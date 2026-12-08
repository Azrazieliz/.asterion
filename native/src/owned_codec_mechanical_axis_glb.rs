//! Equivalent conventional lowering of the representable subset of an
//! actual unwrapped fixed-axis rotation. A shortest-arc glTF segment is
//! admitted only when the native physical angle is affine on the exact
//! same source clock and the entire measured decoded arc is in the same
//! plane, with independently bounded angular error.
use super::{index,number,row,unsupported,Budget,Result,Value};
use crate::{native_geometry::exact_affine_enclosure,owned_mechanics::interval::{sine_cosine,Range}};
use num_bigint::BigUint;
use serde_json::json;
use std::sync::atomic::AtomicBool;

const ANGULAR_ERROR_RADIANS:f64=8e-6;
pub(super) struct Source{
    pub axis:usize,pub coordinates:Vec<f64>,base:[f64;2],
}
pub(super) fn clock_is_exact(key:&Value,time:f32,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    b.charge(96,c)?;
    let numerator=key["numerator"].as_u64().ok_or("E_CLOCK: exact native lifted-key numerator")?;
    let denominator=key["denominator"].as_u64().filter(|v|*v!=0).ok_or("E_CLOCK: exact native lifted-key denominator")?;
    if !time.is_finite()||time<0.{return Ok(false);}
    let bits=time.to_bits();
    let exponent=((bits>>23)&255)as i32;
    let fraction=bits&((1u32<<23)-1);
    let significand=if exponent==0{fraction}else{fraction|(1u32<<23)};
    let shift=if exponent==0{-149}else{exponent-150};
    let left=BigUint::from(numerator);
    let right=BigUint::from(denominator)*BigUint::from(significand);
    Ok(if shift<0{(left<<shift.unsigned_abs()as usize)==right}else{left==(right<<shift as usize)})
}
pub(super) fn source(binding:&Value,coordinate:usize,joint:&Value,keys:&[Value],times:&[f32],states:&[Value],dim:usize,cubic:bool,
    b:&mut Budget,c:&AtomicBool)->Result<Source>{
    let axis=index(&binding["axis"])?;
    let scope=&joint["rotationAxisLift"];
    let radius=number(&scope["maximumAbsRadians"])?;
    if axis>=3||binding["frame"]!="local"||binding["unit"]!="rad"||binding["kind"]!="joint"||binding["id"]!=joint["id"]
        ||binding["path"]!="rotation-axis-lift"||scope["schema"]!="asterion.native-joint-axis-lift/1"||scope["axis"]!=binding["axis"]
        ||scope["maximumAbsRadians"]!=binding["maximumAbsRadians"]||radius<=0.||!joint["limits"].is_null(){
        return Err(unsupported("the actual lifted joint and source chart authority do not match"));
    }
    let base=if joint["rotation"].is_null(){[0.,1.]}else{
        let r=row(&joint["rotation"])?;
        if r.len()!=4{return Err(unsupported("native lifted rest rotation is not a full quaternion"));}
        for k in 0..3{
            if k!=axis&&number(&r[k])?!=0.{return Err(unsupported("rest rotation is not in the same fixed-axis plane"));}
        }
        let x=number(&r[axis])?;let w=number(&r[3])?;
        if (x*x+w*w-1.).abs()>1e-6{return Err(unsupported("native lifted rest quaternion is not normalized"));}
        [x,w]
    };
    if keys.len()!=times.len()||keys.len()!=states.len()||keys.len()<2{
        return Err("E_SHAPE: actual decoded lifted track key extent".into());
    }
    b.reserve(super::super::byte_extent(&[states.len(),64])? as u64)?;
    let mut coordinates=Vec::new();coordinates.try_reserve_exact(states.len())?;
    for (i,key) in keys.iter().enumerate(){
        if !clock_is_exact(key,times[i],b,c)?{return Err(unsupported("the actual lifted angle and GLB channel require exactly the same rational clock"));}
        let q=row(&states[i]["coordinates"])?;
        if q.len()!=dim{return Err("E_SHAPE: actual lifted GLB coordinate state width".into());}
        let angle=number(&q[coordinate])?;
        if angle.abs()>radius{return Err(unsupported("actual native lifted angular position leaves the admitted chart"));}
        coordinates.push(angle);
    }
    for i in 0..coordinates.len()-1{
        b.charge(48,c)?;
        let a=coordinates[i];let z=coordinates[i+1];
        let difference=Range::exact(z).sub(Range::exact(a));
        if !difference.defined||difference.low.abs().max(difference.high.abs())>=std::f64::consts::PI-4.*ANGULAR_ERROR_RADIANS{
            return Err(unsupported("a decoded shortest arc could choose the wrong physical winding"));
        }
        if cubic{
            let v0=row(&states[i]["velocity"])?;let v1=row(&states[i+1]["velocity"])?;
            if v0.len()!=dim||v1.len()!=dim{return Err("E_SHAPE: actual lifted GLB angular velocity width".into());}
            let v0=number(&v0[coordinate])?;let v1=number(&v1[coordinate])?;
            let dt=f64::from(times[i+1])-f64::from(times[i]);
            // Signed dyadic f32 keys induce an exact duration in the
            // allowed source domain. A collapsed/inexact duration cannot
            // change a real Hermite curve into an assumed linear angle.
            let expected=crate::owned_mechanics::clock_projection(&keys[i],&keys[i+1])?.1;
            if !dt.is_finite()||dt<=0.||dt!=expected||v0!=v1
                ||exact_affine_enclosure(&[dt,-1.,1.],&[v0,z,a],0.,b,c)?!=[0.,0.]{
                return Err(unsupported("the native angular Hermite segment is not exact constant-speed rotation"));
            }
        }
    }
    Ok(Source{axis,coordinates,base})
}
pub(super) fn samples(source:&Source,b:&mut Budget,c:&AtomicBool)->Result<Vec<[f32;4]>>{
    b.reserve(super::super::byte_extent(&[source.coordinates.len(),16])? as u64)?;
    let mut result=Vec::new();result.try_reserve_exact(source.coordinates.len())?;
    let [base_sin,base_cos]=source.base;
    for &angle in &source.coordinates{
        b.charge(64,c)?;
        let (sin,cos)=(libm::sin(angle*0.5),libm::cos(angle*0.5));
        let mut sample=[0.;4];sample[source.axis]=(base_sin*cos+base_cos*sin)as f32;sample[3]=(base_cos*cos-base_sin*sin)as f32;
        result.push(sample);
    }
    Ok(result)
}
pub(super) fn verify(source:&Source,received:&[[f32;4]],joint:&str,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if received.len()!=source.coordinates.len(){return Err("E_EXPORT: actual decoded lifted angle sample extent".into());}
    let mut maximum=0f64;
    let mut last:Option<[f64;2]>=None;
    for (i,q) in received.iter().enumerate(){
        b.charge(64,c)?;
        if q.iter().any(|v|!v.is_finite())||(0..3).any(|k|k!=source.axis&&q[k]!=0.){
            return Err("E_EXPORT: actual GLB lifted rotation left its original axis plane".into());
        }
        let q=[f64::from(q[source.axis]),f64::from(q[3])];
        let [x,w]=q.map(Range::exact);
        if (q[0]*q[0]+q[1]*q[1]-1.).abs()>1e-5{
            return Err("E_EXPORT: actual GLB lifted quaternion key is not unit length".into());
        }
        let half=Range::exact(source.coordinates[i]).mul(Range::exact(0.5));
        let sin=sine_cosine(half,false,b,c)?;let cos=sine_cosine(half,true,b,c)?;
        let [a,z]=source.base.map(Range::exact);
        let reference_x=a.mul(cos).add(z.mul(sin));
        let reference_w=z.mul(cos).sub(a.mul(sin));
        let along=x.mul(reference_x).add(w.mul(reference_w));
        let across=x.mul(reference_w).sub(w.mul(reference_x));
        if !along.defined||along.low<=0.||!across.defined{return Err("E_EXPORT: actual GLB lifted quaternion changed its signed arc".into());}
        // atan(r) <= r for r>=0. Multiplication by two converts the
        // quaternion-plane angle to physical rotation radians.
        let error=Range::exact(across.low.abs().max(across.high.abs())).div(Range::exact(along.low)).mul(Range::exact(2.));
        if !error.defined||error.high>ANGULAR_ERROR_RADIANS{
            return Err("E_EXPORT: actual GLB lifted orientation conversion exceeds the angular proof limit".into());
        }
        if let Some(old)=last{
            let directed=Range::exact(old[0]).mul(x).add(Range::exact(old[1]).mul(w));
            if !directed.defined||directed.low<=0.{
                return Err("E_EXPORT: decoded lifted orientations do not trace the admitted shortest signed arc".into());
            }
        }
        last=Some(q);maximum=maximum.max(error.high);
    }
    // Both traces are affine in physical angle on the same interval
    // and stay on one signed great-circle arc. The error between keys is
    // bounded by the maximum endpoint error, not by a sampled render.
    b.reserve(4096+joint.len()as u64*2)?;
    Ok(json!({"joint":joint,"axis":source.axis,"interpolation":"glTF-LINEAR-shortest-arc","keyCount":received.len(),
        "maximumContinuousAngularErrorRadians":maximum,"exactNativeClock":true,"physicalWindingPreservedOnEveryInterval":true,
         "scope":"original fixed-axis plane under glTF Appendix C.4 spherical interpolation; no other importer, material, off-axis or arbitrary Hermite equivalence"}))
}
