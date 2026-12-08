//! Bounded E04 learned frame-window commit, using the authenticated task spool.
use crate::{operative::{tasks::TaskReadBinding,Budget},Result};
use serde_json::{json,Value};

fn count(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: exact animation window count")?)?)}
fn finite(v:&Value)->Result<f64>{v.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_TYPE: actual finite animation window sample".into())}
fn product(axes:&[usize])->Result<usize>{
    axes.iter().try_fold(1usize,|left,&right|left.checked_mul(right).ok_or_else(||"E_LIMIT: animation window extent".into()))
}
fn encoded_sample(value:f64)->u8{
    let scaled=(value.clamp(-1.,1.)+1.)*127.5;
    let floor=scaled.floor();let rest=scaled-floor;
    (if rest>0.5||rest==0.5&&(floor as u32)%2==1{floor+1.}else{floor})as u8
}
fn validate_overlap(proposal:&[Value],previous:&[Value],channels:usize,frames:usize,overlap:usize,plane:usize,b:&mut Budget<'_>)->Result<(f64,f64)>{
    let mut total=0.;let mut max=0f64;let mut evaluated=0usize;
    for ch in 0..channels{
        let start=ch*frames*plane;let end=start+overlap*plane;
        for (index,(current,prior)) in proposal[start..end].iter().zip(&previous[ch*overlap*plane..(ch+1)*overlap*plane]).enumerate(){
            if index%4096==0{b.charge(u64::try_from((end-start-index).min(4096))?*12,0)?;}
            let delta=(finite(current)?-finite(prior)?).abs();
            total+=delta*delta;max=max.max(delta);evaluated+=1;
        }
    }
    let rms=(total/(evaluated as f64)).sqrt();
    if !rms.is_finite()||!max.is_finite(){return Err("E_TYPE: actual finite temporal overlap verification".into());}
    Ok((rms,max))
}

struct Latent<'a>{shape:[usize;5],values:&'a[Value],origin_frame:usize,factor:usize}
fn owned_latent<'a>(program:&Value,media:&'a Value,origin_frame:usize,frames:usize,b:&mut Budget<'_>)->Result<Option<Latent<'a>>>{
    let Some(expected)=program.get("latentShape")else{
        if !media["latent"].is_null(){return Err("E_TYPE: construction latent requires the enrolled codec shape".into());}
        return Ok(None);
    };
    let accepted=expected.as_array().filter(|v|v.len()==5).ok_or("E_TYPE: actual enrolled temporal latent shape")?;
    let actual=&media["latent"];
    let mut shape=[0usize;5];
    for(i,v)in accepted.iter().enumerate(){shape[i]=count(v)?;}
    let factor=count(&program["codecFactor"])?;
    if shape[0]!=1||shape[2].checked_mul(factor)!=Some(frames)||origin_frame%factor!=0||
        actual["shape"]!=*expected{
        return Err("E_SCOPE: actual global temporal latent clock and owned model shape differ".into());
    }
    let extent=product(&shape)?;
    let values=actual["values"].as_array().filter(|values|values.len()==extent).ok_or("E_TYPE: complete unquantized model latent")?;
    for block in values.chunks(4096){
        b.charge(u64::try_from(block.len())?.checked_mul(4).ok_or("E_LIMIT: temporal latent validation work")?,0)?;
        for value in block{finite(value)?;}
    }
    Ok(Some(Latent{shape,values,origin_frame,factor}))
}

fn retain_native_samples(proposal:&[Value],channels:usize,frames:usize,width:usize,height:usize,
    offset:usize,skip:usize,append:usize,latent:Option<&Latent<'_>>,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    use std::io::Write;
    let plane=product(&[width,height])?;
    let mut buffer=Vec::new();buffer.try_reserve_exact(65536+256)?;
    let mut writer=binding.output_writer(namespace,revision,b)?;
    write!(&mut buffer,"{{\"schema\":\"asterion.native-animation-window-state/1\",\"firstFrame\":{offset},\"shape\":[1,{channels},{append},{height},{width}],\"values\":[")?;
    let mut previous=false;
    for k in 0..channels{
        let start=(k*frames+skip)*plane;let end=start+append*plane;
        for batch in proposal[start..end].chunks(4096){
            b.charge(u64::try_from(batch.len())?*24,0)?;
            for value in batch{
                finite(value)?;
                if previous{buffer.push(b',');}else{previous=true;}
                serde_json::to_writer(&mut buffer,value)?;
                if buffer.len()>=65536{writer.write(&buffer,b)?;buffer.clear();}
            }
        }
    }
    buffer.push(b']');
    if let Some(latent)=latent{
        let [one,channels,time,height,width]=latent.shape;
        let origin=latent.origin_frame;
        let factor=latent.factor;
        write!(&mut buffer,",\"productionLatent\":{{\"schema\":\"asterion.animation-window-latent/1\",\"originFrame\":{origin},\"codecFactor\":{factor},\"shape\":[{one},{channels},{time},{height},{width}],\"values\":[")?;
        for (i,batch) in latent.values.chunks(4096).enumerate(){
            b.charge(u64::try_from(batch.len())?.checked_mul(24).ok_or("E_LIMIT: temporal latent serialization work")?,0)?;
            for(j,value)in batch.iter().enumerate(){
                if i!=0||j!=0{buffer.push(b',');}
                serde_json::to_writer(&mut buffer,value)?;
                if buffer.len()>=65536{writer.write(&buffer,b)?;buffer.clear();}
            }
        }
        buffer.extend_from_slice(b"]}");
    }
    buffer.push(b'}');
    writer.write(&buffer,b)?;
    let reference=writer.finish(b)?;
    Ok(json!({"firstFrame":offset,"frameCount":append,"bytes":reference,"sha256":reference["sha256"],
       "mime":"application/json","role":"native-animation-window",
       "latentClock":latent.map(|state|json!({"originFrame":state.origin_frame,"codecFactor":state.factor,
            "shape":state.shape,"nativeLatentRetained":true}))}))
}

pub(crate) fn retain(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    b.charge(0,0)?;
    let input=&inputs["media"];let shape=input["proposal"]["shape"].as_array().filter(|v|v.len()==5&&v[0]==1).ok_or("E_TYPE: animation NCTHW window")?;
    let channels=count(&shape[1])?;let frames=count(&shape[2])?;let height=count(&shape[3])?;let width=count(&shape[4])?;
    let overlap=count(&program["overlapFrames"])?;
    if !matches!(channels,1|3|4)||width==0||height==0||overlap==0||overlap>=frames
        ||frames!=count(&program["windowFrames"])?||width!=count(&program["width"])?||height!=count(&program["height"])?{
        return Err("E_TYPE: animation window does not bind the actual enrolled model extent".into());
    }
    let offset=count(&input["offset"])?;let total=count(&input["totalFrames"])?;
    if total==0||total>count(&program["maximumFrames"])?||offset>=total||offset!=0&&offset<overlap{
        return Err("E_SCOPE: actual global animation window extent".into());
    }
    let plane=product(&[width,height])?;let value_count=product(&[channels,frames,plane])?;
    let proposal=input["proposal"]["values"].as_array().filter(|v|v.len()==value_count).ok_or("E_TYPE: complete actual animation window samples")?;
    let previous=&input["priorTail"];
    let (skip,checked)=if offset==0{
        if !previous.is_null(){return Err("E_SCOPE: first window cannot invent prior state".into());}(0,Value::Null)
    }else{
        if previous["shape"]!=json!([1,channels,overlap,height,width]){return Err("E_TYPE: complete exact retained overlap extent".into());}
        let prior=previous["values"].as_array().filter(|v|v.len()==channels*overlap*plane).ok_or("E_TYPE: actual retained overlap samples")?;
        let (rms,max)=validate_overlap(proposal,prior,channels,frames,overlap,plane,b)?;
        if rms>finite(&program["maximumOverlapRms"])?||max>finite(&program["maximumOverlapAbsolute"])?{
            return Err("E_UNACCEPTED: independently observed native frame-window overlap exceeds its acquired bounds".into());
        }
        (overlap,json!({"rms":rms,"maximum":max,"samples":prior.len(),"policy":"compare-actual-overlap; never-blend-to-hide-disagreement"}))
    };
    let append=(frames-skip).min(total-offset);
    let next=offset+append;
    let latent=owned_latent(program,input,offset-skip,frames,b)?;
    let retain_count=if next==total{0}else{product(&[channels,overlap,plane])?};
    let per_frame=product(&[plane,16])?.checked_add(1<<20).ok_or("E_LIMIT: live temporal frame codec space")?;
    let anchor_count=if retain_count==0{0}else{product(&[channels,plane])?};
    let staging=retain_count.checked_add(anchor_count).and_then(|n|n.checked_mul(64)).and_then(|n|n.checked_add(append.checked_mul(8192)?))
        .and_then(|n|n.checked_add(per_frame)).ok_or("E_LIMIT: live codec and native tail space")?;
    let reserved=u64::try_from(staging)?;
    b.limits.memory_bytes=b.limits.memory_bytes.checked_sub(reserved)
        .filter(|n|*n>=16<<20).ok_or("E_RESOURCE_EXHAUSTED: simultaneous animation frame, native overlap and journal")?;
    let result=(||->Result<Value>{
    // Keep editable native samples independently of playable quantized PNG.
    // The host writer meters aggregate durable output while this routine
    // writes only small serialized ranges from the already live proposal.
    let native_window=retain_native_samples(proposal,channels,frames,width,height,offset,skip,append,latent.as_ref(),binding,namespace,revision,b)?;
    let mut retained=Vec::new();retained.try_reserve_exact(append)?;
    for (out,frame) in (skip..skip+append).enumerate(){
        let mut rgba=vec![0u8;product(&[plane,4])?];
        for px in 0..plane{
            if px%4096==0{b.charge(u64::try_from((plane-px).min(4096))?*32,0)?;}
            for k in 0..4{
                rgba[px*4+k]=if k==3&&channels<4{255}else{
                    let channel=if channels==1{0}else{k};
                    encoded_sample(finite(&proposal[(channel*frames+frame)*plane+px])?)
                };
            }
        }
        b.charge(u64::try_from(plane)?.checked_mul(512).ok_or("E_LIMIT: animation PNG encoding work")?,0)?;
        let bytes=crate::owned_codec::png(&rgba,width,height)?;
        if bytes.len()>count(&program["maximumEncodedFrameBytes"])?{return Err("E_LIMIT: actual encoded animation picture".into());}
        let mut output=binding.output_writer(namespace,revision,b)?;
        output.write(&bytes,b)?;let reference=output.finish(b)?;
        retained.push(json!({"index":offset+out,"bytes":reference,"sha256":reference["sha256"],"mime":"image/png"}));
    }
    let end=skip+append;
    let tail=if retain_count==0{Value::Null}else{
        let mut values=Vec::new();values.try_reserve_exact(retain_count)?;
        for k in 0..channels{
            let first=(k*frames+end-overlap)*plane;
            for batch in proposal[first..first+overlap*plane].chunks(4096){
                b.charge(u64::try_from(batch.len())?*4,0)?;
                for sample in batch{finite(sample)?;values.push(sample.clone());}
            }
        }
        let mut record=json!({"shape":[1,channels,overlap,height,width],"values":null});
        record["values"]=Value::Array(values);record
    };
    let anchor=if anchor_count==0{Value::Null}else{
        let mut values=Vec::new();values.try_reserve_exact(anchor_count)?;
        for k in 0..channels{
            let first=(k*frames+end-overlap)*plane;
            for batch in proposal[first..first+plane].chunks(4096){
                b.charge(u64::try_from(batch.len())?*4,0)?;
                for sample in batch{values.push(sample.clone());}
            }
        }
        let mut record=json!({"shape":[1,channels,height,width],"values":null});record["values"]=Value::Array(values);record
    };
    let mut output=json!({"nextIndex":next,"nativeTail":null,"anchor":null,"retained":null,"overlapObservation":checked,"nativeWindow":native_window});
    output["nativeTail"]=tail;output["anchor"]=anchor;output["retained"]=Value::Array(retained);
    Ok(output)
    })();
    b.limits.memory_bytes+=reserved;
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::atomic::AtomicBool;
    #[test]
    fn overlap_matches_each_channel_at_the_real_shared_clock_not_the_last_frame(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:1<<22,read_bytes:1<<20,output_bytes:1<<20,
            memory_bytes:32<<20,depth:64,branches:10_000},&cancel);
        let samples=|a:&[f64]|a.iter().map(|n|json!(n)).collect::<Vec<_>>();
        let current=samples(&[0.,0.25,1.,1.,-0.25,-0.5,-1.,-1.]);
        let prior=samples(&[0.,0.25,-0.25,-0.5]);
        assert_eq!(validate_overlap(&current,&prior,2,2,1,2,&mut b).unwrap(),(0.,0.));
        let changed=samples(&[0.,0.25,-0.25,0.5]);
        assert_eq!(validate_overlap(&current,&changed,2,2,1,2,&mut b).unwrap(),(0.5,1.));
    }
}
