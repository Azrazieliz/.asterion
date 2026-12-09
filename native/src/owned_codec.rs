//! Generic portable conventional-media codecs used by file-owned programs.
//! Domain construction, source roles, sampling and learned state remain owned
//! by the invoking file. This module cannot open a host path or acquire data.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{io::{Cursor,Write},sync::atomic::AtomicBool};
#[path="owned_document_codec.rs"]mod document;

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
    if program["layout"]=="RGBA8"{
        let(width,height)=(integer(value,"width")?,integer(value,"height")?);
        let frames=value["frames"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual RGBA byte frames")?;
        let count=byte_extent(&[width,height,4])?;
        if width==0||height==0{return Err("E_TYPE: positive RGBA frame extent".into());}
        b.reserve(u64::try_from(byte_extent(&[frames.len(),count])?)?)?;
        let mut output=Vec::with_capacity(frames.len());
        for frame in frames{let bytes=frame.get("nativeBytes").unwrap_or(frame).as_array().filter(|row|row.len()==count).ok_or("E_TYPE: actual RGBA frame byte extent")?;
            let mut raw=Vec::with_capacity(count);for chunk in bytes.chunks(65536){b.charge(chunk.len()as u64,c)?;
                for value in chunk{raw.push(u8::try_from(value.as_u64().ok_or("E_TYPE: actual RGBA octet")?)?);}}
            output.push(raw);
        }return Ok((output,width,height));
    }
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
/// Standard FLAC/WAVE speaker ordering for file-owned conventional profiles.
pub(crate) fn conventional_wave_mask(channels:usize)->Result<u32>{
    const MASKS:[u32;8]=[0x4,0x3,0x7,0x33,0x37,0x3f,0x70f,0x63f];
    channels.checked_sub(1).and_then(|i|MASKS.get(i)).copied().ok_or_else(||"E_CAPABILITY: conventional audio channel layout".into())
}
fn wav(program:&Value,value:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    if program["sampleFormat"]=="float64"{return crate::owned_signal::blocks::float_wav(program,value,b,c);}
    let dimensions=shape(value)?;let values=value["values"].as_array().ok_or("E_TYPE: waveform samples")?;
    if byte_extent(&dimensions)?!=values.len(){return Err("E_TYPE: waveform extent".into());}
    let(channels,frames,planar)=match(program["layout"].as_str(),dimensions.as_slice()){
        (Some("NCT"),[1,ch,n])=>(*ch,*n,true),(Some("TC"),[n,ch])=>(*ch,*n,false),_=>return Err("E_TYPE: waveform layout".into()),
    };
    let rate=u32::try_from(integer(program,"sampleRate")?)?;let depth=u16::try_from(integer(program,"bitDepth")?)?;
    if rate==0||!(1..=8).contains(&channels)||!matches!(depth,16|24|32){return Err("E_TYPE: PCM sample profile".into());}
    b.charge(u64::try_from(values.len())?,c)?;let mut output=Cursor::new(Vec::new());
    let spec=hound::WavSpec{channels:u16::try_from(channels)?,sample_rate:rate,bits_per_sample:depth,sample_format:hound::SampleFormat::Int};
    {let mut writer=hound::WavWriter::new(&mut output,spec)?;let scale=(1u64<<(depth-1))as f64;
        for frame in 0..frames{for channel in 0..channels{let index=if planar{channel*frames+frame}else{frame*channels+channel};let value=number(&values[index])?;
            if !(-1.0..=1.0).contains(&value){return Err("E_PREDICATE: waveform sample ceiling".into());}
            let scaled=value*scale;let lower=libm::floor(scaled);let delta=scaled-lower;
            let rounded=if delta>0.5||(delta==0.5&&(lower as i64)&1!=0){lower+1.0}else{lower};
            writer.write_sample(rounded.clamp(-scale,scale-1.0)as i32)?;
        }}writer.finalize()?;}
    let mut bytes=output.into_inner();
    if channels>2{
        // Set the actual conventional speaker mask before hashing/publication.
        if bytes.len()<60||&bytes[..4]!=b"RIFF"||&bytes[8..16]!=b"WAVEfmt "||
            u32::from_le_bytes(bytes[16..20].try_into()?)<40||u16::from_le_bytes(bytes[20..22].try_into()?)!=0xfffe{
            return Err("E_INTEGRITY: multichannel WAV must retain an extensible format header".into());
        }
        bytes[40..44].copy_from_slice(&conventional_wave_mask(channels)?.to_le_bytes());
    }
    Ok(bytes)
}

/// Quantization is explicit in the owned export profile. The PCM values fed
/// to the FLAC encoder, its STREAMINFO MD5 and a subsequent decoder are the
/// same values; floating input is never mislabeled as losslessly preserved.
fn flac(program:&Value,value:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    use flacenc::{component::BitRepr,error::Verify,source::Fill};
    let dimensions=shape(value)?;
    let samples=value["values"].as_array().ok_or("E_TYPE: actual FLAC waveform")?;
    let(channels,frames,planar)=match(program["layout"].as_str(),dimensions.as_slice()){
        (Some("NCT"),[1,ch,n])=>(*ch,*n,true),
        (Some("TC"),[n,ch])=>(*ch,*n,false),
        _=>return Err("E_TYPE: FLAC waveform layout".into()),
    };
    let rate=integer(program,"sampleRate")?;
    let depth=integer(program,"bitDepth")?;
    let block=integer(program,"blockSize")?;
    if frames==0||channels==0||channels>8||!matches!(depth,16|24)||
        !(16..=65535).contains(&block)||samples.len()!=byte_extent(&[channels,frames])?{
        return Err("E_TYPE: FLAC owned PCM profile or sample extent".into());
    }
    let mut config=flacenc::config::Encoder::default();
    config.block_size=block;config.multithread=false;
    // The acquired export profile fixes the estimator order. It is not a
    // learned checkpoint, and does not change the decoded PCM information.
    let order=integer(program,"predictorOrder")?;
    if !(1..=32).contains(&order){return Err("E_TYPE: FLAC predictor order".into());}
    config.subframe_coding.qlpc.lpc_order=order;
    let config=config.into_verified().map_err(|error|format!("E_TYPE: FLAC encoder profile {error:?}"))?;
    let scratch=byte_extent(&[channels,block,128])?;
    b.reserve(u64::try_from(scratch)?)?;
    let mut framebuf=flacenc::source::FrameBuf::with_size(channels,block)?;
    let mut context=flacenc::source::Context::new(depth,channels);
    let mut stream=flacenc::component::Stream::new(rate,channels,depth)?;
    stream.stream_info_mut().set_block_sizes(block,block)?;
    let mut frame_memory=0u64;
    let scale=(1u64<<(depth-1))as f64;
    for(frame_number,start)in(0..frames).step_by(block).enumerate(){
        let count=(frames-start).min(block);
        let work=byte_extent(&[channels,count,order.checked_mul(order).and_then(|n|n.checked_add(128)).ok_or("E_LIMIT: FLAC coding work")?])?;
        b.charge(u64::try_from(work)?,c)?;
        let mut interleaved=Vec::with_capacity(channels*count);
        for sample in start..start+count{for channel in 0..channels{
            let index=if planar{channel*frames+sample}else{sample*channels+channel};
            let amplitude=number(&samples[index])?;
            if !(-1.0..=1.0).contains(&amplitude){return Err("E_PREDICATE: FLAC sample ceiling".into());}
            let scaled=amplitude*scale;let lower=libm::floor(scaled);let delta=scaled-lower;
            let rounded=if delta>0.5||(delta==0.5&&(lower as i64)&1!=0){lower+1.0}else{lower};
            interleaved.push(rounded.clamp(-scale,scale-1.0)as i32);
        }}
        framebuf.fill_interleaved(&interleaved)?;
        context.fill_interleaved(&interleaved)?;
        // Keep the frame's predictor/residual storage admitted before the
        // generic encoder allocates it; cancellation is checked per frame.
        let retained=u64::try_from(byte_extent(&[channels,count,32])?.checked_add(channels*1024).ok_or("E_LIMIT: FLAC retained frame")?)?;
        b.reserve(retained)?;frame_memory=frame_memory.checked_add(retained).ok_or("E_LIMIT: FLAC frame admission")?;
        let frame=flacenc::encode_fixed_size_frame(&config,&framebuf,frame_number,stream.stream_info())?;
        stream.add_frame(frame);
    }
    if context.total_samples()!=frames{return Err("E_INVARIANT: encoded PCM clock changed".into());}
    stream.stream_info_mut().set_total_samples(frames);
    stream.stream_info_mut().set_md5_digest(&context.md5_digest());
    let bits=stream.count_bits();
    let size=bits.checked_add(7).ok_or("E_LIMIT: FLAC output size")?/8;
    b.reserve(u64::try_from(size)?)?;b.charge(u64::try_from(bits)?,c)?;
    let mut sink=flacenc::bitsink::ByteSink::with_capacity(bits);
    stream.write(&mut sink)?;
    let output=sink.into_inner();
    drop(stream);drop(framebuf);b.release(frame_memory);b.release(u64::try_from(scratch)?);
    Ok(output)
}

/// Actual local compressed-audio decoding. A file-owned resource profile
/// admits the number of decoded samples and packet scratch before decoding;
/// selecting one track is an explicit input when the container has several.
fn audio_decode(program:&Value,inputs:&Value,bytes:Vec<u8>,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    use symphonia::core::{audio::SampleBuffer,codecs::{DecoderOptions,CODEC_TYPE_NULL},
        errors::Error,formats::FormatOptions,io::MediaSourceStream,meta::MetadataOptions,probe::Hint};
    let maximum=integer(program,"maximumFrames")?;
    let maximum_channels=integer(program,"maximumChannels")?;
    let maximum_packet=integer(program,"maximumPacketFrames")?;
    if maximum==0||maximum_channels==0||maximum_packet==0{
        return Err("E_TYPE: explicit decoded audio resource profile".into());
    }
    let source_hash=format!("{:x}",Sha256::digest(&bytes));
    let scratch=byte_extent(&[maximum_packet,maximum_channels,32])?;
    b.reserve(u64::try_from(scratch)?)?;
    let stream=MediaSourceStream::new(Box::new(Cursor::new(bytes)),Default::default());
    let options=FormatOptions{enable_gapless:true,..Default::default()};
    let mut format=symphonia::default::get_probe().format(&Hint::new(),stream,&options,&MetadataOptions::default())?.format;
    let audio_tracks=format.tracks().iter().filter(|track|track.codec_params.codec!=CODEC_TYPE_NULL).collect::<Vec<_>>();
    let selected=if let Some(id)=inputs.get("track").filter(|value|!value.is_null()){
        let id=u32::try_from(id.as_u64().ok_or("E_TYPE: explicit audio track")?)?;
        audio_tracks.iter().copied().find(|track|track.id==id).ok_or("E_NOT_FOUND: selected audio track")?
    }else{
        if audio_tracks.len()!=1{return Err("E_AMBIGUOUS: select the actual source audio track".into());}audio_tracks[0]
    };
    let track_id=selected.id;let params=selected.codec_params.clone();
    if params.max_frames_per_packet.is_some_and(|count|count>maximum_packet as u64){return Err("E_BUDGET: source audio packet exceeds admitted profile".into());}
    let mut decoder_options=DecoderOptions::default();decoder_options.verify=true;
    let mut decoder=symphonia::default::get_codecs().make(&params,&decoder_options)?;
    let mut channels=0usize;let mut rate=0u32;let mut frame_count=0usize;
    let mut planes:Vec<Vec<f32>>=Vec::new();let mut packet_clock=Vec::new();
    loop{
        b.charge(1,c)?;
        let packet=match format.next_packet(){
            Ok(packet)=>packet,
            Err(Error::IoError(error))if error.kind()==std::io::ErrorKind::UnexpectedEof=>break,
            Err(error)=>return Err(format!("E_MEDIA: source audio packet {error}").into()),
        };
        if packet.track_id()!=track_id{continue;}
        b.charge(u64::try_from(packet.buf().len())?,c)?;
        // Packet duration is in its declared time base, not unconditionally
        // PCM samples. The decoder's actual sample capacity is checked too.
        let decoded=decoder.decode(&packet)?;let spec=*decoded.spec();
        let count=decoded.frames();let capacity=decoded.capacity();let channel_count=spec.channels.count();
        if capacity>maximum_packet||channel_count==0||channel_count>maximum_channels||spec.rate==0{
            return Err("E_BUDGET: actual source audio packet resource extent".into());
        }
        if channels==0{channels=channel_count;rate=spec.rate;planes=(0..channels).map(|_|Vec::new()).collect();}
        if channels!=channel_count||rate!=spec.rate{return Err("E_TYPE: changing audio clock/channels require distinct native segments".into());}
        let total=frame_count.checked_add(count).filter(|n|*n<=maximum).ok_or("E_BUDGET: decoded audio exceeds admitted sample clock")?;
        b.reserve(u64::try_from(byte_extent(&[count,channels,4])?)?)?;
        b.charge(u64::try_from(byte_extent(&[count,channels])?)?,c)?;
        let mut interleaved=SampleBuffer::<f32>::new(capacity as u64,spec);
        interleaved.copy_interleaved_ref(decoded);
        if interleaved.samples().len()!=count*channels{return Err("E_INVARIANT: decoded audio channel extent".into());}
        for(frame,sample)in interleaved.samples().chunks_exact(channels).enumerate(){
            for channel in 0..channels{let amplitude=sample[channel];if !amplitude.is_finite(){return Err("E_TYPE: nonfinite decoded audio sample".into());}
                planes[channel].push(amplitude);}
            if frame%4096==0{b.charge(0,c)?;}
        }
        packet_clock.push(json!({"timestamp":packet.ts(),"duration":packet.dur(),"trimStart":packet.trim_start(),
            "trimEnd":packet.trim_end(),"firstSample":frame_count,"decodedSamples":count}));
        frame_count=total;
    }
    let verified=decoder.finalize().verify_ok;
    if verified==Some(false){return Err("E_HASH: decoded audio checksum mismatch".into());}
    if frame_count==0{return Err("E_TYPE: source has no actual audio samples".into());}
    if let(Some(expected),Some(clock))=(params.n_frames,params.time_base){
        // Compare only a genuinely sample-valued declared clock. Other
        // container clocks remain explicit in the returned native metadata.
        if u64::from(clock.numer)*u64::from(rate)==u64::from(clock.denom)&&expected!=frame_count as u64{
            return Err("E_TRUNCATED: source audio does not cover its declared clock".into());
        }
    }
    let extent=byte_extent(&[frame_count,channels,4])?;b.reserve(u64::try_from(extent)?)?;
    let values=planes.into_iter().flatten().collect::<Vec<_>>();
    b.release(u64::try_from(extent)?);b.release(u64::try_from(scratch)?);
    Ok(json!({"audio":{"shape":[1,channels,frame_count],"values":values},"sampleRate":rate,"sourceSha256":source_hash,
        "native":{"track":track_id,"channelMask":params.channels.map(|channels|channels.bits()),
            "timeBase":params.time_base.map(|clock|json!({"numerator":clock.numer,"denominator":clock.denom})),
            "startTimestamp":params.start_ts,"packets":packet_clock,"checksumVerified":verified,
            "declaredFrames":params.n_frames,"encoderDelay":params.delay,"encoderPadding":params.padding}}))
}
fn padded(value:&mut Vec<u8>,byte:u8){while value.len()%4!=0{value.push(byte);}}
fn native_array(v:&Value,columns:usize)->Result<Vec<f32>>{
    let rows=v.as_array().ok_or("E_TYPE: native mesh field")?;let mut result=Vec::new();
    for row in rows{let row=row.as_array().filter(|r|r.len()==columns).ok_or("E_TYPE: native mesh row")?;for value in row{let value=number(value)?;if value.abs()>f32::MAX as f64{return Err("E_RANGE: native mesh f32".into());}result.push(value as f32);}}Ok(result)
}
fn glb_times(value:&Value)->Result<Vec<f32>>{
    let rows=value.as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual animation clock")?;
    let mut result=Vec::with_capacity(rows.len());
    for row in rows{
        let time=if row.is_object(){let numerator=row["numerator"].as_u64().ok_or("E_TYPE: nonnegative exact animation time")?;
            let denominator=row["denominator"].as_u64().filter(|n|*n>0).ok_or("E_TYPE: positive animation denominator")?;numerator as f64/denominator as f64}else{number(row)?};
        let sample=time as f32;
        if time<0.||!sample.is_finite()||result.last().is_some_and(|last|*last>=sample){
            return Err("E_RANGE: native clock loses ordering in the conventional GLB float clock".into());
        }result.push(sample);
    }Ok(result)
}
fn mesh_normals(vertices:&[f32],faces:&Value)->Result<Vec<f32>>{
    let mut normals=vec![0f64;vertices.len()];
    for face in faces.as_array().ok_or("E_TYPE: actual deformation triangles")?{
        let row=face.as_array().filter(|row|row.len()==3).ok_or("E_TYPE: actual deformation triangle")?;
        let ids=row.iter().map(|value|usize::try_from(value.as_u64().ok_or("E_TYPE: deformation index")?).map_err(Into::into)).collect::<Result<Vec<_>>>()?;
        if ids.iter().any(|id|*id>=vertices.len()/3){return Err("E_TYPE: deformation vertex index".into());}
        let point=|id:usize|[f64::from(vertices[id*3]),f64::from(vertices[id*3+1]),f64::from(vertices[id*3+2])];
        let(a,d,e)=(point(ids[0]),point(ids[1]),point(ids[2]));
        let u=[d[0]-a[0],d[1]-a[1],d[2]-a[2]];let v=[e[0]-a[0],e[1]-a[1],e[2]-a[2]];
        let normal=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
        if normal.iter().map(|x|x*x).sum::<f64>()<=f64::MIN_POSITIVE{return Err("E_TYPE: degenerate actual deformation triangle".into());}
        for id in ids{for axis in 0..3{normals[id*3+axis]+=normal[axis];}}
    }
    for normal in normals.chunks_exact_mut(3){let norm=libm::sqrt(normal.iter().map(|value|value*value).sum::<f64>());
        if norm<=f64::MIN_POSITIVE{return Err("E_TYPE: no defined geometric normal at actual vertex".into());}
        for value in normal{*value/=norm;}}
    Ok(normals.into_iter().map(|value|value as f32).collect())
}
fn glb(mesh:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let mut normalized=mesh.clone();
    if let Some(components)=mesh["components"].as_array(){
        normalized["parts"]=json!(components.iter().map(|component|{
            let mut part=component.clone();part["name"]=component["id"].clone();part["faces"]=component["triangles"].clone();
            if let Some(joints)=component.get("joint_indices").filter(|value|value.as_array().is_some_and(|rows|!rows.is_empty())){part["joints"]=joints.clone();}
            else if let Some(record)=part.as_object_mut(){record.remove("joint_indices");record.remove("joints");record.remove("weights");}part
        }).collect::<Vec<_>>());
        if let Some(joints)=mesh["joints"].as_array().filter(|joints|!joints.is_empty()){
            let mut skeleton=Vec::new();for(index,joint)in joints.iter().enumerate(){
                let mut native=joint.clone();native["name"]=joint["id"].clone();
                if native.get("rotation").is_none(){native["rotation"]=json!([0,0,0,1]);}if native.get("scale").is_none(){native["scale"]=json!([1,1,1]);}
                let matrix=mesh["inverse_bind_matrices"][index].as_array().filter(|v|v.len()==4).ok_or("E_TYPE: actual inverse bind matrix")?;
                let mut column_major=Vec::new();for column in 0..4{for row in matrix{column_major.push(number(row.as_array().filter(|v|v.len()==4).ok_or("E_TYPE: inverse bind matrix row")?.get(column).ok_or("E_TYPE: inverse bind matrix column")?)?);}}
                native["inverse_bind"]=json!(column_major);skeleton.push(native);
            }normalized["skeleton"]=json!(skeleton);
        }
        normalized["materials"]=json!(mesh["materials"].as_array().ok_or("E_TYPE: actual material array")?.iter().map(|material|{
            let mut result=if material["gltf"].is_object(){material["gltf"].clone()}else{json!({"name":material["id"],"pbrMetallicRoughness":{}})};
            if let Some(value)=material.get("base_color"){result["pbrMetallicRoughness"]["baseColorFactor"]=value.clone();}
            if let Some(value)=material.get("metallic"){result["pbrMetallicRoughness"]["metallicFactor"]=value.clone();}
            if let Some(value)=material.get("roughness"){result["pbrMetallicRoughness"]["roughnessFactor"]=value.clone();}
            if let Some(texture)=material.get("texture_rgba"){result["nativeTexture"]=texture.clone();}result
        }).collect::<Vec<_>>());
    }
    if let Some(cloth)=mesh.pointer("/timeline/cloth").and_then(Value::as_array){
        let parts=normalized["parts"].as_array_mut().ok_or("E_TYPE: actual cloth components")?;
        let mut selected=std::collections::BTreeSet::new();
        for field in cloth{
            let component=field["component"].as_str().ok_or("E_TYPE: native cloth component identity")?;
            if !selected.insert(component.to_owned())||field["space"]!="world"||field["deformation"]!="final"{
                return Err("E_TYPE: cloth export requires one final world-space deformation per actual component".into());
            }
            let part=parts.iter_mut().find(|part|part["name"].as_str()==Some(component)).ok_or("E_NOT_FOUND: actual cloth component")?;
            let frames=field["positions"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual cloth frames")?;
            let original=native_array(&part["vertices"],3)?;
            let first=native_array(&frames[0],3)?;
            if first.len()!=original.len(){return Err("E_TYPE: cloth preserves actual component topology".into());}
            let normals=mesh_normals(&first,&part["faces"])?;
            part["vertices"]=frames[0].clone();part["normals"]=json!(normals.chunks_exact(3).collect::<Vec<_>>());
            part["finalWorldDeformation"]=field.clone();
            // These are already posed world vertices, so applying the skin
            // again would deform twice. The original independent skin stays
            // in the retained native construction, not in this baked node.
            let record=part.as_object_mut().ok_or("E_TYPE: actual cloth part")?;
            record.remove("joints");record.remove("weights");record.remove("joint_indices");
        }
    }
    let mesh=&normalized;
    let parts=mesh["parts"].as_array().ok_or("E_TYPE: editable native parts")?;
    let(mut binary,mut views,mut accessors,mut meshes,mut nodes)=(Vec::<u8>::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new());
    let mut append=|data:&[u8],component:u32,kind:&str,count:usize,min:Option<Value>,max:Option<Value>|->Result<usize>{
        padded(&mut binary,0);let offset=binary.len();binary.extend_from_slice(data);let view=views.len();views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":data.len()}));
        let id=accessors.len();let mut accessor=json!({"bufferView":view,"componentType":component,"count":count,"type":kind});if let Some(value)=min{accessor["min"]=value;}if let Some(value)=max{accessor["max"]=value;}accessors.push(accessor);Ok(id)
    };
    for part in parts{
        part["name"].as_str().ok_or("E_TYPE: stable actual component name")?;
        let vertices=native_array(&part["vertices"],3)?;if vertices.is_empty(){return Err("E_TYPE: nonempty actual mesh".into());}
        b.charge(u64::try_from(vertices.len())?,c)?;let count=vertices.len()/3;
        let minimum=(0..3).map(|axis|vertices.chunks_exact(3).map(|v|v[axis]).fold(f32::INFINITY,f32::min)).collect::<Vec<_>>();
        let maximum=(0..3).map(|axis|vertices.chunks_exact(3).map(|v|v[axis]).fold(f32::NEG_INFINITY,f32::max)).collect::<Vec<_>>();
        let bytes=vertices.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<_>>();
        let position=append(&bytes,5126,"VEC3",count,Some(json!(minimum)),Some(json!(maximum)))?;
        let mut attributes=json!({"POSITION":position});
        if part.get("normals").is_none_or(|value|value.is_null()){
            let normals=mesh_normals(&vertices,&part["faces"])?;
            attributes["NORMAL"]=json!(append(&normals.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,"VEC3",count,None,None)?);
        }
        for(key,name,columns,kind)in [("normals","NORMAL",3,"VEC3"),("uv","TEXCOORD_0",2,"VEC2"),("tangents","TANGENT",4,"VEC4")]{
            if part.get(key).is_some_and(|value|value.as_array().is_some_and(|rows|!rows.is_empty())){let data=native_array(&part[key],columns)?;if data.len()!=count*columns{return Err("E_TYPE: mesh attribute vertex count".into());}
                if key=="normals"&&data.chunks_exact(3).any(|row|(row.iter().map(|x|f64::from(*x).powi(2)).sum::<f64>()-1.).abs()>1e-4){return Err("E_TYPE: actual GLB normals must be normalized".into());}
                let raw=data.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<_>>();attributes[name]=json!(append(&raw,5126,kind,count,None,None)?);
            }
        }
        for (field,prefix,columns,kind) in [("texcoords","TEXCOORD",2usize,"VEC2"),("colors","COLOR",4usize,"VEC4")]{
            if let Some(sets)=part[field].as_object(){for(set,values)in sets{
                let index=set.parse::<usize>().map_err(|_|"E_TYPE: explicit glTF attribute set")?;
                if index.to_string()!=*set{return Err("E_TYPE: canonical glTF attribute set".into());}
                let data=native_array(values,columns)?;
                if data.len()!=count.checked_mul(columns).ok_or("E_LIMIT: actual attribute extent")?{return Err("E_TYPE: complete native color/UV vertex rows".into());}
                if field=="colors"&&data.iter().any(|value|*value<0.||*value>1.){return Err("E_TYPE: glTF color domain".into());}
                let key=format!("{prefix}_{index}");
                if attributes.get(&key).is_some(){
                    // The direct UV alias is a view of the same original set.
                    // Inconsistent duplicate authorities cannot be exported.
                    if field!="texcoords"||index!=0||native_array(&part["uv"],2)?!=data{return Err("E_TYPE: native attribute aliases disagree".into());}
                    continue;
                }
                attributes[key]=json!(append(&data.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,kind,count,None,None)?);
            }}
        }
        if let Some(joints)=part["joints"].as_array().filter(|rows|!rows.is_empty()){
            let skeleton=mesh["skeleton"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: skin requires actual joints and bind transforms")?;
            let weights=part["weights"].as_array().filter(|rows|rows.len()==count).ok_or("E_TYPE: actual skin weight vertex count")?;
            if joints.len()!=count{return Err("E_TYPE: actual skin joint vertex count".into());}
            let mut maximum=0usize;
            for(row,weight)in joints.iter().zip(weights){let row=row.as_array().filter(|r|!r.is_empty()).ok_or("E_TYPE: actual native skin influences")?;
                let weight=weight.as_array().filter(|r|r.len()==row.len()).ok_or("E_TYPE: paired skin influence weights")?;maximum=maximum.max(row.len());let mut sum=0.;
                for(index,value)in row.iter().zip(weight){let index=usize::try_from(index.as_u64().ok_or("E_TYPE: skin joint index")?)?;if index>=skeleton.len()||index>u16::MAX as usize{return Err("E_RANGE: actual joint palette exceeds this conventional GLB representation".into());}
                    let value=number(value)?;if value<0.{return Err("E_TYPE: nonnegative actual skin weights".into());}sum+=value;}
                if (sum-1.).abs()>1e-5{return Err("E_TYPE: complete native skin weights must sum to one".into());}
            }
            let sets=maximum.checked_add(3).ok_or("E_LIMIT: skin influence sets")?/4;
            for set in 0..sets{let size=count.checked_mul(4).ok_or("E_LIMIT: skin export extent")?;b.reserve(u64::try_from(size.checked_mul(6).ok_or("E_LIMIT: skin export bytes")?)?)?;b.charge(u64::try_from(size)?,c)?;
                let mut joint_bytes=Vec::with_capacity(size*2);let mut weight_bytes=Vec::with_capacity(size*4);
                for(row,weight)in joints.iter().zip(weights){let row=row.as_array().ok_or("E_TYPE: skin joint row")?;let weight=weight.as_array().ok_or("E_TYPE: skin weight row")?;
                    for column in 0..4{let index=set*4+column;let joint=if index<row.len(){u16::try_from(row[index].as_u64().ok_or("E_TYPE: actual joint index")?)?}else{0};
                        let value=if index<weight.len(){number(&weight[index])? as f32}else{0.};joint_bytes.extend_from_slice(&joint.to_le_bytes());weight_bytes.extend_from_slice(&value.to_le_bytes());}}
                attributes[format!("JOINTS_{set}")]=json!(append(&joint_bytes,5123,"VEC4",count,None,None)?);
                attributes[format!("WEIGHTS_{set}")]=json!(append(&weight_bytes,5126,"VEC4",count,None,None)?);
            }
        }else if part["weights"].as_array().is_some_and(|rows|!rows.is_empty()){return Err("E_TYPE: actual skin weights have no joint identities".into());}
        let faces=part["faces"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: nonempty editable triangle indices")?;let mut raw=Vec::new();
        for face in faces{let triangle=face.as_array().filter(|r|r.len()==3).ok_or("E_TYPE: triangle topology")?;let mut unique=std::collections::BTreeSet::new();
            for value in triangle{let index=usize::try_from(value.as_u64().ok_or("E_TYPE: triangle index")?)?;if index>=count||!unique.insert(index){return Err("E_TYPE: invalid triangle vertices".into());}raw.extend_from_slice(&u32::try_from(index)?.to_le_bytes());}}
        let indices=append(&raw,5125,"SCALAR",faces.len()*3,None,None)?;
        let mut primitive=json!({"attributes":attributes,"indices":indices,"mode":4});if let Some(material)=part.get("material").filter(|value|!value.is_null()){
            let index=if let Some(name)=material.as_str(){mesh["materials"].as_array().ok_or("E_TYPE: actual material array")?.iter().position(|row|row["name"].as_str()==Some(name)).ok_or("E_NOT_FOUND: native component material")?}
                else{usize::try_from(material.as_u64().ok_or("E_TYPE: native material index")?)?};
            if index>=mesh["materials"].as_array().ok_or("E_TYPE: actual materials")?.len(){return Err("E_TYPE: native material index range".into());}primitive["material"]=json!(index);
        }
        if let Some(frames)=part.pointer("/finalWorldDeformation/positions").and_then(Value::as_array){
            let baseline=mesh_normals(&vertices,&part["faces"])?;let mut targets=Vec::new();
            for frame in frames{b.charge(u64::try_from(vertices.len())?,c)?;let positions=native_array(frame,3)?;
                if positions.len()!=vertices.len(){return Err("E_TYPE: retained cloth frame vertex count".into());}
                let normals=mesh_normals(&positions,&part["faces"])?;
                let position_delta=positions.iter().zip(&vertices).flat_map(|(a,b)|(a-b).to_le_bytes()).collect::<Vec<_>>();
                let normal_delta=normals.iter().zip(&baseline).flat_map(|(a,b)|(a-b).to_le_bytes()).collect::<Vec<_>>();
                targets.push(json!({"POSITION":append(&position_delta,5126,"VEC3",count,None,None)?,"NORMAL":append(&normal_delta,5126,"VEC3",count,None,None)?}));
            }primitive["targets"]=json!(targets);
        }
        let mesh_index=meshes.len();meshes.push(json!({"name":part["name"],"primitives":[primitive]}));
        let mut node=json!({"mesh":mesh_index,"name":part["name"]});if part["joints"].as_array().is_some_and(|rows|!rows.is_empty()){node["skin"]=json!(0);}nodes.push(node);
    }
    let mesh_nodes=nodes.len();let mut skins=Vec::new();
    if let Some(skeleton)=mesh["skeleton"].as_array().filter(|rows|!rows.is_empty()){
        let mut inverse=Vec::new();for joint in skeleton{let matrix=native_array(&json!([joint["inverse_bind"].clone()]),16)?;inverse.extend(matrix.iter().flat_map(|v|v.to_le_bytes()));}
        let inverse_id=append(&inverse,5126,"MAT4",skeleton.len(),None,None)?;
        for (index,joint)in skeleton.iter().enumerate(){
            let rotation=native_array(&json!([joint["rotation"].clone()]),4)?;let scale=native_array(&json!([joint["scale"].clone()]),3)?;
            native_array(&json!([joint["translation"].clone()]),3)?;
            if (rotation.iter().map(|x|f64::from(*x).powi(2)).sum::<f64>()-1.).abs()>1e-5||scale.iter().any(|x|*x<=0.)||
                (!joint["parent"].is_null()&&!joint["parent"].as_u64().is_some_and(|parent|parent<index as u64)){
                return Err("E_TYPE: actual rig quaternion/scale/topological hierarchy".into());
            }
            let mut node=json!({"name":joint["name"],"translation":joint["translation"],"rotation":joint["rotation"],"scale":joint["scale"]});
            let children=skeleton.iter().enumerate().filter(|(_,candidate)|candidate["parent"].as_u64()==Some(index as u64)).map(|(i,_)|mesh_nodes+i).collect::<Vec<_>>();if !children.is_empty(){node["children"]=json!(children);}nodes.push(node);}
        skins.push(json!({"joints":(mesh_nodes..mesh_nodes+skeleton.len()).collect::<Vec<_>>(),"inverseBindMatrices":inverse_id}));
    }
    let mut animations=Vec::new();
    if let Some(timeline)=mesh.get("timeline"){
        let mut samplers=Vec::new();let mut channels=Vec::new();
        for channel in timeline["channels"].as_array().ok_or("E_TYPE: retained native joint channels")?{
            let target=channel["target"]["id"].as_str().ok_or("E_TYPE: actual animation target")?;
            if channel["target"]["kind"]!="joint"{return Err("E_TYPE: explicit native animation target kind".into());}
            let joint=mesh["skeleton"].as_array().ok_or("E_TYPE: actual animated rig")?.iter().position(|joint|joint["name"].as_str()==Some(target)).ok_or("E_NOT_FOUND: animated joint")?;
            let times=glb_times(channel.get("times").unwrap_or(&timeline["times"]))?;
            let path=channel["path"].as_str().ok_or("E_TYPE: animation target path")?;
            let(columns,kind)=match path{"rotation"=>(4,"VEC4"),"translation"|"scale"=>(3,"VEC3"),_=>return Err("E_TYPE: native animated joint property".into())};
            let interpolation=channel["interpolation"].as_str().ok_or("E_TYPE: explicit native interpolation")?;
            let factor=match interpolation{"LINEAR"|"STEP"=>1,"CUBICSPLINE"=>3,_=>return Err("E_TYPE: GLB interpolation mode".into())};
            let source=channel["samples"].as_array().ok_or("E_TYPE: actual native animation samples")?;
            let source=if factor==3{json!(source.iter().map(|key|key.as_array().filter(|triplet|triplet.len()==3).cloned().ok_or("E_TYPE: native cubic in/value/out triplet")).collect::<std::result::Result<Vec<_>,_>>()?.into_iter().flatten().collect::<Vec<_>>())}else{channel["samples"].clone()};
            let values=native_array(&source,columns)?;
            if values.len()!=byte_extent(&[times.len(),columns,factor])?{return Err("E_TYPE: actual animation sample clock extent".into());}
            for key in values.chunks_exact(columns*factor){let row=&key[if factor==3{columns}else{0}..if factor==3{columns*2}else{columns}];
                if path=="rotation"&&(row.iter().map(|x|f64::from(*x).powi(2)).sum::<f64>()-1.).abs()>1e-5{return Err("E_TYPE: actual animated unit quaternion".into());}
                if path=="scale"&&row.iter().any(|x|*x<=0.){return Err("E_TYPE: actual animated positive scale".into());}}
            b.charge(u64::try_from(values.len())?,c)?;
            let clock=append(&times.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,"SCALAR",times.len(),Some(json!([times[0]])),Some(json!([times[times.len()-1]])))?;
            let samples=append(&values.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,kind,times.len()*factor,None,None)?;
            let sampler=samplers.len();samplers.push(json!({"input":clock,"output":samples,"interpolation":interpolation}));channels.push(json!({"sampler":sampler,"target":{"node":mesh_nodes+joint,"path":path}}));
        }
        for(index,part)in parts.iter().enumerate(){if let Some(frames)=part.pointer("/finalWorldDeformation/positions").and_then(Value::as_array){
            let times=glb_times(&timeline["times"])?;if times.len()!=frames.len(){return Err("E_TYPE: cloth exact clock/frame extent".into());}
            let weight_count=byte_extent(&[frames.len(),frames.len()])?;b.reserve(u64::try_from(byte_extent(&[weight_count,4])?)?)?;b.charge(u64::try_from(weight_count)?,c)?;
            let weights=(0..frames.len()).flat_map(|frame|(0..frames.len()).map(move|target|if target==frame{1f32}else{0.})).collect::<Vec<_>>();
            let clock=append(&times.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,"SCALAR",times.len(),Some(json!([times[0]])),Some(json!([times[times.len()-1]])))?;
            let samples=append(&weights.iter().flat_map(|value|value.to_le_bytes()).collect::<Vec<_>>(),5126,"SCALAR",weight_count,None,None)?;
            meshes[index]["weights"]=json!((0..frames.len()).map(|i|if i==0{1.}else{0.}).collect::<Vec<_>>());
            let sampler=samplers.len();samplers.push(json!({"input":clock,"output":samples,"interpolation":"LINEAR"}));channels.push(json!({"sampler":sampler,"target":{"node":index,"path":"weights"}}));
        }}
        if !channels.is_empty(){animations.push(json!({"name":"Native construction","samplers":samplers,"channels":channels,
            "extras":{"nativeClock":timeline["times"],"duration":timeline["duration"],"sourcePins":timeline["sourcePins"]}}));}
    }
    drop(append);
    let mut materials=mesh.get("materials").cloned().unwrap_or(json!([]));let mut images=Vec::new();
    let mut textures=mesh.pointer("/sourceGltf/document/textures").and_then(Value::as_array).cloned().unwrap_or_default();
    if let Some(source_images)=mesh.pointer("/sourceGltf/images").and_then(Value::as_array){
        for(index,image)in source_images.iter().enumerate(){
            if image["index"].as_u64()!=Some(index as u64)||image["state"]!="materialized"{return Err("E_UNAVAILABLE: original material image is not independently materialized".into());}
            let values=image.pointer("/bytes/nativeBytes").and_then(Value::as_array).ok_or("E_TYPE: true original embedded image bytes")?;
            b.reserve(u64::try_from(values.len())?)?;b.charge(u64::try_from(values.len())?,c)?;
            let encoded=values.iter().map(|value|u8::try_from(value.as_u64().ok_or("E_TYPE: original image octet")?).map_err(Into::into)).collect::<Result<Vec<_>>>()?;
            if image["sha256"].as_str()!=Some(format!("{:x}",Sha256::digest(&encoded)).as_str()){return Err("E_HASH: actual original embedded material image".into());}
            let mime=image["mime"].as_str().ok_or("E_TYPE: actual material image MIME")?;
            if !matches!(mime,"image/png"|"image/jpeg"|"image/webp"|"image/ktx2"){return Err("E_TYPE: material image requires its actual conventional extension declaration".into());}
            padded(&mut binary,0);let view=views.len();views.push(json!({"buffer":0,"byteOffset":binary.len(),"byteLength":encoded.len()}));binary.extend(encoded);
            images.push(json!({"bufferView":view,"mimeType":mime}));
        }
    }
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
        "nodes":nodes,"meshes":meshes,"skins":skins,"materials":materials,"images":images,"textures":textures,"animations":animations,
        "buffers":[{"byteLength":binary.len()}],"bufferViews":views,"accessors":accessors});
    for key in ["samplers","extensionsUsed","extensionsRequired"]{
        if let Some(value)=mesh.pointer(&format!("/sourceGltf/document/{key}")){document[key]=value.clone();}
    }
    // Original extension/native data is retained as explicit editable extras;
    // normative glTF material/rig arrays remain ordinary independent data.
    if let Some(extras)=mesh.get("extras"){document["extras"]=extras.clone();}
    for key in ["skins","materials","images","textures","animations"]{if document[key].as_array().is_some_and(|values|values.is_empty()){document.as_object_mut().ok_or("E_TYPE: GLB document")?.remove(key);}}
    let mut text=serde_json::to_vec(&document)?;padded(&mut text,b' ');
    let length=12usize.checked_add(8+text.len()).and_then(|n|n.checked_add(8+binary.len())).ok_or("E_LIMIT: GLB extent")?;
    let mut out=b"glTF".to_vec();out.extend_from_slice(&2u32.to_le_bytes());out.extend_from_slice(&u32::try_from(length)?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len())?.to_le_bytes());out.extend_from_slice(&0x4e4f534au32.to_le_bytes());out.extend(text);
    out.extend_from_slice(&u32::try_from(binary.len())?.to_le_bytes());out.extend_from_slice(&0x004e4942u32.to_le_bytes());out.extend(binary);Ok(out)
}

/// A codec program is immutable owned content: schema, exact format profile,
/// input port names, tensor layouts, time units and quantization policy.
/// Fixed-extent native 2D correction. The source is an exact oriented
/// projection of the original, not the resampled/8-bit inference tensor.
/// The ordinary operation and retained-tile operation share the conventional
/// ICC transform; unprotected candidate paint is interpreted in sRGB when a
/// source profile is present, and encoded back into that original profile.
fn exact_still_correction(program:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    use crate::owned_video::image_color;
    let base=&input["sourcePixels"];
    let sh=shape(base)?;
    if sh.len()!=4||sh[0]!=1||sh[1]!=4||base["sampleFormat"]!="uint16-expanded-rgba"{
        return Err("E_TYPE: actual exact oriented original RGBA samples".into());
    }
    let(h,w)=(sh[2],sh[3]);let n=byte_extent(&[h,w])?;
    if n==0||n>integer(program,"maximumPixels")?{return Err("E_RESOURCE_EXHAUSTED: exact fixed-extent correction pixels".into());}
    let metadata=&input["sourceMetadata"];
    if metadata["width"].as_u64()!=Some(w as u64)||metadata["height"].as_u64()!=Some(h as u64)||
        metadata["presentationOrientationApplied"]!=true||metadata["otherColorMetadata"]!=false{
        return Err("E_CAPABILITY: exact correction requires admitted complete oriented source and color authority".into());
    }
    let source_depth=integer(metadata,"sourceBitDepth")?;
    if !matches!(source_depth,1|2|4|8|16){return Err("E_TYPE: actual source code precision".into());}
    let depth=if source_depth==16{16usize}else{8usize};
    let source_count=byte_extent(&[4,n])?;
    let codes=base["values"].as_array().filter(|v|v.len()==source_count).ok_or("E_TYPE: complete exact original codes")?;
    let paint=&input["pixels"];let ps=shape(paint)?;
    if ps.len()!=4||ps[0]!=1||!matches!(ps[1],3|4)||ps[2]!=h||ps[3]!=w{return Err("E_TYPE: actual correction candidate extent".into());}
    let paint_count=byte_extent(&[ps[1],n])?;
    let values=paint["values"].as_array().filter(|v|v.len()==paint_count).ok_or("E_TYPE: complete correction candidate")?;
    let mask=input["editable"].as_array().filter(|v|v.len()==n).ok_or("E_TYPE: exact native binary edit mask")?;
    let digest=input["sourceSha256"].as_str().filter(|v|v.len()==64&&v.bytes().all(|v|v.is_ascii_hexdigit())).ok_or("E_TYPE: actual source digest")?;
    let intent=if metadata["srgbIntent"].is_null(){None}else{
        let v=u8::try_from(integer(metadata,"srgbIntent")?)?;if v>3{return Err("E_TYPE: actual sRGB intent".into());}Some(v)
    };
    let before=b.live_bytes;
    let result=(||->Result<Value>{
        let profile=if metadata["iccProfile"].is_null(){None}else{
            if intent.is_some(){return Err("E_CONFLICT: actual source profile and sRGB authority".into());}
            b.reserve(image_color::PROFILE_WORKSPACE)?;
            let raw=image_color::descriptor_bytes(&metadata["iccProfile"])?;
            if metadata["iccProfileSha256"]!=metadata["iccProfile"]["sha256"]{return Err("E_INTEGRITY: exact correction source profile digest".into());}
            b.charge((raw.len()as u64).checked_mul(64).and_then(|v|v.checked_add(1<<20)).ok_or("E_LIMIT: correction ICC initialization")?,c)?;
            let transform=image_color::ColorTransform::new(&raw)?;
            Some((raw,transform))
        };
        let png_color=if metadata["pngColor"].is_null(){None}else{
            if profile.is_some()||intent.is_some(){return Err("E_CONFLICT: explicit original PNG color authority".into());}
            let color=image_color::PngColor::from_descriptor(&metadata["pngColor"])?;
            if metadata["pngColorSha256"]!=color.digest(){return Err("E_INTEGRITY: original PNG color digest".into());}
            b.charge(4096,c)?;Some((color,image_color::ColorTransform::new_png(color)?))
        };
        let row=byte_extent(&[w,4,depth/8])?;
        let uncompressed=byte_extent(&[row.checked_add(1).ok_or("E_LIMIT: fixed correction scanline")?,h])?;
        // Reserve conventional compression, row, encoded bytes, and the
        // portable result's native byte projection before writing any output.
        let compressed_cap=uncompressed.checked_add(uncompressed/8).and_then(|v|v.checked_add(65536)).ok_or("E_LIMIT: fixed correction PNG bound")?;
        let profile_cap=profile.as_ref().map_or(0,|(raw,_)|raw.len()+65536);
        let output_cap=compressed_cap.checked_add(profile_cap).and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: fixed correction PNG extent")?;
        let grant=u64::try_from(output_cap)?.checked_mul(72).and_then(|v|v.checked_add(row as u64)).and_then(|v|v.checked_add(1<<20)).ok_or("E_LIMIT: fixed correction serialization")?;
        b.reserve(grant)?;
        let mut compressor=flate2::write::ZlibEncoder::new(Vec::new(),flate2::Compression::new(6));
        let mut scanline=Vec::new();scanline.try_reserve_exact(row+1)?;
        let mut preserved=0usize;let mut selected=0usize;
        for y in 0..h{
            scanline.clear();scanline.push(0);
            for x in 0..w{
                let p=y*w+x;b.charge(32,c)?;
                let editable=mask[p].as_bool().ok_or("E_TYPE: exact Boolean edit mask")?;
                let mut out=[0u16;4];
                if editable{
                    selected+=1;
                    let mut rgba=[1.;4];
                    for k in 0..ps[1]{let v=number(&values[k*n+p])?;if !(-1.0..=1.0).contains(&v){return Err("E_RANGE: signed-unit candidate paint".into());}rgba[k]=(v+1.)*0.5;}
                    if let Some(transform)=profile.as_ref().map(|(_,t)|t).or_else(||png_color.as_ref().map(|(_,t)|t)){
                        b.charge(1024,c)?;
                        let rgb=transform.source([image_color::linear_srgb(rgba[0]),image_color::linear_srgb(rgba[1]),image_color::linear_srgb(rgba[2])])?;
                        rgba[..3].copy_from_slice(&rgb);
                    }
                    out=rgba.map(|v|(v.clamp(0.,1.)*65535.).round()as u16);
                }else{
                    preserved+=1;
                    for k in 0..4{out[k]=u16::try_from(codes[k*n+p].as_u64().ok_or("E_TYPE: exact original unsigned sample")?)?;}
                }
                for v in out{
                    if depth==8{
                        if !editable&&v%257!=0{return Err("E_PRECISION: source sample is not exactly representable in PNG8".into());}
                        scanline.push(((u32::from(v)+128)/257)as u8);
                    }else{scanline.extend_from_slice(&v.to_be_bytes());}
                }
            }
            b.charge(u64::try_from(scanline.len())?.checked_mul(16).ok_or("E_LIMIT: correction compression work")?,c)?;
            compressor.write_all(&scanline)?;
        }
        if selected==0{return Err("E_SCOPE: actual correction has no editable pixels".into());}
        let compressed=compressor.finish()?;
        if compressed.len()>compressed_cap{return Err("E_RESOURCE_EXHAUSTED: actual fixed correction compressed extent".into());}
        let mut bytes=Vec::new();bytes.try_reserve_exact(output_cap)?;
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut header=png_header(w,h)?;header[8]=depth as u8;png_chunk(&mut bytes,b"IHDR",&header)?;
        if let Some((raw,_))=&profile{
            b.charge((raw.len()as u64).checked_mul(32).ok_or("E_LIMIT: ICC output work")?,c)?;
            png_chunk(&mut bytes,b"iCCP",&image_color::png_chunk_data(raw)?)?;
        }else if let Some((color,_))=&png_color{let(gamma,chrm)=color.chunks();png_chunk(&mut bytes,b"gAMA",&gamma)?;png_chunk(&mut bytes,b"cHRM",&chrm)?;}
        else if let Some(intent)=intent{png_chunk(&mut bytes,b"sRGB",&[intent])?;}
        for block in compressed.chunks(65536){b.charge((block.len()as u64)*9+32,c)?;png_chunk(&mut bytes,b"IDAT",block)?;}
        png_chunk(&mut bytes,b"IEND",&[])?;
        if bytes.len()>output_cap{return Err("E_RESOURCE_EXHAUSTED: actual fixed correction output extent".into());}
        let hash=format!("{:x}",Sha256::digest(&bytes));
        Ok(json!({"bytes":{"nativeBytes":bytes},"mime":"image/png","sha256":hash,"format":"png",
            "metadata":{"sourceSha256":digest,"extent":[w,h],"bitDepth":depth,"sourceBitDepth":source_depth,
                "srgbIntent":intent,"iccProfileSha256":metadata["iccProfileSha256"],"pngColorSha256":metadata["pngColorSha256"],"protectedSourceCodesWrittenDirectly":true,
                "protectedOrUnaffectedPixels":preserved,"selectedPixels":selected,"independentOriginalComparison":"pending"}}))
    })();
    // The returned portable output remains admitted by the enclosing kernel.
    if result.is_err(){b.release(b.live_bytes.checked_sub(before).ok_or("E_INVARIANT: fixed correction budget")?);}
    result
}

pub fn encode(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if program["schema"]!="asterion.codec/1"{return Err("E_TYPE: owned codec declaration".into());}
    let format=program["format"].as_str().ok_or("E_TYPE: codec format")?;let port=program["input"].as_str().ok_or("E_TYPE: codec input port")?;
    let input=inputs.get(port).ok_or("E_TYPE: codec actual input")?;
    if format=="png"&&program["layout"]=="native-exact-correction"{return exact_still_correction(program,input,b,c);}
    if format=="gif"{
        let(frames,width,height)=pixels(program,input,b,c)?;
        let(bytes,metadata)=crate::owned_gif::encode(&frames,width,height,&inputs["durations"],program,b,c)?;
        b.release(u64::try_from(byte_extent(&[frames.len(),width,height,4])?)?);
        b.charge(u64::try_from(bytes.len())?,c)?;
        let hash=format!("{:x}",Sha256::digest(&bytes));
        return Ok(json!({"bytes":{"nativeBytes":bytes},"mime":"image/gif","sha256":hash,"format":"gif","metadata":metadata}));
    }
    let(bytes,mime)=match format{
        "png"|"apng"|"ugoira"|"mov"=>{let(frames,w,h)=pixels(program,input,b,c)?;let bytes=match format{
            "png"=>{if frames.len()!=1{return Err("E_TYPE: still image frame count".into());}png(&frames[0],w,h)?},
            "apng"=>animation(&frames,w,h,&inputs["durations"],u32::try_from(program["plays"].as_u64().unwrap_or(0))?)?,
            "ugoira"=>ugoira(&frames,w,h,&inputs["durations"])?,
            _=>movie(&frames,w,h,&inputs["durations"],b,c)?};
            b.release(u64::try_from(byte_extent(&[frames.len(),w,h,4])?)?);
            (bytes,if format=="png"{"image/png"}else if format=="apng"{"image/apng"}else if format=="mov"{"video/quicktime"}else{"application/zip"})},
        "wav"=>(if program["layout"]=="audio-blocks"{crate::owned_signal::blocks::encode(program,input,b,c)?}else{wav(program,input,b,c)?},"audio/wav"),
        "flac"=>(if program["layout"]=="audio-blocks"{crate::owned_signal::blocks::encode(program,input,b,c)?}else{flac(program,input,b,c)?},"audio/flac"),
        "glb"=>(glb(input,b,c)?,"model/gltf-binary"),
        "json"=>{
            let maximum=program["maximumBytes"].as_u64().ok_or("E_TYPE: exact owned JSON output byte grant")?;
            let(native,encoded)=crate::native_program::canonical_extent(input,b.max_bytes.saturating_sub(b.live_bytes),0)?;
            if encoded>maximum{return Err("E_RESOURCE_EXHAUSTED: actual native field document extent".into());}
            b.reserve(native.checked_add(encoded.checked_mul(2).ok_or("E_LIMIT: actual native field serialization")?).ok_or("E_LIMIT: actual native field serialization")?)?;
            b.charge(encoded,c)?;(crate::operative::canonical(input)?,"application/json")},
        "txt"|"markdown"=>(input.as_str().ok_or("E_TYPE: authored native text")?.as_bytes().to_vec(),if format=="txt"{"text/plain"}else{"text/markdown"}),
        "docx"=>(document::encode(program,input,b,c)?,"application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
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
            let format=if bytes.starts_with(b"II\x2b\x00")||bytes.starts_with(b"MM\x00\x2b"){image::ImageFormat::Tiff}else{image::guess_format(&bytes)?};if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::WebP|image::ImageFormat::Gif|image::ImageFormat::Bmp|image::ImageFormat::Tiff){return Err("E_UNSUPPORTED: actual admitted image codec".into());}
            let maximum=usize::try_from(program["maximumPixels"].as_u64().unwrap_or(b.max_bytes/64))?;
            let conditioning=if let Some(value)=program.get("conditioningExtent"){
                let values=value.as_array().filter(|v|v.len()==2).ok_or("E_TYPE: explicit inference image extent")?;
                let w=u32::try_from(values[0].as_u64().filter(|v|*v>0).ok_or("E_TYPE: inference image width")?)?;
                let h=u32::try_from(values[1].as_u64().filter(|v|*v>0).ok_or("E_TYPE: inference image height")?)?;Some((w,h))
            }else if format==image::ImageFormat::Gif{
                let size=bytes.get(6..10).ok_or("E_TRUNCATED: GIF logical screen")?;
                Some((u32::from(u16::from_le_bytes([size[0],size[1]])),u32::from(u16::from_le_bytes([size[2],size[3]]))))
            }else if format==image::ImageFormat::Tiff{
                let [w,h]=crate::owned_video::tiff_conditioning::dimensions(&mut crate::owned_video::SliceSource(&bytes),b,c)?;Some((w,h))
            }else if format==image::ImageFormat::Bmp{
                let [w,h]=crate::owned_video::bmp_slice_dimensions(&bytes)?;Some((w,h))
            }else{None};
            let channels=program["conditioningChannels"].as_u64().unwrap_or(4);
            if !matches!(channels,3|4){return Err("E_TYPE: explicit image-conditioning color channels".into());}
            // A conditioned original must not allocate a second complete
            // decoded canvas merely to obtain the requested inference extent.
            // PNG uses scanline/Adam7 decoding and JPEG uses MCU strips
            // or bounded coefficient replay. WebP uses bounded VP8L entropy
            // history or rolling VP8 color/alpha reconstruction.
            if let Some((w,h))=conditioning{
                if matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::WebP|image::ImageFormat::Gif|image::ImageFormat::Bmp|image::ImageFormat::Tiff){
                    let rgba_bytes=u64::from(w).checked_mul(u64::from(h)).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: source conditioning RGBA extent")?;
                    let output_extent=u64::from(w).checked_mul(u64::from(h)).and_then(|n|n.checked_mul(channels)).ok_or("E_LIMIT: image-conditioning extent")?;
                    let window=match program.get("conditioningWindowInput"){
                        None=>None,
                        Some(name)=>{
                            let key=name.as_str().ok_or("E_TYPE: declared source window input")?;
                            let value=inputs.get(key).ok_or("E_TYPE: missing declared source window")?;
                            if value.is_null(){None}else{
                                let values=value.as_array().filter(|v|v.len()==4).ok_or("E_TYPE: oriented source window [x,y,width,height]")?;
                                let mut window=[0u32;4];for(i,v)in values.iter().enumerate(){window[i]=u32::try_from(v.as_u64().ok_or("E_TYPE: integer source window")?)?;}
                                Some(window)
                            }
                        },
                    };
                    let retained=output_extent.checked_mul(64).ok_or("E_LIMIT: native image value tree")?;
                    b.reserve(retained)?;
                    let result=(||->Result<Value>{
                        let(codec,mime,implementation)=if format==image::ImageFormat::Png{("png","image/png","bounded-png-scanline-adam7")}
                            else if format==image::ImageFormat::Jpeg{("jpeg","image/jpeg","bounded-jpeg-mcu-strips")}
                            else if format==image::ImageFormat::WebP{("webp","image/webp","bounded-webp-rolling-scanlines")}
                            else if format==image::ImageFormat::Gif{("gif","image/gif","bounded-gif-lzw-scanlines")}
                            else if format==image::ImageFormat::Bmp{("bmp","image/bmp","bounded-bmp-native-rle-scanlines")}
                            else{("tiff","image/tiff","bounded-tiff-strips-tiles")};
                        let(image,(width,height),selected,digest,profile_digest,png_color_digest)=crate::owned_video::image_color::condition_slice(&bytes,codec,maximum,window,[w,h],b,c)?;
                        let conversion=(||->Result<Vec<f32>>{
                            b.charge(output_extent,c)?;
                            let mut values=Vec::new();values.try_reserve_exact(usize::try_from(output_extent)?)?;
                            for channel in 0..channels as usize{for pixel in image.pixels(){values.push(f32::from(pixel[channel])/127.5-1.0);}}
                            Ok(values)
                        })();
                        drop(image);b.release(rgba_bytes);
                        let values=conversion?;
                        Ok(json!({"pixels":{"shape":[1,channels,h,w],"values":values},"sourceSha256":digest,
                            "native":{"mime":mime,"width":width,"height":height,"originalResourcePreserved":true,"presentationOrientationApplied":true,
                                "colorSpace":if profile_digest.is_some()||png_color_digest.is_some(){"sRGB from authenticated original complete color authority; linear-light premultiplied filtering"}else{"actual decoded source code values; original color-profile bytes retained"},
                                "iccProfileSha256":profile_digest,"pngColorSha256":png_color_digest,
                                "conditioning":{"width":w,"height":h,"channels":channels,"filter":"lanczos3",
                                    "sourceWindow":selected,"sourceWindowFrame":"EXIF-oriented-pixel-coordinates",
                                    "implementation":implementation,"fullOriginalDecodedCanvasRetained":false,
                                    "canonicalRepresentationReplaced":false}}}))
                    })();
                    if result.is_err(){b.release(retained);}
                    b.release(u64::try_from(bytes.len())?);return result;
                }
            }
            if program.get("conditioningWindowInput").is_some(){
                return Err("E_UNSUPPORTED: bounded source windows are not yet implemented for this compressed image codec".into());
            }
            let image=crate::owned_video::decode_image(&bytes,format,maximum,maximum,None,b,c)?;
            let(width,height)=image.dimensions();
            let extent=u64::from(width).checked_mul(u64::from(height)).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: decoded image extent")?;
            let(out_width,out_height)=conditioning.unwrap_or((width,height));
            let output_extent=u64::from(out_width).checked_mul(u64::from(out_height)).and_then(|n|n.checked_mul(channels)).ok_or("E_LIMIT: image-conditioning extent")?;
            b.reserve(output_extent.checked_mul(64).ok_or("E_LIMIT: native image value tree")?)?;
            let filtered_bytes=if conditioning.is_some(){u64::from(out_width).checked_mul(u64::from(out_height)).and_then(|n|n.checked_mul(32)).ok_or("E_LIMIT: image-filter scratch")?}else{0};
            b.reserve(filtered_bytes)?;
            let image=if let Some((w,h))=conditioning{b.charge(u64::from(width)*u64::from(height)+output_extent.checked_mul(64).ok_or("E_LIMIT: image-filter work")?,c)?;
                image::imageops::resize(&image,w,h,image::imageops::FilterType::Lanczos3)}else{image};
            let mut values=Vec::with_capacity(usize::try_from(output_extent)?);
            for channel in 0..channels as usize{for pixel in image.pixels(){values.push(f32::from(pixel[channel])/127.5-1.0);}}
            b.charge(u64::try_from(values.len())?,c)?;drop(image);b.release(extent+filtered_bytes);
            let mime=match format{image::ImageFormat::Png=>"image/png",image::ImageFormat::Jpeg=>"image/jpeg",image::ImageFormat::WebP=>"image/webp",_=>unreachable!()};
            Ok(json!({"pixels":{"shape":[1,channels,out_height,out_width],"values":values},"sourceSha256":format!("{:x}",Sha256::digest(&bytes)),
                "native":{"mime":mime,"width":width,"height":height,"originalResourcePreserved":true,"presentationOrientationApplied":true,
                    "colorSpace":"actual decoded source code values; original color-profile bytes retained",
                    "conditioning":{"width":out_width,"height":out_height,"channels":channels,"filter":if conditioning.is_some(){"lanczos3"}else{"identity"},"canonicalRepresentationReplaced":false}}}))
        },
        "audio"=>audio_decode(program,inputs,bytes,b,c),
        "video"=>crate::owned_video::decode(program,inputs,&bytes,b,c),
        "wav"=>{
            if program["sampleFormat"]=="float64"{return crate::owned_signal::blocks::decode_float_wav(bytes,b,c);}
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
        "json"=>{
            let maximum=program["maximumBytes"].as_u64().filter(|v|*v>0).ok_or("E_TYPE: explicit source JSON byte bound")?;
            if bytes.len()as u64>maximum{return Err("E_LIMIT: actual calibration document extent".into());}
            // A one-byte scalar cannot allocate more than this conservative
            // tree allowance. Duplicate source keys are rejected by the same
            // lossless reader used by native acquisition and owned grammars.
            b.reserve((bytes.len()as u64).checked_mul(192).and_then(|n|n.checked_add(4096)).ok_or("E_LIMIT: source JSON tree")?)?;
            struct Reader<'a,'b>{bytes:&'a [u8],offset:usize,budget:&'b mut Budget,cancel:&'b AtomicBool}
            impl std::io::Read for Reader<'_,'_>{fn read(&mut self,out:&mut[u8])->std::io::Result<usize>{
                let count=out.len().min(4096).min(self.bytes.len().saturating_sub(self.offset));
                self.budget.charge(count as u64+1,self.cancel).map_err(|error|std::io::Error::other(error.to_string()))?;
                out[..count].copy_from_slice(&self.bytes[self.offset..self.offset+count]);self.offset+=count;Ok(count)
            }}
            let value:crate::owned_json::StrictValue=serde_json::from_reader(Reader{bytes:&bytes,offset:0,budget:b,cancel:c})?;
            b.charge(bytes.len()as u64,c)?;Ok(json!({"value":value.0,"sourceSha256":format!("{:x}",Sha256::digest(&bytes))}))
        },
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
            let mut images=Vec::new();for image in parsed.images(){b.charge(1,c)?;match image.source(){
                gltf::image::Source::View{view,mime_type}=>{if view.buffer().index()!=0{return Err("E_UNAVAILABLE: embedded image depends on an external buffer".into());}
                    let start=view.offset();let end=start.checked_add(view.length()).filter(|end|*end<=binary.len()).ok_or("E_TYPE: actual embedded image byte range")?;
                    b.reserve(u64::try_from(view.length())?)?;let encoded=binary[start..end].to_vec();b.charge(u64::try_from(encoded.len())?,c)?;
                    images.push(json!({"index":image.index(),"mime":mime_type,"bytes":{"nativeBytes":encoded},"sha256":format!("{:x}",Sha256::digest(&encoded)),"state":"materialized"}));},
                gltf::image::Source::Uri{uri,mime_type}=>{images.push(json!({"index":image.index(),"mime":mime_type,"uri":uri,"state":"external-dependency-not-acquired"}));},
            }}
            Ok(json!({"parts":parts,"nodes":nodes,"skins":skins,"animations":animations,"images":images,"document":document,"nativeBytes":{"nativeBytes":bytes},"sourceSha256":format!("{:x}",Sha256::digest(&bytes))}))
        },
        _=>Err("E_UNSUPPORTED: portable media decoder format".into()),
    }
}

#[cfg(test)]
mod future_exact_still_correction_tests{
    use super::*;
    #[test]
    fn fixed_extent_correction_preserves_sixteen_bit_protected_transparent_codes_and_color()->Result<()>{
        let color=crate::owned_video::image_color::PngColor{gamma:50000,chromaticities:[31270,32900,68000,32000,26500,69000,15000,6000]};
        let input=json!({"sourcePixels":{"shape":[1,4,1,2],"sampleFormat":"uint16-expanded-rgba","values":[1001,5000,43210,1200,42,65535,0,32768]},
            "pixels":{"shape":[1,4,1,2],"values":[-1.,1.,-1.,0.,-1.,-1.,1.,1.]},
            "sourceMetadata":{"width":2,"height":1,"presentationOrientationApplied":true,"otherColorMetadata":false,
                "sourceBitDepth":16,"srgbIntent":null,"pngColor":color.descriptor(),"pngColorSha256":color.digest()},
            "sourceSha256":"a".repeat(64),"editable":[false,true]});
        let cancel=AtomicBool::new(false);let mut b=Budget::new(64<<20,1<<30);
        let result=exact_still_correction(&json!({"maximumPixels":2}),&input,&mut b,&cancel)?;
        let bytes=result["bytes"]["nativeBytes"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()as u8).collect::<Vec<_>>();
        let output=image::load_from_memory_with_format(&bytes,image::ImageFormat::Png)?.to_rgba16();
        assert_eq!(output.dimensions(),(2,1));assert_eq!(output.get_pixel(0,0).0,[1001,43210,42,0]);
        assert_eq!(output.get_pixel(1,0).0[3],65535);assert_eq!(result["metadata"]["protectedOrUnaffectedPixels"],1);
        let mut source=crate::owned_video::SliceSource(&bytes);
        let mut b=Budget::new(64<<20,1<<30);
        assert_eq!(crate::owned_video::image_color::read_png_color(&mut source,&mut b,&cancel)?,Some(color));
        Ok(())
    }
}
