//! An exact original 16-bit registered axial first-hit depth raster is an
//! operational geometric witness. Invalid or no-return codes stay unknown;
//! neither a depth map nor its retrieval alone asserts an occupied solid.
use super::{count,positive,scalar};
use crate::{owned_inference::Budget,Result};
use image::{DynamicImage,ImageFormat,ImageReader};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{io::Cursor,sync::atomic::{AtomicBool,Ordering}};

pub(super) struct Observation{pub(super) intervals:Vec<Option<[f64;2]>>,pub(super) receipt:Value}

fn outward(v:f64,up:bool)->f64{
    if !v.is_finite(){return v;}
    if v==0.{return if up{f64::from_bits(1)}else{-f64::from_bits(1)};}
    f64::from_bits(if (v>0.)==up{v.to_bits()+1}else{v.to_bits()-1})
}
fn metric(code:u16,scale:f64,offset:f64,error:f64)->Option<[f64;2]>{
    // Each floating operation independently expands its own bound. The
    // stored scale and offset are the exact registered binary64 calibration;
    // error separately covers the original instrument and code quantization.
    let product=f64::from(code)*scale;
    let lo=outward(outward(outward(product,false)+offset,false)-error,false);
    let hi=outward(outward(outward(product,true)+offset,true)+error,true);
    (lo.is_finite()&&hi.is_finite()&&lo>0.&&hi>=lo).then_some([lo,hi])
}
pub(super) struct CancelReader<'a>{bytes:Cursor<&'a[u8]>,cancel:&'a AtomicBool}
impl<'a> CancelReader<'a>{
    pub(super) fn new(bytes:&'a [u8],cancel:&'a AtomicBool)->Self{Self{bytes:Cursor::new(bytes),cancel}}
}
impl std::io::Read for CancelReader<'_>{
    fn read(&mut self,out:&mut[u8])->std::io::Result<usize>{
        if self.cancel.load(Ordering::Relaxed){return Err(std::io::Error::other("E_CANCELLED: registered depth decode"));}
        let n=out.len().min(4096);
        std::io::Read::read(&mut self.bytes,&mut out[..n])
    }
}
impl std::io::BufRead for CancelReader<'_>{
    fn fill_buf(&mut self)->std::io::Result<&[u8]>{
        if self.cancel.load(Ordering::Relaxed){return Err(std::io::Error::other("E_CANCELLED: registered depth decode"));}
        let data=std::io::BufRead::fill_buf(&mut self.bytes)?;
        Ok(&data[..data.len().min(4096)])
    }
    fn consume(&mut self,amount:usize){std::io::BufRead::consume(&mut self.bytes,amount);}
}
impl std::io::Seek for CancelReader<'_>{
    fn seek(&mut self,position:std::io::SeekFrom)->std::io::Result<u64>{
        if self.cancel.load(Ordering::Relaxed){return Err(std::io::Error::other("E_CANCELLED: registered depth decode"));}
        std::io::Seek::seek(&mut self.bytes,position)
    }
}
pub(super) fn acquire(view:&Value,policy:&Value,width:usize,height:usize,aggregate:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Observation>{
    let source=&view["nativeDepth"];
    if source["schema"]!="asterion.character-calibrated-original-depth/1"||source["captureRoot"]!=view["evidenceRoot"]||
        source["frame"]!=view["frame"]||source["component"]!=view["component"]||source["extent"]!=view["extent"]||
        source["pixelConvention"]!="top-left-pixel-cell"||source["mime"]!="image/png"||
        source["kind"]!="first-visible-axial-depth-rounded"||source["units"]!="m"||
        source["sourceRoot"].as_str().is_none_or(|v|v.is_empty()||v.len()>256)||!view["frontDepth"].is_null(){
        return Err("E_EVIDENCE: exact registered native first-hit depth, not a second or rescaled camera".into());
    }
    let scale=positive(&source["metresPerCode"])?;let offset=scalar(&source["offsetMetres"])?;
    let error=positive(&source["maximumAbsoluteErrorMetres"])?;
    if error<0.5*scale{return Err("E_EVIDENCE: depth uncertainty must include the signed rounded-code quantization".into());}
    let invalid=source["invalidCodes"].as_array().ok_or("E_EVIDENCE: actual registered no-return code set")?;
    if invalid.len()>u16::MAX as usize+1{return Err("E_LIMIT: actual registered no-return code set".into());}
    let expected=source["sha256"].as_str().filter(|v|v.len()==64&&v.bytes().all(|v|matches!(v,b'a'..=b'f'|b'0'..=b'9')))
        .ok_or("E_EVIDENCE: exact signed original depth byte hash")?;
    let encoded=&view["nativeDepthInput"];
    let rows=encoded.get("nativeBytes").unwrap_or(encoded).as_array().ok_or("E_EVIDENCE: complete authorized native depth bytes")?;
    if rows.is_empty()||rows.len()!=count(&source["encodedBytes"])?||rows.len()>count(&policy["maximumEncodedBytesPerDepth"])?{
        return Err("E_LIMIT: actual encoded registered depth size".into());
    }
    *aggregate=aggregate.checked_sub(rows.len()).ok_or("E_LIMIT: actual aggregate registered depth byte allowance")?;
    let pixels=width.checked_mul(height).ok_or("E_LIMIT: registered native depth pixel extent")?;
    let baseline=b.live_bytes;
    let compressed=u64::try_from(rows.len())?;
    let decoding=u64::try_from(pixels)?.checked_mul(96).and_then(|n|n.checked_add(compressed.checked_mul(4)?))
        .and_then(|n|n.checked_add(196608)).ok_or("E_LIMIT: registered depth decoder and retained native workspace")?;
    b.reserve(decoding)?;
    let mut raw=Vec::with_capacity(rows.len());let mut digest=Sha256::new();
    for chunk in rows.chunks(4096){
        b.charge(u64::try_from(chunk.len())?.checked_mul(8).ok_or("E_LIMIT: registered native depth source authentication")?,c)?;
        let at=raw.len();for item in chunk{raw.push(u8::try_from(count(item)?)?);}
        digest.update(&raw[at..]);
    }
    if format!("{:x}",digest.finalize())!=expected{return Err("E_EVIDENCE: registered native depth SHA-256 differs from signed original".into());}
    super::mask::admitted_png(&raw,16,&[0],b,c)?;
    let w=u32::try_from(width)?;let h=u32::try_from(height)?;
    // Read the actual IHDR extent before allowing decoder allocation, then
    // preserve 16-bit native samples. RGBA8 or gamma/display conversion
    // would silently destroy the metric depth code domain.
    let original_w=u32::from_be_bytes(raw[16..20].try_into()?);let original_h=u32::from_be_bytes(raw[20..24].try_into()?);
    if (original_w,original_h)!=(w,h){return Err("E_INTEGRITY: registered native depth raster differs from calibrated extent".into());}
    b.charge(u64::try_from(pixels)?.checked_mul(512).and_then(|n|n.checked_add(compressed.checked_mul(16)?))
        .ok_or("E_LIMIT: actual registered depth codec work")?,c)?;
    let mut reader=ImageReader::with_format(CancelReader::new(&raw,c),ImageFormat::Png);
    let mut limits=image::Limits::default();limits.max_image_width=Some(w);limits.max_image_height=Some(h);limits.max_alloc=Some(decoding);
    reader.limits(limits);
    let decoded=reader.decode()?;b.charge(0,c)?;
    let DynamicImage::ImageLuma16(decoded)=decoded else{return Err("E_INTEGRITY: actual PNG codec did not preserve the unsigned 16-bit depth code domain".into());};
    if decoded.dimensions()!=(w,h){return Err("E_INTEGRITY: decoded registered depth differs from calibrated extent".into());}
    let mut no_return=vec![false;1usize<<16];
    for row in invalid{
        b.charge(4,c)?;
        let id=usize::from(u16::try_from(count(row)?)?);
        if no_return[id]{return Err("E_EVIDENCE: duplicate registered no-return depth pixel code".into());}
        no_return[id]=true;
    }
    let mut intervals=Vec::with_capacity(pixels);let mut observed=0usize;
    for chunk in decoded.as_raw().chunks(4096){
        b.charge(u64::try_from(chunk.len())?.checked_mul(24).ok_or("E_LIMIT: actual metric depth calibration work")?,c)?;
        for &code in chunk{
            let range=if no_return[usize::from(code)]{None}else{metric(code,scale,offset,error)};
            observed+=usize::from(range.is_some());intervals.push(range);
        }
    }
    if observed==0{return Err("E_EVIDENCE: registered native depth has no admissible finite first hit".into());}
    drop(decoded);drop(raw);drop(no_return);
    let retained=u64::try_from(pixels)?.checked_mul(u64::try_from(std::mem::size_of::<Option<[f64;2]>>())?)
        .and_then(|n|n.checked_add(2048)).ok_or("E_LIMIT: retained metric first-hit depth intervals")?;
    b.live_bytes=baseline.checked_add(retained).ok_or("E_LIMIT: actual retained registered depth workspace")?;
    Ok(Observation{intervals,receipt:json!({"state":"decoded-exact-registered-first-hit-depth","sourceRoot":source["sourceRoot"],
        "sha256":expected,"observedDepthPixels":observed,"unknownDepthPixels":pixels-observed,"encodedBytes":rows.len(),
        "kind":"outward metric axial first-hit bounds; no-return pixels do not carve an occupied solid"})})
}
