//! Conventional, bounded original ICC extraction and RGB color management.
//! The existing immutable source digest authenticates these bytes along with
//! the actual image; no separate profile authority or host file is acquired.
use crate::{owned_inference::Budget,Result};
use super::png_conditioning::ImageByteSource;
use moxcms::{ColorProfile,DataColorSpace,Layout,ParsingOptions,RenderingIntent,TransformF64BitExecutor,TransformOptions};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,io::Write,sync::atomic::AtomicBool};

pub(crate) const MAX_PROFILE:usize=512<<10;
// A conservative shared workspace ceiling for admitted profile parsing,
// bounded CLUT/TRC data and the two conventional floating point transforms.
pub(crate) const PROFILE_WORKSPACE:u64=32<<20;
const MAX_TAGS:usize=128;
const PARSE_SCRATCH:u64=(MAX_PROFILE*3+65536)as u64;
fn add(a:usize,z:usize)->Result<usize>{a.checked_add(z).ok_or_else(||"E_LIMIT: source color metadata extent".into())}
fn read(source:&mut impl ImageByteSource,at:usize,out:&mut[u8],b:&mut Budget,c:&AtomicBool)->Result<()>{
    if add(at,out.len())?>source.len(){return Err("E_TRUNCATED: original color metadata range".into());}
    b.charge(u64::try_from(out.len())?.checked_add(8).ok_or("E_LIMIT: source color metadata work")?,c)?;
    source.read_at(at,out)
}
fn bytes(source:&mut impl ImageByteSource,at:usize,n:usize,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    if n==0||n>maximum{return Err("E_LIMIT: actual original ICC segment extent".into());}
    let mut result=Vec::new();result.try_reserve_exact(n)?;result.resize(n,0);read(source,at,&mut result,b,c)?;Ok(result)
}
fn png_profile(source:&mut impl ImageByteSource,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<u8>>>{
    let mut signature=[0u8;8];read(source,0,&mut signature,b,c)?;
    if &signature!=b"\x89PNG\r\n\x1a\n"{return Err("E_TYPE: actual PNG signature".into());}
    let mut at=8usize;let mut found=None;let mut idat=false;let mut srgb=false;
    while at<source.len(){
        let mut h=[0u8;8];read(source,at,&mut h,b,c)?;
        let n=usize::try_from(u32::from_be_bytes(h[..4].try_into()?))?;
        let start=add(at,8)?;let end=add(start,n)?;let next=add(end,4)?;
        if next>source.len(){return Err("E_TRUNCATED: actual PNG metadata chunk".into());}
        match &h[4..]{
            b"IDAT"=>idat=true,
            b"sRGB"=>{srgb=true;}
            b"iCCP"=>{
                if idat||found.is_some()||srgb{return Err("E_CONFLICT: actual PNG ICC profile authority/order".into());}
                // The exact native decoder also verifies every source chunk
                // CRC, complete compressed extent and whole-source SHA-256.
                b.reserve(PARSE_SCRATCH)?;
                let raw=bytes(source,start,n,MAX_PROFILE+4096,b,c)?;
                let nul=raw.iter().position(|v|*v==0).filter(|i|(1..=79).contains(i)).ok_or("E_TYPE: PNG ICC profile name")?;
                if raw.get(nul+1)!=Some(&0)||nul+2>=raw.len(){return Err("E_TYPE: PNG ICC compression method".into());}
                let compressed=&raw[nul+2..];
                let mut out=Vec::new();out.try_reserve_exact(MAX_PROFILE+1)?;
                let mut inflate=flate2::Decompress::new(true);
                b.charge(u64::try_from(compressed.len())?.checked_mul(24).ok_or("E_LIMIT: ICC inflate work")?,c)?;
                let status=inflate.decompress_vec(compressed,&mut out,flate2::FlushDecompress::Finish)?;
                b.charge(u64::try_from(out.len())?.checked_mul(16).ok_or("E_LIMIT: ICC expansion work")?,c)?;
                if status!=flate2::Status::StreamEnd||inflate.total_in()!=compressed.len()as u64||out.len()>MAX_PROFILE{
                    return Err("E_LIMIT: complete bounded PNG ICC expansion".into());}
                found=Some(out);
            }
            b"IEND"=>break,
            _=>{}
        }
        at=next;
    }
    if srgb&&found.is_some(){return Err("E_CONFLICT: simultaneous PNG ICC and sRGB authority".into());}
    Ok(found)
}
fn jpeg_profile(source:&mut impl ImageByteSource,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<u8>>>{
    let mut h=[0u8;2];read(source,0,&mut h,b,c)?;if h!=[0xff,0xd8]{return Err("E_TYPE: actual JPEG SOI".into());}
    let mut at=2usize;let mut expected=None;let mut parts=BTreeMap::<u8,Vec<u8>>::new();let mut total=0usize;
    while at<source.len(){
        read(source,at,&mut h,b,c)?;
        if h[0]!=0xff{return Err("E_TYPE: JPEG color marker incidence".into());}
        at=add(at,2)?;let mut marker=h[1];
        while marker==0xff{let mut next=[0u8;1];read(source,at,&mut next,b,c)?;at=add(at,1)?;marker=next[0];}
        if marker==0xda||marker==0xd9{break;}
        if marker==1{continue;}
        if marker==0||marker==0xd8||(0xd0..=0xd7).contains(&marker){return Err("E_TYPE: JPEG pre-scan marker".into());}
        read(source,at,&mut h,b,c)?;
        let size=usize::from(u16::from_be_bytes(h));
        if size<2||add(at,size)?>source.len(){return Err("E_TRUNCATED: actual JPEG color segment".into());}
        let start=add(at,2)?;let n=size-2;
        if marker==0xe2&&n>=14{
            let mut prefix=[0u8;14];read(source,start,&mut prefix,b,c)?;
            if &prefix[..12]==b"ICC_PROFILE\0"{
                let seq=prefix[12];let count=prefix[13];
                if count==0||seq==0||seq>count||expected.is_some_and(|v|v!=count)||parts.contains_key(&seq){
                    return Err("E_CONFLICT: JPEG ICC segment sequence".into());}
                if expected.is_none(){b.reserve(PARSE_SCRATCH)?;}
                expected=Some(count);total=add(total,n-14)?;
                if total>MAX_PROFILE{return Err("E_LIMIT: actual JPEG ICC profile bytes".into());}
                parts.insert(seq,bytes(source,start+14,n-14,MAX_PROFILE,b,c)?);
            }
        }
        at=add(at,size)?;
    }
    if let Some(count)=expected{
        if parts.len()!=usize::from(count){return Err("E_INTEGRITY: missing JPEG ICC profile segment".into());}
        let mut out=Vec::new();out.try_reserve_exact(total)?;
        for seq in 1..=count{out.extend_from_slice(parts.get(&seq).ok_or("E_INTEGRITY: JPEG ICC segment order")?);}
        Ok(Some(out))
    }else{Ok(None)}
}
fn webp_profile(source:&mut impl ImageByteSource,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<u8>>>{
    let mut h=[0u8;12];read(source,0,&mut h,b,c)?;
    if &h[..4]!=b"RIFF"||&h[8..]!=b"WEBP"||add(u32::from_le_bytes(h[4..8].try_into()?)as usize,8)?!=source.len(){
        return Err("E_TYPE: complete WebP color metadata container".into());}
    let mut at=12usize;let mut profile=None;let mut flag=false;let mut picture=false;
    while at<source.len(){
        let mut h=[0u8;8];read(source,at,&mut h,b,c)?;
        let n=u32::from_le_bytes(h[4..].try_into()?)as usize;let start=add(at,8)?;let end=add(start,n)?;
        let next=add(end,n&1)?;
        if next>source.len(){return Err("E_TRUNCATED: actual WebP ICC chunk".into());}
        match &h[..4]{
            b"VP8X"=>{let mut f=[0u8;1];if n!=10||at!=12{return Err("E_TYPE: WebP extended color header".into());}read(source,start,&mut f,b,c)?;flag=f[0]&0x20!=0;}
            b"VP8 "|b"VP8L"|b"ANMF"=>picture=true,
            b"ICCP"=>{
                if !flag||picture||profile.is_some(){return Err("E_CONFLICT: actual WebP ICC profile authority/order".into());}
                b.reserve(PARSE_SCRATCH)?;
                profile=Some(bytes(source,start,n,MAX_PROFILE,b,c)?);
            }
            _=>{}
        }
        at=next;
    }
    if flag!=profile.is_some(){return Err("E_INTEGRITY: WebP ICC feature flag/profile presence".into());}
    Ok(profile)
}
pub(crate) fn read_profile(source:&mut impl ImageByteSource,codec:&str,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<u8>>>{
    let before=b.live_bytes;
    let result=match codec{"png"=>png_profile(source,b,c),"jpeg"=>jpeg_profile(source,b,c),"webp"=>webp_profile(source,b,c),
        _=>Err("E_TYPE: actual original ICC codec".into())};
    let retained=result.as_ref().ok().and_then(|v|v.as_ref()).map_or(0,|v|v.capacity())as u64;
    b.release(b.live_bytes.checked_sub(before).and_then(|v|v.checked_sub(retained)).ok_or("E_INVARIANT: original profile scratch")?);
    result
}
fn validate(raw:&[u8])->Result<()>{
    if !(132..=MAX_PROFILE).contains(&raw.len())||u32::from_be_bytes(raw[..4].try_into()?)as usize!=raw.len()||
        &raw[36..40]!=b"acsp"||&raw[16..20]!=b"RGB "{
        return Err("E_CAPABILITY: admitted complete RGB ICC profile required".into());}
    let count=u32::from_be_bytes(raw[128..132].try_into()?)as usize;
    let end=add(132,count.checked_mul(12).ok_or("E_LIMIT: ICC tag table")?)?;
    if count==0||count>MAX_TAGS||end>raw.len(){return Err("E_LIMIT: bounded ICC tag table".into());}
    let mut tags=BTreeMap::new();let mut ranges=Vec::<(usize,usize)>::new();
    for row in raw[132..end].chunks_exact(12){
        let key:[u8;4]=row[..4].try_into()?;
        let at=u32::from_be_bytes(row[4..8].try_into()?)as usize;let size=u32::from_be_bytes(row[8..].try_into()?)as usize;
        let z=add(at,size)?;
        if tags.insert(key,()).is_some()||at<end||at%4!=0||size<8||z>raw.len(){return Err("E_INTEGRITY: actual ICC tag extent or duplicate".into());}
        if ranges.iter().any(|&(a,b)|(a,b)!=(at,z)&&a<z&&at<b){return Err("E_INTEGRITY: partially overlapping ICC tag payloads".into());}
        ranges.push((at,z));
    }
    Ok(())
}
pub(crate) struct ColorTransform{
    to_linear:Box<TransformF64BitExecutor>,
    from_linear:Box<TransformF64BitExecutor>,
}
impl ColorTransform{
    pub(crate) fn new(raw:&[u8])->Result<Self>{
        validate(raw)?;
        let source=ColorProfile::new_from_slice_with_options(raw,ParsingOptions{
            max_profile_size:MAX_PROFILE+1,max_allowed_clut_size:MAX_PROFILE/2,max_allowed_trc_size:16384
        }).map_err(|e|format!("E_TYPE: actual ICC source profile: {e}"))?;
        if source.color_space!=DataColorSpace::Rgb{return Err("E_CAPABILITY: actual RGB ICC profile".into());}
        let mut linear=ColorProfile::new_srgb();
        linear.red_trc=Some(moxcms::curve_from_gamma(1.));
        linear.green_trc=linear.red_trc.clone();linear.blue_trc=linear.red_trc.clone();
        linear.cicp=None;
        let options=TransformOptions{rendering_intent:RenderingIntent::RelativeColorimetric,
            allow_use_cicp_transfer:false,prefer_fixed_point:false,allow_extended_range_rgb_xyz:true,..Default::default()};
        let to_linear=source.create_transform_f64(Layout::Rgb,&linear,Layout::Rgb,options)
            .map_err(|e|format!("E_CAPABILITY: actual ICC source-to-linear transform: {e}"))?;
        let from_linear=linear.create_transform_f64(Layout::Rgb,&source,Layout::Rgb,options)
            .map_err(|e|format!("E_CAPABILITY: actual ICC linear-to-source transform: {e}"))?;
        Ok(Self{to_linear,from_linear})
    }
    fn transform(executor:&TransformF64BitExecutor,input:[f64;3])->Result<[f64;3]>{
        if input.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite actual color input".into());}
        let mut result=[0.;3];executor.transform(&input,&mut result).map_err(|e|format!("E_NUMERIC: actual ICC transform: {e}"))?;
        if result.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite actual ICC transform output".into());}Ok(result)
    }
    pub(crate) fn linear(&self,input:[f64;3])->Result<[f64;3]>{Self::transform(&*self.to_linear,input)}
    pub(crate) fn source(&self,input:[f64;3])->Result<[f64;3]>{Self::transform(&*self.from_linear,input)}
}
pub(crate) fn srgb(value:f64)->f64{
    let value=value.clamp(0.,1.);if value<=0.0031308{12.92*value}else{1.055*libm::pow(value,1./2.4)-0.055}
}
pub(crate) fn linear_srgb(value:f64)->f64{
    if value<=0.04045{value/12.92}else{libm::pow((value+0.055)/1.055,2.4)}
}
pub(crate) fn descriptor(raw:&[u8])->Value{
    json!({"schema":"asterion.original-rgb-icc/1","sha256":format!("{:x}",Sha256::digest(raw)),
        "bytes":raw,"renderingIntent":"relative-colorimetric","conditioningSpace":"sRGB",
        "blendSpace":"extended-linear-sRGB"})
}
pub(crate) fn descriptor_bytes(value:&Value)->Result<Vec<u8>>{
    if value["schema"]!="asterion.original-rgb-icc/1"||value["renderingIntent"]!="relative-colorimetric"||
        value["conditioningSpace"]!="sRGB"||value["blendSpace"]!="extended-linear-sRGB"{
        return Err("E_TYPE: actual original ICC descriptor".into());}
    let bytes=value["bytes"].as_array().filter(|v|v.len()<=MAX_PROFILE).ok_or("E_LIMIT: bounded original ICC bytes")?;
    let mut raw=Vec::new();raw.try_reserve_exact(bytes.len())?;
    for v in bytes{raw.push(u8::try_from(v.as_u64().ok_or("E_TYPE: actual ICC profile byte")?)?);}
    validate(&raw)?;
    if value["sha256"]!=format!("{:x}",Sha256::digest(&raw)){return Err("E_INTEGRITY: original ICC descriptor digest".into());}Ok(raw)
}
pub(crate) fn png_chunk_data(raw:&[u8])->Result<Vec<u8>>{
    validate(raw)?;
    let mut out=b"Asterion source ICC\0\0".to_vec();
    let mut compressed=flate2::write::ZlibEncoder::new(Vec::new(),flate2::Compression::fast());
    compressed.write_all(raw)?;out.extend_from_slice(&compressed.finish()?);Ok(out)
}


/// Ordinary acquisition uses the exact same conventional source-profile
/// projection as resource-backed production. Profile and transform workspace
/// are released before returning the requested bounded output.
pub(crate) fn condition_slice(raw:&[u8],codec:&str,maximum:usize,window:Option<[u32;4]>,output:[u32;2],
    b:&mut Budget,c:&AtomicBool)->Result<(image::RgbaImage,(u32,u32),[u32;4],String,Option<String>)>{
    let before=b.live_bytes;
    let result=(||->Result<_>{
        let mut source=super::SliceSource(raw);
        let profile=read_profile(&mut source,codec,b,c)?;
        let transform=if let Some(raw)=&profile{
            b.reserve(PROFILE_WORKSPACE)?;
            b.charge(u64::try_from(raw.len())?.checked_mul(64).and_then(|v|v.checked_add(1<<20)).ok_or("E_LIMIT: actual ICC initialization")?,c)?;
            Some(ColorTransform::new(raw)?)
        }else{None};
        let profile_digest=profile.as_ref().map(|raw|format!("{:x}",Sha256::digest(raw)));
        let(image,extent,selected,digest)=match codec{
            "png"=>super::decode_png_managed_projection(&mut source,maximum,window,output,None,transform.as_ref(),b,c)?,
            "jpeg"=>super::decode_jpeg_managed_projection(&mut source,maximum,window,output,None,transform.as_ref(),b,c)?,
            "webp"=>super::decode_webp_managed_projection(&mut source,maximum,window,output,None,transform.as_ref(),b,c)?,
            _=>return Err("E_TYPE: actual original still-image codec".into())
        };
        Ok((image,extent,selected,digest,profile_digest))
    })();
    let retained=if result.is_ok(){u64::from(output[0]).checked_mul(u64::from(output[1])).and_then(|v|v.checked_mul(4)).ok_or("E_LIMIT: managed image output bytes")?}else{0};
    b.release(b.live_bytes.checked_sub(before).and_then(|v|v.checked_sub(retained)).ok_or("E_INVARIANT: managed source projection memory")?);
    result
}
