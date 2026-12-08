//! Learn an independent interior skin law from authorized registered pose
//! returns. Fit no existing seam or joint state. Held-outs are never a
//! numerical input and must still pass the independent decoded cap gate.
use super::{count,finite,rows,vector,CapSkin,Point};
use crate::{native_geometry::{exact_barycentric_point,exact_triangle_weights},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

pub(super) struct Pin{
    pub id:String,pub point:Point,pub joints:BTreeMap<u64,f64>,pub fit_observation:Value,
}
fn sha(value:&Value)->Result<&str>{
    value.as_str().filter(|v|v.len()==64&&v.bytes().all(|n|n.is_ascii_digit()||(b'a'..=b'f').contains(&n)))
        .ok_or_else(||"E_EVIDENCE: exact registered fit original digest".into())
}
type Datapoint=([[f64;3];4],Point,f64,f64);

fn solve(rows:&[Datapoint],dimension:usize,b:&mut Budget,c:&AtomicBool)->Result<([f64;4],f64)>{
    // Enumerate the finite simplex faces. In each face eliminate one
    // influence by the partition constraint and solve its least squares.
    // The full-domain factorization must first establish identifiability.
    let mut best=None::<([f64;4],f64)>;
    for mask in (1u8..(1u8<<dimension)).rev(){
        let ids=(0..dimension).filter(|i|mask&(1u8<<*i)!=0).collect::<Vec<_>>();
        let reference=ids[0];let n=ids.len()-1;
        let mut a=[[0.;4];3];
        for (columns,y,_,_) in rows{
            b.charge(96,c)?;
            for k in 0..3{
                let target=y[k]-columns[reference][k];
                let column:[f64;3]=std::array::from_fn(|i|if i<n{columns[ids[i+1]][k]-columns[reference][k]}else{0.});
                for i in 0..n{
                    for j in 0..n{a[i][j]+=column[i]*column[j];}
                    a[i][3]+=column[i]*target;
                }
            }
        }
        let max=a.iter().take(n).flat_map(|row|row.iter().take(n)).map(|v|v.abs()).fold(0.,f64::max);
        if a.iter().flatten().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite measured cap fit normal equations".into());}
        let mut rank=true;
        for i in 0..n{
            b.charge(96,c)?;
            let pivot=(i..n).max_by(|j,k|a[*j][i].abs().total_cmp(&a[*k][i].abs())).unwrap_or(i);
            if max==0.||a[pivot][i].abs()<=max*1e-10{rank=false;break;}
            a.swap(i,pivot);let divisor=a[i][i];
            for v in &mut a[i]{*v/=divisor;}
            let normalized=a[i];
            for j in 0..n{
                if j==i{continue;}
                let multiplier=a[j][i];for k in 0..4{a[j][k]-=multiplier*normalized[k];}
            }
        }
        if !rank{
            if mask==(1u8<<dimension)-1{return Err("E_UNIDENTIFIED: independent fit poses do not resolve the authorized interior influence domain".into());}
            continue;
        }
        let mut w=[0.;4];
        for i in 0..n{w[ids[i+1]]=a[i][3];}
        w[reference]=1.-w.iter().sum::<f64>();
        if w.iter().any(|v|!v.is_finite()||*v<0.||*v>1.){continue;}
        let mut residual=0.;
        let mut accepted=true;
        for (columns,y,radius,limit) in rows{
            b.charge(64,c)?;
            let p:Point=std::array::from_fn(|k|(0..dimension).map(|j|columns[j][k]*w[j]).sum::<f64>());
            let error=(p[0]-y[0]).hypot(p[1]-y[1]).hypot(p[2]-y[2]);
            let guard=128.*f64::EPSILON*(1.+p.iter().chain(y).map(|v|v.abs()).fold(0.,f64::max));
            residual+=error*error;
            if !error.is_finite()||error+radius+guard>*limit{accepted=false;break;}
        }
        if accepted&&residual.is_finite()&&best.as_ref().is_none_or(|(_,old)|residual<*old){
            best=Some((w,residual));
        }
    }
    let (w,_)=best.ok_or("E_UNIDENTIFIED: independently registered fit returns do not admit a common cap interior skin law")?;
    let mut maximum=0f64;
    for (columns,y,radius,_) in rows{
        b.charge(48,c)?;
        let p:Point=std::array::from_fn(|k|(0..dimension).map(|j|columns[j][k]*w[j]).sum::<f64>());
        maximum=maximum.max((p[0]-y[0]).hypot(p[1]-y[1]).hypot(p[2]-y[2])+radius);
    }
    Ok((w,maximum))
}
pub(super) fn fit(config:&Value,cap:&Value,component:&str,source:&Value,rig:&Value,rig_policy:&Value,attachment:&CapSkin<'_>,
    b:&mut Budget,c:&AtomicBool)->Result<Vec<Pin>>{
    if config["schema"]!="asterion.native-trim-cap-interior-deformation-fit/1"||cap["requireHeldOutInteriorMeasurements"]!=true
        ||!matches!(attachment,CapSkin::Weighted{..}){
        return Err("E_EVIDENCE: fitted cap needs signed articulated palette and a mandatory independent interior hold-out gate".into());
    }
    let specs=rows(config,"anchors")?;
    let fit_poses=rows(rig,"capInteriorFitPoses")?;
    if !(1..=128).contains(&specs.len())||!(2..=32).contains(&fit_poses.len()){
        return Err("E_LIMIT: bounded native fitted interior anchor and fit pose count".into());
    }
    let mut used=BTreeSet::new();let mut fit_ids=BTreeSet::new();
    let mut heldout=BTreeSet::new();let mut heldout_ids=BTreeSet::new();
    for pose in rows(rig,"poses")?{
        b.charge(32,c)?;
        let id=pose["id"].as_str().ok_or("E_EVIDENCE: actual retained held-out pose identity")?;
        b.reserve(64)?;heldout_ids.insert(id);
        for item in rows(pose,"evidence")?{
            b.charge(16,c)?;
            if let Some(value)=item.get("sourceSha256").or_else(||item.get("sha256")){
                b.reserve(96)?;heldout.insert(sha(value)?);
            }else if let Some(digest)=item.as_str().filter(|x|x.len()==64&&x.bytes().all(|n|n.is_ascii_hexdigit())){
                b.reserve(96)?;heldout.insert(digest);
            }
        }
    }
    for pose in fit_poses{
        b.charge(64,c)?;b.reserve(512)?;
        let id=pose["id"].as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_BINDING: exact independent fit capture identity")?;
        let original=sha(&pose["sourceSha256"])?;
        if pose["partition"]!="fit"||pose["independent"]!=true||pose["registration"]!="independent-metric-observation"
            ||pose["coordinateFrame"]!="component-local-metric"||pose["component"]!=component
            ||heldout.contains(original)||heldout_ids.contains(id)||!used.insert(original)||!fit_ids.insert(id)
            ||rows(pose,"observations")?.len()!=specs.len(){
            return Err("E_EVIDENCE: exact fit-original partition, scope and coverage must be distinct from held-outs".into());
        }
    }
    let mut rig_size=1024u64;
    for key in ["joints","inverse_bind_matrices"]{
        rig_size=rig_size.checked_add(crate::native_program::value_bytes(&source[key],b.max_bytes.saturating_sub(b.live_bytes),0)?)
            .ok_or("E_LIMIT: actual source fitted cap rig catalog")?;
    }
    b.reserve(rig_size.checked_mul(2).ok_or("E_LIMIT: actual source fitted cap rig catalog")?)?;
    let rig_record=json!({"joints":source["joints"],"inverse_bind_matrices":source["inverse_bind_matrices"],"matrixConvention":"row-major"});
    let matrices=crate::owned_skin::retained_skin_transform_bank(&rig_record,fit_poses,rig_policy,b,c)?;
    let policy_shares=count(&rig_policy["maximumInfluences"])?.min(4);
    let mut names=BTreeSet::new();let mut points=BTreeSet::new();let mut pins=Vec::new();
    for spec in specs{
        b.charge(128,c)?;b.reserve(u64::try_from(fit_poses.len())?*256+4096)?;
        let id=spec["id"].as_str().filter(|s|!s.is_empty()&&s.len()<=256&&names.insert(*s)).ok_or("E_SCOPE: unique native interior deformation anchor")?;
        let point=vector::<3>(&spec["bindPointMeters"])?;
        if point.iter().any(|v|f64::from(*v as f32)!=*v)||!points.insert(point.map(|v|if v==0.{0}else{v.to_bits()})){
            return Err("E_UNIDENTIFIED: unique exact conventionally representable interior fit anchor".into());
        }
        let allowed=rows(spec,"jointIndices")?;
        if allowed.len()<2||allowed.len()>policy_shares{return Err("E_SCOPE: bounded fit joint influence incidence".into());}
        let mut indices=Vec::new();
        for row in allowed{
            let at=count(row)?;
            if indices.last().is_some_and(|i|*i>=at){return Err("E_SCOPE: sorted unique interior fit joint incidence".into());}
            indices.push(at);
        }
        let scope=indices.iter().map(|j|(*j as u64,1.)).collect::<BTreeMap<_,_>>();
        if !attachment.admit(&scope){return Err("E_SCOPE: fit cannot introduce an unauthorized cap joint".into());}
        let mut data=Vec::new();
        for (pose,bank) in fit_poses.iter().zip(&matrices){
            b.charge(u64::try_from(specs.len())?.checked_mul(16).ok_or("E_LIMIT: exact fit-original anchor lookup work")?,c)?;
            let mut matching=rows(pose,"observations")?.iter().filter(|entry|entry["id"]==id);
            let observed=matching.next().ok_or("E_EVIDENCE: missing measured fit-original interior anchor")?;
            if matching.next().is_some()||vector::<3>(&observed["bindPointMeters"])?!=point{
                return Err("E_EVIDENCE: ambiguous registered material point in fit original".into());
            }
            let target=vector::<3>(&observed["measuredPointMeters"])?;
            let radius=finite(&observed["registrationRadiusMeters"])?;
            let limit=finite(&spec["maximumTotalFitErrorMeters"])?;
            if radius<0.||radius>=limit{return Err("E_EVIDENCE: interior registration exceeds admitted fit residual".into());}
            let mut columns=[[0.;3];4];
            for (local,&at) in indices.iter().enumerate(){
                b.charge(64,c)?;
                let m=bank.get(at).ok_or("E_BINDING: exact fit pose joint matrix")?;
                columns[local]=std::array::from_fn(|k|m[k][3]+(0..3).map(|j|m[k][j]*point[j]).sum::<f64>());
            }
            data.push((columns,target,radius,limit));
        }
        let (weights,error)=solve(&data,indices.len(),b,c)?;
        let joints=indices.into_iter().zip(weights).filter(|(_,w)|*w>0.).map(|(i,w)|(i as u64,w)).collect();
        pins.push(Pin{id:id.to_owned(),point,joints,fit_observation:json!({"id":id,
            "actualOriginalFitCaptures":used,"maximumFittedCaptureResidualIncludingRegistrationMeters":error,
            "heldOutUsedForFitting":false})});
    }
    Ok(pins)
}
pub(super) fn coordinates(pin:&Pin,parent:[Point;3],b:&mut Budget,c:&AtomicBool)->Result<Option<[f64;3]>>{
    let Some(interval)=exact_triangle_weights(pin.point,parent,b,c)?else{return Ok(None);};
    let weights=interval.map(|v|v[0]);
    if (0..3).any(|i|weights[i]<=0.||weights[i]!=interval[i][1])
        ||!exact_barycentric_point(pin.point,parent,weights,b,c)?{
        return Err("E_UNIDENTIFIED: fit anchor must be strictly inside one cap triangle with exact retained ancestry".into());
    }
    Ok(Some(weights))
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn actual_fit_can_learn_independent_interior_translation_and_abstain_on_rank_loss(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let sample=|s:f64|([[0.;3],[0.,0.,s],[0.;3],[0.;3]],[0.,0.,s*0.25],0.001,0.01);
        let (weights,_) = solve(&[sample(1.),sample(-2.)],2,&mut b,&c).unwrap();
        assert!((weights[0]-0.75).abs()<1e-10&&(weights[1]-0.25).abs()<1e-10);
        assert!(solve(&[sample(0.),sample(0.)],2,&mut b,&c).is_err());
    }
}
