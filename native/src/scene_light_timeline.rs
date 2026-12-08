//! Evaluates authored per-light direct radiance on the actual exact native
//! playback clock. This does not change camera, materials, ambient, or
//! independent spatial visibility authority.
use crate::{scene_camera_dolly,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,sync::atomic::{AtomicBool,Ordering as AtomicOrdering}};

fn tuple(v:&Value)->Result<[f32;3]>{
    let row=v.as_array().filter(|a|a.len()==3).ok_or("E_SHAPE: exact linear spectral radiance tuple")?;
    let mut out=[0.;3];
    for (value,src) in out.iter_mut().zip(row){
        *value=src.as_f64().filter(|n|(0. ..=1e6).contains(n)).ok_or("E_RANGE: finite nonnegative source radiance")? as f32;
    }
    Ok(out)
}
fn exact_time(v:&Value)->Result<[u64;2]>{
    let time=scene_camera_dolly::exact_time(v)?;
    let [mut a,mut z]=time;
    while z!=0{let rest=a%z;a=z;z=rest;}
    if a!=1||v.as_object().is_none_or(|v|v.len()!=2){return Err("E_CLOCK: reduced exact light time".into());}
    Ok(time)
}
fn compare(a:[u64;2],z:[u64;2])->Ordering{(u128::from(a[0])*u128::from(z[1])).cmp(&(u128::from(z[0])*u128::from(a[1])))}
pub(super) fn count(lighting:&Value)->Result<usize>{
    let lights=lighting["directional"].as_array().filter(|v|v.len()<=64).ok_or("E_SHAPE: bounded source directional lights")?;
    lights.iter().try_fold(0usize,|mut sum,light|{
        for name in ["radianceTrack","orientationTrack"]{
            let Some(track)=light.get(name)else{continue};
            let times=track["times"].as_array().filter(|v|(2..=4096).contains(&v.len())).ok_or("E_LIMIT: exact timed directional light extent")?;
            sum=sum.checked_add(times.len()).filter(|&n|n<=32768).ok_or("E_LIMIT: aggregate authored directional light keys")?;
        }
        Ok(sum)
    })
}
pub(crate) fn orientation(row:&Value)->Result<[f32;4]>{
    let row=row.as_array().filter(|v|v.len()==4).ok_or("E_SHAPE: actual source light quaternion")?;
    let mut unit=[0.;4];
    for (out,value) in unit.iter_mut().zip(row){
        *out=value.as_f64().filter(|v|(-1. ..=1.).contains(v)).ok_or("E_RANGE: exact source light quaternion components")? as f32;
    }
    scene_camera_dolly::normalized(unit)?;
    Ok(unit)
}
fn light_direction(track:&Value,start:[u64;2],end:[u64;2],at:[u64;2],source_clock:&Value,original:[f32;3],cancel:&AtomicBool)
    ->Result<([f32;3],usize)>{
    if track["schema"]!="asterion.native-directional-orientation-track/1"||track.as_object().is_none_or(|v|v.len()!=4)||
        !matches!(track["interpolation"].as_str(),Some("step"|"linear")){
        return Err("E_TYPE: explicit signed direct illumination orientation track".into());
    }
    let keys=track["times"].as_array().filter(|v|(2..=4096).contains(&v.len())).ok_or("E_LIMIT: actual light orientation times")?;
    let samples=track["orientations"].as_array().filter(|v|v.len()==keys.len()).ok_or("E_SHAPE: actual light orientation values")?;
    let initial=scene_camera_dolly::camera_basis(scene_camera_dolly::normalized(orientation(&samples[0])?)?)[2];
    if exact_time(&keys[0])?!=start||exact_time(&keys[keys.len()-1])?!=end||
        initial.into_iter().zip(original).any(|(a,z)|(a-f64::from(z)).abs()>2e-6){
        return Err("E_BINDING: tracked light must retain its actual original direction and clip extent".into());
    }
    let mut previous=None;let mut left=0usize;
    for (i,(time,q)) in keys.iter().zip(samples).enumerate(){
        if cancel.load(AtomicOrdering::Relaxed){return Err("E_CANCELLED: native directional light orientation".into());}
        let time=exact_time(time)?;orientation(q)?;
        if previous.is_some_and(|p|compare(p,time)!=Ordering::Less){return Err("E_CLOCK: actual directional light orientation order".into());}
        if compare(time,at)!=Ordering::Greater{left=i;}
        previous=Some(time);
    }
    let a=orientation(&samples[left])?;
    let q=if track["interpolation"]=="step"||left+1==keys.len()||exact_time(&keys[left])?==at{scene_camera_dolly::normalized(a)?}else{
        let part=crate::owned_mechanics::clock_projection(&keys[left],source_clock)?.1;
        let dt=crate::owned_mechanics::clock_projection(&keys[left],&keys[left+1])?.1;
        scene_camera_dolly::shortest_rotation(a,orientation(&samples[left+1])?,(part/dt).clamp(0.,1.))?
    };
    Ok((scene_camera_dolly::camera_basis(q)[2].map(|q|q as f32),keys.len()))
}
pub(super) fn sample(lighting:&Value,timeline:&Value,source_clock:&Value,time:f64,
    destination:&mut[([f32;3],[f32;3])],cancel:&AtomicBool)->Result<Value>{
    let lights=lighting["directional"].as_array().filter(|v|v.len()==destination.len()).ok_or("E_BINDING: actual directional light catalog")?;
    let extent=timeline["times"].as_array().filter(|v|v.len()>=2).ok_or("E_BINDING: timed light needs an actual native clip clock")?;
    let start=exact_time(&extent[0])?;let end=exact_time(extent.last().ok_or("E_CLOCK: final light clock")?)?;
    let at=exact_time(source_clock)?;
    if at[0] as f64/at[1] as f64!=time||compare(at,start)==Ordering::Less||compare(at,end)==Ordering::Greater{
        return Err("E_CLOCK: authored light sample is not on the actual clip clock".into());
    }
    let mut observation=Vec::new();
    for (slot,(target,original)) in destination.iter_mut().zip(lights).enumerate(){
        if let Some(track)=original.get("orientationTrack"){
            let (actual,count)=light_direction(track,start,end,at,source_clock,target.0,cancel)?;
            target.0=actual;
            observation.push(json!({"lightSlot":slot,"sourceClock":source_clock,"interpolation":track["interpolation"],
                "actualLightDirection":actual,"sourceKeyCount":count}));
        }
        let Some(track)=original.get("radianceTrack")else{continue};
        if track["schema"]!="asterion.native-directional-radiance-track/1"||track.as_object().is_none_or(|v|v.len()!=4)||
            !matches!(track["interpolation"].as_str(),Some("step"|"linear")){
            return Err("E_TYPE: actual directional light track schema and interpolation".into());
        }
        let keys=track["times"].as_array().filter(|v|(2..=4096).contains(&v.len())).ok_or("E_LIMIT: exact light clock extent")?;
        let values=track["radiances"].as_array().filter(|v|v.len()==keys.len()).ok_or("E_SHAPE: source light clock and radiance count")?;
        let first=exact_time(&keys[0])?;
        if compare(first,start)!=Ordering::Equal||compare(exact_time(&keys[keys.len()-1])?,end)!=Ordering::Equal||
            tuple(&values[0])?!=target.1{
            return Err("E_BINDING: light track does not retain its actual original radiance and clip extent".into());
        }
        let mut previous=None;
        let mut left=0usize;
        for (i,(clock,value)) in keys.iter().zip(values).enumerate(){
            if cancel.load(AtomicOrdering::Relaxed){return Err("E_CANCELLED: native direct light track".into());}
            let clock=exact_time(clock)?;tuple(value)?;
            if previous.is_some_and(|p|compare(p,clock)!=Ordering::Less){
                return Err("E_CLOCK: strictly increasing exact directional light clock".into());
            }
            previous=Some(clock);
            if compare(clock,at)!=Ordering::Greater{left=i;}
        }
        let a=tuple(&values[left])?;
        let radiance=if track["interpolation"]=="step"||left+1==keys.len()||compare(exact_time(&keys[left])?,at)==Ordering::Equal{a}else{
            let delta=crate::owned_mechanics::clock_projection(&keys[left],source_clock)?.1;
            let width=crate::owned_mechanics::clock_projection(&keys[left],&keys[left+1])?.1;
            let u=(delta/width).clamp(0.,1.);
            let z=tuple(&values[left+1])?;
            std::array::from_fn(|k|(f64::from(a[k])*(1.-u)+f64::from(z[k])*u)as f32)
        };
        target.1=radiance;
        observation.push(json!({"lightSlot":slot,"sourceClock":source_clock,"interpolation":track["interpolation"],
            "actualSpectralRadiance":radiance,"sourceKeyCount":keys.len()}));
    }
    Ok(json!({"state":"native-direct-lighting-sampled-on-exact-clock","channels":observation,
        "nonanimatedDirectionsRetained":true,"ambientAndExposureUnchanged":true}))
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn exact_source_knot_can_step_while_other_lights_keep_their_authority(){
        let a=json!({"numerator":0,"denominator":1});let m=json!({"numerator":1,"denominator":2});let z=json!({"numerator":1,"denominator":1});
        let c=AtomicBool::new(false);
        let mut lighting=json!({"directional":[{"radianceTrack":{"schema":"asterion.native-directional-radiance-track/1",
            "times":[a,m,z],"radiances":[[2,0,0],[0,4,0],[0,0,6]],"interpolation":"step"}},{}]});
        let clip=json!({"times":[a,z]});
        let mut lights=[([0.,1.,0.],[2.,0.,0.]),([1.,0.,0.],[7.,8.,9.])];
        let before=json!({"numerator":1,"denominator":4});
        sample(&lighting,&clip,&before,0.25,&mut lights,&c).unwrap();
        assert_eq!(lights[0].1,[2.,0.,0.]);
        sample(&lighting,&clip,&m,0.5,&mut lights,&c).unwrap();
        assert_eq!(lights[0],([0.,1.,0.],[0.,4.,0.]));
        assert_eq!(lights[1].1,[7.,8.,9.]);
        lights[0].1=[2.,0.,0.];
        lighting["directional"][0]["radianceTrack"]["interpolation"]=json!("linear");
        sample(&lighting,&clip,&before,0.25,&mut lights,&c).unwrap();
        assert_eq!(lights[0].1,[1.,2.,0.]);
    }
}
