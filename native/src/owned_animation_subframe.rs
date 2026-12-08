//! Bounded E04 learned subframe frame extraction and independent reference
//! observation. Both anchors are reopened as actual signed conventional PNGs.
//! This observes a numerical interior sample, not all intervening points.
use crate::{owned_inference::Budget,Result};
use image::RgbaImage;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::sync::atomic::AtomicBool;

fn extent(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_SHAPE: actual subframe extent")?)?)}
fn finite(v:&Value)->Result<f64>{v.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_NUMERIC: finite learned subframe raster sample".into())}
fn count(a:usize,z:usize)->Result<usize>{a.checked_mul(z).ok_or_else(||"E_LIMIT: actual subframe raster extent".into())}
fn scaled(n:usize,k:usize)->Result<u64>{Ok(u64::try_from(count(n,k)?)?)}
fn encoded(v:f64)->u8{((v.clamp(-1.,1.)+1.)*127.5).round_ties_even() as u8}
fn dims(p:&Value)->Result<(usize,usize,usize,usize)>{
    let s=p["mediaShape"].as_array().filter(|r|r.len()==5&&r[0]==1).ok_or("E_SHAPE: owned phase window media topology")?;
    let (ch,n,h,w)=(extent(&s[1])?,extent(&s[2])?,extent(&s[3])?,extent(&s[4])?);
    if !matches!(ch,1|3|4)||n<2||h==0||w==0{return Err("E_SHAPE: bounded learned native subframe dimensions".into());}
    Ok((ch,n,h,w))
}
fn digest(bytes:&[u8],b:&mut Budget,c:&AtomicBool)->Result<String>{
    let mut sha=Sha256::new();
    for piece in bytes.chunks(65536){b.charge((piece.len()as u64).div_ceil(4)+1,c)?;sha.update(piece);}
    Ok(format!("{:x}",sha.finalize()))
}
pub(crate) fn interpolate_noise(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;
    let shape=p["latentShape"].as_array().filter(|v|v.len()==5&&v[0]==1).ok_or("E_SHAPE: owned subframe noise topology")?;
    let size=shape.iter().try_fold(1,|size,axis|count(size,extent(axis)?))?;
    let left=&input["left"];let right=&input["right"];
    if size==0||left["shape"]!=p["latentShape"]||right["shape"]!=p["latentShape"]{
        return Err("E_SHAPE: identical original phase-addressed noise topology".into());
    }
    let a=left["values"].as_array().filter(|v|v.len()==size).ok_or("E_SHAPE: full left phase noise")?;
    let z=right["values"].as_array().filter(|v|v.len()==size).ok_or("E_SHAPE: full next phase noise")?;
    let n=extent(&input["offset"]["numerator"])?;let d=extent(&input["offset"]["denominator"])?;
    let stride=extent(&p["codecFactor"])?;
    if d==0||d>extent(&p["maximumSubframeDenominator"])?||n>d||stride==0{
        return Err("E_CLOCK: subframe shift must stay within its admitted latent noise cell".into());
    }
    let u=n as f64/(d as f64*stride as f64);
    let v=1.-u;
    let toward=u*u*(3.-2.*u);let from=v*v*(3.-2.*v);
    b.reserve(scaled(size,64)?.checked_add(8192).ok_or("E_LIMIT: actual interpolated native noise")?)?;
    let mut values=Vec::new();values.try_reserve_exact(size)?;
    for (i,(a,z)) in a.iter().zip(z).enumerate(){
        if i%4096==0{b.charge(scaled((size-i).min(4096),16)?,c)?;}
        let a=finite(a)?;let z=finite(z)?;
        let v=if n==0{a}else if n==d&&stride==1{z}else{(a*from+z*toward).clamp(a.min(z),a.max(z))};
        if !v.is_finite(){return Err("E_NUMERIC: unresolved native phase-addressed noise interpolation".into());}
        values.push(json!(v));
    }
    let mut result=json!({"noise":{"shape":p["latentShape"],"values":null}});
    result["noise"]["values"]=Value::Array(values);
    Ok(result)
}
pub(crate) fn render_frame(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;
    let (ch,n,h,w)=dims(p)?;
    let id=extent(&input["localFrame"])?;
    if id>=n||input["media"]["shape"]!=p["mediaShape"]{return Err("E_SCOPE: selected sample is outside the actual learned codec window".into());}
    let area=count(w,h)?;let available=count(count(ch,n)?,area)?;
    let values=input["media"]["values"].as_array().filter(|v|v.len()==available).ok_or("E_SHAPE: actual full learned decoder media")?;
    let raw=count(area,4)?;
    b.reserve(scaled(raw,24)?.checked_add(1<<20).ok_or("E_LIMIT: subframe PNG rendering workspace")?)?;
    let mut pixels=Vec::new();pixels.try_reserve_exact(raw)?;
    for pixel in 0..area{
        if pixel%4096==0{b.charge(scaled((area-pixel).min(4096),64)?,c)?;}
        for k in 0..4{
            let value=if k==3&&ch<4{255}else{
                let use_channel=if ch==1{0}else{k};
                encoded(finite(&values[(use_channel*n+id)*area+pixel])?)
            };
            pixels.push(value);
        }
    }
    b.charge(scaled(area,512)?,c)?;
    let png=crate::owned_codec::png(&pixels,w,h)?;
    let cap=extent(&p["maximumEncodedFrameBytes"])?;
    if png.len()>cap{return Err("E_RESOURCE_EXHAUSTED: actual learned subframe exceeds admitted PNG byte cap".into());}
    let sha256=digest(&png,b,c)?;
    b.reserve(scaled(png.len(),64)?.checked_add(8192).ok_or("E_LIMIT: learned subframe exact PNG projection")?)?;
    Ok(json!({"raster":{"bytes":{"nativeBytes":png},"mime":"image/png","sha256":sha256},"localFrame":id}))
}
pub(crate) fn spool(p:&Value,input:&Value,binding:&crate::operative::tasks::TaskReadBinding,namespace:&str,revision:&str,
    budget:&mut crate::operative::Budget<'_>)->Result<Value>{
    let raster=&input["raster"];
    let cap=extent(&p["maximumEncodedFrameBytes"])?;
    let octets=raster["bytes"]["nativeBytes"].as_array().filter(|v|v.len()>=8&&v.len()<=cap)
        .ok_or("E_LIMIT: bounded retained learned-rate PNG octets")?;
    let expected=raster["sha256"].as_str().filter(|v|v.len()==64).ok_or("E_TYPE: actual learned-rate PNG sha256")?;
    if !octets.iter().take(8).zip(b"\x89PNG\r\n\x1a\n").all(|(byte,sig)|byte.as_u64()==Some(u64::from(*sig))){
        return Err("E_TYPE: task spool needs actual independently observed PNG bytes".into());
    }
    let mut buffer=[0u8;4096];
    if budget.limits.memory_bytes<8192{return Err("E_RESOURCE_EXHAUSTED: bounded learned-rate PNG spool buffer".into());}
    let mut writer=binding.output_writer(namespace,revision,budget)?;
    for chunk in octets.chunks(buffer.len()){
        budget.charge(scaled(chunk.len(),4)?,0)?;
        for (byte,target) in chunk.iter().zip(&mut buffer){
            *target=u8::try_from(byte.as_u64().ok_or("E_TYPE: retained learned-rate octet")?)?;
        }
        writer.write(&buffer[..chunk.len()],budget)?;
    }
    let result=writer.finish(budget)?;
    if result["sha256"].as_str()!=Some(expected){return Err("E_INTEGRITY: retained learned-rate PNG does not match the observed bytes".into());}
    Ok(json!({"bytes":result,"sha256":expected,"mime":"image/png"}))
}
fn reopen(value:&Value,w:usize,h:usize,cap:usize,b:&mut Budget,c:&AtomicBool)->Result<RgbaImage>{
    let before=b.live_bytes;
    let result=(||->Result<RgbaImage>{
        let octets=value["bytes"]["nativeBytes"].as_array().filter(|v|!v.is_empty()&&v.len()<=cap)
            .ok_or("E_TYPE: actual bounded retained or learned PNG bytes")?;
        b.reserve((octets.len()as u64).checked_add(256).ok_or("E_LIMIT: source subframe byte workspace")?)?;
        let mut bytes=Vec::new();bytes.try_reserve_exact(octets.len())?;
        for piece in octets.chunks(4096){
            b.charge(scaled(piece.len(),3)?,c)?;
            for byte in piece{bytes.push(u8::try_from(byte.as_u64().ok_or("E_TYPE: native subframe PNG octet")?)?);}
        }
        let sha=digest(&bytes,b,c)?;
        if value["sha256"].as_str()!=Some(sha.as_str())||!bytes.starts_with(b"\x89PNG\r\n\x1a\n"){
            return Err("E_INTEGRITY: independently observed actual learned or retained PNG bytes hash/layout mismatch".into());
        }
        let area=count(w,h)?;
        let dimensions=(u32::try_from(w)?,u32::try_from(h)?);
        crate::owned_animation_phase_replay::admit_authored_png(&bytes,dimensions.0,dimensions.1,b,c)?;
        let decoded=crate::owned_video::decode_image(&bytes,image::ImageFormat::Png,area,area,Some(dimensions),b,c)?;
        if decoded.dimensions()!=dimensions||decoded.as_raw().len()!=count(area,4)?{
            return Err("E_SHAPE: actual PNG dimensions differ from pinned phase canvas".into());
        }
        Ok(decoded)
    })();
    b.live_bytes=before;
    if let Ok(frame)=&result{
        b.reserve(u64::try_from(frame.as_raw().capacity())?.checked_add(256).ok_or("E_LIMIT: independent subframe PNG retention")?)?;
    }
    result
}
fn premultiplied(bytes:&[u8],at:usize)->[f64;4]{
    let a=f64::from(bytes[at+3])/255.;
    std::array::from_fn(|i|if i==3{a}else{f64::from(bytes[at+i])/255.*a})
}
#[derive(Default)]
struct Error {sum:f64,maximum:f64}
impl Error{
    fn observe(&mut self,a:[f64;4],z:[f64;4]){
        for k in 0..4{let delta=(a[k]-z[k]).abs();self.sum+=delta*delta;self.maximum=self.maximum.max(delta);}
    }
    fn value(&self,total:f64)->Value{json!({"rms":(self.sum/total).sqrt(),"maximum":self.maximum})}
    fn within(&self,total:f64,rms:f64,max:f64)->bool{(self.sum/total).sqrt()<=rms&&self.maximum<=max}
}
pub(crate) fn observe_boundary(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let before=b.live_bytes;
    let result=(||->Result<Value>{
        let (_,_,h,w)=dims(p)?;let cap=extent(&p["maximumEncodedFrameBytes"])?;
        let rms=finite(&p["maximumRightEndpointRms"])?;let maximum=finite(&p["maximumRightEndpointAbsolute"])?;
        if !(0.0..=1.0).contains(&maximum)||rms<0.||rms>maximum{return Err("E_RANGE: native learned-subframe anchor thresholds".into());}
        let a=reopen(&input["left"],w,h,cap,b,c)?;let z=reopen(&input["right"],w,h,cap,b,c)?;
        let ra=reopen(&input["replayLeft"],w,h,cap,b,c)?;let rz=reopen(&input["replayRight"],w,h,cap,b,c)?;
        let area=count(w,h)?;let mut error=Error::default();
        let left_exact=a.as_raw()==ra.as_raw();
        for i in 0..area{
            if i%4096==0{b.charge(scaled((area-i).min(4096),64)?,c)?;}
            error.observe(premultiplied(z.as_raw(),i*4),premultiplied(rz.as_raw(),i*4));
        }
        let size=count(area,4)? as f64;
        let right_agrees=error.within(size,rms,maximum);
        b.reserve(8192)?;
        Ok(json!({"schema":"asterion.planar-learned-subframe-anchors/1","passed":left_exact&&right_agrees,
            "state":if !left_exact{"unresolved-original-left-reproduction"}else if !right_agrees{"unresolved-learned-right-anchor"}else{"bounded-learned-endpoints"},
            "leftDecodedPixelsExact":left_exact,"rightDecodedEndpointWithinPolicy":right_agrees,"rightDecodedEndpoint":error.value(size),
            "originalLeftSha256":input["left"]["sha256"],"originalRightSha256":input["right"]["sha256"],
            "learnedLeftSha256":input["replayLeft"]["sha256"],"learnedRightSha256":input["replayRight"]["sha256"],
            "continuousTrajectoryProved":false}))
    })();
    b.live_bytes=before;
    if result.is_ok(){b.reserve(8192)?;}result
}
pub(crate) fn observe_interior(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let before=b.live_bytes;
    let result=(||->Result<Value>{
        let (_,_,h,w)=dims(p)?;let cap=extent(&p["maximumEncodedFrameBytes"])?;
        let fraction=&input["fraction"];
        let n=extent(&fraction["numerator"])?;let d=extent(&fraction["denominator"])?;
        if n==0||n>=d||d>extent(&p["maximumSubframeDenominator"])?{return Err("E_CLOCK: proper retained learned-interior fraction".into());}
        let u=n as f64/d as f64;
        let rms=finite(&p["maximumInteriorDeviationRms"])?;let maximum=finite(&p["maximumInteriorDeviationAbsolute"])?;
        if !(0.0..=1.0).contains(&maximum)||rms<0.||rms>maximum{return Err("E_RANGE: native learned-subframe interior thresholds".into());}
        let a=reopen(&input["left"],w,h,cap,b,c)?;let z=reopen(&input["right"],w,h,cap,b,c)?;
        let sample=reopen(&input["sample"],w,h,cap,b,c)?;
        let area=count(w,h)?;let mut error=Error::default();
        for i in 0..area{
            if i%4096==0{b.charge(scaled((area-i).min(4096),128)?,c)?;}
            let first=premultiplied(a.as_raw(),i*4);let last=premultiplied(z.as_raw(),i*4);
            error.observe(premultiplied(sample.as_raw(),i*4),std::array::from_fn(|k|(1.-u)*first[k]+u*last[k]));
        }
        let size=count(area,4)? as f64;
        let within=error.within(size,rms,maximum);
        b.reserve(8192)?;
        Ok(json!({"schema":"asterion.planar-learned-subframe-interior-observation/1","passed":within,
            "state":if within{"bounded-observed-learned-sample"}else{"unresolved-learned-interior-envelope"},
            "sampleSha256":input["sample"]["sha256"],"originalLeftSha256":input["left"]["sha256"],
            "originalRightSha256":input["right"]["sha256"],"interiorDifferenceFromLinearReference":error.value(size),
            "fraction":fraction,"scope":"actual-reopened-learned-interior-png-versus-retained-visible-anchors",
            "learnedEndpointCorrespondenceTestedHere":false,"continuousTrajectoryProved":false}))
    })();
    b.live_bytes=before;
    if result.is_ok(){b.reserve(8192)?;}result
}
pub(crate) fn observe(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let before=b.live_bytes;
    let result=observe_scoped(p,input,b,c);
    b.live_bytes=before;
    if let Ok(measured)=&result{
        let n=crate::native_program::value_bytes(measured,b.max_bytes.saturating_sub(before),0)?;
        b.charge(n.div_ceil(8)+1,c)?;b.reserve(n)?;
    }
    result
}
fn observe_scoped(p:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;
    let (_,_,h,w)=dims(p)?;
    let cap=extent(&p["maximumEncodedFrameBytes"])?;
    let fraction=&input["fraction"];
    let n=extent(&fraction["numerator"])?;let d=extent(&fraction["denominator"])?;
    let den_cap=extent(&p["maximumSubframeDenominator"])?;
    if n==0||n>=d||d>den_cap{return Err("E_CLOCK: proper independently checked subframe fraction".into());}
    let u=n as f64/d as f64;
    let a_end=finite(&p["maximumRightEndpointRms"])?;let z_end=finite(&p["maximumRightEndpointAbsolute"])?;
    let a_inner=finite(&p["maximumInteriorDeviationRms"])?;let z_inner=finite(&p["maximumInteriorDeviationAbsolute"])?;
    if [a_end,z_end,a_inner,z_inner].iter().any(|v|!(0.0..=1.0).contains(v))||a_end>z_end||a_inner>z_inner{
        return Err("E_RANGE: explicit independently enrolled subframe comparison bounds".into());
    }
    let left=reopen(&input["left"],w,h,cap,b,c)?;
    let right=reopen(&input["right"],w,h,cap,b,c)?;
    let replay_zero=reopen(&input["replayLeft"],w,h,cap,b,c)?;
    // Exact bytes are not needed to compare two lossless equivalent
    // integer anchors; their independently decoded world of pixels is.
    let left_exact=left.as_raw()==replay_zero.as_raw();
    let allocated=u64::try_from(replay_zero.as_raw().capacity())?.checked_add(256).ok_or("E_LIMIT: replay left release")?;
    drop(replay_zero);b.release(allocated);
    let replay_one=reopen(&input["replayRight"],w,h,cap,b,c)?;
    let sample=reopen(&input["sample"],w,h,cap,b,c)?;
    let mut right_error=Error::default();
    let mut actual_change=Error::default();
    let mut contrast_left=Error::default();let mut contrast_right=Error::default();
    let area=count(w,h)?;
    for i in 0..area{
        if i%4096==0{b.charge(scaled((area-i).min(4096),192)?,c)?;}
        let at=i*4;
        let l=premultiplied(left.as_raw(),at);let r=premultiplied(right.as_raw(),at);
        let fresh_r=premultiplied(replay_one.as_raw(),at);let actual=premultiplied(sample.as_raw(),at);
        right_error.observe(fresh_r,r);
        actual_change.observe(actual,std::array::from_fn(|k|(1.-u)*l[k]+u*r[k]));
        contrast_left.observe(actual,l);contrast_right.observe(actual,r);
    }
    let total=count(area,4)? as f64;
    let right_agrees=right_error.within(total,a_end,z_end);
    let within=actual_change.within(total,a_inner,z_inner);
    let passed=left_exact&&right_agrees&&within;
    b.reserve(8192)?;
    Ok(json!({"state":if passed{"sampled-learned-interior-bound-to-retained-anchors"}else if !left_exact{
        "unresolved-original-left-reproduction"}else if !right_agrees{"unresolved-learned-right-anchor"}else{"unresolved-learned-interior-envelope"},
        "passed":passed,"leftDecodedPixelsExact":left_exact,"rightDecodedEndpoint":right_error.value(total),
        "rightDecodedEndpointWithinPolicy":right_agrees,"interiorDifferenceFromLinearReference":actual_change.value(total),
        "interiorWithinPolicy":within,"interiorDifferenceFromLeft":contrast_left.value(total),"interiorDifferenceFromRight":contrast_right.value(total),
        "scope":"independently-reopened-retained-png-anchors-and-actual-phase-shifted-learned-output",
        "sampleSha256":input["sample"]["sha256"],"fraction":fraction,"learnedContinuousTrajectoryProved":false,
        "conventionalRepeatAuthorized":false}))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn configuration()->Value{json!({"mediaShape":[1,4,2,1,1],"latentShape":[1,1,2,1,1],"codecFactor":1,
        "maximumEncodedFrameBytes":65536,"maximumSubframeDenominator":16,
        "maximumRightEndpointRms":0.0,"maximumRightEndpointAbsolute":0.0,
        "maximumInteriorDeviationRms":0.7,"maximumInteriorDeviationAbsolute":1.0})}
    fn time(n:usize,d:usize)->Value{json!({"numerator":n,"denominator":d})}
    fn raster(rgba:[u8;4],b:&mut Budget,c:&AtomicBool)->Result<Value>{
        let bytes=crate::owned_codec::png(&rgba,1,1)?;
        let hash=digest(&bytes,b,c)?;
        Ok(json!({"sha256":hash,"mime":"image/png","bytes":{"nativeBytes":bytes}}))
    }
    #[test]
    fn exact_noise_anchors_and_frozen_pair_produce_a_real_intermediate_state()->Result<()>{
        let p=configuration();let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let a=json!({"shape":[1,1,2,1,1],"values":[-1.,2.]});
        let z=json!({"shape":[1,1,2,1,1],"values":[1.,4.]});
        let request=|t|json!({"left":a,"right":z,"offset":t});
        assert_eq!(interpolate_noise(&p,&request(time(0,1)),&mut b,&c)?["noise"],a);
        assert_eq!(interpolate_noise(&p,&request(time(1,1)),&mut b,&c)?["noise"],z);
        assert_eq!(interpolate_noise(&p,&request(time(1,2)),&mut b,&c)?["noise"]["values"],json!([0.,3.]));
        assert!(interpolate_noise(&p,&request(time(3,2)),&mut b,&c).is_err());
        Ok(())
    }
    #[test]
    fn extracts_the_actual_fractional_model_rgba_not_an_endpoint_blend()->Result<()>{
        let p=configuration();let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let frame=render_frame(&p,&json!({"media":{"shape":[1,4,2,1,1],
            "values":[-1.,1.,-1.,-1.,-1.,1.,1.,1.]},"localFrame":1}),&mut b,&c)?;
        let purple=raster([255,0,255,255],&mut b,&c)?;
        assert_eq!(frame["raster"],purple);
        let left=raster([255,0,0,255],&mut b,&c)?;
        let right=raster([0,255,0,255],&mut b,&c)?;
        let accepted=observe(&p,&json!({"left":left,"right":right,"replayLeft":left,"replayRight":right,
            "sample":purple,"fraction":time(1,2)}),&mut b,&c)?;
        assert_eq!(accepted["passed"],true);
        assert_eq!(accepted["leftDecodedPixelsExact"],true);
        assert_eq!(accepted["rightDecodedEndpoint"]["rms"],0.);
        assert_eq!(accepted["interiorDifferenceFromLinearReference"]["maximum"],1.);
        assert_eq!(accepted["learnedContinuousTrajectoryProved"],false);
        let failed=observe(&p,&json!({"left":left,"right":right,"replayLeft":left,"replayRight":purple,
            "sample":purple,"fraction":time(1,2)}),&mut b,&c)?;
        assert_eq!(failed["passed"],false);
        assert_eq!(failed["state"],"unresolved-learned-right-anchor");
        let mut forged=left.clone();forged["sha256"]=json!("0".repeat(64));
        assert!(observe(&p,&json!({"left":forged,"right":right,"replayLeft":left,"replayRight":right,
            "sample":purple,"fraction":time(1,2)}),&mut b,&c).is_err());
        Ok(())
    }
    #[test]
    fn a_reused_anchor_receipt_is_distinct_from_each_runtime_interior_observation()->Result<()>{
        let p=configuration();let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let left=raster([255,0,0,255],&mut b,&c)?;
        let right=raster([0,255,0,255],&mut b,&c)?;
        let two=raster([0,0,128,255],&mut b,&c)?;
        let a=observe_boundary(&p,&json!({"left":left,"right":right,"replayLeft":left,"replayRight":right}),&mut b,&c)?;
        assert_eq!(a["leftDecodedPixelsExact"],true);
        assert_eq!(a["passed"],true);
        let r=observe_interior(&p,&json!({"left":left,"right":right,"sample":two,"fraction":time(2,3)}),&mut b,&c)?;
        assert_eq!(r["learnedEndpointCorrespondenceTestedHere"],false);
        assert_eq!(r["originalRightSha256"],a["originalRightSha256"]);
        assert_eq!(r["sampleSha256"],two["sha256"]);
        assert_eq!(r["fraction"],time(2,3));
        assert_eq!(r["continuousTrajectoryProved"],false);
        Ok(())
    }
}
