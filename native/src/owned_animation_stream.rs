//! APNG materialization over already authenticated, independently readable
//! journal PNG pictures. No whole-animation raster or encoded byte array.
use crate::{operative::{field,Budget,tasks::{TaskReadBinding,TaskOutputWriter}},Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};

fn count(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: animation stream extent")?)?)}
fn chunk(writer:&mut TaskOutputWriter,kind:&[u8;4],prefix:&[u8],data:&[u8],b:&mut Budget<'_>)->Result<()>{
    let size=prefix.len().checked_add(data.len()).ok_or("E_LIMIT: streamed APNG chunk")?;
    b.charge(u64::try_from(size)?.checked_mul(8).and_then(|n|n.checked_add(32)).ok_or("E_LIMIT: APNG CRC work")?,0)?;
    let mut crc=0xffff_ffffu32;
    for octet in kind.iter().chain(prefix).chain(data){
        crc^=u32::from(*octet);
        for _ in 0..8{crc=(crc>>1)^(0xedb8_8320&0u32.wrapping_sub(crc&1));}
    }
    writer.write(&u32::try_from(size)?.to_be_bytes(),b)?;
    writer.write(kind,b)?;
    if !prefix.is_empty(){writer.write(prefix,b)?;}
    if !data.is_empty(){writer.write(data,b)?;}
    writer.write(&(!crc).to_be_bytes(),b)
}
fn take_sequence(sequence:&mut u32)->Result<[u8;4]>{
    let number=sequence.to_be_bytes();
    *sequence=sequence.checked_add(1).ok_or("E_LIMIT: exact APNG sequence")?;
    Ok(number)
}
fn png_span(bytes:&[u8],offset:usize)->Result<(&[u8],&[u8],usize)>{
    let head=offset.checked_add(8).ok_or("E_LIMIT: retained PNG offset")?;
    let header=bytes.get(offset..head).ok_or("E_TRUNCATED: retained PNG header")?;
    let extent=usize::try_from(u32::from_be_bytes(header[..4].try_into()?))?;
    let end=head.checked_add(extent).ok_or("E_LIMIT: retained PNG extent")?;
    let next=end.checked_add(4).filter(|n|*n<=bytes.len()).ok_or("E_TRUNCATED: retained PNG data")?;
    Ok((&header[4..8],&bytes[head..end],next))
}

pub(crate) fn encode(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    b.charge(0,0)?;
    let media=&inputs["media"];
    if media["schema"]!="asterion.native-animation-frames/1"||program["format"]!="apng"{
        return Err("E_TYPE: retained-frame APNG operation".into());
    }
    let frames=media["frames"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: complete frame manifest")?;
    if frames.len()>count(&program["maximumFrames"])?{return Err("E_LIMIT: actual APNG frame manifest".into());}
    let width=count(&media["width"])?;let height=count(&media["height"])?;
    let maximum_pixels=count(&program["maximumFramePixels"])?;
    let pixels=width.checked_mul(height).filter(|n|*n>0&&*n<=maximum_pixels).ok_or("E_LIMIT: actual APNG canvas")?;
    let canvas=(u32::try_from(width)?,u32::try_from(height)?);
    let frame_cap=count(&program["maximumEncodedFrameBytes"])?;
    let play_count=u32::try_from(count(&media["plays"])?)?;
    let mut header=[0u8;13];
    header[..4].copy_from_slice(&canvas.0.to_be_bytes());header[4..8].copy_from_slice(&canvas.1.to_be_bytes());
    header[8]=8;header[9]=6;
    let mut writer=binding.output_writer(namespace,revision,b)?;
    writer.write(b"\x89PNG\r\n\x1a\n",b)?;
    chunk(&mut writer,b"IHDR",&[],&header,b)?;
    chunk(&mut writer,b"sRGB",&[],&[0],b)?;
    let mut control=[0u8;8];control[..4].copy_from_slice(&u32::try_from(frames.len())?.to_be_bytes());
    control[4..].copy_from_slice(&play_count.to_be_bytes());chunk(&mut writer,b"acTL",&[],&control,b)?;
    let mut sequence=0;
    for(index,row)in frames.iter().enumerate(){
        if count(&row["index"])?!=index{return Err("E_INTEGRITY: ordered nonduplicated animation frames".into());}
        let handle=&row["retained"];let actual=binding.actual_handle(handle)?;
        if actual.media_type!="image/png"||actual.bytes==0||actual.bytes>u64::try_from(frame_cap)?{
            return Err("E_TYPE: bounded retained still PNG required".into());
        }
        let bytes=binding.read(field(handle,"artifact")?,0,actual.bytes,b)?;
        b.charge(u64::try_from(bytes.len())?.div_ceil(16)+1,0)?;
        if format!("{:x}",Sha256::digest(&bytes))!=actual.sha256{return Err("E_INTEGRITY: actual recovered frame content hash".into());}
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n"){return Err("E_TYPE: retained frame PNG signature".into());}
        let(kind,raw,mut cursor)=png_span(&bytes,8)?;
        if kind!=b"IHDR"||raw!=header.as_slice(){return Err("E_TYPE: expected complete noninterlaced native RGBA8 frame".into());}
        let memory=b.limits.memory_bytes.checked_sub(u64::try_from(bytes.capacity())?)
            .filter(|n|*n>=16<<20).ok_or("E_RESOURCE_EXHAUSTED: simultaneous PNG and task stream working set")?;
        let mut decoder=crate::owned_inference::Budget::new(memory,b.limits.work.saturating_sub(b.work));
        let decoded=crate::owned_video::decode_image(&bytes,image::ImageFormat::Png,pixels,pixels,Some(canvas),&mut decoder,b.cancellation());
        b.charge(decoder.work,0)?;
        let decoded=decoded?;
        if decoded.dimensions()!=canvas{return Err("E_INTEGRITY: retained presented frame extent".into());}
        drop(decoded);
        let(n,d)=crate::owned_codec::rational(&row["duration"])?;
        let mut timing=[0u8;26];
        timing[..4].copy_from_slice(&take_sequence(&mut sequence)?);
        timing[4..12].copy_from_slice(&header[..8]);
        timing[20..22].copy_from_slice(&u16::try_from(n).map_err(|_|"E_RANGE: exact APNG delay numerator")?.to_be_bytes());
        timing[22..24].copy_from_slice(&u16::try_from(d).map_err(|_|"E_RANGE: exact APNG delay denominator")?.to_be_bytes());
        chunk(&mut writer,b"fcTL",&[],&timing,b)?;
        let mut saw_data=false;
        let mut saw_color=false;
        loop{
            b.charge(1,0)?;
            let(kind,data,next)=png_span(&bytes,cursor)?;cursor=next;
            match kind{
                b"sRGB" if !saw_data&&!saw_color&&data==&[0]=>{saw_color=true;}
                b"IDAT" if saw_color=>{
                    saw_data=true;
                    if index==0{chunk(&mut writer,b"IDAT",&[],data,b)?;}
                    else{chunk(&mut writer,b"fdAT",&take_sequence(&mut sequence)?,data,b)?;}
                }
                b"IEND" if saw_data&&data.is_empty()&&cursor==bytes.len()=>break,
                _=>return Err("E_TYPE: unexpected retained frame chunks; refused to change image interpretation".into()),
            }
        }
    }
    chunk(&mut writer,b"IEND",&[],&[],b)?;
    let reference=writer.finish(b)?;
    Ok(json!({"bytes":reference,"sha256":reference["sha256"],"mime":"image/apng","format":"apng",
        "metadata":{"extent":[width,height],"frameCount":frames.len(),"plays":play_count,"exactRationalDelays":true,
            "sourceFramesReopened":true,"finalIndependentPlaybackAcceptance":"pending"}}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn retained_png_spans_cannot_escape_their_authenticated_buffer(){
        let bytes=b"\x00\x00\x00\x01sRGB\x00\x00\x00\x00\x00\x00\x00\x00\x00IEND\x00\x00\x00\x00";
        let(kind,data,next)=png_span(bytes,0).unwrap();
        assert_eq!(kind,b"sRGB");assert_eq!(data,&[0]);
        assert_eq!(png_span(bytes,next).unwrap().0,b"IEND");
        assert!(png_span(&bytes[..bytes.len()-1],next).is_err());
        let mut sequence=u32::MAX;
        assert!(take_sequence(&mut sequence).is_err());
    }
}
