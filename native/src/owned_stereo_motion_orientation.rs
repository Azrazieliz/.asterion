//! Recover a genuine local rotation from independently co-observed metric
//! parent and child axes, not an angle guessed from a moving image plane.
use super::{clock,cross,dot,finite_row,length,real,reduced,scale,sub,triangulate,Budget,Camera,Clock,Result,V3};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

fn normal(v:V3)->Result<V3>{
    let n=length(v);
    if !n.is_finite()||n<1e-12{return Err("E_UNIDENTIFIED: visible original orientation direction has no metric lever".into());}
    Ok(scale(v,n.recip()))
}
fn basis(origin:V3,x:V3,y:V3,arms:[f64;2],tolerance:f64)->Result<[V3;3]>{
    let (a,z)=(sub(x,origin),sub(y,origin));
    let forward=normal(a)?;let second=normal(z)?;
    if (length(a)-arms[0]).abs()>tolerance||(length(z)-arms[1]).abs()>tolerance||
        dot(forward,second).abs()*arms[0].min(arms[1])>tolerance{
        return Err("E_UNACCEPTED: actual original rigid local basis changed length or orthogonality".into());
    }
    let right=normal(sub(second,scale(forward,dot(second,forward))))?;
    Ok([forward,right,cross(forward,right)])
}
fn quaternion(m:[[f64;3];3])->Result<[f64;4]>{
    let trace=m[0][0]+m[1][1]+m[2][2];
    let mut q=[0.;4];
    if trace>0.{
        q[3]=0.5*(1.+trace).sqrt();
        let d=4.*q[3];
        q[0]=(m[2][1]-m[1][2])/d;q[1]=(m[0][2]-m[2][0])/d;q[2]=(m[1][0]-m[0][1])/d;
    }else{
        let i=(0..3).max_by(|&a,&b|m[a][a].total_cmp(&m[b][b])).ok_or("E_INTERNAL: original quaternion diagonal")?;
        let (j,k)=((i+1)%3,(i+2)%3);
        q[i]=0.5*(1.+m[i][i]-m[j][j]-m[k][k]).sqrt();
        let d=4.*q[i];
        q[j]=(m[j][i]+m[i][j])/d;q[k]=(m[k][i]+m[i][k])/d;q[3]=(m[k][j]-m[j][k])/d;
    }
    unit(q)
}
fn qdot(a:[f64;4],z:[f64;4])->f64{a.into_iter().zip(z).map(|(x,y)|x*y).sum()}
fn unit(q:[f64;4])->Result<[f64;4]>{
    let norm=qdot(q,q).sqrt();
    if !norm.is_finite()||(norm-1.).abs()>1e-6{return Err("E_EVIDENCE: unit original orientation authority".into());}
    Ok(q.map(|v|v/norm))
}
fn canonical(q:[f64;4])->[f64;4]{
    let mut pivot=0;
    for i in 1..4{if q[i].abs()>q[pivot].abs(){pivot=i;}}
    if q[pivot]<0.{q.map(|v|-v)}else{q}
}
pub(super) fn observe(request:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let chart=&request["chart"];
    if chart["schema"]!="asterion.native-stereo-local-orientation-chart/1"||
        chart["geometricAuthority"]!="independently-registered-parent-and-joint-frame-markers"||
        chart["clockAuthority"]!="actual-original-camera-clock-calibration"||
        chart["frame"].as_str().is_none_or(str::is_empty){
        return Err("E_EVIDENCE: real signed metric local orientation and camera clocks".into());
    }
    let views=request["views"].as_array().filter(|v|v.len()==2).ok_or("E_EVIDENCE: two actual camera originals")?;
    if views[0]["sourceRoot"]==views[1]["sourceRoot"]||views[0]["sourceSha256"]==views[1]["sourceSha256"]{
        return Err("E_EVIDENCE: physically independent camera originals for local orientation".into());
    }
    let a=&views[0]["fixedHingeBinding"];let z=&views[1]["fixedHingeBinding"];
    let keys=["schema","authority","frame","joint","parent","receiverRigCatalogDigest","restQuaternion",
        "restTime","maximumRestDeviationRadians","maximumAngularSpeedRadiansPerSecond"];
    if a!=z||a.as_object().is_none_or(|o|o.len()!=keys.len()||keys.iter().any(|k|!o.contains_key(*k)))||
        a["schema"]!="asterion.native-original-skeleton-orientation-chart/1"||
        a["authority"]!="independently-registered-original-joint-orientation"||a["frame"]!=chart["frame"]||
        a["joint"].as_str().is_none_or(|s|s.is_empty()||s.len()>512)||
        !a["parent"].is_null()&&a["parent"].as_str().is_none_or(|s|s.is_empty()||s.len()>512)||
        a["receiverRigCatalogDigest"].as_str().is_none_or(|s|s.len()!=64||!s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())){
        return Err("E_EVIDENCE: both original cameras must bind the same immutable joint, parent and rest register".into());
    }
    let rest=canonical(unit(finite_row::<4>(&a["restQuaternion"])?)?);
    let rest_clock=clock(&a["restTime"])?;
    let cap=real(&a["maximumRestDeviationRadians"])?;
    let speed=real(&a["maximumAngularSpeedRadiansPerSecond"])?;
    let gauge=clock(&chart["secondsPerClockUnit"])?;
    let pa=finite_row::<2>(&chart["parentArmsMetres"])?;
    let ca=finite_row::<2>(&chart["childArmsMetres"])?;
    let gap=real(&policy["maximumRayGapMetres"])?;
    let tolerance=real(&policy["maximumArmErrorMetres"])?;
    let leverage=real(&policy["minimumTriangulationSine"])?;
    let pixel=real(&policy["maximumReprojectionPixels"])?;
    let sigma=real(&chart["angularMeasurementSigmaRad"])?;
    let arm=pa.into_iter().chain(ca).fold(f64::INFINITY,f64::min);
    if rest_clock.0<0||gauge.0<=0||cap<=0.||cap>=std::f64::consts::PI||speed<=0.||
        gap<=0.||tolerance<=0.||pixel<=0.||leverage<=0.||leverage>=1.||arm<4.*tolerance||
        sigma<2.*(gap/arm).atan()||sigma>=cap||sigma>real(&policy["maximumAngularSigmaRad"])?{
        return Err("E_EVIDENCE: physically resolved original markers, clock, and angular uncertainty".into());
    }
    let left=Camera::new(&views[0]["projection"])?;let right=Camera::new(&views[1]["projection"])?;
    if length(sub(left.origin,right.origin))<real(&policy["minimumBaselineMetres"])?{
        return Err("E_UNIDENTIFIED: stereo local frame has no independent baseline".into());
    }
    let min=policy["minimumTrackSamples"].as_u64().ok_or("E_TYPE: camera orientation sample floor")?;
    let max=policy["maximumObservations"].as_u64().ok_or("E_TYPE: camera orientation sample ceiling")?;
    let rows=views[0]["frames"].as_array().filter(|r|(min..=max).contains(&(r.len()as u64))).ok_or("E_LIMIT: actual raw left frame count")?;
    let other=views[1]["frames"].as_array().filter(|r|r.len()==rows.len()).ok_or("E_EVIDENCE: actual camera clocks must align")?;
    b.reserve(u64::try_from(rows.len())?.checked_mul(825).and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: native orientation output residency")?)?;
    let mut prior=None::<Clock>;let mut output=Vec::new();output.try_reserve_exact(rows.len())?;
    let mut registered=false;let mut observed=0u64;
    let marker_keys=["origin","parentX","parentY","childX","childY"];
    for (x,z) in rows.iter().zip(other){
        b.charge(6144,c)?;
        let time=clock(&x["time"])?;
        if clock(&z["time"])?!=time||time.0<0||prior.is_some_and(|p|time.0*p.1<=p.0*time.1){
            return Err("E_CLOCK: ordered complete native stereo local orientation times".into());
        }
        prior=Some(time);
        let exact=reduced(time.0.checked_mul(gauge.0).ok_or("E_LIMIT: orientation clock numerator")?,
            time.1.checked_mul(gauge.1).ok_or("E_LIMIT: orientation clock denominator")?);
        let stamp=json!({"numerator":i64::try_from(exact.0)?,"denominator":i64::try_from(exact.1)?});
        if marker_keys.iter().any(|k|x[*k].is_null()||z[*k].is_null()){
            output.push(json!({"time":stamp,"value":[0.,0.,0.,0.],"visible":[false,false,false,false],"sigma":sigma}));
            continue;
        }
        let point=|key:&str|triangulate(left,right,finite_row::<2>(&x[key])?,finite_row::<2>(&z[key])?,leverage,gap,pixel);
        let o=point("origin")?;
        let p=basis(o,point("parentX")?,point("parentY")?,pa,tolerance)?;
        let q=basis(o,point("childX")?,point("childY")?,ca,tolerance)?;
        let mut local=quaternion(std::array::from_fn(|i|std::array::from_fn(|j|dot(p[i],q[j]))))?;
        let gauge_dot=qdot(local,rest);
        if gauge_dot<0.{local=local.map(|v|-v);}
        if time==rest_clock{
            if 2.*gauge_dot.abs().clamp(0.,1.).acos()>sigma{
                return Err("E_UNACCEPTED: actually observed native joint does not match registered local rest orientation".into());
            }
            registered=true;
        }
        output.push(json!({"time":stamp,"value":local,"visible":[true,true,true,true],"sigma":sigma}));
        observed+=1;
    }
    if min<3||observed<min||!registered{
        return Err("E_EVIDENCE: actual signed camera rest orientation and enough shared original frames are required".into());
    }
    let domain=json!({"quantity":"joint-local-quaternion","joint":a["joint"],"parent":a["parent"],
        "restQuaternion":rest,"receiverRigCatalogDigest":a["receiverRigCatalogDigest"],
        "maximumRestDeviationRadians":cap,"maximumAngularSpeedRadiansPerSecond":speed});
    Ok(json!({"state":"actual-observed-stereo-local-orientation","samples":output,"phaseOrigin":output[0]["time"],
        "sourceRoots":[views[0]["sourceRoot"],views[1]["sourceRoot"]],"sourceSha256":[views[0]["sourceSha256"],views[1]["sourceSha256"]],
        "fixedHingeDomain":domain,"orientationObservation":{"actualRegisteredRestCoobserved":true,
            "actualParentAndChildAreaBases":true,"visibleCount":observed,"predictedMissingOrientations":false},
        "canonicalMutation":false,"forceEvidence":false}))
}

#[cfg(test)]
mod future_observation_cases{
    use super::*;
    use super::super::add;

    #[test]
    fn actual_two_camera_rays_remove_parent_motion_and_recover_multi_axis_joint(){
        let left=json!([[200.,0.,80.,0.],[0.,200.,60.,0.],[0.,0.,1.,0.]]);
        let right=json!([[200.,0.,80.,-40.],[0.,200.,60.,0.],[0.,0.,1.,0.]]);
        let frames=|camera:Camera|(0..6).map(|i|{
            let t=f64::from(i);
            let world_pitch=0.1*t;
            let (s,c)=world_pitch.sin_cos();
            let world=|p:V3|[p[0],p[1]*c-p[2]*s,p[1]*s+p[2]*c];
            let pivot=[0.1+t*0.02,0.015*t,2.];
            let (b,a)=(0.06*t,0.055*t*t);
            let (bz,bc)=b.sin_cos();let (az,ac)=a.sin_cos();
            let point=|local|camera.project(add(pivot,scale(world(local),0.3)));
            json!({"time":[i,10],"origin":camera.project(pivot),"parentX":point([1.,0.,0.]),"parentY":point([0.,1.,0.]),
                "childX":point([ac*bc,az*bc,-bz]),"childY":point([-az,ac,0.])})
        }).collect::<Vec<_>>();
        let binding=json!({"schema":"asterion.native-original-skeleton-orientation-chart/1",
            "authority":"independently-registered-original-joint-orientation","frame":"bench-metric","joint":"wrist","parent":"forearm",
            "receiverRigCatalogDigest":"1".repeat(64),"restQuaternion":[0.,0.,0.,1.],"restTime":[0,1],
            "maximumRestDeviationRadians":2.,"maximumAngularSpeedRadiansPerSecond":12.});
        let mut request=json!({"chart":{"schema":"asterion.native-stereo-local-orientation-chart/1","frame":"bench-metric",
            "geometricAuthority":"independently-registered-parent-and-joint-frame-markers",
            "clockAuthority":"actual-original-camera-clock-calibration","secondsPerClockUnit":[1,1],
            "parentArmsMetres":[0.3,0.3],"childArmsMetres":[0.3,0.3],"angularMeasurementSigmaRad":0.002},
            "views":[{"sourceRoot":"left-root","sourceSha256":"a".repeat(64),"projection":left,
                "fixedHingeBinding":binding,"frames":frames(Camera::new(&left).unwrap())},
                {"sourceRoot":"right-root","sourceSha256":"b".repeat(64),"projection":right,
                "fixedHingeBinding":binding,"frames":frames(Camera::new(&right).unwrap())}]});
        let policy=json!({"maximumRayGapMetres":0.0001,"maximumReprojectionPixels":0.05,"maximumArmErrorMetres":0.005,
            "minimumTriangulationSine":0.025,"minimumBaselineMetres":0.1,"maximumAngularSigmaRad":0.005,
            "maximumObservations":24,"minimumTrackSamples":4});
        let solve=|r:&Value|super::super::observe(r,&policy,&mut Budget::new(1<<24,1<<28),&AtomicBool::new(false));
        let product=solve(&request).unwrap();
        assert_eq!(product["fixedHingeDomain"]["parent"],"forearm");
        let s=finite_row::<4>(&product["samples"][5]["value"]).unwrap();
        let(b,a)=(0.15f64,0.6875f64);
        let q=[-a.sin()*b.sin(),a.cos()*b.sin(),a.sin()*b.cos(),a.cos()*b.cos()];
        assert!((1.-qdot(s,q).abs()).abs()<1e-8);
        request["views"][1]["frames"][2]["childY"]=Value::Null;
        let partial=solve(&request).unwrap();
        assert_eq!(partial["samples"][2]["visible"],json!([false,false,false,false]));
        request["views"][0]["frames"][0]["parentX"]=Value::Null;
        assert!(solve(&request).unwrap_err().to_string().contains("camera rest orientation"));
    }
}
