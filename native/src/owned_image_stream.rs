//! Bounded retained image tiles and a real streaming PNG encoder.
//! Pixels remain f32 until final conventional quantization. Every overlapping
//! tile participates in a measured linear-light, premultiplied-alpha partition
//! of unity. Disagreement is independently measured before output publication.
use crate::{operative::{Budget,tasks::{TaskReadBinding,TaskOutputWriter}},Result};
use serde_json::{json,Value};
use std::collections::VecDeque;
const CACHE:usize=65536;
fn count(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: actual image extent")?)?)}
fn scalar(v:&Value)->Result<f64>{v.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_TYPE: finite actual image scalar".into())}
fn mul(a:usize,z:usize)->Result<usize>{a.checked_mul(z).ok_or_else(||"E_LIMIT: actual image byte extent".into())}
fn reserve(bytes:u64,b:&mut Budget<'_>)->Result<()>{b.limits.memory_bytes=b.limits.memory_bytes.checked_sub(bytes).filter(|n|*n>=16<<20).ok_or("E_RESOURCE_EXHAUSTED: bounded image plus authenticated journal memory")?;Ok(())}
fn extent(v:&Value)->Result<[usize;2]>{let row=v.as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual width/height")?;let result=[count(&row[0])?,count(&row[1])?];if result.contains(&0){return Err("E_TYPE: positive image extent".into());}Ok(result)}
fn word(bytes:&[u8],offset:usize)->Result<usize>{Ok(usize::try_from(u64::from_le_bytes(bytes.get(offset..offset+8).ok_or("E_INTEGRITY: actual tile header")?.try_into()?))?)}
pub(crate) fn retain(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    let media=&inputs["media"];let image=&media["pixels"];let shape=image["shape"].as_array().filter(|s|s.len()==4&&s[0]==1).ok_or("E_TYPE: actual NCHW image tile")?;
    let channels=count(&shape[1])?;let height=count(&shape[2])?;let width=count(&shape[3])?;let origin=media["origin"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: exact global tile origin")?;
    if !matches!(channels,3|4)||width==0||height==0||mul(width,height)?>count(&program["maximumTilePixels"])?{return Err("E_RESOURCE_EXHAUSTED: actual generated image tile extent".into());}
    let x=count(&origin[0])?;let y=count(&origin[1])?;let pixels=mul(width,height)?;let samples=mul(pixels,channels)?;let values=image["values"].as_array().filter(|v|v.len()==samples).ok_or("E_TYPE: complete actual image tile values")?;
    let wide=program["sampleFormat"]=="float64";if program.get("sampleFormat").is_some()&&!wide&&program["sampleFormat"]!="float32"{return Err("E_TYPE: actual retained pixel precision".into());}
    let scalar_bytes=if wide{8}else{4};let bytes=mul(mul(pixels,channels)?,scalar_bytes)?;let mut header=Vec::with_capacity(64);header.extend_from_slice(if wide{b"ASTILE02"}else{b"ASTILE01"});
    for value in [width,height,x,y,channels,bytes,0]{header.extend_from_slice(&(value as u64).to_le_bytes());}
    reserve(CACHE as u64,b)?;let mut writer=binding.output_writer(namespace,revision,b)?;writer.write(&header,b)?;let mut buffer=Vec::with_capacity(CACHE);
    for pixel in 0..pixels{b.charge(channels as u64+1,0)?;for channel in 0..channels{let value=scalar(&values[channel*pixels+pixel])?;let stored=value as f32;
        if !(-1.0..=1.0).contains(&value)||!wide&&(!stored.is_finite()||f64::from(stored)!=value){return Err("E_PRECISION: retained image tile must preserve every actual declared-precision sample".into());}
        if wide{buffer.extend_from_slice(&value.to_le_bytes());}else{buffer.extend_from_slice(&stored.to_le_bytes());}if buffer.len()==CACHE{writer.write(&buffer,b)?;buffer.clear();}}}
    if !buffer.is_empty(){writer.write(&buffer,b)?;}drop(buffer);b.limits.memory_bytes+=CACHE as u64;let reference=writer.finish(b)?;
    Ok(json!({"bytes":reference,"sha256":reference["sha256"],"mime":"application/vnd.asterion.image-tile","format":"asterion-image-tile"}))
}
struct Tile{id:String,x:usize,y:usize,width:usize,height:usize,channels:usize,scalar_bytes:usize,bytes:usize}
struct Cached{tile:usize,start:usize,bytes:Vec<u8>}
struct Source<'a>{binding:&'a TaskReadBinding,tiles:Vec<Tile>,cache:VecDeque<Cached>,slots:usize,columns:usize,rows:usize,stride:[usize;2],extent:[usize;2],overlap:usize,reserved:u64}
impl<'a> Source<'a>{
    fn read(value:&Value,program:&Value,binding:&'a TaskReadBinding,b:&mut Budget<'_>)->Result<Self>{let image=extent(&value["extent"])?;let tile=extent(&value["tileExtent"])?;let overlap=count(&value["overlap"])?;
        if overlap==0||overlap>=tile[0]||overlap>=tile[1]||mul(image[0],image[1])?>count(&program["maximumPixels"])?||mul(tile[0],tile[1])?>count(&program["maximumTilePixels"])?{return Err("E_RESOURCE_EXHAUSTED: actual tile/output extent or overlap".into());}
        let stride=[tile[0]-overlap,tile[1]-overlap];let columns=image[0].saturating_sub(overlap).div_ceil(stride[0]).max(1);let height=image[1].saturating_sub(overlap).div_ceil(stride[1]).max(1);
        let rows=value["tiles"].as_array().ok_or("E_TYPE: actual retained image tile manifest")?;if rows.len()!=mul(columns,height)?||rows.len()>count(&program["maximumTiles"])?{return Err("E_SCOPE: complete exact row-major image tile coverage".into());}
        let slots=count(&program["cacheBlocks"])?;if slots==0{return Err("E_RESOURCE_EXHAUSTED: actual image tile cache".into());}
        let reserved=mul(slots,CACHE+32)?.checked_add(mul(rows.len(),512)?).and_then(|n|n.checked_add(2<<20)).ok_or("E_LIMIT: actual tile cache and descriptor working memory")? as u64;reserve(reserved,b)?;
        let mut tiles=Vec::with_capacity(rows.len());for(i,row)in rows.iter().enumerate(){b.charge(1,0)?;let handle=&row["retained"];let actual=binding.actual_handle(handle)?;
            if actual.media_type!="application/vnd.asterion.image-tile"{return Err("E_TYPE: retained artifact is not an exact native image tile".into());}
            let id=crate::operative::field(handle,"artifact")?;let header=binding.read(id,0,64,b)?;
            let scalar_bytes=match header.get(..8){Some(v)if v==b"ASTILE01"=>4,Some(v)if v==b"ASTILE02"=>8,_=>return Err("E_INTEGRITY: actual retained image tile format".into())};
            let width=word(&header,8)?;let h=word(&header,16)?;let x=word(&header,24)?;let y=word(&header,32)?;let channels=word(&header,40)?;let data=word(&header,48)?;
            let expected_bytes=data.checked_add(64).ok_or("E_LIMIT: actual retained image byte extent")?;
            if [width,h]!=tile||x!=mul(i%columns,stride[0])?||y!=mul(i/columns,stride[1])?||!matches!(channels,3|4)||word(&header,56)?!=0||data!=mul(mul(width,h)?,mul(channels,scalar_bytes)?)?||actual.bytes!=expected_bytes as u64{
                return Err("E_INTEGRITY: actual generated tile header differs from the complete native layout".into());}
            tiles.push(Tile{id:id.into(),x,y,width,height:h,channels,scalar_bytes,bytes:expected_bytes});
        }Ok(Self{binding,tiles,cache:VecDeque::with_capacity(slots),slots,columns,rows:height,stride,extent:image,overlap,reserved})
    }
    fn sample(&mut self,tile:usize,x:usize,y:usize,b:&mut Budget<'_>)->Result<[f64;4]>{let row=&self.tiles[tile];let offset=64+((y-row.y)*row.width+x-row.x)*row.channels*row.scalar_bytes;let start=64+(offset-64)/CACHE*CACHE;
        let old=self.cache.iter().position(|v|v.tile==tile&&v.start==start);let entry=if let Some(i)=old{self.cache.remove(i).ok_or("E_INTERNAL: actual tile cache")?}else{
            Cached{tile,start,bytes:self.binding.read(&row.id,start as u64,(start+CACHE+32).min(row.bytes)as u64,b)?}};
        let mut result=[0.,0.,0.,1.];for(channel,value)in result.iter_mut().enumerate().take(row.channels){let at=offset-entry.start+channel*row.scalar_bytes;
            let actual=if row.scalar_bytes==8{f64::from_le_bytes(entry.bytes.get(at..at+8).ok_or("E_INTEGRITY: actual f64 tile channel bytes")?.try_into()?)}else{f64::from(f32::from_le_bytes(entry.bytes.get(at..at+4).ok_or("E_INTEGRITY: actual f32 tile channel bytes")?.try_into()?))};
            if !actual.is_finite()||!(-1.0..=1.0).contains(&actual){return Err("E_NUMERIC: actual retained tile sample domain".into());}*value=(actual+1.)*0.5;}
        if self.cache.len()==self.slots{self.cache.pop_back();}self.cache.push_front(entry);Ok(result)
    }
    fn contributors(&self,x:usize,y:usize)->Vec<(usize,f64)>{let cx=(x/self.stride[0]).min(self.columns-1);let cy=(y/self.stride[1]).min(self.rows-1);let mut out=Vec::new();
        let nx=self.overlap.div_ceil(self.stride[0])+1;let ny=self.overlap.div_ceil(self.stride[1])+1;
        for row in cy.saturating_sub(ny)..=cy{for column in cx.saturating_sub(nx)..=cx{let i=row*self.columns+column;let t=&self.tiles[i];if x<t.x||y<t.y||x>=t.x+t.width||y>=t.y+t.height{continue;}
            let axis=|p:usize,start:usize,width:usize,total:usize|{let local=p-start;let mut w=1f64;if start>0&&local<self.overlap{w*= (local as f64+0.5)/self.overlap as f64;}
                if start+width<total&&local>=width-self.overlap{w*= (width as f64-local as f64-0.5)/self.overlap as f64;}w};
            out.push((i,axis(x,t.x,t.width,self.extent[0])*axis(y,t.y,t.height,self.extent[1])));}}
        out
    }
}
fn linear(v:f64)->f64{if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}}
fn srgb(v:f64)->f64{if v<=0.0031308{12.92*v}else{1.055*v.powf(1./2.4)-0.055}}
fn crc(kind:&[u8;4],bytes:&[u8])->u32{let mut crc=!0u32;for &byte in kind.iter().chain(bytes){crc^=u32::from(byte);for _ in 0..8{crc=(crc>>1)^(0xedb88320u32&0u32.wrapping_sub(crc&1));}}!crc}
fn chunk(kind:&[u8;4],bytes:&[u8],writer:&mut TaskOutputWriter,b:&mut Budget<'_>)->Result<()>{b.charge(bytes.len()as u64*8+32,0)?;writer.write(&u32::try_from(bytes.len())?.to_be_bytes(),b)?;writer.write(kind,b)?;writer.write(bytes,b)?;writer.write(&crc(kind,bytes).to_be_bytes(),b)}
fn compress(compressor:&mut flate2::Compress,input:&[u8],finish:bool,writer:&mut TaskOutputWriter,b:&mut Budget<'_>)->Result<()>{let mut offset=0;let mut buffer=[0u8;CACHE];
    loop{let before_in=compressor.total_in();let before_out=compressor.total_out();b.charge((input.len()-offset)as u64+1,0)?;
        let status=compressor.compress(&input[offset..],&mut buffer,if finish{flate2::FlushCompress::Finish}else{flate2::FlushCompress::None})?;
        let read=usize::try_from(compressor.total_in()-before_in)?;let written=usize::try_from(compressor.total_out()-before_out)?;offset+=read;
        if written>0{chunk(b"IDAT",&buffer[..written],writer,b)?;}if status==flate2::Status::StreamEnd{return Ok(());}if !finish&&offset==input.len(){return Ok(());}
        if read==0&&written==0{return Err("E_CODEC: actual streaming PNG deflate made no progress".into());}
    }
}
pub(crate) fn encode(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    let value=&inputs["media"];if value["schema"]!="asterion.image-tiles/1"||program["format"]!="png"||program["layout"]!="image-tiles"{return Err("E_TYPE: actual complete native image tile export".into());}
    let mut source=Source::read(value,program,binding,b)?;let bitdepth=count(&program["bitDepth"])?;if !matches!(bitdepth,8|16){return Err("E_TYPE: actual PNG precision".into());}
    let tolerance=scalar(&program["maximumOverlapRms"])?;let maximum=scalar(&program["maximumOverlapAbsolute"])?;if tolerance<0.||maximum<0.{return Err("E_TYPE: actual overlap quality tolerance".into());}
    let mut writer=binding.output_writer(namespace,revision,b)?;writer.write(b"\x89PNG\r\n\x1a\n",b)?;let mut header=Vec::new();header.extend_from_slice(&u32::try_from(source.extent[0])?.to_be_bytes());header.extend_from_slice(&u32::try_from(source.extent[1])?.to_be_bytes());header.extend_from_slice(&[bitdepth as u8,6,0,0,0]);chunk(b"IHDR",&header,&mut writer,b)?;chunk(b"sRGB",&[0],&mut writer,b)?;
    let compression=count(&program["compressionLevel"])?;if compression>9{return Err("E_TYPE: actual PNG zlib compression level".into());}
    let mut compressor=flate2::Compress::new(flate2::Compression::new(compression as u32),true);let mut buffer=Vec::with_capacity(CACHE);let mut error=0.;let mut compared=0u64;let mut max_error=0f64;
    for y in 0..source.extent[1]{buffer.push(0);for x in 0..source.extent[0]{let contributors=source.contributors(x,y);b.charge(contributors.len()as u64*64+1,0)?;
        if contributors.is_empty(){return Err("E_INTEGRITY: actual output pixel has no owned generated tile".into());}let mut values=Vec::new();let mut total=0.;let mut color=[0.;4];
        for(tile,w)in contributors{let mut rgba=source.sample(tile,x,y,b)?;for i in 0..3{rgba[i]=linear(rgba[i])*rgba[3];}for i in 0..4{color[i]+=rgba[i]*w;}total+=w;values.push(rgba);}
        for v in &mut color{*v/=total;}if values.len()>1{for rgba in &values{for i in 0..4{let delta=(rgba[i]-color[i]).abs();max_error=max_error.max(delta);error+=delta*delta;compared=compared.checked_add(1).ok_or("E_LIMIT: actual overlap measurements")?;}}}
        for i in 0..4{let actual=if i==3{color[i]}else if color[3]>0.{srgb((color[i]/color[3]).clamp(0.,1.))}else{0.};let limit=if bitdepth==8{255.}else{65535.};let sample=(actual.clamp(0.,1.)*limit).round()as u16;
            if bitdepth==8{buffer.push(sample as u8);}else{buffer.extend_from_slice(&sample.to_be_bytes());}
            if buffer.len()>=CACHE-8{compress(&mut compressor,&buffer,false,&mut writer,b)?;buffer.clear();}}
    }}if !buffer.is_empty(){compress(&mut compressor,&buffer,false,&mut writer,b)?;}compress(&mut compressor,&[],true,&mut writer,b)?;
    let rms=if compared>0{(error/compared as f64).sqrt()}else{0.};if !rms.is_finite()||rms>tolerance||max_error>maximum{return Err("E_UNACCEPTED: actual independently generated tile overlap exceeds the acquired image fidelity contract".into());}
    chunk(b"IEND",&[],&mut writer,b)?;let extent=source.extent;let reserved=source.reserved;drop(source);drop(buffer);drop(compressor);b.limits.memory_bytes+=reserved;let reference=writer.finish(b)?;
    Ok(json!({"bytes":reference,"sha256":reference["sha256"],"mime":"image/png","format":"png","metadata":{"extent":extent,"bitDepth":bitdepth,
        "overlapRms":rms,"maximumOverlapDifference":max_error,"comparedChannels":compared,"blend":"linear-srgb-premultiplied-alpha-partition-of-unity","completePixelCoverage":true,"independentIdentityAndArtisticAcceptance":"pending"}}))
}

#[cfg(test)]
#[path="owned_image_stream_tests.rs"]
mod future_native_image_regressions;
