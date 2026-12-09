//! Replay an independently enrolled retained combined skin against separate
//! actual fit and held-out metric poses. No weights or hidden support fitted here.
use super::{count,positive,size,tuple,Point,Range,RationalVertex};
use crate::{owned_inference::Budget,owned_skin,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};
type Matrix=[[f64;4];4];
type Box3=[Range;3];
fn array(v:&Value)->Result<&[Value]>{v.as_array().map(Vec::as_slice).ok_or("E_BINDING: combined rig observed incidence array".into())}
fn unresolved(state:&str)->Value{json!({"state":state,"nativePosedBody":null,
    "originalUnposedBodyRetained":true,"heldoutUsedForFitting":false,"canonicalMutation":false})}
fn identities<'a>(v:&'a Value,b:&mut Budget,c:&AtomicBool)->Result<[BTreeSet<&'a str>;4]>{
    let mut ids:[BTreeSet<&str>;4]=std::array::from_fn(|_|BTreeSet::new());
    for (i,key) in ["evidenceRoot","sourceMediaSha256","sourceWork","captureLineage"].into_iter().enumerate(){
        let value=&v[key];
        if let Some(rows)=value.as_array(){
            if i!=3{return Err("E_EVIDENCE: exact original combined-rig source identity".into());}
            for row in rows{
                let pin=row.as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_EVIDENCE: actual capture ancestor pin")?;
                b.charge(u64::try_from(pin.len())?+32,c)?;b.reserve(128)?;
                if !ids[i].insert(pin){return Err("E_EVIDENCE: duplicate combined pose capture ancestor".into());}
            }
        }else if let Some(pin)=value.as_str().filter(|v|!v.is_empty()&&v.len()<=256){
            b.charge(u64::try_from(pin.len())?+32,c)?;b.reserve(128)?;
            ids[i].insert(pin);
        }else if !value.is_null(){
            return Err("E_EVIDENCE: actual combined-rig source identity".into());
        }
    }
    Ok(ids)
}
fn independent(source:&Value,request:&Value,attached:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let ids=identities(source,b,c)?;
    if ids.iter().any(BTreeSet::is_empty){return Err("E_EVIDENCE: complete independent source work and capture ancestry".into());}
    let collar=&attached["registrationCollar"];
    let earlier=request["vertices"].as_array().into_iter().flatten()
        .chain(["occlusionCapture","shapeReference"].into_iter().filter_map(|k|request.get(k)))
        .chain([&attached["poseObservation"],&collar["fit"],&collar["heldout"]]).filter(|v|!v.is_null());
    for prior in earlier{
        b.charge(64,c)?;
        let shares=b.with_live_scope(|b|{
            let prior_ids=identities(prior,b,c)?;
            Ok(ids.iter().zip(prior_ids).any(|(own,original)|!own.is_disjoint(&original)))
        })?;
        if shares||prior["evidence"]==source["evidenceRoot"]{
            return Err("E_EVIDENCE: combined rig or pose reuses an original reconstruction source or ancestor".into());
        }
    }
    Ok(())
}
fn scoped(record:&Value,pin:&Value,grant:&Value,request:&Value,geometry_digest:&str,domain:&str,
    b:&mut Budget,c:&AtomicBool)->Result<()>{
    let _=super::super::digest_pin(&record["sourceMediaSha256"])?;
    if record["evidenceRoot"]!=pin["evidenceRoot"]||record["evidenceRoot"]==grant["evidenceRoot"]||
        record["sourceMediaSha256"]!=pin["sourceMediaSha256"]||record["registeredRestPoseSha256"]!=grant["registeredPoseSha256"]||
        record["registeredTargetStateSha256"]!=grant["registeredTargetStateSha256"]||record["characterForm"]!=grant["characterForm"]||
        record["component"]!=grant["component"]||record["bareConfigurationSha256"]!=grant["bareConfigurationSha256"]||
        record["frame"]!=request["frame"]||record["units"]!="m"||record["attachedRestGeometryDigest"]!=geometry_digest||
        super::super::body_rig::digest(domain,record,b,c)?!=super::super::digest_pin(&pin["recordDigest"])?{
        return Err("E_SCOPE: separately signed same-form combined rig, exact native rest geometry and measurement scope".into());
    }
    Ok(())
}
fn compare(predicted:Box3,row:&Value,tolerance:f64,worst:&mut f64)->Result<bool>{
    if row.is_null(){return Ok(false);}
    if row["state"]!="observed-registered-metric"{return Err("E_EVIDENCE: actual registered combined-surface measurement".into());}
    let actual=tuple::<3>(&row["position"])?;
    let error=positive(&row["maximumPositionErrorMetres"])?;
    for i in 0..3{
        let d=predicted[i].sub(Range::exact(actual[i]));
        let upper=Range::exact(d.low.abs().max(d.high.abs())).add(Range::exact(error));
        if !d.defined||!upper.defined||upper.high>tolerance{return Ok(false);}
        *worst=worst.max(upper.high);
    }
    Ok(true)
}
fn measured_bounds(row:&Value)->Result<Box3>{
    let point=tuple::<3>(&row["position"])?;
    let error=positive(&row["maximumPositionErrorMetres"])?;
    Ok(point.map(|v|Range::exact(v).add(Range::interval(-error,error))))
}
fn pose_vertex(rest:Box3,ids:&Value,weights:&Value,bank:&[Matrix],maximum:usize,tolerance:f64,
    b:&mut Budget,c:&AtomicBool)->Result<Box3>{
    let ids=array(ids)?;let weights=array(weights)?;
    if ids.is_empty()||ids.len()!=weights.len()||ids.len()>maximum{return Err("E_RIG: bounded exact retained vertex joint support".into());}
    b.reserve(u64::try_from(ids.len())?.checked_mul(112).ok_or("E_LIMIT: retained vertex pose joint incidence")?)?;
    let mut unique=BTreeSet::new();let mut result=[Range::exact(0.);3];let mut sum=Range::exact(0.);
    for (id,weight) in ids.iter().zip(weights){
        b.charge(192,c)?;
        let id=count(id)?;
        let w=weight.as_f64().filter(|x|x.is_finite()&&(0. ..=1.).contains(x)).ok_or("E_RIG: nonnegative measured skin weight")?;
        if !unique.insert(id){return Err("E_RIG: retained vertex repeats its joint".into());}
        let matrix=bank.get(id).ok_or("E_RIG: actual retained joint index")?;
        sum=sum.add(Range::exact(w));
        for axis in 0..3{
            let transform=(0..3).fold(Range::exact(matrix[axis][3]),|a,k|
                a.add(Range::exact(matrix[axis][k]).mul(rest[k])));
            result[axis]=result[axis].add(Range::exact(w).mul(transform));
        }
    }
    if !sum.defined||sum.low<1.-tolerance||sum.high>1.+tolerance||result.iter().any(|v|!v.defined){
        return Err("E_RIG: retained influence partition or directed posed arithmetic failed".into());
    }
    Ok(result)
}
pub(super) fn verify(assembled:&Value,request:&Value,grant:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        let p=&grant["rigPoseReadback"];
        let attached=&request["retainedBodyAttachment"];
        let fit=&attached["rigPoseReadback"]["fit"];let heldout=&attached["rigPoseReadback"]["heldout"];
        if p["schema"]!="asterion.character-separately-enrolled-combined-rig-pose-policy/1"||
            fit["schema"]!="asterion.character-retained-combined-body-rig-fit/1"||fit["partition"]!="fit"||
            heldout["schema"]!="asterion.character-observed-combined-body-pose/1"||heldout["partition"]!="heldout"||
            heldout["epistemic"]!="measured-metric-native-correspondence"||fit["heldoutUsedForFitting"]!=false{
            return Err("E_SCOPE: combined skin replay requires actual retained rig fitting and independent withheld measurement".into());
        }
        let rest=&assembled["nativeBody"];let maps=array(&assembled["sourceMaps"])?;
        let geometry=super::super::body_rig::body_geometry_digest(rest,b,c)?;
        scoped(fit,&p["fit"],grant,request,&geometry,"K01-retained-combined-rig-fit/v1",b,c)?;
        scoped(heldout,&p["heldout"],grant,request,&geometry,"K01-independent-combined-posed-original/v1",b,c)?;
        independent(fit,request,attached,b,c)?;independent(heldout,request,attached,b,c)?;
        if b.with_live_scope(|b|{
            let a=identities(fit,b,c)?;let z=identities(heldout,b,c)?;
            Ok(a.iter().zip(z).any(|(x,y)|!x.is_disjoint(&y)))
        })?{
            return Err("E_EVIDENCE: fit and withheld rig measurements share original ancestry".into());
        }
        let fit_pose=&fit["observedFitPose"];let held_pose=&heldout["observedHeldoutPose"];
        for pose in [fit_pose,held_pose]{
            if pose["registeredPoseSha256"]==grant["registeredPoseSha256"]||
                super::super::body_rig::digest("K01-measured-body-alternate-local-pose/v1",&pose["joints"],b,c)?
                !=super::super::digest_pin(&pose["registeredPoseSha256"])?{
                return Err("E_BINDING: exact independent original combined joint pose digest".into());
            }
        }
        let rig=&fit["nativeRiggedBody"];
        if rig["space"]!="rig-bind-world"||rig["frame"]!=rest["frame"]||rig["units"]!="m"||rig["characterForm"]!=rest["characterForm"]||
            rig["restPoseSha256"]!=grant["registeredPoseSha256"]||
            super::super::body_rig::body_geometry_digest(rig,b,c)?!=geometry{
            return Err("E_BINDING: retained rig must own the complete exact composed geometry and bind frame".into());
        }
        let policy=&p["skinPolicy"];
        // Only the actual owned hierarchy and inverse-bind evaluator supplies
        // skin matrices; no substitute arithmetic or inferred influences.
        let poses=b.with_live_scope(|b|{
            let poses=json!([{"joints":fit_pose["joints"]},{"joints":held_pose["joints"]}]);
            b.reserve(crate::native_program::value_bytes(&poses,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            owned_skin::retained_skin_transform_bank(rig,array(&poses)?,policy,b,c)
        })?;
        let matrix_bytes=u64::try_from(poses.iter().try_fold(0usize,|s,v|s.checked_add(v.len()).ok_or("E_LIMIT: retained skin matrices"))?)?
            .checked_mul(160).ok_or("E_LIMIT: retained combined pose transform storage")?;
        b.reserve(matrix_bytes)?;
        if fit_pose["registeredPoseSha256"]==held_pose["registeredPoseSha256"]||poses[0]==poses[1]{
            return Err("E_EVIDENCE: combined rig fit and heldout must be distinct actual posed transforms".into());
        }
        let maximum=size(&policy["maximumInfluences"])?;let unity=positive(&policy["weightTolerance"])?;
        let max_error=positive(&p["maximumCoordinateErrorMetres"])?;
        let max_pairs=size(&p["maximumPosePairs"])?;
        if max_pairs>16_777_216{return Err("E_LIMIT: directed combined body pair checks".into());}
        let parts=array(&rest["components"])?;let rig_parts=array(&rig["components"])?;
        let fit_parts=array(&fit_pose["components"])?;let observed_parts=array(&held_pose["components"])?;
        if [maps.len(),rig_parts.len(),fit_parts.len(),observed_parts.len()].iter().any(|v|*v!=parts.len())||
            parts.len()>size(&policy["maximumComponents"])?{
            return Err("E_BINDING: complete same-ordered combined body part catalogs".into());
        }
        let mut vertices_left=size(&policy["maximumVertices"])?;
        let mut faces_left=size(&policy["maximumFaces"])?;
        let mut output=Vec::new();let mut all=Vec::new();let mut all_faces=Vec::new();
        let mut worst=0f64;let mut heldout_worst=0f64;let mut seam_checks=0usize;
        for i in 0..parts.len(){
            let part=&parts[i];let bound=&rig_parts[i];let fitted=&fit_parts[i];let observed=&observed_parts[i];
            let faces=array(&part["triangles"])?;let vertices=array(&part["vertices"])?;
            let n=vertices.len();
            vertices_left=vertices_left.checked_sub(n).ok_or("E_LIMIT: combined rig vertex extent")?;
            faces_left=faces_left.checked_sub(faces.len()).ok_or("E_LIMIT: combined rig face extent")?;
            if [bound,fitted,observed,&maps[i]].iter().any(|v|v.get("id").or_else(||v.get("component"))!=part.get("id"))||
                fitted["triangles"]!=part["triangles"]||observed["triangles"]!=part["triangles"]||
                !bound["capCorrective"].is_null(){
                return Err("E_BINDING: actual ordered authored pose triangles and independent source maps".into());
            }
            let weights=array(&bound["weights"])?;let joints=array(&bound["joint_indices"])?;
            let a=array(&fitted["vertices"])?;let z=array(&observed["vertices"])?;
            if [weights.len(),joints.len(),a.len(),z.len()].iter().any(|v|*v!=n){
                return Err("E_BINDING: complete actual signed combined skin and pose vertex incidence".into());
            }
            let sources=array(&maps[i]["faceSources"])?;
            if faces.len()!=sources.len(){return Err("E_INTEGRITY: actual combined seam source extent".into());}
            b.reserve(u64::try_from(n)?.checked_mul(448).ok_or("E_LIMIT: actual directed combined rig readback vertex storage")?)?;
            let mut seam=vec![BTreeMap::<usize,BTreeSet<usize>>::new();n];
            let offset=all.len();
            for (face,source) in faces.iter().zip(sources){
                let row=array(face)?;
                if row.len()!=3{return Err("E_BINDING: actual combined posed face incidence".into());}
                let src=count(&source["sourcePatchIndex"])?;let original=count(&source["sourceFace"])?;
                let ids=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
                for v in ids{
                    let owners=seam.get_mut(v).ok_or("E_INTEGRITY: actual combined pose vertex index")?;
                    b.charge(32,c)?;b.reserve(120)?;
                    owners.entry(src).or_default().insert(original);
                }
                b.reserve(64)?;
                all_faces.push(ids.map(|v|offset+v));
            }
            let observed_seams=observed["seamVertices"].as_object().ok_or("E_BINDING: actual source-side welded pose checks")?;
            if observed_seams.len()!=seam.iter().filter(|v|v.len()>=2).count(){
                return Ok(unresolved("unresolved-incomplete-independent-combined-posed-seam-observations"));
            }
            let mut emitted=Vec::new();emitted.try_reserve_exact(n)?;
            let original=&part["sourceAuthority"]["rationalRefinement"];
            for k in 0..n{
                let display=tuple::<3>(&vertices[k])?;
                let rest_vertex=if original.is_null(){display.map(Range::exact)}else{
                    let exact=array(&original["exactVertices"])?.get(k).ok_or("E_INTEGRITY: actual rational rest vertex authority")?;
                    let (_,enclosure)=RationalVertex::read(exact,b,c)?.presentation(b,c)?;
                    std::array::from_fn(|axis|Range::interval(enclosure[axis][0].min(display[axis]),enclosure[axis][1].max(display[axis])))
                };
                let (fit_position,posed)=b.with_live_scope(|b|->Result<_>{
                    Ok((pose_vertex(rest_vertex,&joints[k],&weights[k],&poses[0],maximum,unity,b,c)?,
                        pose_vertex(rest_vertex,&joints[k],&weights[k],&poses[1],maximum,unity,b,c)?))
                })?;
                if !compare(fit_position,&a[k],max_error,&mut worst)?||!compare(posed,&z[k],max_error,&mut heldout_worst)?{
                    return Ok(unresolved("unresolved-combined-rig-has-unsupported-or-conflicting-posed-vertex"));
                }
                if seam[k].len()>=2{
                    let Some(seam_rows)=observed_seams.get(&k.to_string()).and_then(Value::as_array).filter(|v|v.len()==seam[k].len())else{
                        return Ok(unresolved("unresolved-incomplete-independent-combined-posed-seam-observations"));
                    };
                    let mut owners=BTreeSet::new();
                    let mut common=measured_bounds(&z[k])?;
                    for sample in seam_rows{
                        b.charge(64,c)?;b.reserve(80)?;
                        let patch=count(&sample["sourcePatchIndex"])?;
                        let face=count(&sample["sourceFace"])?;
                        if !owners.insert(patch)||!seam[k].get(&patch).is_some_and(|v|v.contains(&face))||
                            !compare(posed,sample,max_error,&mut heldout_worst)?{
                            return Ok(unresolved("unresolved-independent-posed-seam-source-side-conflict"));
                        }
                        let next=measured_bounds(sample)?;
                        for axis in 0..3{
                            if !common[axis].defined||!next[axis].defined{
                                return Ok(unresolved("unresolved-independent-posed-seam-source-side-conflict"));
                            }
                            common[axis]=Range::interval(common[axis].low.max(next[axis].low),common[axis].high.min(next[axis].high));
                            if !common[axis].defined{
                                return Ok(unresolved("unresolved-independent-posed-seam-source-side-conflict"));
                            }
                        }
                        seam_checks+=1;
                    }
                }
                let point:Point=posed.map(|v|(v.low*0.5+v.high*0.5).clamp(v.low,v.high));
                emitted.push(point);all.push(posed);
            }
            if maps[i]["nativeOpenBoundaryEdges"].as_array().is_some_and(Vec::is_empty){
                let oriented=b.with_live_scope(|b|{
                    b.reserve(u64::try_from(faces.len())?.checked_mul(96).ok_or("E_LIMIT: reopened closed posed body triangles")?)?;
                    let triangles=all_faces[all_faces.len()-faces.len()..].iter()
                        .map(|&f|f.map(|v|emitted[v-offset])).collect::<Vec<_>>();
                    crate::native_geometry::shell_orientation(&triangles,b,c)
                })?;
                if oriented!=std::cmp::Ordering::Greater{return Ok(unresolved("unresolved-combined-posed-closed-shell-orientation"));}
            }
            b.reserve(crate::native_program::value_bytes(&part["triangles"],b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            output.push(json!({"id":part["id"],"vertices":emitted,"triangles":part["triangles"]}));
        }
        let mut remaining=max_pairs;
        if seam_checks==0||!crate::owned_mechanics::verify_directed_shell_cell(&all,&all_faces,max_pairs,&mut remaining,b,c)?{
            return Ok(unresolved("unresolved-combined-posed-body-directed-shell"));
        }
        Ok(json!({"schema":"asterion.character-verified-combined-body-pose/1","state":"retained-combined-rig-replayed-and-independently-measured",
            "nativePosedBody":{"frame":rest["frame"],"units":"m","space":"world","deformation":"final","components":output},
            "actualOriginalSourceSideSeamChecks":seam_checks,"actualDirectedShellPairsChecked":max_pairs-remaining,
            "originalRestGeometryDigest":geometry,"registeredPoseSha256":held_pose["registeredPoseSha256"],
            "actualFitCoordinateErrorUpperMetres":worst,"actualHeldoutCoordinateErrorUpperMetres":heldout_worst,
            "fitEvidenceRoot":fit["evidenceRoot"],"heldoutEvidenceRoot":heldout["evidenceRoot"],
            "retainedRigReplayedWithoutRefitting":true,"heldoutUsedForFitting":false,
            "poseLaw":"retained-linear-blend-actual-native-joint-transforms",
            "materialOrFuturePoseCoverageCertified":false,"canonicalMutation":false}))
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_combined_skin_refuses_unobserved_inferred_vertex_or_missing_seam_side(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<30);
        let rest_pose="a".repeat(64);let cfg="b".repeat(64);let target="c".repeat(64);
        let points=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
        let faces=[[0,1,2],[1,0,3]];
        let joint=|z:f64|json!({"id":"root","parent":null,"translation":[0.,0.,z],"rotation":[0.,0.,0.,1.],"scale":[1.,1.,1.]});
        let native=json!({"frame":"world","units":"m","characterForm":"form","components":[
            {"id":"seam","vertices":points,"triangles":faces}]});
        let assembly=json!({"nativeBody":native,"sourceMaps":[{"component":"seam","nativeOpenBoundaryEdges":[[0,2],[2,1],[1,3],[3,0]],
            "faceSources":[{"sourcePatchIndex":0,"sourceFace":0},{"sourcePatchIndex":1,"sourceFace":0}]}]});
        let geometry=super::super::super::body_rig::body_geometry_digest(&assembly["nativeBody"],&mut b,&cancel).unwrap();
        let digest=|domain:&str,v:&Value,b:&mut Budget|super::super::super::body_rig::digest(domain,v,b,&cancel).unwrap();
        let measurement=|point:Point,z:f64|json!({"state":"observed-registered-metric","position":[point[0],point[1],point[2]+z],
            "maximumPositionErrorMetres":0.00001});
        let observed_pose=|z:f64,b:&mut Budget|{
            let joints=json!([joint(z)]);
            let pose_pin=digest("K01-measured-body-alternate-local-pose/v1",&joints,b);
            let observed=points.map(|v|measurement(v,z));
            json!({"registeredPoseSha256":pose_pin,"joints":joints,"components":[{"component":"seam","triangles":faces,"vertices":observed}]})
        };
        let mut rig=assembly["nativeBody"].clone();
        rig["space"]=json!("rig-bind-world");rig["matrixConvention"]=json!("row-major");rig["restPoseSha256"]=json!(rest_pose);
        rig["joints"]=json!([joint(0.)]);
        rig["inverse_bind_matrices"]=json!([[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]]);
        rig["components"][0]["weights"]=json!([[1.],[1.],[1.],[1.]]);
        rig["components"][0]["joint_indices"]=json!([[0],[0],[0],[0]]);
        let signed=|root:&str,work:&str,media:&str|json!({"evidenceRoot":root,"sourceWork":work,"sourceMediaSha256":media,
            "captureLineage":[work],"registeredRestPoseSha256":rest_pose,"registeredTargetStateSha256":target,
            "characterForm":"form","component":"body","frame":"world","units":"m","bareConfigurationSha256":cfg,
            "attachedRestGeometryDigest":geometry});
        let mut fit=signed("rig-fit","rig-fit-work",&"d".repeat(64));
        fit["schema"]=json!("asterion.character-retained-combined-body-rig-fit/1");
        fit["partition"]=json!("fit");fit["heldoutUsedForFitting"]=json!(false);
        fit["nativeRiggedBody"]=rig;fit["observedFitPose"]=observed_pose(0.25,&mut b);
        let mut heldout=signed("rig-withheld","rig-withheld-work",&"e".repeat(64));
        heldout["schema"]=json!("asterion.character-observed-combined-body-pose/1");
        heldout["partition"]=json!("heldout");heldout["epistemic"]=json!("measured-metric-native-correspondence");
        heldout["observedHeldoutPose"]=observed_pose(0.5,&mut b);
        let side=|vertex:usize,patch:usize|{
            let mut observed=measurement(points[vertex],0.5);
            observed["sourceFace"]=json!(0);observed["sourcePatchIndex"]=json!(patch);observed
        };
        heldout["observedHeldoutPose"]["components"][0]["seamVertices"]=json!({
            "0":[side(0,0),side(0,1)],"1":[side(1,0),side(1,1)]});
        let fit_pin=digest("K01-retained-combined-rig-fit/v1",&fit,&mut b);
        let held_pin=|v:&Value,b:&mut Budget|digest("K01-independent-combined-posed-original/v1",v,b);
        let skin=json!({"maximumVertices":16,"maximumFaces":32,"maximumJoints":2,"maximumInfluences":2,
            "maximumComponents":4,"maximumPoses":3,"maximumIterations":64,"maximumPairChecks":128,"maximumPolarIterations":32,
            "minimumEdgeLength":0.0001,"minimumDoubleArea":0.0001,"minimumScale":0.1,"maximumScale":2.,
            "weightTolerance":1e-8,"quaternionTolerance":1e-8,"matrixTolerance":1e-8,"inverseTolerance":1e-12,
            "polarTolerance":1e-10,"solverTolerance":1e-10,"minimumEdgeRatio":0.8,"maximumEdgeRatio":1.2,
            "minimumAreaRatio":0.8,"maximumAreaRatio":1.2,"maximumDualLinearDifference":0.0001});
        let mut grant=json!({"evidenceRoot":"original-rest-body","registeredPoseSha256":rest_pose,
            "registeredTargetStateSha256":target,"characterForm":"form","bareConfigurationSha256":cfg,"component":"body",
            "rigPoseReadback":{"schema":"asterion.character-separately-enrolled-combined-rig-pose-policy/1",
                "maximumCoordinateErrorMetres":0.001,"maximumPosePairs":128,"skinPolicy":skin,
                "fit":{"evidenceRoot":fit["evidenceRoot"],"sourceMediaSha256":fit["sourceMediaSha256"],"recordDigest":fit_pin},
                "heldout":{"evidenceRoot":heldout["evidenceRoot"],"sourceMediaSha256":heldout["sourceMediaSha256"],
                    "recordDigest":held_pin(&heldout,&mut b)}}});
        let mut req=json!({"frame":"world","retainedBodyAttachment":{"rigPoseReadback":{"fit":fit,"heldout":heldout}}});
        let result=verify(&assembly,&req,&grant,&mut b,&cancel).unwrap();
        assert_eq!(result["state"],"retained-combined-rig-replayed-and-independently-measured");
        assert_eq!(result["actualOriginalSourceSideSeamChecks"],4);
        assert_eq!(result["nativePosedBody"]["components"][0]["vertices"][3],json!([0.,0.,1.5]));
        let mut bad=heldout.clone();
        bad["observedHeldoutPose"]["components"][0]["vertices"][3]=Value::Null;
        grant["rigPoseReadback"]["heldout"]["recordDigest"]=json!(held_pin(&bad,&mut b));
        req["retainedBodyAttachment"]["rigPoseReadback"]["heldout"]=bad;
        let result=verify(&assembly,&req,&grant,&mut b,&cancel).unwrap();
        assert!(result["nativePosedBody"].is_null());
        assert_eq!(result["state"],"unresolved-combined-rig-has-unsupported-or-conflicting-posed-vertex");
        let mut reprojected=heldout.clone();
        reprojected["observedHeldoutPose"]["components"][0]["seamVertices"]["0"][1]["position"][2]=json!(0.5004);
        grant["rigPoseReadback"]["heldout"]["recordDigest"]=json!(held_pin(&reprojected,&mut b));
        req["retainedBodyAttachment"]["rigPoseReadback"]["heldout"]=reprojected;
        let result=verify(&assembly,&req,&grant,&mut b,&cancel).unwrap();
        assert_eq!(result["state"],"unresolved-independent-posed-seam-source-side-conflict");
        heldout["observedHeldoutPose"]["components"][0]["seamVertices"]["0"][1]["sourcePatchIndex"]=json!(0);
        grant["rigPoseReadback"]["heldout"]["recordDigest"]=json!(held_pin(&heldout,&mut b));
        req["retainedBodyAttachment"]["rigPoseReadback"]["heldout"]=heldout;
        let result=verify(&assembly,&req,&grant,&mut b,&cancel).unwrap();
        assert!(result["nativePosedBody"].is_null());
        assert_eq!(result["state"],"unresolved-independent-posed-seam-source-side-conflict");
    }
}
