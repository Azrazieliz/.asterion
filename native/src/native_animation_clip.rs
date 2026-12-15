//! A portable sample-and-hold projection of the completed E04 joint curves.
//! No world placement, inferred character labels, camera, scene or audio track
//! is smuggled into this local rig. Page boundaries never change timestamps.
use super::*;
use std::sync::atomic::AtomicBool;

fn clock(i:usize,fps:usize)->Result<f32>{
    let t=i as f64/fps as f64;
    let mut stored=t as f32;
    // STEP at frame i must select i, not i-1 if binary32 rounded upward.
    // The upper bound keeps adjacent frame windows disjoint.
    if (stored as f64)*fps as f64>i as f64{stored=f32::from_bits(stored.to_bits()-1)}
    let product=(stored as f64)*fps as f64;
    if !product.is_finite()||product>i as f64||i as f64-product>=0.5{
        return Err("E_CLOCK: binary32 cannot preserve this Animation sample grid".into())
    }
    Ok(stored)
}

fn rotation(angles:Vec3)->Result<[f32;4]>{
    let [x,y,z]=angles;
    let [cx,sx]=turn(x/2.);let [cy,sy]=turn(y/2.);let [cz,sz]=turn(z/2.);
    let q=[sx*cy*cz-cx*sy*sz,cx*sy*cz+sx*cy*sz,cx*cy*sz-sx*sy*cz,cx*cy*cz+sx*sy*sz].map(|v|v as f32);
    // Reconstruct the projected basis from the actual four stored floats.
    // Typical engine readers normalize; also require the raw unit product.
    let [x,y,z,w]=q.map(f64::from);
    let out=[[1.-2.*(y*y+z*z),2.*(x*y+z*w),2.*(x*z-y*w)],
        [2.*(x*y-z*w),1.-2.*(x*x+z*z),2.*(y*z+x*w)],
        [2.*(x*z+y*w),2.*(y*z-x*w),1.-2.*(x*x+y*y)]];
    let actual=Matrix{axes:ID,origin:ZERO}.compose(ZERO,angles);
    need((x*x+y*y+z*z+w*w-1.).abs()<=1e-6&&
        out.iter().flatten().zip(actual.axes.iter().flatten()).all(|(a,b)|(a-b).abs()<=1e-6))?;
    Ok(q)
}

pub(crate) fn emit(q:&Value,mut result:Value,memory:u64,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
    let frames=positive(&q["duration"])?;
    let fps=positive(&q["fps"])?;
    let original=positive(&q["binaryBytes"])?;
    need((2..i32::MAX as usize).contains(&frames)&&fps<=65535&&original<=u32::MAX as usize&&original%4==0)?;
    let samples=frames+1;
    let (_,extra)=layout(q)?;
    let scratch=memory.checked_sub(extra as u64+65536).ok_or("E_RESOURCE_EXHAUSTED: E04 local rig workspace")?;
    let rig=Rig::read(&q["skin"],frames,b)?;
    if rig.morph.is_some(){return Err("E_UNAVAILABLE: this GLB route cannot discard E04 shape keys".into())}
    let targets=rig.bones.iter().enumerate().filter_map(|(i,j)|(!j.keys.is_empty()).then_some(i)).collect::<Vec<_>>();
    if !rig.bones.iter().any(|joint|{
        let base=joint.sample(0,rig.smooth);
        joint.keys.iter().any(|key|key.angles!=base)
    }){return Err("E_UNAVAILABLE: add a changing pivot pose before exporting a rig clip".into())}
    let tail=product(&[samples,4+targets.len()*16])?;
    let bin=original.checked_add(tail).filter(|v|*v<=u32::MAX as usize).ok_or("E_LIMIT: GLB clip length")?;
    for field in ["sourceSha256","plan","cutEvidence"]{
        let id=operative::field(q,field)?;
        need(id.len()==64&&id.bytes().all(|ch|ch.is_ascii_hexdigit()))?;
    }
    let scope=digest(&serde_json::to_vec(&json!(["e04.pivot-clip/1",q["expected"],q["plan"],q["sourceSha256"],
        q["cutEvidence"],q["skin"],frames,fps,original]))?);
    result["scope"]=json!(scope);
    result["samples"]=json!(samples);
    result["mime"]=json!("model/gltf-binary");
    result["tailBytes"]=json!(tail);
    result["sourceSha256"]=q["sourceSha256"].clone();
    if q["mode"]=="pivot-header"{
        let n=positive(&q["json"]["bytes"])?;
        if n%4!=0||n as u64>scratch/4{return Err("E_RESOURCE_EXHAUSTED: direct GLB JSON".into())}
        let source=unpack(&q["json"],n,b)?;
        let mut wk=crate::owned_inference::Budget::new(scratch/2,b.limits.work.saturating_sub(b.work));
        let prefix=crate::owned_codec::pivot_glb::header(&source,original,rig.bones.len(),&targets,samples,
            clock(frames,fps)?,tail,&mut wk,cancel);
        b.record_observed(wk.work,0,false)?;
        let prefix=prefix?;
        if prefix.len()as u64>scratch/12{return Err("E_RESOURCE_EXHAUSTED: signed GLB header".into())}
        b.charge(prefix.len()as u64*32,0)?;
        result["binaryBytes"]=json!(bin);
        result["bytes"]=json!(bin+prefix.len());
        result["targets"]=json!(targets);
        result["prefixBytes"]=json!(prefix.len());
        result["sha256"]=json!(digest(&prefix));
        result["data"]=json!(encode(&prefix));
    }else{
        need(q["scope"]==scope&&q["mode"]=="pivot-page")?;
        let lane=usize::try_from(q["lane"].as_u64().ok_or("E_TYPE: pivot lane")?)?;
        let start=usize::try_from(q["start"].as_u64().ok_or("E_TYPE: pivot sample")?)?;
        let count=positive(&q["count"])?;
        need(lane<=targets.len()&&start<samples&&count<=samples-start)?;
        let width=if lane==0{4}else{16};
        let extent=product(&[count,width])?;
        if extent as u64>scratch/12{return Err("E_RESOURCE_EXHAUSTED: rig clip page".into())}
        let mut block=Vec::new();block.try_reserve_exact(extent)?;
        for i in start..start+count{
            if i%128==0{b.check()?;}
            b.charge(if lane==0{512}else{3072},0)?;
            if lane==0{block.extend_from_slice(&clock(i,fps)?.to_le_bytes())}
            else{
                let track=&rig.bones[targets[lane-1]];
                let angles=track.sample(i.min(frames-1),rig.smooth);
                for scalar in rotation(angles)?{block.extend_from_slice(&scalar.to_le_bytes());}
            }
        }
        result["lane"]=json!(lane);
        if lane!=0{result["pivot"]=json!(targets[lane-1]);}
        result["start"]=json!(start);result["count"]=json!(count);
        result["sha256"]=json!(digest(&block));result["data"]=json!(encode(&block));
    }
    b.output(&result)?;
    Ok(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn real_frame_rates_never_round_a_step_into_the_next_sample(){
        for fps in [23,24,25,30,60,120,65535]{
            let mut before=-1.;
            for i in 0..=45*fps{
                let time=clock(i,fps).unwrap();
                assert!(time>before&&(time as f64)*(fps as f64)<=i as f64);
                before=time;
            }
        }
        assert!(clock(16_777_217,1).is_err());
    }
    #[test]fn rotations_reopen_in_gl_tf_xyzw_order(){
        let [x,y,z,w]=rotation([0.,0.,90.]).unwrap();
        assert_eq!([x,y],[0.,0.]);
        assert!((z-std::f32::consts::FRAC_1_SQRT_2).abs()<1e-6&&z==w);
        rotation([-60.,80.,20.]).unwrap();
    }
}
