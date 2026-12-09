//! Reconstruct real scalar hinge samples from two separately pinned original
//! camera observations. Observers select locators but cannot supply angles;
//! all metric rays, arm checks and unwrapped coordinates come from the originals.
use super::{add,cross,dot,finite_row,length,real,scale,sub,Budget,Camera,Result,V3};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

type Clock=(i128,i128);
fn reduced(n:i128,d:i128)->Clock{
    let (mut a,mut z)=(n.abs(),d);
    while z!=0{(a,z)=(z,a%z);}
    (n/a,d/a)
}
fn clock(v:&Value)->Result<Clock>{
    if let Some(x)=v.as_f64().filter(|x|x.is_finite()&&x.abs()<=1.0e12){
        if x==0.{return Ok((0,1));}
        let bits=x.abs().to_bits();let exponent=((bits>>52)as i32)-1023-52;
        if bits>>52==0{return Err("E_LIMIT: subnormal original phase clock".into());}
        let fraction=(bits&((1u64<<52)-1))|(1u64<<52);
        let shift=fraction.trailing_zeros();
        let mantissa=i128::from(fraction>>shift);
        let signed=if x<0.{-mantissa}else{mantissa};
        let exponent=exponent+shift as i32;
        if exponent>=0{return Ok((signed.checked_shl(exponent as u32).ok_or("E_LIMIT: original time numerator")?,1));}
        if exponent< -62{return Err("E_LIMIT: original clock requires a bounded dyadic denominator or measured rational clock".into());}
        return Ok((signed,1i128<<exponent.unsigned_abs()));
    }
    let (a,z)=if let Some(row)=v.as_array().filter(|row|row.len()==2){(&row[0],&row[1])}else{(&v["numerator"],&v["denominator"])};
    let n=a.as_i64().filter(|v|v.unsigned_abs()<=1<<53).ok_or("E_EVIDENCE: exact original stereo clock numerator")?;
    let d=z.as_u64().filter(|v|*v>0&&*v<=1<<53).ok_or("E_EVIDENCE: exact original stereo clock denominator")?;
    Ok(reduced(i128::from(n),i128::from(d)))
}
fn triangulate(a:Camera,z:Camera,u:[f64;2],v:[f64;2],minimum:f64,gap:f64,pixels:f64)->Result<V3>{
    let d=a.ray(u[0],u[1]);let e=z.ray(v[0],v[1]);
    let (dn,en)=(length(d),length(e));
    if dn<=0.||en<=0.||!dn.is_finite()||!en.is_finite(){return Err("E_EVIDENCE: actual nonzero original stereo hinge rays".into());}
    let d=scale(d,dn.recip());let e=scale(e,en.recip());
    let o=sub(z.origin,a.origin);
    let common=dot(d,e);
    let determinant=1.-common*common;
    if determinant<minimum*minimum||!determinant.is_finite(){return Err("E_UNIDENTIFIED: original hinge triangulation ray leverage".into());}
    let (q,w)=(dot(d,o),dot(e,o));
    let forward=(q-common*w)/determinant;let other=(common*q-w)/determinant;
    if forward<=0.||other<=0.||!forward.is_finite()||!other.is_finite(){
        return Err("E_EVIDENCE: triangulated original hinge sample must be visible to both actual cameras".into());
    }
    let left=add(a.origin,scale(d,forward));
    let right=add(z.origin,scale(e,other));
    if length(sub(left,right))>gap{return Err("E_UNACCEPTED: calibrated original hinge rays disagree".into());}
    let midpoint=scale(add(left,right),0.5);
    let l=a.project(midpoint).ok_or("E_UNACCEPTED: original hinge left camera does not reopen")?;
    let r=z.project(midpoint).ok_or("E_UNACCEPTED: original hinge right camera does not reopen")?;
    if (l[0]-u[0]).hypot(l[1]-u[1]).max((r[0]-v[0]).hypot(r[1]-v[1]))>pixels{
        return Err("E_UNACCEPTED: actual reprojected hinge marker differs from its calibrated observation".into());
    }
    Ok(midpoint)
}
pub(crate) fn observe(request:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let chart=&request["chart"];
    if chart["schema"]!="asterion.native-stereo-hinge-chart/1"||chart["geometricAuthority"]!="independently-measured-hinge-frame-and-arms"||
        chart["clockAuthority"]!="actual-original-camera-clock-calibration"||
        chart["frame"].as_str().is_none_or(str::is_empty){
        return Err("E_EVIDENCE: actual signed metric and clock gauge for original stereo Motion".into());
    }
    let coordinates=chart["clockField"].as_str().filter(|s|matches!(*s,"time"|"phase"))
        .ok_or("E_EVIDENCE: actual original hinge clock field")?;
    let delta=clock(&chart["secondsPerClockUnit"])?;
    if delta.0<=0{return Err("E_EVIDENCE: positive original Motion clock gauge".into());}
    let f=finite_row::<3>(&chart["frameBasis"]["forward"])?;
    let l=finite_row::<3>(&chart["frameBasis"]["lateral"])?;
    let n=finite_row::<3>(&chart["frameBasis"]["normal"])?;
    let arms=finite_row::<2>(&chart["armLengthsMetres"])?;
    let gap=real(&policy["maximumRayGapMetres"])?;
    let reprojection=real(&policy["maximumReprojectionPixels"])?;
    let tolerance=real(&policy["maximumArmErrorMetres"])?;
    let leverage=real(&policy["minimumTriangulationSine"])?;
    let swing=real(&policy["maximumUnaliasedAnglePerKnot"])?;
    let sigma=real(&chart["angularMeasurementSigmaRad"])?;
    if (dot(cross(f,l),n)-1.).abs()>1.0e-7||
        [f,l,n].into_iter().any(|v|(dot(v,v)-1.).abs()>1.0e-7)||
        [dot(f,l),dot(f,n),dot(l,n)].into_iter().any(|v|v.abs()>1.0e-7)||
        arms.iter().any(|v|*v<=0.||*v<4.*tolerance)||gap<=0.||reprojection<=0.||tolerance<=0.||
        !(0. ..1.).contains(&leverage)||leverage==0.||swing<=0.||swing>=std::f64::consts::PI||
        sigma<=0.||sigma>real(&policy["maximumAngularSigmaRad"])?||sigma<(gap/arms[1]).atan(){
        return Err("E_TYPE: bounded measured hinge frame, ray error, uncertainty and arm resolution".into());
    }
    let views=request["views"].as_array().filter(|v|v.len()==2)
        .ok_or("E_EVIDENCE: exact two independently recorded stereo originals")?;
    if views[0]["sourceRoot"]==views[1]["sourceRoot"]||views[0]["sourceSha256"]==views[1]["sourceSha256"]{
        return Err("E_EVIDENCE: stereo Motion inputs cannot share an original occurrence".into());
    }
    let a=Camera::new(&views[0]["projection"])?;let z=Camera::new(&views[1]["projection"])?;
    if length(sub(a.origin,z.origin))<real(&policy["minimumBaselineMetres"])?{
        return Err("E_EVIDENCE: actual original camera centers must be separately resolved".into());
    }
    let maximum=policy["maximumObservations"].as_u64().ok_or("E_TYPE: stereo hinge observation extent")?;
    let min=policy["minimumTrackSamples"].as_u64().ok_or("E_TYPE: stereo hinge sample floor")?;
    let view_rows=|i:usize|views[i]["frames"].as_array().filter(|v|v.len()as u64>=min&&v.len()as u64<=maximum)
        .ok_or("E_EVIDENCE: actual bounded original hinge frame series");
    let left=view_rows(0)?;let right=view_rows(1)?;
    if min<3||left.len()!=right.len(){return Err("E_EVIDENCE: independently observed camera clocks need the complete aligned hinge series".into());}
    b.reserve(u64::try_from(left.len())?.checked_mul(768).and_then(|n|n.checked_add(8192))
        .ok_or("E_LIMIT: actual observed stereo hinge output and source pin residency")?)?;
    let mut previous_clock:Option<Clock>=None;
    let mut previous_visible:Option<(Clock,f64)>=None;
    let mut missing=0usize;let mut gap_since_last=false;
    let mut output=Vec::with_capacity(left.len());
    for (x,y) in left.iter().zip(right){
        b.charge(2500,c)?;
        let raw=clock(&x[coordinates])?;
        if clock(&y[coordinates])?!=raw||(coordinates=="phase"&&(raw.0<0||raw.0>raw.1)){
            return Err("E_EVIDENCE: actual coobserved original camera times must agree".into());
        }
        if raw.0<0||previous_clock.is_some_and(|last|raw.0*last.1<=last.0*raw.1){
            return Err("E_EVIDENCE: strictly ordered exact original stereo Motion clock".into());
        }
        previous_clock=Some(raw);
        let time=reduced(raw.0.checked_mul(delta.0).ok_or("E_LIMIT: original calibrated stereo time numerator")?,
            raw.1.checked_mul(delta.1).ok_or("E_LIMIT: original calibrated stereo time denominator")?);
        let exact_time=json!({"numerator":i64::try_from(time.0)?,"denominator":i64::try_from(time.1)?});
        if ["root","hinge","tip"].into_iter().any(|key|x[key].is_null()||y[key].is_null()){
            missing+=1;gap_since_last|=previous_visible.is_some();
            output.push(json!({"time":exact_time,"value":[0.0],"visible":[false],"sigma":sigma,
                "availability":"unobserved-original-marker","placeholderNotAValueOrObservation":true}));
            continue;
        }
        let point=|key:&str|triangulate(a,z,finite_row::<2>(&x[key])?,finite_row::<2>(&y[key])?,leverage,gap,reprojection);
        let root=point("root")?;let hinge=point("hinge")?;let tip=point("tip")?;
        let (first,second)=(sub(hinge,root),sub(tip,hinge));
        if [first,second].into_iter().zip(arms).any(|(v,len)|
            (length(v)-len).abs()>tolerance||dot(n,v).abs()>tolerance)||
            dot(f,first)<=0.||dot(l,first).abs()>tolerance{
            return Err("E_UNACCEPTED: triangulated original edge does not match the independently calibrated hinge chart".into());
        }
        let mut angle=dot(l,second).atan2(dot(f,second));
        if let Some((before,last))=previous_visible{
            angle+=( (last-angle)/std::f64::consts::TAU).round()*std::f64::consts::TAU;
            let angular_distance=(angle-last).abs()+2.*sigma;
            if angular_distance>swing{
                return Err("E_UNIDENTIFIED: original Motion hinge branch changes faster than its measured clock".into());
            }
            if gap_since_last{
                let rate=real(&chart["independentlyBoundedAngularSpeedRadPerSecond"])?;
                let phase_distance=(raw.0*before.1-before.0*raw.1)as f64/(raw.1*before.1)as f64;
                let maximum=rate*phase_distance*(delta.0 as f64/delta.1 as f64);
                if rate<=0.||!maximum.is_finite()||maximum+2.*sigma>=swing||angular_distance>maximum+4.*sigma{
                    return Err("E_UNIDENTIFIED: independently bounded Motion clock cannot disambiguate a hidden hinge revolution".into());
                }
            }
        }
        gap_since_last=false;
        previous_visible=Some((raw,angle));
        output.push(json!({"time":exact_time,"value":[angle],"visible":[true],"sigma":sigma}));
    }
    if ((output.len()-missing)as u64)<min{
        return Err("E_EVIDENCE: too few independently observed original stereo hinge samples".into());
    }
    Ok(json!({"samples":output,"phaseOrigin":output.first().ok_or("E_EVIDENCE: actual first original hinge frame")?["time"],
        "sourceRoots":[views[0]["sourceRoot"],views[1]["sourceRoot"]],"sourceSha256":[views[0]["sourceSha256"],views[1]["sourceSha256"]],
        "state":"actual-observed-stereo-hinge","occludedOriginalSamples":missing,"hiddenTrajectoryObserved":false,
        "forceEvidence":false,"canonicalMutation":false}))
}


#[cfg(test)]
mod future_calibrated_stereo_hinge_source{
    use super::*;
    #[test]
    fn actual_two_camera_rays_and_clock_recover_kinematic_hinge_samples(){
        let a=json!([[200.,0.,80.,0.],[0.,200.,60.,0.],[0.,0.,1.,0.]]);
        let z=json!([[200.,0.,80.,-40.],[0.,200.,60.,0.],[0.,0.,1.,0.]]);
        let motion=|camera:Camera| (0..5).map(|i|{
            let angle=0.1*(f64::from(i)*std::f64::consts::FRAC_PI_2).sin();
            let root=[0.,0.,2.];let hinge=[0.3,0.,2.];
            let tip=[0.3+0.3*angle.cos(),0.3*angle.sin(),2.];
            json!({"phase":[i,4],"root":camera.project(root),"hinge":camera.project(hinge),"tip":camera.project(tip)})
        }).collect::<Vec<_>>();
        let mut request=json!({"chart":{"schema":"asterion.native-stereo-hinge-chart/1","frame":"bench-metric",
            "geometricAuthority":"independently-measured-hinge-frame-and-arms","clockAuthority":"actual-original-camera-clock-calibration",
            "clockField":"phase","secondsPerClockUnit":[2,1],"angularMeasurementSigmaRad":0.002,"armLengthsMetres":[0.3,0.3],
            "frameBasis":{"forward":[1.,0.,0.],"lateral":[0.,1.,0.],"normal":[0.,0.,1.]}},
            "views":[{"sourceRoot":"left-root","sourceSha256":"a".repeat(64),"projection":a,"frames":motion(Camera::new(&a).unwrap())},
            {"sourceRoot":"right-root","sourceSha256":"b".repeat(64),"projection":z,"frames":motion(Camera::new(&z).unwrap())}]});
        let policy=json!({"maximumRayGapMetres":0.0001,"maximumReprojectionPixels":0.1,"maximumArmErrorMetres":0.005,
            "minimumTriangulationSine":0.025,"maximumUnaliasedAnglePerKnot":0.4,"maximumAngularSigmaRad":0.02,
            "minimumBaselineMetres":0.1,"maximumObservations":24,"minimumTrackSamples":4});
        let check=|v:&Value|observe(v,&policy,&mut Budget::new(1<<24,1<<28),&AtomicBool::new(false));
        let out=check(&request).unwrap();
        assert_eq!(out["samples"][1]["time"],json!({"numerator":1,"denominator":2}));
        assert!((out["samples"][1]["value"][0].as_f64().unwrap()-0.1).abs()<1.0e-9);
        assert_eq!(out["forceEvidence"],false);
        request["views"][1]["frames"][1]["phase"]=json!([126,500]);
        assert!(check(&request).is_err());
    }
}
