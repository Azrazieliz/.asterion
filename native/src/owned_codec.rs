//! Generic portable conventional-media codecs used by file-owned programs.
//! Domain construction, source roles, sampling and learned state remain owned
//! by the invoking file. This module cannot open a host path or acquire data.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{io::{Cursor,Write},sync::atomic::AtomicBool};

fn integer(v:&Value,key:&str)->Result<usize>{Ok(usize::try_from(v[key].as_u64().ok_or_else(||format!("E_TYPE: codec {key}"))?)?)}
fn number(v:&Value)->Result<f64>{v.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_TYPE: finite media sample".into())}
fn byte_extent(values:&[usize])->Result<usize>{values.iter().try_fold(1usize,|a,n|a.checked_mul(*n).ok_or_else(||"E_LIMIT: media extent".into()))}
fn shape(v:&Value)->Result<Vec<usize>>{v["shape"].as_array().ok_or("E_TYPE: tensor shape")?.iter().map(|n|Ok(usize::try_from(n.as_u64().ok_or("E_TYPE: tensor axis")?)?)).collect()}
fn crc32(bytes:&[u8])->u32{let mut crc=!0u32;for &byte in bytes{crc^=u32::from(byte);for _ in 0..8{crc=(crc>>1)^(0xedb8_8320u32.wrapping_mul(crc&1));}}!crc}
fn png_chunk(out:&mut Vec<u8>,name:&[u8;4],body:&[u8])->Result<()>{out.extend_from_slice(&u32::try_from(body.len())?.to_be_bytes());out.extend_from_slice(name);out.extend_from_slice(body);let start=out.len()-body.len()-4;let checksum=crc32(&out[start..]);out.extend_from_slice(&checksum.to_be_bytes());Ok(())}
fn compressed_rows(rgba:&[u8],width:usize,height:usize)->Result<Vec<u8>>{
    let mut z=flate2::write::ZlibEncoder::new(Vec::new(),flate2::Compression::new(6));
    let row=width.checked_mul(4).ok_or("E_LIMIT: PNG row")?;
    if rgba.len()!=byte_extent(&[row,height])?{return Err("E_TYPE: RGBA extent".into());}
    for pixels in rgba.chunks_exact(row){z.write_all(&[0])?;z.write_all(pixels)?;}Ok(z.finish()?)
}
fn png_header(width:usize,height:usize)->Result<Vec<u8>>{if width==0||height==0{return Err("E_TYPE: positive image extent".into());}let mut h=Vec::new();h.extend_from_slice(&u32::try_from(width)?.to_be_bytes());h.extend_from_slice(&u32::try_from(height)?.to_be_bytes());h.extend_from_slice(&[8,6,0,0,0]);Ok(h)}
fn png(rgba:&[u8],width:usize,height:usize)->Result<Vec<u8>>{let mut out=b"\x89PNG\r\n\x1a\n".to_vec();png_chunk(&mut out,b"IHDR",&png_header(width,height)?)?;png_chunk(&mut out,b"sRGB",&[0])?;png_chunk(&mut out,b"IDAT",&compressed_rows(rgba,width,height)?)?;png_chunk(&mut out,b"IEND",&[])?;Ok(out)}

fn pixels(program:&Value,value:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Vec<u8>>,usize,usize)>{
    let dimensions=shape(value)?;let values=value["values"].as_array().ok_or("E_TYPE: actual pixel values")?;
    if byte_extent(&dimensions)?!=values.len(){return Err("E_TYPE: pixel tensor extent".into());}
    let(layout,domain)=(program["layout"].as_str().ok_or("E_TYPE: image layout")?,program["sampleDomain"].as_str().ok_or("E_TYPE: sample domain")?);
    let(frames,channels,height,width)=match(layout,dimensions.as_slice()){
        ("NCHW",[n,ch,h,w])=>(*n,*ch,*h,*w),("NCTHW",[1,ch,t,h,w])=>(*t,*ch,*h,*w),
        ("NHWC",[n,h,w,ch])=>(*n,*ch,*h,*w),("HWC",[h,w,ch])=>(1,*ch,*h,*w),
        _=>return Err("E_TYPE: native image tensor layout".into()),
    };
    if !matches!(channels,1|3|4)||frames==0||width==0||height==0{return Err("E_TYPE: native pixel channels/extent".into());}
    let bytes=byte_extent(&[frames,width,height,4])?;b.reserve(u64::try_from(bytes)?)?;b.charge(u64::try_from(bytes)?,c)?;
    let mut result=Vec::with_capacity(frames);
    for frame in 0..frames{let mut rgba=vec![0u8;width*height*4];for y in 0..height{for x in 0..width{for channel in 0..4{
        let output=(y*width+x)*4+channel;
        if channel==3&&channels<4{rgba[output]=255;continue;}
        let selected=if channels==1{0}else{channel};
        let index=match layout{"NCHW"=>((frame*channels+selected)*height+y)*width+x,
            "NCTHW"=>((selected*frames+frame)*height+y)*width+x,"NHWC"=>((frame*height+y)*width+x)*channels+selected,
            "HWC"=>(y*width+x)*channels+selected,_=>unreachable!()};
        let value=number(&values[index])?;let scaled=match domain{"signed-unit"=>(value.clamp(-1.0,1.0)+1.0)*127.5,"unit"=>value.clamp(0.0,1.0)*255.0,
            "byte"=>{if value<0.0||value>255.0||value.fract()!=0.0{return Err("E_TYPE: exact byte pixel".into());}value},_=>return Err("E_TYPE: declared pixel domain".into())};
        // Ties-to-even is shared with the acquired torch reference quantizer.
        let floor=libm::floor(scaled);let fraction=scaled-floor;let rounded=if fraction>0.5||(fraction==0.5&&(floor as u64)&1==1){floor+1.0}else{floor};rgba[output]=rounded as u8;
    }}}result.push(rgba);}Ok((result,width,height))
}
fn rational(value:&Value)->Result<(u64,u64)>{
    let numerator=value["numerator"].as_u64().ok_or("E_TYPE: positive frame duration numerator")?;
    let denominator=value["denominator"].as_u64().filter(|n|*n>0).ok_or("E_TYPE: positive frame duration denominator")?;
    if numerator==0{return Err("E_TYPE: positive frame duration".into());}let(mut a,mut d)=(numerator,denominator);while d!=0{let r=a%d;a=d;d=r;}Ok((numerator/a,denominator/a))
}
fn animation(frames:&[Vec<u8>],width:usize,height:usize,durations:&Value,plays:u32)->Result<Vec<u8>>{
    let durations=durations.as_array().filter(|d|d.len()==frames.len()).ok_or("E_TYPE: exact frame schedule")?;
    let mut out=b"\x89PNG\r\n\x1a\n".to_vec();png_chunk(&mut out,b"IHDR",&png_header(width,height)?)?;png_chunk(&mut out,b"sRGB",&[0])?;
    let mut control=Vec::new();control.extend_from_slice(&u32::try_from(frames.len())?.to_be_bytes());control.extend_from_slice(&plays.to_be_bytes());png_chunk(&mut out,b"acTL",&control)?;
    let mut sequence=0u32;
    for(index,frame)in frames.iter().enumerate(){let(n,d)=rational(&durations[index])?;let(n,d)=(u16::try_from(n).map_err(|_|"E_RANGE: exact APNG numerator")?,u16::try_from(d).map_err(|_|"E_RANGE: exact APNG denominator")?);
        let mut f=Vec::new();f.extend_from_slice(&sequence.to_be_bytes());sequence=sequence.checked_add(1).ok_or("E_LIMIT: APNG sequence")?;
        f.extend_from_slice(&u32::try_from(width)?.to_be_bytes());f.extend_from_slice(&u32::try_from(height)?.to_be_bytes());f.extend_from_slice(&[0;8]);
        f.extend_from_slice(&n.to_be_bytes());f.extend_from_slice(&d.to_be_bytes());f.extend_from_slice(&[0,0]);png_chunk(&mut out,b"fcTL",&f)?;
        let data=compressed_rows(frame,width,height)?;if index==0{png_chunk(&mut out,b"IDAT",&data)?;}else{let mut data_record=sequence.to_be_bytes().to_vec();sequence=sequence.checked_add(1).ok_or("E_LIMIT: APNG sequence")?;data_record.extend(data);png_chunk(&mut out,b"fdAT",&data_record)?;}
    }png_chunk(&mut out,b"IEND",&[])?;Ok(out)
}
fn ugoira(frames:&[Vec<u8>],width:usize,height:usize,durations:&Value)->Result<Vec<u8>>{
    let durations=durations.as_array().filter(|v|v.len()==frames.len()).ok_or("E_TYPE: exact Ugoira schedule")?;
    let mut archive=zip::ZipWriter::new(Cursor::new(Vec::new()));let options=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut schedule=Vec::new();
    for(index,frame)in frames.iter().enumerate(){let filename=format!("{index:08}.png");let(n,d)=rational(&durations[index])?;
        let millis=u128::from(n)*1000;if millis%u128::from(d)!=0{return Err("E_RANGE: Ugoira requires exact millisecond timing".into());}
        archive.start_file(&filename,options)?;archive.write_all(&png(frame,width,height)?)?;schedule.push(json!({"file":filename,"delay":u64::try_from(millis/u128::from(d))?}));
    }archive.start_file("animation.json",options)?;archive.write_all(&serde_json::to_vec(&json!({"frames":schedule}))?)?;Ok(archive.finish()?.into_inner())
}

fn atom(kind:&[u8;4],body:&[u8])->Result<Vec<u8>>{
    let length=body.len().checked_add(8).ok_or("E_LIMIT: movie atom extent")?;
    let mut output=Vec::new();
    if let Ok(length)=u32::try_from(length){output.extend_from_slice(&length.to_be_bytes());output.extend_from_slice(kind);}
    else{output.extend_from_slice(&1u32.to_be_bytes());output.extend_from_slice(kind);output.extend_from_slice(&u64::try_from(body.len().checked_add(16).ok_or("E_LIMIT: large movie atom")?)?.to_be_bytes());}
    output.extend_from_slice(body);Ok(output)
}
fn full_atom(kind:&[u8;4],version:u8,flags:u32,body:&[u8])->Result<Vec<u8>>{
    if flags>0x00ff_ffff{return Err("E_TYPE: movie atom flags".into());}
    let mut value=vec![version];value.extend_from_slice(&flags.to_be_bytes()[1..]);value.extend_from_slice(body);atom(kind,&value)
}
fn movie_matrix()->Vec<u8>{[0x0001_0000u32,0,0,0,0x0001_0000,0,0,0,0x4000_0000].iter().flat_map(|x|x.to_be_bytes()).collect()}
fn gcd(mut a:u64,mut b:u64)->u64{while b!=0{let r=a%b;a=b;b=r;}a}

/// A conventional QuickTime movie with lossless, independently decodable PNG
/// samples. The native frame schedule is preserved as exact stts durations;
/// there is no duplicated terminal frame, hidden frame-rate rounding, lossy
/// chroma conversion, or dependency on an acquired video model.
/// Atom and sample definitions: developer.apple.com/documentation/quicktime-file-format.
fn movie(frames:&[Vec<u8>],width:usize,height:usize,durations:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let schedule=durations.as_array().filter(|v|!v.is_empty()&&v.len()==frames.len()).ok_or("E_TYPE: exact video frame schedule")?;
    let times=schedule.iter().map(rational).collect::<Result<Vec<_>>>()?;
    let scale=times.iter().try_fold(1u64,|scale,(_,den)|scale.checked_div(gcd(scale,*den)).and_then(|n|n.checked_mul(*den)).filter(|n|*n<=u64::from(u32::MAX)).ok_or("E_RANGE: exact video time scale"))?;
    let ticks=times.iter().map(|(n,d)|n.checked_mul(scale/d).and_then(|n|u32::try_from(n).ok()).ok_or_else(||"E_RANGE: exact video sample duration".into())).collect::<Result<Vec<_>>>()?;
    let duration=ticks.iter().try_fold(0u64,|a,n|a.checked_add(u64::from(*n)).ok_or("E_LIMIT: movie duration"))?;
    let sample_count=u32::try_from(frames.len())?;let w=u16::try_from(width).map_err(|_|"E_RANGE: QuickTime video width")?;let h=u16::try_from(height).map_err(|_|"E_RANGE: QuickTime video height")?;
    let mut ftyp=b"qt  ".to_vec();ftyp.extend_from_slice(&0u32.to_be_bytes());ftyp.extend_from_slice(b"qt  ");let ftyp=atom(b"ftyp",&ftyp)?;
    // The media data atom uses its 64-bit size form, so large outputs retain
    // their correct offsets without a second encoding or a 4-GiB wraparound.
    let mut mdat=Vec::new();let mut offsets=Vec::new();let mut sizes=Vec::new();
    for frame in frames{b.charge(u64::try_from(frame.len())?,c)?;let sample=png(frame,width,height)?;b.reserve(u64::try_from(sample.len())?)?;
        offsets.push(u64::try_from(ftyp.len())?.checked_add(16).and_then(|n|n.checked_add(mdat.len()as u64)).ok_or("E_LIMIT: movie sample offset")?);
        sizes.push(u32::try_from(sample.len()).map_err(|_|"E_RANGE: video sample byte count")?);mdat.extend_from_slice(&sample);
    }
    let mut mvhd=Vec::new();mvhd.extend_from_slice(&[0;16]);mvhd.extend_from_slice(&(scale as u32).to_be_bytes());mvhd.extend_from_slice(&duration.to_be_bytes());
    mvhd.extend_from_slice(&0x0001_0000u32.to_be_bytes());mvhd.extend_from_slice(&0x0100u16.to_be_bytes());mvhd.extend_from_slice(&[0;10]);mvhd.extend(movie_matrix());mvhd.extend_from_slice(&[0;24]);mvhd.extend_from_slice(&2u32.to_be_bytes());
    let mut tkhd=Vec::new();tkhd.extend_from_slice(&[0;16]);tkhd.extend_from_slice(&1u32.to_be_bytes());tkhd.extend_from_slice(&[0;4]);tkhd.extend_from_slice(&duration.to_be_bytes());tkhd.extend_from_slice(&[0;16]);tkhd.extend(movie_matrix());tkhd.extend_from_slice(&(u32::from(w)<<16).to_be_bytes());tkhd.extend_from_slice(&(u32::from(h)<<16).to_be_bytes());
    let mut mdhd=Vec::new();mdhd.extend_from_slice(&[0;16]);mdhd.extend_from_slice(&(scale as u32).to_be_bytes());mdhd.extend_from_slice(&duration.to_be_bytes());mdhd.extend_from_slice(&[0;4]);
    let mut handler=b"mhlrvide".to_vec();handler.extend_from_slice(&[0;12]);let name=b"Asterion video";handler.push(u8::try_from(name.len())?);handler.extend_from_slice(name);
    let mut sample=vec![0;6];sample.extend_from_slice(&1u16.to_be_bytes());sample.extend_from_slice(&[0;16]);sample.extend_from_slice(&w.to_be_bytes());sample.extend_from_slice(&h.to_be_bytes());
    sample.extend_from_slice(&0x0048_0000u32.to_be_bytes());sample.extend_from_slice(&0x0048_0000u32.to_be_bytes());sample.extend_from_slice(&[0;4]);sample.extend_from_slice(&1u16.to_be_bytes());
    let mut compressor=[0u8;32];compressor[0]=3;compressor[1..4].copy_from_slice(b"PNG");sample.extend_from_slice(&compressor);sample.extend_from_slice(&32u16.to_be_bytes());sample.extend_from_slice(&(-1i16).to_be_bytes());
    let mut stsd=1u32.to_be_bytes().to_vec();stsd.extend(atom(b"png ",&sample)?);
    let mut runs=Vec::<(u32,u32)>::new();for delta in ticks{if let Some((count,last))=runs.last_mut(){if *last==delta&&*count<u32::MAX{*count+=1;continue;}}runs.push((1,delta));}
    let mut stts=u32::try_from(runs.len())?.to_be_bytes().to_vec();for(count,delta)in runs{stts.extend_from_slice(&count.to_be_bytes());stts.extend_from_slice(&delta.to_be_bytes());}
    let stsc=[1u32,1,1,1].iter().flat_map(|v|v.to_be_bytes()).collect::<Vec<_>>();
    let mut stsz=0u32.to_be_bytes().to_vec();stsz.extend_from_slice(&sample_count.to_be_bytes());for size in sizes{stsz.extend_from_slice(&size.to_be_bytes());}
    let mut co64=sample_count.to_be_bytes().to_vec();for offset in offsets{co64.extend_from_slice(&offset.to_be_bytes());}
    let mut table=full_atom(b"stsd",0,0,&stsd)?;table.extend(full_atom(b"stts",0,0,&stts)?);table.extend(full_atom(b"stsc",0,0,&stsc)?);table.extend(full_atom(b"stsz",0,0,&stsz)?);table.extend(full_atom(b"co64",0,0,&co64)?);
    let mut dref=1u32.to_be_bytes().to_vec();dref.extend(full_atom(b"url ",0,1,&[])?);
    let mut minf=full_atom(b"vmhd",0,1,&[0;8])?;minf.extend(atom(b"dinf",&full_atom(b"dref",0,0,&dref)?)?);minf.extend(atom(b"stbl",&table)?);
    let mut mdia=full_atom(b"mdhd",1,0,&mdhd)?;mdia.extend(full_atom(b"hdlr",0,0,&handler)?);mdia.extend(atom(b"minf",&minf)?);
    let mut track=full_atom(b"tkhd",1,7,&tkhd)?;track.extend(atom(b"mdia",&mdia)?);let mut moov=full_atom(b"mvhd",1,0,&mvhd)?;moov.extend(atom(b"trak",&track)?);
    let mut output=ftyp;output.extend_from_slice(&1u32.to_be_bytes());output.extend_from_slice(b"mdat");output.extend_from_slice(&u64::try_from(mdat.len().checked_add(16).ok_or("E_LIMIT: video data extent")?)?.to_be_bytes());output.extend_from_slice(&mdat);output.extend(atom(b"moov",&moov)?);
    b.release(u64::try_from(mdat.len())?);Ok(output)
}
fn wav(program:&Value,value:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let dimensions=shape(value)?;let values=value["values"].as_array().ok_or("E_TYPE: waveform samples")?;
    if byte_extent(&dimensions)?!=values.len(){return Err("E_TYPE: waveform extent".into());}
    let(channels,frames,planar)=match(program["layout"].as_str(),dimensions.as_slice()){
        (Some("NCT"),[1,ch,n])=>(*ch,*n,true),(Some("TC"),[n,ch])=>(*ch,*n,false),_=>return Err("E_TYPE: waveform layout".into()),
    };
    let rate=u32::try_from(integer(program,"sampleRate")?)?;let depth=u16::try_from(integer(program,"bitDepth")?)?;
    if rate==0||channels==0||!matches!(depth,16|24|32){return Err("E_TYPE: PCM sample profile".into());}
    b.charge(u64::try_from(values.len())?,c)?;let mut output=Cursor::new(Vec::new());
    let spec=hound::WavSpec{channels:u16::try_from(channels)?,sample_rate:rate,bits_per_sample:depth,sample_format:hound::SampleFormat::Int};
    {let mut writer=hound::WavWriter::new(&mut output,spec)?;let scale=(1u64<<(depth-1))as f64;
        for frame in 0..frames{for channel in 0..channels{let index=if planar{channel*frames+frame}else{frame*channels+channel};let value=number(&values[index])?;
            if !(-1.0..=1.0).contains(&value){return Err("E_PREDICATE: waveform sample ceiling".into());}
            let scaled=value*scale;let lower=libm::floor(scaled);let delta=scaled-lower;
            let rounded=if delta>0.5||(delta==0.5&&(lower as i64)&1!=0){lower+1.0}else{lower};
            writer.write_sample(rounded.clamp(-scale,scale-1.0)as i32)?;
        }}writer.finalize()?;}
    Ok(output.into_inner())
}
fn padded(value:&mut Vec<u8>,byte:u8){while value.len()%4!=0{value.push(byte);}}
fn native_array(v:&Value,columns:usize)->Result<Vec<f32>>{
    let rows=v.as_array().ok_or("E_TYPE: native mesh field")?;let mut result=Vec::new();
    for row in rows{let row=row.as_array().filter(|r|r.len()==columns).ok_or("E_TYPE: native mesh row")?;for value in row{let value=number(value)?;if value.abs()>f32::MAX as f64{return Err("E_RANGE: native mesh f32".into());}result.push(value as f32);}}Ok(result)
}
fn glb(mesh:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let mut normalized=mesh.clone();
    if let Some(components)=mesh["components"].as_array(){
        normalized["parts"]=json!(components.iter().map(|component|{
            let mut part=component.clone();part["name"]=component["id"].clone();part["faces"]=component["triangles"].clone();
            if let Some(joints)=component.get("joint_indices"){part["joints"]=joints.clone();}part
        }).collect::<Vec<_>>());
        if let Some(joints)=mesh["joints"].as_array(){
            let mut skeleton=Vec::new();for(index,joint)in joints.iter().enumerate(){
                let mut native=joint.clone();native["name"]=joint["id"].clone();
                if native.get("rotation").is_none(){native["rotation"]=json!([0,0,0,1]);}if native.get("scale").is_none(){native["scale"]=json!([1,1,1]);}
                let matrix=mesh["inverse_bind_matrices"][index].as_array().filter(|v|v.len()==4).ok_or("E_TYPE: actual inverse bind matrix")?;
                let mut column_major=Vec::new();for column in 0..4{for row in matrix{column_major.push(number(row.as_array().filter(|v|v.len()==4).ok_or("E_TYPE: inverse bind matrix row")?.get(column).ok_or("E_TYPE: inverse bind matrix column")?)?);}}
                native["inverse_bind"]=json!(column_major);skeleton.push(native);
            }normalized["skeleton"]=json!(skeleton);
        }
        normalized["materials"]=json!(mesh["materials"].as_array().ok_or("E_TYPE: actual material array")?.iter().map(|material|{
            let mut result=json!({"name":material["id"],"pbrMetallicRoughness":{"baseColorFactor":material["base_color"],
                "metallicFactor":material["metallic"],"roughnessFactor":material["roughness"]}});
            if let Some(texture)=material.get("texture_rgba"){result["nativeTexture"]=texture.clone();}result
        }).collect::<Vec<_>>());
    }
    let mesh=&normalized;
    let parts=mesh["parts"].as_array().ok_or("E_TYPE: editable native parts")?;
    let(mut binary,mut views,mut accessors,mut meshes,mut nodes)=(Vec::<u8>::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new());
    let mut append=|data:&[u8],component:u32,kind:&str,count:usize,min:Option<Value>,max:Option<Value>|->Result<usize>{
        padded(&mut binary,0);let offset=binary.len();binary.extend_from_slice(data);let view=views.len();views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":data.len()}));
        let id=accessors.len();let mut accessor=json!({"bufferView":view,"componentType":component,"count":count,"type":kind});if let Some(value)=min{accessor["min"]=value;}if let Some(value)=max{accessor["max"]=value;}accessors.push(accessor);Ok(id)
    };
    for part in parts{
        let vertices=native_array(&part["vertices"],3)?;if vertices.is_empty(){return Err("E_TYPE: nonempty actual mesh".into());}
        b.charge(u64::try_from(vertices.len())?,c)?;let count=vertices.len()/3;
        let minimum=(0..3).map(|axis|vertices.chunks_exact(3).map(|v|v[axis]).fold(f32::INFINITY,f32::min)).collect::<Vec<_>>();
        let maximum=(0..3).map(|axis|vertices.chunks_exact(3).map(|v|v[axis]).fold(f32::NEG_INFINITY,f32::max)).collect::<Vec<_>>();
        let bytes=vertices.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<_>>();
        let position=append(&bytes,5126,"VEC3",count,Some(json!(minimum)),Some(json!(maximum)))?;
        let mut attributes=json!({"POSITION":position});
        for(key,name,columns,kind)in [("normals","NORMAL",3,"VEC3"),("uv","TEXCOORD_0",2,"VEC2"),("weights","WEIGHTS_0",4,"VEC4")]{
            if part.get(key).is_some(){let data=native_array(&part[key],columns)?;if data.len()!=count*columns{return Err("E_TYPE: mesh attribute vertex count".into());}
                let raw=data.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<_>>();attributes[name]=json!(append(&raw,5126,kind,count,None,None)?);
            }
        }
        if let Some(joints)=part["joints"].as_array(){if joints.len()!=count{return Err("E_TYPE: skin joint vertex count".into());}let mut raw=Vec::new();for row in joints{for value in row.as_array().filter(|r|r.len()==4).ok_or("E_TYPE: four skin joint slots")?{raw.extend_from_slice(&u16::try_from(value.as_u64().ok_or("E_TYPE: skin joint index")?)?.to_le_bytes());}}attributes["JOINTS_0"]=json!(append(&raw,5123,"VEC4",count,None,None)?);}
        let faces=part["faces"].as_array().ok_or("E_TYPE: editable triangle indices")?;let mut raw=Vec::new();
        for face in faces{let triangle=face.as_array().filter(|r|r.len()==3).ok_or("E_TYPE: triangle topology")?;let mut unique=std::collections::BTreeSet::new();
            for value in triangle{let index=usize::try_from(value.as_u64().ok_or("E_TYPE: triangle index")?)?;if index>=count||!unique.insert(index){return Err("E_TYPE: invalid triangle vertices".into());}raw.extend_from_slice(&u32::try_from(index)?.to_le_bytes());}}
        let indices=append(&raw,5125,"SCALAR",faces.len()*3,None,None)?;
        let mut primitive=json!({"attributes":attributes,"indices":indices,"mode":4});if let Some(material)=part.get("material"){primitive["material"]=material.clone();}
        let mesh_index=meshes.len();meshes.push(json!({"name":part["name"],"primitives":[primitive]}));
        let mut node=json!({"mesh":mesh_index,"name":part["name"]});if part.get("joints").is_some(){node["skin"]=json!(0);}nodes.push(node);
    }
    let mesh_nodes=nodes.len();let mut skins=Vec::new();
    if let Some(skeleton)=mesh["skeleton"].as_array(){
        let mut inverse=Vec::new();for joint in skeleton{let matrix=native_array(&json!([joint["inverse_bind"].clone()]),16)?;inverse.extend(matrix.iter().flat_map(|v|v.to_le_bytes()));}
        let inverse_id=append(&inverse,5126,"MAT4",skeleton.len(),None,None)?;
        for (index,joint)in skeleton.iter().enumerate(){let mut node=json!({"name":joint["name"],"translation":joint["translation"],"rotation":joint["rotation"],"scale":joint["scale"]});
            let children=skeleton.iter().enumerate().filter(|(_,candidate)|candidate["parent"].as_u64()==Some(index as u64)).map(|(i,_)|mesh_nodes+i).collect::<Vec<_>>();if !children.is_empty(){node["children"]=json!(children);}nodes.push(node);}
        skins.push(json!({"joints":(mesh_nodes..mesh_nodes+skeleton.len()).collect::<Vec<_>>(),"inverseBindMatrices":inverse_id}));
    }
    drop(append);
    let mut materials=mesh.get("materials").cloned().unwrap_or(json!([]));let mut images=Vec::new();let mut textures=Vec::new();
    for material in materials.as_array_mut().ok_or("E_TYPE: actual material array")?{
        if let Some(texture)=material.as_object_mut().ok_or("E_TYPE: material record")?.remove("nativeTexture"){
            let(frames,width,height)=pixels(&json!({"layout":"HWC","sampleDomain":"byte"}),&texture,b,c)?;
            if frames.len()!=1{return Err("E_TYPE: static material texture frame count".into());}let encoded=png(&frames[0],width,height)?;
            b.release(u64::try_from(width.checked_mul(height).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: texture extent")?)?);
            padded(&mut binary,0);let view=views.len();views.push(json!({"buffer":0,"byteOffset":binary.len(),"byteLength":encoded.len()}));binary.extend(encoded);
            let image=images.len();images.push(json!({"bufferView":view,"mimeType":"image/png"}));let index=textures.len();textures.push(json!({"source":image}));
            material["pbrMetallicRoughness"]["baseColorTexture"]=json!({"index":index});
        }
    }padded(&mut binary,0);
    let mut scene=(0..mesh_nodes).collect::<Vec<_>>();if let Some(skeleton)=mesh["skeleton"].as_array(){scene.extend(skeleton.iter().enumerate().filter(|(_,joint)|joint["parent"].is_null()).map(|(i,_)|mesh_nodes+i));}
    let mut document=json!({"asset":{"version":"2.0","generator":"Asterion native owned output"},"scene":0,"scenes":[{"nodes":scene}],
        "nodes":nodes,"meshes":meshes,"skins":skins,"materials":materials,"images":images,"textures":textures,
        "buffers":[{"byteLength":binary.len()}],"bufferViews":views,"accessors":accessors});
    // Original extension/native data is retained as explicit editable extras;
    // normative glTF material/rig arrays remain ordinary independent data.
    if let Some(extras)=mesh.get("extras"){document["extras"]=extras.clone();}
    let mut text=serde_json::to_vec(&document)?;padded(&mut text,b' ');
    let length=12usize.checked_add(8+text.len()).and_then(|n|n.checked_add(8+binary.len())).ok_or("E_LIMIT: GLB extent")?;
    let mut out=b"glTF".to_vec();out.extend_from_slice(&2u32.to_le_bytes());out.extend_from_slice(&u32::try_from(length)?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len())?.to_le_bytes());out.extend_from_slice(&0x4e4f534au32.to_le_bytes());out.extend(text);
    out.extend_from_slice(&u32::try_from(binary.len())?.to_le_bytes());out.extend_from_slice(&0x004e4942u32.to_le_bytes());out.extend(binary);Ok(out)
}

/// A codec program is immutable owned content: schema, exact format profile,
/// input port names, tensor layouts, time units and quantization policy.
pub fn encode(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if program["schema"]!="asterion.codec/1"{return Err("E_TYPE: owned codec declaration".into());}
    let format=program["format"].as_str().ok_or("E_TYPE: codec format")?;let port=program["input"].as_str().ok_or("E_TYPE: codec input port")?;
    let input=inputs.get(port).ok_or("E_TYPE: codec actual input")?;
    let(bytes,mime)=match format{
        "png"|"apng"|"ugoira"|"mov"=>{let(frames,w,h)=pixels(program,input,b,c)?;let bytes=match format{
            "png"=>{if frames.len()!=1{return Err("E_TYPE: still image frame count".into());}png(&frames[0],w,h)?},
            "apng"=>animation(&frames,w,h,&inputs["durations"],u32::try_from(program["plays"].as_u64().unwrap_or(0))?)?,
            "ugoira"=>ugoira(&frames,w,h,&inputs["durations"])?,
            _=>movie(&frames,w,h,&inputs["durations"],b,c)?};
            b.release(u64::try_from(byte_extent(&[frames.len(),w,h,4])?)?);
            (bytes,if format=="png"{"image/png"}else if format=="apng"{"image/apng"}else if format=="mov"{"video/quicktime"}else{"application/zip"})},
        "wav"=>(wav(program,input,b,c)?,"audio/wav"),
        "glb"=>(glb(input,b,c)?,"model/gltf-binary"),
        "txt"|"markdown"=>(input.as_str().ok_or("E_TYPE: authored native text")?.as_bytes().to_vec(),if format=="txt"{"text/plain"}else{"text/markdown"}),
        _=>return Err("E_UNSUPPORTED: portable media encoder format".into()),
    };
    b.charge(u64::try_from(bytes.len())?,c)?;if bytes.len()as u64>b.max_bytes{return Err("E_BUDGET: encoded media extent".into());}
    let hash=format!("{:x}",Sha256::digest(&bytes));Ok(json!({"bytes":{"nativeBytes":bytes},"mime":mime,"sha256":hash,"format":format}))
}

pub fn decode(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if program["schema"]!="asterion.codec/1"{return Err("E_TYPE: owned codec declaration".into());}
    let encoded=&inputs["bytes"];
    let encoded=encoded.get("nativeBytes").unwrap_or(encoded).as_array().ok_or("E_TYPE: native encoded byte string")?;
    b.reserve(u64::try_from(encoded.len())?)?;
    b.charge(u64::try_from(encoded.len())?,c)?;
    let mut bytes=Vec::with_capacity(encoded.len());
    for item in encoded{bytes.push(u8::try_from(item.as_u64().ok_or("E_TYPE: encoded byte")?)?);}
    b.charge(u64::try_from(bytes.len())?,c)?;if bytes.len()as u64>b.max_bytes{return Err("E_BUDGET: source media extent".into());}
    match program["format"].as_str().ok_or("E_TYPE: source codec")?{
        "image"=>{
            let format=image::guess_format(&bytes)?;if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg){return Err("E_UNSUPPORTED: actual admitted image codec".into());}
            let(width,height)=image::ImageReader::with_format(Cursor::new(&bytes),format).into_dimensions()?;
            let extent=u64::from(width).checked_mul(u64::from(height)).and_then(|n|n.checked_mul(16)).ok_or("E_LIMIT: decoded image extent")?;
            b.reserve(extent)?;let mut reader=image::ImageReader::with_format(Cursor::new(&bytes),format);let mut limits=image::Limits::default();limits.max_alloc=Some(b.max_bytes);reader.limits(limits);
            let image=reader.decode()?.into_rgba8();let mut values=Vec::with_capacity(image.as_raw().len());
            for channel in 0..4{for pixel in image.pixels(){values.push(f32::from(pixel[channel])/127.5-1.0);}}
            b.charge(u64::try_from(values.len())?,c)?;b.release(extent);
            Ok(json!({"pixels":{"shape":[1,4,height,width],"values":values},"sourceSha256":format!("{:x}",Sha256::digest(&bytes)),"native":{"mime":if format==image::ImageFormat::Png{"image/png"}else{"image/jpeg"},"width":width,"height":height}}))
        },
        "wav"=>{
            let mut reader=hound::WavReader::new(Cursor::new(&bytes))?;let spec=reader.spec();let frames=reader.duration()as usize;let channels=usize::from(spec.channels);
            let extent=byte_extent(&[frames,channels,4])?;b.reserve(u64::try_from(extent)?)?;
            let samples=if spec.sample_format==hound::SampleFormat::Float{reader.samples::<f32>().map(|x|Ok(x?)).collect::<Result<Vec<_>>>()?}
                else{let divisor=(1u64.checked_shl(u32::from(spec.bits_per_sample.saturating_sub(1))).ok_or("E_RANGE: PCM depth")?)as f32;reader.samples::<i32>().map(|x|Ok((x? as f32)/divisor)).collect::<Result<Vec<_>>>()?};
            if samples.len()!=frames*channels||samples.iter().any(|x|!x.is_finite()){return Err("E_TYPE: actual finite waveform extent".into());}
            let mut values=Vec::with_capacity(samples.len());for channel in 0..channels{for frame in 0..frames{values.push(samples[frame*channels+channel]);}}
            b.charge(u64::try_from(samples.len())?,c)?;b.release(u64::try_from(extent)?);
            Ok(json!({"audio":{"shape":[1,channels,frames],"values":values},"sampleRate":spec.sample_rate,"sourceSha256":format!("{:x}",Sha256::digest(&bytes))}))
        },
        "text"=>Ok(json!({"text":String::from_utf8(bytes)?})),
        "glb"=>{
            let parsed=gltf::Gltf::from_slice(&bytes)?;if parsed.buffers().any(|buffer|!matches!(buffer.source(),gltf::buffer::Source::Bin)){return Err("E_UNAVAILABLE: explicit external geometry buffer".into());}
            let binary=parsed.blob.as_ref().ok_or("E_TYPE: actual GLB binary")?;let mut parts=Vec::new();
            for mesh in parsed.meshes(){for primitive in mesh.primitives(){let reader=primitive.reader(|buffer|if buffer.index()==0{Some(binary.as_slice())}else{None});
                let vertices=reader.read_positions().ok_or("E_TYPE: actual GLB positions")?.collect::<Vec<_>>();b.charge(u64::try_from(vertices.len())?,c)?;
                let indices=reader.read_indices().map(|v|v.into_u32().collect::<Vec<_>>());let normals=reader.read_normals().map(|v|v.collect::<Vec<_>>());
                let uv=reader.read_tex_coords(0).map(|v|v.into_f32().collect::<Vec<_>>());let joints=reader.read_joints(0).map(|v|v.into_u16().collect::<Vec<_>>());let weights=reader.read_weights(0).map(|v|v.into_f32().collect::<Vec<_>>());
                let tangents=reader.read_tangents().map(|values|values.collect::<Vec<_>>());
                let morphs=reader.read_morph_targets().map(|(positions,normals,tangents)|json!({
                    "positions":positions.map(|v|v.collect::<Vec<_>>()),"normals":normals.map(|v|v.collect::<Vec<_>>()),"tangents":tangents.map(|v|v.collect::<Vec<_>>())})).collect::<Vec<_>>();
                let mut texcoords=serde_json::Map::new();let mut colors=serde_json::Map::new();let mut joint_sets=serde_json::Map::new();let mut weight_sets=serde_json::Map::new();
                for(semantic,accessor)in primitive.attributes(){
                    b.charge(u64::try_from(accessor.count())?,c)?;
                    match semantic{
                        gltf::Semantic::TexCoords(set)=>{texcoords.insert(set.to_string(),json!(reader.read_tex_coords(set).ok_or("E_TYPE: actual texture-coordinate accessor")?.into_f32().collect::<Vec<_>>()));},
                        gltf::Semantic::Colors(set)=>{colors.insert(set.to_string(),json!(reader.read_colors(set).ok_or("E_TYPE: actual vertex-color accessor")?.into_rgba_f32().collect::<Vec<_>>()));},
                        gltf::Semantic::Joints(set)=>{joint_sets.insert(set.to_string(),json!(reader.read_joints(set).ok_or("E_TYPE: actual joint-index accessor")?.into_u16().collect::<Vec<_>>()));},
                        gltf::Semantic::Weights(set)=>{weight_sets.insert(set.to_string(),json!(reader.read_weights(set).ok_or("E_TYPE: actual joint-weight accessor")?.into_f32().collect::<Vec<_>>()));},
                        _=>{},
                    }
                }
                parts.push(json!({"mesh":mesh.index(),"primitive":primitive.index(),"vertices":vertices,"indices":indices,"normals":normals,"tangents":tangents,
                    "uv":uv,"texcoords":texcoords,"colors":colors,"joints":joints,"weights":weights,"jointSets":joint_sets,"weightSets":weight_sets,
                    "morphTargets":morphs,"morphWeights":mesh.weights(),"mode":format!("{:?}",primitive.mode()),"material":primitive.material().index()}));
            }}
            let nodes=parsed.nodes().map(|node|{let(translation,rotation,scale)=node.transform().decomposed();json!({
                "index":node.index(),"name":node.name(),"matrix":node.transform().matrix(),"matrixLayout":"column-major",
                "translation":translation,"rotation":rotation,"scale":scale,"children":node.children().map(|child|child.index()).collect::<Vec<_>>(),
                "mesh":node.mesh().map(|mesh|mesh.index()),"skin":node.skin().map(|skin|skin.index()),"weights":node.weights(),"camera":node.camera().map(|camera|camera.index())})}).collect::<Vec<_>>();
            let mut skins=Vec::new();for skin in parsed.skins(){
                let joints=skin.joints().map(|joint|joint.index()).collect::<Vec<_>>();
                let matrices=skin.reader(|buffer|if buffer.index()==0{Some(binary.as_slice())}else{None}).read_inverse_bind_matrices()
                    .map(|values|values.map(|matrix|matrix.into_iter().flatten().collect::<Vec<_>>()).collect::<Vec<_>>());
                if matrices.as_ref().is_some_and(|values|values.len()!=joints.len()){return Err("E_TYPE: actual skin inverse-bind extent".into());}
                b.charge(u64::try_from(joints.len().checked_mul(16).ok_or("E_LIMIT: skin extent")?)?,c)?;
                skins.push(json!({"index":skin.index(),"name":skin.name(),"joints":joints,"skeleton":skin.skeleton().map(|node|node.index()),
                    "inverseBindMatrices":matrices,"matrixLayout":"column-major","inverseBindMatricesImplicitIdentity":skin.inverse_bind_matrices().is_none()}));
            }
            let mut animations=Vec::new();for animation in parsed.animations(){
                let mut channels=Vec::new();for channel in animation.channels(){
                    use gltf::animation::util::ReadOutputs;
                    let reader=channel.reader(|buffer|if buffer.index()==0{Some(binary.as_slice())}else{None});
                    let times=reader.read_inputs().ok_or("E_TYPE: actual animation clock")?.collect::<Vec<_>>();
                    if times.is_empty()||times.iter().any(|time|!time.is_finite()||*time<0.)||times.windows(2).any(|pair|pair[0]>=pair[1]){return Err("E_TYPE: strictly increasing finite animation clock".into());}
                    let (path,width,values)=match reader.read_outputs().ok_or("E_TYPE: actual animation samples")?{
                        ReadOutputs::Translations(values)=>("translation",3,values.flatten().collect::<Vec<_>>()),
                        ReadOutputs::Rotations(values)=>("rotation",4,values.into_f32().flatten().collect::<Vec<_>>()),
                        ReadOutputs::Scales(values)=>("scale",3,values.flatten().collect::<Vec<_>>()),
                        ReadOutputs::MorphTargetWeights(values)=>{
                            let width=channel.target().node().mesh().and_then(|mesh|mesh.primitives().next().map(|primitive|primitive.morph_targets().count())).ok_or("E_TYPE: actual morph animation target")?;
                            if width==0{return Err("E_TYPE: morph animation has no actual targets".into());}("weights",width,values.into_f32().collect::<Vec<_>>())
                        },
                    };
                    let interpolation=match channel.sampler().interpolation(){gltf::animation::Interpolation::Linear=>"LINEAR",gltf::animation::Interpolation::Step=>"STEP",gltf::animation::Interpolation::CubicSpline=>"CUBICSPLINE"};
                    let factor=if interpolation=="CUBICSPLINE"{3}else{1};
                    let expected=times.len().checked_mul(width).and_then(|n|n.checked_mul(factor)).ok_or("E_LIMIT: animation sample extent")?;
                    if values.len()!=expected||values.iter().any(|value|!value.is_finite()){return Err("E_TYPE: actual animation sample extent/numerical domain".into());}
                    b.charge(u64::try_from(values.len())?,c)?;
                    channels.push(json!({"target":{"node":channel.target().node().index(),"path":path},"times":times,
                        "interpolation":interpolation,"sampleWidth":width,"samples":values.chunks_exact(width).map(|row|row.to_vec()).collect::<Vec<_>>(),
                        "cubicTripletOrder":if factor==3{Some(["inTangent","value","outTangent"])}else{None}}));
                }animations.push(json!({"index":animation.index(),"name":animation.name(),"channels":channels}));
            }
            let length=bytes.len();let mut document=Value::Null;let mut cursor=12usize;
            while cursor.checked_add(8).is_some_and(|end|end<=length){let n=u32::from_le_bytes(bytes[cursor..cursor+4].try_into()?)as usize;let kind=&bytes[cursor+4..cursor+8];cursor+=8;let end=cursor.checked_add(n).filter(|end|*end<=length).ok_or("E_TYPE: GLB chunk extent")?;if kind==b"JSON"{document=serde_json::from_slice(&bytes[cursor..end])?;}cursor=end;}
            Ok(json!({"parts":parts,"nodes":nodes,"skins":skins,"animations":animations,"document":document,"nativeBytes":{"nativeBytes":bytes},"sourceSha256":format!("{:x}",Sha256::digest(&bytes))}))
        },
        _=>Err("E_UNSUPPORTED: portable media decoder format".into()),
    }
}
