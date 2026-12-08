//! Lower representable local mechanical trajectories to ordinary glTF TRS
//! channels. Retained generalized coordinates remain the source of truth.
//! Unsupported surface/quaternion paths never become stationary exports.
use super::{byte_extent,number,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

#[derive(Debug)]
pub(super) struct Unavailable(&'static str);
impl std::fmt::Display for Unavailable{
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
        write!(f,"E_CAPABILITY: equivalent GLB encoding of the retained mechanical coordinate path: {}",self.0)
    }
}
impl std::error::Error for Unavailable{}
fn unsupported(why:&'static str)->Box<dyn std::error::Error>{Box::new(Unavailable(why))}

fn index(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: mechanical GLB index")?)?)}
fn row(value:&Value)->Result<&[Value]>{value.as_array().map(Vec::as_slice).ok_or_else(||"E_TYPE: mechanical GLB array".into())}

pub(super) fn lower(mesh:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let timeline=&mesh["timeline"];
    let track=&timeline["coordinatePath"];
    if track.is_null(){return Ok(None);}
    if track["schema"]!="asterion.mechanical-coordinate-trajectory/1"{
        return Err(unsupported("unrecognized trajectory contract"));
    }
    let cubic=match track["interpolation"].as_str(){
        Some("linear")=>false,Some("cubic-hermite")=>true,_=>return Err(unsupported("unrecognized interpolation")),
    };
    if !row(&timeline["channels"])?.is_empty()||!row(&timeline["cloth"])?.is_empty(){
        return Err(unsupported("mixed conventional and coordinate channels need a unified authority check"));
    }
    let source_times=row(&timeline["times"])?;
    if source_times.len()<2||source_times.last()!=Some(&timeline["duration"]){
        return Err(unsupported("the source duration must equal the final exported key"));
    }
    let states=row(&track["states"])?;
    let segments=row(&track["segments"])?;
    let bindings=row(&track["bindings"])?;
    if states.len()!=source_times.len()||segments.len()!=states.len()-1||bindings.is_empty(){
        return Err("E_SHAPE: mechanical GLB states, clock, and coordinate bindings".into());
    }
    b.reserve(u64::try_from(byte_extent(&[source_times.len(),32])?)?)?;
    b.charge(u64::try_from(byte_extent(&[source_times.len(),128])?)?,c)?;
    let mut times=Vec::new();times.try_reserve_exact(source_times.len())?;
    for key in source_times{
        b.charge(1,c)?;
        let n=key["numerator"].as_u64().ok_or("E_CLOCK: native GLB rational numerator")?;
        let d=key["denominator"].as_u64().filter(|v|*v!=0).ok_or("E_CLOCK: native GLB rational denominator")?;
        let time=n as f64/d as f64;let encoded=time as f32;
        if !encoded.is_finite()||f64::from(encoded)!=time||times.last().is_some_and(|last|*last>=encoded){
            return Err(unsupported("this profile requires strictly increasing keys exactly representable in the GLB float clock"));
        }
        times.push(encoded);
    }
    if times[0]!=0.{return Err("E_CLOCK: mechanical GLB timeline origin".into());}
    for (i,segment) in segments.iter().enumerate(){
        b.charge(32,c)?;
        let(start,dt)=crate::owned_mechanics::clock_projection(&source_times[i],&source_times[i+1])?;
        if start!=f64::from(times[i])||dt!=f64::from(times[i+1])-f64::from(times[i])
            ||number(&segment["startTime"])?!=start||number(&segment["dt"])?!=dt
            ||segment["sourceClock"]["units"]!="s"||segment["sourceClock"]["start"]!=source_times[i]
            ||segment["sourceClock"]["end"]!=source_times[i+1]{
            return Err(unsupported("numerical Hermite and GLB clocks do not coincide"));
        }
    }
    if mesh["matrixConvention"]!="row-major"||mesh["skinConvention"]!="world-joint-times-inverse-bind"
        ||mesh["componentCoordinates"]!="bind-world"{
        return Err(unsupported("the source frame, inverse-bind and skin conventions are not admitted"));
    }
    for component in row(&mesh["components"])?{
        b.charge(32,c)?;
        if component.get("transform").is_some_and(|v|!v.is_null())
            ||component["morphTargets"].as_array().is_some_and(|v|!v.is_empty())
            ||component["morph_targets"].as_array().is_some_and(|v|!v.is_empty()){
            return Err(unsupported("base component transform or morph must be represented before offering an alternate"));
        }
    }
    let joints=row(&mesh["joints"])?;
    for (i,joint) in joints.iter().enumerate(){
        b.charge(16,c)?;
        if !joint["parent"].is_null()&&!joint["parent"].as_u64().is_some_and(|p|p<i as u64){
            return Err(unsupported("joint hierarchy is not lowered to conventional parent indexes"));
        }
        if joint.get("angle").is_some_and(|v|!v.is_null())&&joint["rotation"].is_null(){
            return Err(unsupported("an axis-angle rest orientation must first be projected without changing the pose"));
        }
    }

    let extent=u64::try_from(byte_extent(&[bindings.len(),192])?)?;
    b.reserve(extent)?;
    let mut groups=BTreeMap::<(usize,&str),[Option<usize>;3]>::new();
    for (coordinate,bind) in bindings.iter().enumerate(){
        b.charge((joints.len()as u64).checked_mul(16).ok_or("E_LIMIT: mechanical GLB target lookup")?,c)?;
        let (property,units)=match (bind["kind"].as_str(),bind["path"].as_str()){
            (Some("joint"),Some("translation"))=>("translation","m"),
            (Some("joint"),Some("scale"))=>("scale","unit"),
            _=>return Err(unsupported("surface or quaternion binding has no admitted conventional representation in this profile")),
        };
        let axis=index(&bind["axis"])?;
        if axis>=3||bind["frame"]!="local"||bind["unit"]!=units{
            return Err("E_UNITS: mechanical GLB local joint coordinate".into());
        }
        let id=bind["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: mechanical GLB joint identity")?;
        let mut ids=joints.iter().enumerate().filter(|(_,joint)|joint["id"]==id);
        let (joint,_)=ids.next().ok_or("E_SCOPE: mechanical GLB joint does not exist")?;
        if ids.next().is_some(){return Err("E_SCOPE: ambiguous mechanical GLB joint identity".into());}
        let axes=groups.entry((joint,property)).or_insert([None;3]);
        if axes[axis].replace(coordinate).is_some(){return Err("E_CONFLICT: repeated mechanical GLB joint axis".into());}
    }
    b.reserve(u64::try_from(byte_extent(&[groups.len(),states.len(),if cubic{768}else{256}])?)?)?;
    let mut channels=Vec::new();channels.try_reserve_exact(groups.len())?;
    for ((joint,property),axes) in groups{
        let defaults=row(&joints[joint][property])?;
        if defaults.len()!=3{return Err("E_TYPE: complete default mechanical joint components".into());}
        let mut values=Vec::new();let mut tangents=Vec::new();
        values.try_reserve_exact(states.len())?;tangents.try_reserve_exact(states.len())?;
        for state in states{
            b.charge(64,c)?;
            let q=row(&state["coordinates"])?;let v=row(&state["velocity"])?;
            if q.len()!=bindings.len()||v.len()!=bindings.len(){return Err("E_SHAPE: mechanical GLB coordinate state width".into());}
            let mut value=[0f32;3];let mut tangent=[0f32;3];
            for axis in 0..3{
                value[axis]=number(match axes[axis]{Some(i)=>&q[i],None=>&defaults[axis]})? as f32;
                if let Some(i)=axes[axis]{tangent[axis]=number(&v[i])? as f32;}
                if !value[axis].is_finite()||!tangent[axis].is_finite(){return Err(unsupported("coordinate or derivative is outside binary32"));}
                if property=="scale"&&value[axis]<=0.{return Err(unsupported("GLB scale key must be positive"));}
            }
            values.push(value);tangents.push(tangent);
        }
        if cubic&&property=="scale"{
            // Positivity of every Bernstein control guarantees that the
            // encoded cubic cannot introduce a zero or reflected scale.
            for i in 0..times.len()-1{
                b.charge(24,c)?;
                let width=f64::from(times[i+1])-f64::from(times[i]);
                for axis in 0..3{
                    if f64::from(values[i][axis])+width*f64::from(tangents[i][axis])/3.<=0.
                        ||f64::from(values[i+1][axis])-width*f64::from(tangents[i+1][axis])/3.<=0.{
                        return Err(unsupported("strictly positive cubic scale could not be bounded"));
                    }
                }
            }
        }
        let samples=if cubic{json!(values.into_iter().zip(tangents).map(|(value,tangent)|[tangent,value,tangent]).collect::<Vec<_>>())}else{json!(values)};
        channels.push(json!({"target":{"kind":"joint","id":joints[joint]["id"]},"path":property,
            "interpolation":if cubic{"CUBICSPLINE"}else{"LINEAR"},"samples":samples}));
    }
    Ok(Some(Value::Array(channels)))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn lowering_retains_cubic_derivatives_and_unbound_axes(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<21);
        let a=json!({"numerator":0,"denominator":1});let z=json!({"numerator":1,"denominator":1});
        let mut mesh=json!({"joints":[{"id":"wrist","translation":[2.,3.,4.]}],
            "matrixConvention":"row-major","skinConvention":"world-joint-times-inverse-bind",
            "componentCoordinates":"bind-world","components":[],
            "timeline":{"channels":[],"cloth":[],"times":[a,z],"duration":z,"coordinatePath":{
                "schema":"asterion.mechanical-coordinate-trajectory/1","interpolation":"cubic-hermite",
                "states":[{"coordinates":[2.],"velocity":[4.]},{"coordinates":[2.],"velocity":[-4.]}],
                "bindings":[{"kind":"joint","id":"wrist","path":"translation","axis":0,"frame":"local","unit":"m"}],
                "segments":[{"startTime":0.,"dt":1.,"sourceClock":{"start":a,"end":z,"units":"s"}}]
            }}});
        let actual=lower(&mesh,&mut b,&c).unwrap().unwrap();
        assert_eq!(actual[0]["samples"],json!([[[4.,0.,0.],[2.,3.,4.],[4.,0.,0.]],[[-4.,0.,0.],[2.,3.,4.],[-4.,0.,0.]]]));
        mesh["components"]=json!([{"id":"surface","vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]]}]);
        mesh["materials"]=json!([]);
        mesh["inverse_bind_matrices"]=json!([[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]]);
        let encoded=super::super::glb(&mesh,&mut b,&c).unwrap();
        assert!(verify_binary(&mesh,&encoded,&mut b,&c).is_ok());
        // Same endpoint keys, different interior curve.
        let mut wrong=mesh.clone();
        wrong["timeline"]["coordinatePath"]["states"][0]["velocity"][0]=json!(0.);
        wrong["timeline"]["coordinatePath"]["states"][1]["velocity"][0]=json!(0.);
        assert!(verify_binary(&wrong,&encoded,&mut b,&c).is_err());
        mesh["timeline"]["coordinatePath"]["bindings"][0]["kind"]=json!("component");
        assert!(lower(&mesh,&mut b,&c).is_err());
        let unavailable=super::super::encode(&json!({"schema":"asterion.codec/1","format":"glb","input":"media",
            "optionalMechanicalExport":true}),&json!({"media":mesh}),&mut b,&c).unwrap();
        assert_eq!(unavailable["state"],"unavailable");
        assert!(unavailable["artifact"].is_null());

    }
}

// Read the actual binary attribute accessors independently of the lowering
// records. A cubic segment stays within its scalar Bernstein control hull;
// bounding differences at all four controls checks the complete interval,
// not merely equality of keys and one handpicked intermediate frame.
pub(super) fn verify_binary(source:&Value,bytes:&[u8],b:&mut Budget,c:&AtomicBool)->Result<()>{
    use gltf::animation::{Interpolation,Property,util::ReadOutputs};
    use std::collections::BTreeSet;
    let baseline=b.live_bytes;
    let result=(||->Result<()>{
        let extent=u64::try_from(bytes.len())?;
        b.reserve(extent.checked_mul(8).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: decoded GLB animation proof scratch")?)?;
        b.charge(extent.checked_mul(4).ok_or("E_LIMIT: GLB animation byte verification work")?,c)?;
        let decoded=gltf::Gltf::from_slice(bytes)?;
        let binary=decoded.blob.as_deref().ok_or("E_EXPORT: verified GLB animation has no binary samples")?;
        let timeline=&source["timeline"];let track=&timeline["coordinatePath"];
        let bindings=row(&track["bindings"])?;let states=row(&track["states"])?;
        let keys=row(&timeline["times"])?;let joints=row(&source["joints"])?;
        let cubic=track["interpolation"]=="cubic-hermite";
        let span=if cubic{3}else{1};let centre=usize::from(cubic);
        let mut animations=decoded.animations();
        let animation=animations.next().ok_or("E_EXPORT: actual decoded mechanical GLB has no animation")?;
        if animations.next().is_some(){return Err("E_EXPORT: ambiguous mechanical GLB timeline".into());}
        let mut used=BTreeSet::new();let mut channel_ids=BTreeSet::new();
        for channel in animation.channels(){
            b.charge(32,c)?;
            let target=channel.target();let node=target.node();
            let id=node.name().ok_or("E_EXPORT: decoded joint name")?;
            let property=match target.property(){Property::Translation=>"translation",Property::Scale=>"scale",
                _=>return Err("E_EXPORT: unexpected decoded mechanical animation property".into())};
            if !channel_ids.insert((id,property))||node.mesh().is_some(){return Err("E_EXPORT: duplicate or non-joint decoded animation target".into());}
            let mut matching=joints.iter().filter(|joint|joint["id"]==id);
            let joint=matching.next().ok_or("E_EXPORT: decoded channel does not target a retained joint")?;
            if matching.next().is_some(){return Err("E_EXPORT: decoded joint identity is ambiguous".into());}
            let defaults=row(&joint[property])?;
            if defaults.len()!=3{return Err("E_EXPORT: decoded joint needs its complete source defaults".into());}
            let mut axes=[None;3];
            for (coordinate,bind) in bindings.iter().enumerate(){
                b.charge(8,c)?;
                if bind["kind"]=="joint"&&bind["id"]==id&&bind["path"]==property{
                    let axis=index(&bind["axis"])?;
                    if axis>=3||axes[axis].replace(coordinate).is_some()||!used.insert(coordinate){
                        return Err("E_EXPORT: decoded mechanical channel changes joint axis authority".into());
                    }
                }
            }
            if axes.iter().all(Option::is_none){return Err("E_EXPORT: an extra channel has no retained driven axis".into());}
            if channel.sampler().interpolation()!=(if cubic{Interpolation::CubicSpline}else{Interpolation::Linear}){
                return Err("E_EXPORT: decoded mechanical interpolation changed".into());
            }
            let reader=channel.reader(|buffer|if buffer.index()==0{Some(binary)}else{None});
            let times=reader.read_inputs().ok_or("E_EXPORT: decoded clock accessor")?.collect::<Vec<_>>();
            if times.len()!=keys.len(){return Err("E_EXPORT: decoded animation clock extent changed".into());}
            for (key,time) in keys.iter().zip(&times){
                b.charge(8,c)?;
                let n=key["numerator"].as_u64().ok_or("E_CLOCK: native key numerator")?;
                let d=key["denominator"].as_u64().filter(|v|*v!=0).ok_or("E_CLOCK: native key denominator")?;
                if f64::from(*time)!=n as f64/d as f64{return Err("E_EXPORT: decoded mechanical clock changed".into());}
            }
            let values=match (property,reader.read_outputs()){
                ("translation",Some(ReadOutputs::Translations(values)))=>values.collect::<Vec<_>>(),
                ("scale",Some(ReadOutputs::Scales(values)))=>values.collect::<Vec<_>>(),
                _=>return Err("E_EXPORT: decoded mechanical accessor type differs".into()),
            };
            if values.len()!=byte_extent(&[states.len(),span])?{return Err("E_EXPORT: decoded mechanical key/derivative extent changed".into());}
            let actual=|key:usize,slot:usize,axis:usize|f64::from(values[key*span+slot][axis]);
            let expected=|key:usize,axis:usize,field:&str|->Result<f64>{
                match axes[axis]{
                    Some(index)=>number(row(&states[key][field])?.get(index).ok_or("E_SHAPE: source mechanical state extent")?),
                    None if field=="coordinates"=>number(&defaults[axis]),
                    None=>Ok(0.),
                }
            };
            let compare=|actual:f64,expected:f64|->Result<()>{
                // Stated conversion bound, not a physical or artistic gate.
                let allowed=1e-6+8.*f64::from(f32::EPSILON)*expected.abs();
                if !actual.is_finite()||!expected.is_finite()||(actual-expected).abs()>allowed{
                    return Err("E_EXPORT: decoded mechanical curve differs from the native track".into());
                }
                Ok(())
            };
            for i in 0..states.len(){
                b.charge(48,c)?;
                for axis in 0..3{
                    let a=actual(i,centre,axis);
                    let x=expected(i,axis,"coordinates")?;
                    compare(a,x)?;
                    if cubic&&i+1<states.len(){
                        let width=f64::from(times[i+1])-f64::from(times[i]);
                        let z=actual(i+1,centre,axis);let y=expected(i+1,axis,"coordinates")?;
                        compare(a+width*actual(i,2,axis)/3.,x+width*expected(i,axis,"velocity")?/3.)?;
                        compare(z-width*actual(i+1,0,axis)/3.,y-width*expected(i+1,axis,"velocity")?/3.)?;
                    }
                }
            }
        }
        if used.len()!=bindings.len(){return Err("E_EXPORT: decoded animation dropped retained mechanical coordinates".into());}
        Ok(())
    })();
    b.live_bytes=baseline;result
}
