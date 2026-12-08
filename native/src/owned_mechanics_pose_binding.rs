//! An independent sample observer: compare the collision expression for each
//! primitive vertex with the actual renderer's post-deformation world point.
//! The observer does not derive positions from renderer metadata or certify
//! interpolation between observed times.
use super::{continuous::Path,interval::{Range,State,evaluate},real,vector,Budget,Result,Value};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn seconds(value:&Value)->Result<f64>{
    let n=value["numerator"].as_u64().ok_or("E_CLOCK: sample numerator")?;
    let d=value["denominator"].as_u64().filter(|v|*v!=0).ok_or("E_CLOCK: sample denominator")?;
    Ok(n as f64/d as f64)
}

fn discrepancy(bound:Range,actual:f64,absolute:f64,relative:f64)->Result<f64>{
    if !bound.defined||!actual.is_finite(){return Err("E_BINDING: unresolved mechanical or rendered vertex position".into());}
    let difference=bound.sub(Range::exact(actual));
    let magnitude=difference.low.abs().max(difference.high.abs());
    let scale=bound.low.abs().max(bound.high.abs()).max(actual.abs());
    let allowance=Range::exact(relative).mul(Range::exact(scale)).add(Range::exact(absolute));
    if !difference.defined||!allowance.defined||magnitude>allowance.low{
        return Err("E_BINDING: rendered vertex differs from its retained mechanical position".into());
    }
    Ok(magnitude)
}

pub(crate) fn verify(
    native:&Value,geometry:&Value,time:f64,policy:&Value,
    mut rendered:impl FnMut(usize)->Result<[f32;3]>,b:&mut Budget,c:&AtomicBool,
)->Result<Value>{
    b.charge(1,c)?;
    let absolute=real(&policy["absoluteMetres"])?;
    let relative=real(&policy["relative"])?;
    if absolute<0.||relative<0.{return Err("E_TYPE: nonnegative signed render position admission".into());}
    let timeline=&native["timeline"];
    let track=&timeline["coordinatePath"];
    let bindings=track["bindings"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: complete pose coordinate bindings")?;
    b.charge((bindings.len()as u64).checked_mul(64).ok_or("E_LIMIT: coordinate binding comparison work")?,c)?;
    if track["schema"]!="asterion.mechanical-coordinate-trajectory/1"||track["bindings"]!=geometry["sourceBindings"]{
        return Err("E_BINDING: collision expressions and playback must use identical coordinate identities".into());
    }
    let times=timeline["times"].as_array().filter(|v|v.len()>=2).ok_or("E_CLOCK: pose sample clock")?;
    let states=track["states"].as_array().filter(|v|v.len()==times.len()).ok_or("E_BINDING: pose state extent")?;
    let segments=track["segments"].as_array().filter(|v|v.len()==times.len()-1).ok_or("E_CLOCK: pose interval extent")?;
    let end=seconds(times.last().ok_or("E_CLOCK: final pose clock")?)?;
    if time<0.||time>end||seconds(&timeline["duration"])?!=end{return Err("E_CLOCK: frame outside complete mechanical trajectory".into());}
    // Ordered distinct display clocks have already passed the renderer's
    // independent track admission. Locate the proof interval without copying
    // or retaining every prior state.
    let(mut low,mut high)=(0,times.len()-1);
    while high-low>1{
        b.charge(16,c)?;
        let mid=low+(high-low)/2;
        if seconds(&times[mid])?<=time{low=mid;}else{high=mid;}
    }
    let segment=&segments[low];
    let (a,dt)=super::clock_projection(&times[low],&times[high])?;
    let z=seconds(&times[high])?;
    if time<a||time>z||z<=a||real(&segment["dt"])?!=dt||real(&segment["startTime"])?!=a
        ||segment["sourceClock"]["units"]!="s"||segment["sourceClock"]["start"]!=times[low]||segment["sourceClock"]["end"]!=times[high]{
        return Err("E_CLOCK: collision sample and rendered interval are not the same retained exact clock".into());
    }
    let cubic=match track["interpolation"].as_str(){
        Some("linear")=>false,Some("cubic-hermite")=>true,_=>return Err("E_BINDING: retained mechanical interpolation".into())
    };
    b.charge((bindings.len()as u64).checked_mul(64).ok_or("E_LIMIT: sampled state work")?,c)?;
    let q0=vector(&states[low]["coordinates"],bindings.len(),b)?;
    let q1=vector(&states[high]["coordinates"],bindings.len(),b)?;
    let v0=vector(&states[low]["velocity"],bindings.len(),b)?;
    let v1=vector(&states[high]["velocity"],bindings.len(),b)?;
    let path=Path{previous:&q0,previous_velocity:&v0,current:&q1,current_velocity:&v1,dt,cubic};
    let u=if time==a{Range::exact(0.)}else if time==z{Range::exact(1.)}else{
        let r=Range::exact(time).sub(Range::exact(a)).div(Range::exact(z).sub(Range::exact(a)));
        if !r.defined{return Err("E_CLOCK: unresolved mechanical time parameter enclosure".into());}
        Range::interval(r.low.max(0.),r.high.min(1.))
    };
    let coordinate=|index|path.value(index,u,false);
    let velocity=|index|path.value(index,u,true);
    let state=State{coordinate:&coordinate,velocity:&velocity,time:Some(Range::exact(a).add(u.mul(Range::exact(dt))))};
    let vertices=geometry["vertices"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: complete collision vertex universe")?;
    let mut maximum=0f64;
    for (index,vertex) in vertices.iter().enumerate(){
        b.charge(16,c)?;
        let source=vertex["position"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: complete collision position expressions")?;
        let actual=rendered(index)?;
        for axis in 0..3{
            let baseline=b.live_bytes;
            let bound=evaluate(&source[axis],&state,policy,b,c);
            b.live_bytes=baseline;
            maximum=maximum.max(discrepancy(bound?,f64::from(actual[axis]),absolute,relative)?);
        }
    }
    b.reserve(4096)?;
    Ok(json!({"state":"observed-agreement","sampleSeconds":time,"clockInterval":[&times[low],&times[high]],
        "vertices":vertices.len(),"maxCoordinateDifferenceEnclosureMetres":maximum,"absoluteToleranceMetres":absolute,
        "relativeTolerance":relative,"comparison":"all rendered world coordinates against bounded independent collision expressions",
        "continuousSurfaceEquivalence":false}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn interior_motion_disagrees_with_a_rest_position_that_matches_endpoints(){
        let c=AtomicBool::new(false);
        let a=json!({"numerator":0,"denominator":1});let z=json!({"numerator":1,"denominator":1});
        let bindings=json!([{"id":"moving"}]);
        let scene=json!({"timeline":{"times":[a,z],"duration":z,"coordinatePath":{
            "schema":"asterion.mechanical-coordinate-trajectory/1","bindings":bindings,"interpolation":"cubic-hermite",
            "segments":[{"startTime":0.,"dt":1.,"sourceClock":{"start":a,"end":z,"units":"s"}}],
            "states":[{"coordinates":[0.],"velocity":[4.]},{"coordinates":[0.],"velocity":[-4.]}]
        }}});
        let geometry=json!({"sourceBindings":bindings,"vertices":[{"position":[{"op":"coordinate","index":0},0.,0.]}]});
        let policy=json!({"maximumExpressionNodes":64,"maximumExpressionDepth":8,"relative":1e-6,"absoluteMetres":1e-6});
        let sample=|time,x|verify(&scene,&geometry,time,&policy,|_|Ok([x,0.,0.]),&mut Budget::new(1<<20,1<<20),&c);
        assert!(sample(0.,0.).is_ok());
        assert!(sample(1.,0.).is_ok());
        assert!(sample(0.5,1.).is_ok());
        assert!(sample(0.5,0.).is_err());
    }
}
