//! Streaming, checked PNG conditioning for E01/E02. The source remains an
//! immutable compressed resource. Supports all legal still PNG sample formats
//! and Adam7; presentation orientation is applied before window sampling.
//! Source code values are conditioned to the existing 8-bit RGBA input
//! semantics, not falsely interpreted as calibrated scene radiance.
use super::{amount,image_header,span,be32};
use crate::{owned_inference::Budget,Result};
use image::RgbaImage;
use std::sync::atomic::AtomicBool;

const SCRATCH:usize=512*1024;
const ADAM7:[(usize,usize,usize,usize);7]=[
    (0,0,8,8),(4,0,8,8),(0,4,4,8),(2,0,4,4),
    (0,2,2,4),(1,0,2,2),(0,1,1,2)];

fn checked_add(a:usize,z:usize)->Result<usize>{a.checked_add(z).ok_or_else(||"E_LIMIT: PNG conditioning allocation".into())}
fn checked_product(values:&[usize])->Result<usize>{values.iter().try_fold(1,|a,n|amount(a,*n))}
fn filled<T:Clone>(count:usize,value:T)->Result<Vec<T>>{
    let mut out=Vec::new();out.try_reserve_exact(count)?;out.resize(count,value);Ok(out)
}
fn pass_count(size:usize,start:usize,stride:usize)->usize{
    if size<=start{0}else{(size-start-1)/stride+1}
}
fn row_bytes(width:usize,samples:usize,depth:usize)->Result<usize>{
    Ok(checked_add(checked_product(&[width,samples,depth])?,7)?/8)
}
struct Header<'a>{width:usize,height:usize,depth:usize,color:u8,samples:usize,
    interlaced:bool,orientation:u16,palette:Option<&'a[u8]>,transparency:Option<&'a[u8]>,
    compressed:u64}
impl<'a> Header<'a>{
    fn parse(raw:&'a[u8],maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        // Shared strict dimensions, EXIF, every chunk CRC, terminal extent,
        // and exclusion of hidden animation are verified before inflation.
        let(w,h,orientation)=image_header(raw,image::ImageFormat::Png,b,c)?;
        let(width,height)=(usize::try_from(w)?,usize::try_from(h)?);
        if amount(width,height)?>maximum{return Err("E_BUDGET: actual original PNG pixel extent".into());}
        let ihdr=span(raw,16,13)?;
        let depth=usize::from(ihdr[8]);let color=ihdr[9];
        let samples=match(color,depth){
            (0,1|2|4|8|16)=>1,(2,8|16)=>3,(3,1|2|4|8)=>1,
            (4,8|16)=>2,(6,8|16)=>4,
            _=>return Err("E_TYPE: actual PNG color/depth combination".into()),
        };
        if ihdr[10]!=0||ihdr[11]!=0||ihdr[12]>1{return Err("E_TYPE: PNG compression/filter/interlace method".into());}
        let(mut palette,mut transparency)=(None,None);
        let(mut idat,mut closed)=(false,false);
        let mut compressed=0u64;let mut pos=8usize;
        while pos<raw.len(){
            b.charge(1,c)?;
            let n=usize::try_from(be32(raw,pos)?)?;
            let k=span(raw,checked_add(pos,4)?,4)?;
            let data=span(raw,checked_add(pos,8)?,n)?;
            pos=checked_add(pos,checked_add(n,12)?)?;
            if !k.iter().all(u8::is_ascii_alphabetic)||!k[2].is_ascii_uppercase(){
                return Err("E_TYPE: actual PNG chunk identifier".into());
            }
            if idat&&k!=b"IDAT"{closed=true;}
            match k{
                b"IHDR"=>{},
                b"PLTE"=>{
                    if idat||palette.is_some()||transparency.is_some()||matches!(color,0|4)
                        ||n==0||n%3!=0||n>768||(color==3&&n/3>1usize<<depth){
                        return Err("E_TYPE: actual PNG palette extent/order".into());
                    }
                    palette=Some(data);
                },
                b"tRNS"=>{
                    let valid=match color{
                        0=>n==2,2=>n==6,3=>palette.is_some_and(|p|n>0&&n<=p.len()/3),_=>false,
                    };
                    if idat||transparency.is_some()||!valid{return Err("E_TYPE: actual PNG transparency extent/order".into());}
                    // Transparent values are in the original sample domain.
                    if color!=3{
                        let max=(1u32<<depth)-1;
                        if data.chunks_exact(2).any(|p|u32::from(u16::from_be_bytes([p[0],p[1]]))>max){
                            return Err("E_TYPE: PNG transparent sample exceeds source depth".into());
                        }
                    }
                    transparency=Some(data);
                },
                b"IDAT"=>{
                    if closed||(color==3&&palette.is_none()){
                        return Err("E_TYPE: noncontiguous PNG data or missing indexed palette".into());
                    }
                    idat=true;compressed=compressed.checked_add(u64::try_from(n)?).ok_or("E_LIMIT: PNG compressed extent")?;
                },
                b"IEND"=>break,
                _ if k[0].is_ascii_uppercase()=>return Err("E_UNSUPPORTED: unknown critical PNG chunk".into()),
                _=>{},
            }
        }
        if !idat||compressed==0{return Err("E_TRUNCATED: PNG has no compressed image stream".into());}
        Ok(Self{width,height,depth,color,samples,interlaced:ihdr[12]==1,orientation,palette,transparency,compressed})
    }
    fn display_extent(&self)->(usize,usize){
        if self.orientation>=5{(self.height,self.width)}else{(self.width,self.height)}
    }
    fn sample(&self,row:&[u8],index:usize)->u16{
        match self.depth{
            16=>u16::from_be_bytes([row[index*2],row[index*2+1]]),
            8=>u16::from(row[index]),
            n=>{let bit=index*n;u16::from((row[bit/8]>>(8-n-bit%8))&((1u8<<n)-1))}
        }
    }
    fn rgba(&self,row:&[u8],pixel:usize)->Result<[u8;4]>{
        let at=pixel*self.samples;let sample=|i|self.sample(row,at+i);
        let max=(1u32<<self.depth)-1;
        let to_byte=|n:u16|((u32::from(n)*255+max/2)/max)as u8;
        let transparent=|i:usize|self.transparency.map(|p|u16::from_be_bytes([p[i*2],p[i*2+1]]));
        Ok(match self.color{
            0=>{let n=sample(0);let v=to_byte(n);[v,v,v,if transparent(0)==Some(n){0}else{255}]},
            2=>{let rgb=[sample(0),sample(1),sample(2)];[to_byte(rgb[0]),to_byte(rgb[1]),to_byte(rgb[2]),
                if (0..3).all(|i|transparent(i)==Some(rgb[i])){0}else{255}]},
            3=>{let i=usize::from(sample(0));let p=self.palette.ok_or("E_TYPE: missing PNG palette")?;
                let rgb=p.get(i*3..i*3+3).ok_or("E_INTEGRITY: PNG palette index outside actual entries")?;
                [rgb[0],rgb[1],rgb[2],self.transparency.and_then(|t|t.get(i)).copied().unwrap_or(255)]},
            4=>{let v=to_byte(sample(0));[v,v,v,to_byte(sample(1))]},
            6=>[to_byte(sample(0)),to_byte(sample(1)),to_byte(sample(2)),to_byte(sample(3))],
            _=>return Err("E_TYPE: unsupported PNG sample layout".into()),
        })
    }
}

/// A single zlib stream spanning adjacent IDAT chunks. No concatenated
/// compressed allocation or expanded canvas. StreamEnd and exact compressed
/// consumption are required, not merely a successful number of output rows.
struct Inflate<'a>{
    raw:&'a[u8],next:usize,at:usize,end:usize,ended:bool,z:flate2::Decompress
}
impl<'a> Inflate<'a>{
    fn new(raw:&'a[u8])->Self{Self{raw,next:8,at:0,end:0,ended:false,z:flate2::Decompress::new(true)}}
    fn refill(&mut self)->Result<()>{
        while self.at==self.end&&self.next<self.raw.len(){
            let n=usize::try_from(be32(self.raw,self.next)?)?;
            let kind=span(self.raw,checked_add(self.next,4)?,4)?;
            let start=checked_add(self.next,8)?;let end=checked_add(start,n)?;
            self.next=checked_add(end,4)?;
            if kind==b"IDAT"{self.at=start;self.end=end;}
        }
        Ok(())
    }
    fn read(&mut self,out:&mut[u8],b:&mut Budget,c:&AtomicBool)->Result<usize>{
        if self.ended{return Ok(0);}
        if out.is_empty(){return Ok(0);}
        loop{
            b.charge(0,c)?;self.refill()?;
            let take=(self.end-self.at).min(65536);
            let input=span(self.raw,self.at,take)?;
            let a=self.z.total_in();let z=self.z.total_out();
            let status=self.z.decompress(input,out,if take==0{flate2::FlushDecompress::Finish}else{flate2::FlushDecompress::None})?;
            let consumed=usize::try_from(self.z.total_in()-a)?;
            let produced=usize::try_from(self.z.total_out()-z)?;
            self.at=checked_add(self.at,consumed)?;
            if status==flate2::Status::StreamEnd{self.ended=true;}
            if produced!=0||self.ended{return Ok(produced);}
            if consumed==0{return Err("E_TRUNCATED: PNG deflate did not reach a complete stream".into());}
        }
    }
    fn exact(&mut self,mut out:&mut[u8],b:&mut Budget,c:&AtomicBool)->Result<()>{
        while !out.is_empty(){
            let n=self.read(out,b,c)?;
            if n==0{return Err("E_TRUNCATED: PNG scanline data".into());}
            out=&mut out[n..];
        }
        Ok(())
    }
    fn finish(&mut self,total:u64,b:&mut Budget,c:&AtomicBool)->Result<()>{
        let mut extra=[0u8;1];
        if self.read(&mut extra,b,c)?!=0||!self.ended||self.z.total_in()!=total{
            return Err("E_INTEGRITY: PNG expanded or compressed stream exceeds the exact source image".into());
        }
        Ok(())
    }
}

fn paeth(a:u8,b:u8,c:u8)->u8{
    let(a,b,c)=(i32::from(a),i32::from(b),i32::from(c));let p=a+b-c;
    let(pa,pb,pc)=((p-a).abs(),(p-b).abs(),(p-c).abs());
    if pa<=pb&&pa<=pc{a as u8}else if pb<=pc{b as u8}else{c as u8}
}
fn unfilter(filter:u8,current:&mut[u8],previous:&[u8],step:usize)->Result<()>{
    if filter>4{return Err("E_TYPE: invalid PNG scanline filter".into());}
    for i in 0..current.len(){
        let a=if i>=step{current[i-step]}else{0};
        let z=previous[i];let d=if i>=step{previous[i-step]}else{0};
        let prediction=match filter{
            0=>0,1=>a,2=>z,3=>((u16::from(a)+u16::from(z))/2)as u8,4=>paeth(a,z,d),_=>unreachable!(),
        };
        current[i]=current[i].wrapping_add(prediction);
    }
    Ok(())
}

fn sinc(x:f64)->f64{
    if x==0.{1.}else if x.fract()==0.{0.}else{let p=std::f64::consts::PI*x;p.sin()/p}
}
fn lanczos(x:f64)->f64{if x.abs()>=3.{0.}else{sinc(x)*sinc(x/3.)}}

/// Separable source-pixel-center Lanczos3 on the explicitly selected
/// oriented window. Only destination-axis normalization and one row/column
/// of contributions are retained. The final destination is the sole raster.
struct Axis{
    begin:usize,end:usize,output:usize,ratio:f64,scale:f64,normal:Vec<f64>
}
impl Axis{
    fn new(begin:usize,length:usize,output:usize,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if length==0||output==0{return Err("E_TYPE: empty PNG conditioning axis".into());}
        let end=checked_add(begin,length)?;
        let ratio=length as f64/output as f64;let scale=ratio.max(1.);
        let mut axis=Self{begin,end,output,ratio,scale,normal:filled(output,0.)?};
        for dest in 0..output{
            let center=axis.center(dest);let support=3.*scale;
            let first=((center-support).ceil().max(begin as f64))as usize;
            let last=((center+support).floor().min((end-1)as f64))as usize;
            if first>last{return Err("E_INTEGRITY: empty PNG filter support".into());}
            b.charge(u64::try_from(last-first+1)?.checked_mul(32).ok_or("E_LIMIT: PNG filter normalization work")?,c)?;
            let mut norm=0.;for x in first..=last{norm+=lanczos((x as f64-center)/scale);}
            if !norm.is_finite()||norm.abs()<1e-12{return Err("E_INTEGRITY: degenerate PNG filter normalization".into());}
            axis.normal[dest]=norm;
        }
        Ok(axis)
    }
    fn center(&self,dest:usize)->f64{self.begin as f64+(dest as f64+0.5)*self.ratio-0.5}
    fn destinations(&self,source:usize)->std::ops::Range<usize>{
        if source<self.begin||source>=self.end{return 0..0;}
        let s=source as f64+0.5-self.begin as f64;let support=3.*self.scale;
        // A conservative one-index margin avoids excluding a nonzero tap
        // due to floating-point rounding; weight() discards zero support.
        let first=(((s-support)/self.ratio-0.5).floor().max(0.))as usize;
        let end=(((s+support)/self.ratio-0.5).ceil()+1.).max(0.)as usize;
        first.min(self.output)..end.min(self.output)
    }
    fn weight(&self,source:usize,dest:usize)->f64{
        lanczos((source as f64-self.center(dest))/self.scale)/self.normal[dest]
    }
}
fn oriented(header:&Header<'_>,x:usize,y:usize)->(usize,usize){
    match header.orientation{
        1=>(x,y),2=>(header.width-1-x,y),3=>(header.width-1-x,header.height-1-y),
        4=>(x,header.height-1-y),5=>(y,x),6=>(header.height-1-y,x),
        7=>(header.height-1-y,header.width-1-x),8=>(y,header.width-1-x),
        _=>unreachable!(),
    }
}
fn construct(raw:&[u8],header:&Header<'_>,window:[usize;4],output:[usize;2],b:&mut Budget,c:&AtomicBool)->Result<RgbaImage>{
    let[x,y,w,h]=window;let[ow,oh]=output;
    let ax=Axis::new(x,w,ow,b,c)?;let ay=Axis::new(y,h,oh,b,c)?;
    let count=amount(ow,oh)?;
    let mut accum=filled(count,[0f64;4])?;
    let mut mixed=filled(ow.max(oh),[0f64;4])?;
    let max_row=row_bytes(header.width,header.samples,header.depth)?;
    let mut current=filled(max_row,0u8)?;let mut previous=filled(max_row,0u8)?;
    let bpp=checked_add(amount(header.samples,header.depth)?,7)?/8;
    let mut stream=Inflate::new(raw);
    let plain=[(0usize,0usize,1usize,1usize)];
    let passes=if header.interlaced{ADAM7.as_slice()}else{plain.as_slice()};
    for &(sx,sy,dx,dy) in passes{
        let pw=pass_count(header.width,sx,dx);let ph=pass_count(header.height,sy,dy);
        if pw==0||ph==0{continue;}
        let len=row_bytes(pw,header.samples,header.depth)?;
        previous[..len].fill(0);
        for py in 0..ph{
            let charge=u64::try_from(len)?.checked_mul(24).and_then(|n|n.checked_add(u64::try_from(pw).ok()?.checked_mul(12)?)).ok_or("E_LIMIT: PNG scanline work")?;
            b.charge(charge,c)?;
            let mut filter=[0u8;1];stream.exact(&mut filter,b,c)?;
            stream.exact(&mut current[..len],b,c)?;
            unfilter(filter[0],&mut current[..len],&previous[..len],bpp)?;
            let raw_y=sy+py*dy;
            let transposed=header.orientation>=5;
            let(first_x,first_y)=oriented(header,sx,raw_y);
            let(along,fixed,fixed_coord)=if transposed{(&ay,&ax,first_x)}else{(&ax,&ay,first_y)};
            let fixed_dest=fixed.destinations(fixed_coord);
            // The whole stream is decoded and validated even for a crop;
            // out-of-window pixels are not retained in the output.
            mixed[..along.output].fill([0.;4]);
            for px in 0..pw{
                let raw_x=sx+px*dx;
                let rgba=header.rgba(&current[..len],px)?;
                if fixed_dest.is_empty(){continue;}
                let(tx,ty)=oriented(header,raw_x,raw_y);
                let coord=if transposed{ty}else{tx};
                let dests=along.destinations(coord);
                b.charge(u64::try_from(dests.len())?.checked_mul(40).ok_or("E_LIMIT: PNG horizontal sample work")?,c)?;
                for dest in dests{
                    let weight=along.weight(coord,dest);
                    for k in 0..4{mixed[dest][k]+=weight*f64::from(rgba[k]);}
                }
            }
            if !fixed_dest.is_empty(){
                b.charge(u64::try_from(checked_product(&[fixed_dest.len(),along.output,12])?)?,c)?;
                for dest in fixed_dest{
                    let weight=fixed.weight(fixed_coord,dest);
                    for i in 0..along.output{
                        let index=if transposed{i*ow+dest}else{dest*ow+i};
                        for k in 0..4{accum[index][k]+=weight*mixed[i][k];}
                    }
                }
            }
            std::mem::swap(&mut current,&mut previous);
        }
    }
    stream.finish(header.compressed,b,c)?;
    let mut bytes=Vec::new();bytes.try_reserve_exact(amount(count,4)?)?;
    b.charge(u64::try_from(count)?.checked_mul(8).ok_or("E_LIMIT: PNG output quantization work")?,c)?;
    for pixel in accum{for value in pixel{
        if !value.is_finite(){return Err("E_INTEGRITY: nonfinite PNG conditioning sample".into());}
        bytes.push(value.round().clamp(0.,255.)as u8);
    }}
    RgbaImage::from_raw(u32::try_from(ow)?,u32::try_from(oh)?,bytes).ok_or_else(||"E_INTEGRITY: actual conditioned PNG extent".into())
}

/// Window = [oriented x, oriented y, width, height]. Output extent is [w,h].
/// Caller owns the returned RGBA8 allocation and releases 4*w*h bytes.
pub(crate) fn decode_png_conditioning(raw:&[u8],maximum:usize,window:Option<[u32;4]>,output:[u32;2],b:&mut Budget,c:&AtomicBool)->Result<(RgbaImage,(u32,u32),[u32;4])>{
    let header=Header::parse(raw,maximum,b,c)?;
    let(dw,dh)=header.display_extent();
    let selected=window.unwrap_or([0,0,u32::try_from(dw)?,u32::try_from(dh)?]);
    let[x,y,w,h]=selected.map(|v|v as usize);
    let[ow,oh]=output.map(|v|v as usize);
    if w==0||h==0||ow==0||oh==0||checked_add(x,w)?>dw||checked_add(y,h)?>dh{
        return Err("E_TYPE: PNG conditioning window or output outside admitted extent".into());
    }
    let pixels=amount(ow,oh)?;
    if pixels>maximum{return Err("E_BUDGET: actual PNG conditioning output extent".into());}
    let retained=amount(pixels,4)?;
    let row=amount(row_bytes(header.width,header.samples,header.depth)?,2)?;
    let scratch=[SCRATCH,row,amount(pixels,32)?,amount(ow.max(oh),32)?,amount(checked_add(ow,oh)?,8)?]
        .into_iter().try_fold(0usize,checked_add)?;
    let reservation=u64::try_from(checked_add(retained,scratch)?)?;
    // The compressed decoder consumes bounded slices and exact scanline
    // output. Charge input work before handing it to the zlib implementation.
    b.charge(header.compressed.checked_mul(16).ok_or("E_LIMIT: PNG compressed decoding work")?,c)?;
    b.reserve(reservation)?;
    let result=construct(raw,&header,[x,y,w,h],[ow,oh],b,c);
    b.release(if result.is_ok(){u64::try_from(scratch)?}else{reservation});
    Ok((result?,(u32::try_from(dw)?,u32::try_from(dh)?),selected))
}

#[cfg(test)]
mod future_tests{
    use super::*;
    use std::io::Write;
    fn png(width:u32,height:u32,depth:u8,color:u8,interlace:u8,extra:&[(&[u8;4],&[u8])],rows:&[u8])->Vec<u8>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<30);
        let mut bytes=Vec::with_capacity(rows.len()*2+4096);bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut header=Vec::new();header.extend_from_slice(&width.to_be_bytes());header.extend_from_slice(&height.to_be_bytes());header.extend_from_slice(&[depth,color,0,0,interlace]);
        super::super::png_chunk(&mut bytes,b"IHDR",&header,&mut b,&c).unwrap();
        for &(kind,data) in extra{super::super::png_chunk(&mut bytes,kind,data,&mut b,&c).unwrap();}
        let mut encoder=flate2::write::ZlibEncoder::new(Vec::new(),flate2::Compression::fast());encoder.write_all(rows).unwrap();
        let compressed=encoder.finish().unwrap();
        for part in compressed.chunks(7){super::super::png_chunk(&mut bytes,b"IDAT",part,&mut b,&c).unwrap();}
        super::super::png_chunk(&mut bytes,b"IEND",&[],&mut b,&c).unwrap();bytes
    }
    #[test]
    fn native_window_preserves_original_code_values_and_palette_alpha(){
        let raw=png(4,1,2,3,0,&[(b"PLTE",&[255,0,0,0,255,0,0,0,255,255,255,255]),(b"tRNS",&[0,64,128,255])],&[0,0b00011011]);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<30);
        let(image,extent,window)=decode_png_conditioning(&raw,100,Some([1,0,2,1]),[2,1],&mut b,&c).unwrap();
        assert_eq!(extent,(4,1));assert_eq!(window,[1,0,2,1]);
        assert_eq!(image.into_raw(),vec![0,255,0,64,0,0,255,128]);assert_eq!(b.live_bytes,8);
    }
    #[test]
    fn adam7_reassembles_pass_pixels_without_full_source_canvas(){
        let mut rows=Vec::new();
        for(sx,sy,dx,dy)in ADAM7{
            let pw=pass_count(9,sx,dx);let ph=pass_count(9,sy,dy);
            if pw==0||ph==0{continue;}
            for y in 0..ph{rows.push(0);for x in 0..pw{
                rows.extend_from_slice(&[(sx+x*dx)as u8,(sy+y*dy)as u8,91,255]);
            }}
        }
        let raw=png(9,9,8,6,1,&[],&rows);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<30);
        let(image,_,_)=decode_png_conditioning(&raw,100,Some([3,5,4,3]),[4,3],&mut b,&c).unwrap();
        for(y,row)in image.rows().enumerate(){for(x,pixel)in row.enumerate(){assert_eq!(pixel.0,[(x+3)as u8,(y+5)as u8,91,255]);}}
    }
    #[test]
    fn conditioning_rejects_excess_expansion_and_preserves_failed_work(){
        let raw=png(1,1,8,6,0,&[],&[0,1,2,3,4,5]);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<30);
        assert!(decode_png_conditioning(&raw,100,None,[1,1],&mut b,&c).is_err());
        assert!(b.work>0);assert_eq!(b.live_bytes,0);
    }
    #[test]
    fn large_constant_source_fits_small_decode_budget(){
        let(w,h)=(2048usize,1024usize);
        let mut rows=vec![0;(w*4+1)*h];
        for row in rows.chunks_exact_mut(w*4+1){for p in row[1..].chunks_exact_mut(4){p.copy_from_slice(&[19,70,133,255]);}}
        let raw=png(w as u32,h as u32,8,6,0,&[],&rows);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,10_000_000_000);
        let(image,_,_)=decode_png_conditioning(&raw,w*h,None,[17,11],&mut b,&c).unwrap();
        assert!(image.pixels().all(|p|p.0==[19,70,133,255]));
        assert!(b.peak_bytes<(w*h*4)as u64);
    }
}
