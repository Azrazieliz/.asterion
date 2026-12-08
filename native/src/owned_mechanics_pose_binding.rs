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

fn same_rational(a:&Value,z:&Value)->Result<bool>{
    let ratio=|v:&Value|->Result<(u128,u128)>{Ok((
        u128::from(v["numerator"].as_u64().ok_or("E_CLOCK: exact trajectory numerator")?),
        u128::from(v["denominator"].as_u64().filter(|n|*n>0).ok_or("E_CLOCK: exact trajectory denominator")?)))};
    let(n,d)=ratio(a)?;let(m,e)=ratio(z)?;Ok(n*e==m*d)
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

/// Check every exact playback segment against the actual directed solver
/// witness that traversed the entire interval, not a producer's declared
/// frame count or an unrelated sample receipt.
pub(crate) fn verify_continuous_binding(timeline:&Value,certified:&Value,geometry:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let track=&timeline["coordinatePath"];
    let times=timeline["times"].as_array().filter(|v|v.len()>=2).ok_or("E_CLOCK: complete rendered coordinate path")?;
    let states=track["states"].as_array().filter(|v|v.len()==times.len()).ok_or("E_BINDING: exact rendered coordinate states")?;
    let segments=track["segments"].as_array().filter(|v|v.len()+1==times.len()).ok_or("E_BINDING: exact rendered segment count")?;
    let certified=certified.as_array().filter(|v|v.len()==segments.len()).ok_or("E_BINDING: independently certified solver segment count")?;
    let coordinates=track["bindings"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: complete coordinate binding universe")?;
    let expected_kind=match track["interpolation"].as_str(){
        Some("linear")=>"linear-coordinate",Some("cubic-hermite")=>"cubic-hermite-coordinate",
        _=>return Err("E_BINDING: actual renderer coordinate basis".into()),
    };
    if track["schema"]!="asterion.mechanical-coordinate-trajectory/1"||track["bindings"]!=geometry["sourceBindings"]
        ||!same_rational(times.last().ok_or("E_CLOCK: final trajectory state")?,&timeline["duration"])?{
        return Err("E_BINDING: exact full renderer/collision binding universe and final clock".into());
    }
    let geometry_size=crate::native_program::value_bytes(geometry,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let count=coordinates.len();
    let match_vectors=|a:&Value,z:&Value,b:&mut Budget|->Result<bool>{
        let a=a.as_array().filter(|v|v.len()==count).ok_or("E_BINDING: exact certified state vector")?;
        let z=z.as_array().filter(|v|v.len()==count).ok_or("E_BINDING: exact retained renderer state vector")?;
        for (x,y) in a.iter().zip(z){
            b.charge(8,c)?;
            if real(x)?!=real(y)?{return Ok(false);}
        }
        Ok(true)
    };
    for index in 0..segments.len(){
        b.charge(geometry_size.checked_add(256).ok_or("E_LIMIT: mechanical surface binding verification work")?,c)?;
        let segment=&segments[index];let proof=&certified[index]["continuousVerification"];
        let path=&proof["path"];let collision=&proof["geometry"];
        if proof["schema"]!="asterion.mechanical-continuous-verification/1"||proof["coverageComplete"]!=true||proof["state"]!="proved"
            ||collision["schema"]!="asterion.mechanical-collision-verification/1"||collision["coverageComplete"]!=true
            ||collision["state"]!="proved"||collision["geometry"]!=*geometry{
            return Err("E_BINDING: same independently checked complete surface universe is required over every segment".into());
        }
        let(a,dt)=super::clock_projection(&times[index],&times[index+1])?;
        if path["kind"]!=expected_kind||path["parameter"]!=json!([0.,1.])||real(&path["startTime"])?!=a
            ||real(&path["dt"])?!=dt||real(&segment["startTime"])?!=a||real(&segment["dt"])?!=dt
            ||path["sourceClock"]!=segment["sourceClock"]||path["sourceClock"]["units"]!="s"
            ||path["sourceClock"]["start"]!=times[index]||path["sourceClock"]["end"]!=times[index+1]{
            return Err("E_BINDING: actual solver and renderer segment clocks or interpolation differ".into());
        }
        for (source,key,state) in [("startCoordinates","coordinates",index),("endCoordinates","coordinates",index+1),
            ("startVelocity","velocity",index),("endVelocity","velocity",index+1)]{
            if !match_vectors(&path[source],&states[state][key],b)?{
                return Err("E_BINDING: actual solver and renderer coordinate or derivative state differs".into());
            }
        }
    }
    b.reserve(4096)?;
    Ok(json!({"complete":true,"segments":segments.len(),"coordinates":count,
        "scope":"every-retained-renderer-coordinate-polynomial-matches-its-independently-certified-solver-cell",
        "worldSurfaceTransformEquivalence":"requires-renderer-binding-and-separate-surface-observation",
        "rasterOrMaterialEquivalence":false}))
}

#[cfg(test)]
mod continuous_binding_tests{
    use super::*;
    #[test]
    fn exact_matching_endpoint_positions_do_not_bind_a_changed_cubic_derivative(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(1<<20,1<<21);
        let a=json!({"numerator":0,"denominator":1});let z=json!({"numerator":1,"denominator":1});
        let clock=json!({"start":a,"end":z,"units":"s"});
        let geometry=json!({"sourceBindings":[{"id":"native-surface-axis"}]});
        let mut timeline=json!({"times":[a,z],"duration":{"numerator":2,"denominator":2},"coordinatePath":{
            "schema":"asterion.mechanical-coordinate-trajectory/1","bindings":geometry["sourceBindings"],"interpolation":"cubic-hermite",
            "states":[{"coordinates":[0.],"velocity":[2.]},{"coordinates":[0.],"velocity":[-2.]}],
            "segments":[{"startTime":0.,"dt":1.,"sourceClock":clock}]}});
        let solver=json!([{"continuousVerification":{"schema":"asterion.mechanical-continuous-verification/1",
            "coverageComplete":true,"state":"proved",
            "geometry":{"schema":"asterion.mechanical-collision-verification/1","coverageComplete":true,"state":"proved","geometry":geometry},
            "path":{"kind":"cubic-hermite-coordinate","parameter":[0.,1.],"startTime":0.,"dt":1.,"sourceClock":clock,
                "startCoordinates":[0.],"endCoordinates":[0.],"startVelocity":[2.],"endVelocity":[-2.]}}}]);
        assert_eq!(verify_continuous_binding(&timeline,&solver,&geometry,&mut b,&cancel).unwrap()["complete"],true);
        timeline["coordinatePath"]["states"][1]["velocity"]=json!([-1.]);
        assert!(verify_continuous_binding(&timeline,&solver,&geometry,&mut b,&cancel).is_err());
    }
}
