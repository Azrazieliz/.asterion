//! Reopen a separately retained native element and its fitted body-joint mount
//! against an actual second paired Character pose. Never weld or ingest element
//! vertices into intrinsic body authority.
use super::{array,compare,count,independent,positive,scoped,shared_identity,identities,size,
    tuple,Box3,Matrix,Point,Range};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

fn pending(reason:&str)->Value{
    json!({"state":reason,"independentlyPlacedEquipment":null,"intrinsicBodyAuthorityUnchanged":true,
        "independentEquipmentAuthorityUnchanged":true,"continuousEquippedMotionVerified":false,"canonicalMutation":false})
}
fn m4(row:&Value)->Result<Matrix>{
    let rows=array(row)?;
    if rows.len()!=4{return Err("E_TYPE: complete row-major native element mounting transform".into());}
    let matrix=[tuple(&rows[0])?,tuple(&rows[1])?,tuple(&rows[2])?,tuple(&rows[3])?];
    if matrix[3]!=[0.,0.,0.,1.]{return Err("E_TYPE: affine native element mounting transform".into());}
    Ok(matrix)
}
fn proper(matrix:Matrix,tolerance:f64)->bool{
    let safe=|r:Range,reference:f64|{
        let d=r.sub(Range::exact(reference));d.defined&&d.low>=-tolerance&&d.high<=tolerance
    };
    let m=matrix.map(|row|row.map(Range::exact));
    for i in 0..3{for j in 0..3{
        let dot=(0..3).fold(Range::exact(0.),|dot,k|dot.add(m[i][k].mul(m[j][k])));
        if !safe(dot,if i==j{1.}else{0.}){return false;}
    }}
    let det=(0..3).fold(Range::exact(0.),|det,i|{
        let j=(i+1)%3;let k=(i+2)%3;
        det.add(m[0][i].mul(m[1][j].mul(m[2][k]).sub(m[1][k].mul(m[2][j]))))
    });
    safe(det,1.)
}
fn transform(matrix:Matrix,p:Box3)->Box3{
    std::array::from_fn(|i|(0..3).fold(Range::exact(matrix[i][3]),|a,k|
        a.add(Range::exact(matrix[i][k]).mul(p[k]))))
}
fn digest(domain:&str,v:&Value,b:&mut Budget,c:&AtomicBool)->Result<String>{
    super::super::super::body_rig::digest(domain,v,b,c)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify(request:&Value,grant:&Value,native_rig:&Value,poses:&[Vec<Matrix>],
    rest_geometry:&str,rest_source:&str,body_start:&[Box3],body_end:&[Box3],body_faces:&[[usize;3]],
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        let readback=&grant["rigPoseReadback"];
        let attachment=&request["retainedBodyAttachment"];
        let records=&attachment["rigPoseReadback"];
        let equipment=&records["carriedEquipment"];
        let local=&equipment["local"];let fit=&equipment["fit"];let heldout=&equipment["heldout"];
        let fit_body=&records["fit"];let heldout_body=&records["heldout"];let timed_body=&records["sweep"];
        let limits=&readback["carriedEquipment"];
        if poses.len()!=2||body_start.len()!=body_end.len()||body_start.is_empty(){
            return Err("E_INTEGRITY: exact reopened intrinsic body rig for carried equipment".into());
        }
        let element=&limits["elementIdentity"];
        if element.as_str().is_none_or(str::is_empty)||!matches!(limits["kind"].as_str(),Some("clothing"|"equipment"|"weapons")){
            return Err("E_SCOPE: original retained independent canonical equipment identity".into());
        }
        for (row,key,domain) in [
            (local,"equipmentGeometry","K01-independent-carried-equipment-geometry/v1"),
            (fit,"equipmentFit","K01-original-carried-equipment-fit/v1"),
            (heldout,"equipmentHeldout","K01-independent-carried-equipment-posed-original/v1"),
        ]{
            scoped(row,&readback[key],grant,request,rest_geometry,rest_source,domain,b,c)?;
            if row["elementIdentity"]!=*element||row["elementKind"]!=limits["kind"]{
                return Err("E_SCOPE: actual separate original asset and matching canonical equipment identity".into());
            }
            independent(row,request,attachment,b,c)?;
            b.with_live_scope(|b|{
                let own=identities(row,b,c)?;
                for prior in [local,fit,heldout,fit_body,heldout_body,timed_body]{
                    if std::ptr::eq(row,prior)||prior.is_null(){continue;}
                    if b.with_live_scope(|b|{
                        let ids=identities(prior,b,c)?;
                        shared_identity(&own,&ids,b,c)
                    })?{return Err("E_EVIDENCE: independent equipment geometry, fit and heldout must not reuse body or equipment original capture ancestry".into());}
                }
                Ok(())
            })?;
        }
        if local["schema"]!="asterion.character-retained-independent-carried-element/1"||local["partition"]!="geometry"||
            fit["schema"]!="asterion.character-retained-carried-element-mount/1"||fit["partition"]!="fit"||
            fit["heldoutUsedForFitting"]!=false||
            heldout["schema"]!="asterion.character-observed-carried-element-pose/1"||heldout["partition"]!="heldout"||
            heldout["epistemic"]!="measured-registered-equipment-geometry"{
            return Err("E_EVIDENCE: separately retained local equipment and actually measured original fit/heldout mount states".into());
        }
        let fit_pose=&fit_body["observedFitPose"]["registeredPoseSha256"];
        let held_pose=&heldout_body["observedHeldoutPose"]["registeredPoseSha256"];
        let source=&local["nativeLocalElement"];
        let source_digest=digest("K01-independent-carried-element-local-native-geometry/v1",source,b,c)?;
        let mount=&fit["retainedMount"];
        let mount_digest=digest("K01-combined-character-rig-native-element-mount/v1",mount,b,c)?;
        if fit["originalElementGeometryDigest"]!=source_digest||heldout["originalElementGeometryDigest"]!=source_digest||
            heldout["retainedMountDigest"]!=mount_digest||fit["registeredObservedBodyPoseSha256"]!=*fit_pose||
            heldout["registeredObservedBodyPoseSha256"]!=*held_pose||source["id"]!=*element||
            source["units"]!="m"||source["space"]!="element-local"||source["frame"].as_str().is_none_or(str::is_empty)||
            mount["localFrame"]!=source["frame"]||mount["worldFrame"]!=request["frame"]||mount["units"]!="m"||
            mount["matrixConvention"]!="row-major"||mount["schema"]!="asterion.character-retained-rigid-bind-state-mount/1"||
            ["joints","joint_indices","skin","weights","morphTargets","morph_targets"].iter().any(|k|!source[*k].is_null()){
            return Err("E_BINDING: exact unchanged local object, fitted proper mount and same independently posed intrinsic body".into());
        }
        let joint_id=mount["jointId"].as_str().filter(|v|!v.is_empty()).ok_or("E_RIG: stable actual equipment support joint identity")?;
        let mut joint=None;
        for (i,node) in array(&native_rig["joints"])?.iter().enumerate(){
            b.charge(32,c)?;
            if node["id"]==joint_id&&joint.replace(i).is_some(){
                return Err("E_RIG: ambiguous equipment body joint".into());
            }
        }
        let joint=joint.ok_or("E_BINDING: equipment mount joint is not in the actual retained articulated body")?;
        let mut supported=false;
        for part in array(&native_rig["components"])?{
            for (ids,weights) in array(&part["joint_indices"])?.iter().zip(array(&part["weights"])?){
                for (id,weight) in array(ids)?.iter().zip(array(weights)?){
                    b.charge(64,c)?;
                    if count(id)?==joint&&weight.as_f64().is_some_and(|v|v>0.){supported=true;break;}
                }
                if supported{break;}
            }
            if supported{break;}
        }
        if !supported{return Err("E_BINDING: equipment mount joint has no intrinsic native mesh influence".into());}
        let start=poses[0].get(joint).copied().ok_or("E_BINDING: actual fitted equipment joint transform")?;
        let end=poses[1].get(joint).copied().ok_or("E_BINDING: actual independently heldout equipment joint transform")?;
        let local_to_bind=m4(&mount["matrix"])?;
        let matrix_error=positive(&limits["maximumOrthogonalityError"])?;
        if matrix_error>1e-5||![local_to_bind,start,end].into_iter().all(|m|proper(m,matrix_error)){
            return Ok(pending("unresolved-carried-equipment-no-proper-rigid-mount-or-joint-motion"));
        }

        let positions=array(&source["vertices"])?;let triangles=array(&source["triangles"])?;
        let f=&fit["observedElementPose"];let h=&heldout["observedElementPose"];
        let a=array(&f["vertices"])?;let z=array(&h["vertices"])?;
        let n=positions.len();let max_pairs=size(&limits["maximumPairs"])?;
        if n<3||n>size(&limits["maximumVertices"])?.min(524288)||triangles.is_empty()||
            triangles.len()>size(&limits["maximumFaces"])?.min(1048576)||max_pairs>16_777_216||
            a.len()!=n||z.len()!=n||f["triangles"]!=source["triangles"]||h["triangles"]!=source["triangles"]{
            return Err("E_BINDING: complete bounded independent native element geometry and oriented actual pose incidence".into());
        }
        let maximum=positive(&limits["maximumCoordinateErrorMetres"])?;
        let mut points=[Vec::new(),Vec::new()];let mut displayed:[Vec<Point>;2]=[Vec::new(),Vec::new()];
        let body_n=body_start.len();
        b.reserve(u64::try_from(n)?.checked_mul(1120).and_then(|bytes|
            bytes.checked_add(u64::try_from(body_n).ok()?.checked_mul(192)?)).ok_or("E_LIMIT: retained equipment and two independent body worksets")?)?;
        for (bank,body) in points.iter_mut().zip([body_start,body_end]){
            bank.try_reserve_exact(body_n.checked_add(n).ok_or("E_LIMIT: actual equipped native positions")?)?;
            bank.extend_from_slice(body);
        }
        for vertices in &mut displayed{vertices.try_reserve_exact(n)?;}
        let mut worst=[0.,0.];
        let mut actual_change=false;
        for k in 0..n{
            b.charge(768,c)?;
            let p=tuple::<3>(&positions[k])?;
            let in_bind=transform(local_to_bind,p.map(Range::exact));
            let bounds=[transform(start,in_bind),transform(end,in_bind)];
            for (i,original) in [a,z].into_iter().enumerate(){
                if !compare(bounds[i],&original[k],maximum,&mut worst[i])?{
                    return Ok(pending("unresolved-carried-equipment-independent-original-does-not-match-mount"));
                }
                points[i].push(bounds[i]);
                displayed[i].push(bounds[i].map(|r|r.low*0.5+r.high*0.5));
            }
            actual_change|=(0..3).any(|axis|{
                let delta=bounds[1][axis].sub(bounds[0][axis]);
                delta.defined&&(delta.low>maximum||delta.high< -maximum)
            });
        }
        if !actual_change{return Ok(pending("unresolved-carried-equipment-no-independently-resolvable-movement"));}
        let total=body_faces.len().checked_add(triangles.len()).ok_or("E_LIMIT: exact equipped surface faces")?;
        b.reserve(u64::try_from(total)?.checked_mul(144).ok_or("E_LIMIT: original and equipped face incidence")?)?;
        let mut faces=Vec::new();faces.try_reserve_exact(total)?;
        faces.extend_from_slice(body_faces);
        let mut seen=std::collections::BTreeSet::new();
        for row in triangles{
            b.charge(192,c)?;
            let row=array(row)?;
            if row.len()!=3{return Err("E_BINDING: exact carried surface triangle incidence".into());}
            let ids=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
            let mut key=ids;key.sort_unstable();
            if key[0]==key[1]||key[1]==key[2]||key[2]>=n||!seen.insert(key){
                return Err("E_EVIDENCE: unique valid independent oriented equipment triangles".into());
            }
            faces.push(ids.map(|i|body_n+i));
        }
        let mut remaining=max_pairs;
        for points in &points{
            if !crate::owned_mechanics::verify_directed_shell_cell(points,&faces,max_pairs,&mut remaining,b,c)?{
                return Ok(pending("unresolved-carried-equipment-fit-or-heldout-surface-contact"));
            }
        }
        Ok(json!({"schema":"asterion.character-independently-checked-carried-equipment/1",
            "state":"retained-joint-carriage-replayed-and-independently-observed",
            "independentlyPlacedEquipment":{"id":element,"frame":request["frame"],"localFrame":source["frame"],"units":"m",
                "triangles":source["triangles"],"fit":{"registeredBodyPoseSha256":fit_pose,"vertices":displayed[0]},
                "heldout":{"registeredBodyPoseSha256":held_pose,"vertices":displayed[1]}},
            "nativeElementGeometryDigest":source_digest,"originalComponentEvidenceRoot":local["evidenceRoot"],
            "fittedMountDigest":mount_digest,"nativeJointId":joint_id,"actualMeasuredCoordinateErrorUpperMetres":worst,
            "actualDirectedCombinedSurfacePairsChecked":max_pairs-remaining,"surfaceNonintersectionVerifiedAtBothPoses":true,
            "continuousEquippedMotionVerified":false,"solidContainmentVerified":false,"intentionalContactVerified":false,
            "fitEvidenceRoot":fit["evidenceRoot"],"heldoutEvidenceRoot":heldout["evidenceRoot"],
            "intrinsicBodyAuthorityUnchanged":true,"independentEquipmentAuthorityUnchanged":true,
            "heldoutUsedForFitting":false,"receiverTrainingRequired":false,"canonicalMutation":false}))
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn separate_equipment_replays_the_child_joint_and_does_not_inherit_its_parent_rotation(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<30);
        let source=(0..4).map(|i|format!("{i:x}").repeat(64)).collect::<Vec<_>>();
        let opaque="a".repeat(64);let cfg="b".repeat(64);let state="c".repeat(64);
        let rest_geo="d".repeat(64);let rest_source="e".repeat(64);
        let local_points=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]];
        let tri=[[0,1,2]];
        let base=|i:usize,role:&str|json!({"evidenceRoot":format!("actual-{role}"),"sourceWork":format!("work-{role}"),
            "sourceMediaSha256":source[i],"captureLineage":[format!("ancestor-{role}")],
            "registeredRestPoseSha256":opaque,"registeredTargetStateSha256":state,"characterForm":"form","component":"body",
            "bareConfigurationSha256":cfg,"frame":"world","units":"m","attachedRestGeometryDigest":rest_geo,
            "attachedSourceCorrespondenceDigest":rest_source});
        let mut local=base(0,"local");
        local["schema"]=json!("asterion.character-retained-independent-carried-element/1");local["partition"]=json!("geometry");
        local["nativeLocalElement"]=json!({"id":"satchel","frame":"satchel-local","units":"m","space":"element-local",
            "vertices":local_points,"triangles":tri,"materials":[{"id":"retained-local-fibre"}]});
        let model=digest("K01-independent-carried-element-local-native-geometry/v1",&local["nativeLocalElement"],&mut b,&c).unwrap();
        let mut fit=base(1,"mount-fit");let mut heldout=base(2,"mount-heldout");
        for v in [&mut local,&mut fit,&mut heldout]{v["elementIdentity"]=json!("satchel");v["elementKind"]=json!("equipment");}
        fit["schema"]=json!("asterion.character-retained-carried-element-mount/1");fit["partition"]=json!("fit");
        fit["heldoutUsedForFitting"]=json!(false);
        fit["retainedMount"]=json!({"schema":"asterion.character-retained-rigid-bind-state-mount/1","jointId":"righthand",
            "localFrame":"satchel-local","worldFrame":"world","units":"m","matrixConvention":"row-major",
            "matrix":[[1.,0.,0.,3.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]});
        heldout["schema"]=json!("asterion.character-observed-carried-element-pose/1");heldout["partition"]=json!("heldout");
        heldout["epistemic"]=json!("measured-registered-equipment-geometry");
        heldout["retainedMountDigest"]=json!(digest("K01-combined-character-rig-native-element-mount/v1",&fit["retainedMount"],&mut b,&c).unwrap());
        for v in [&mut fit,&mut heldout]{v["originalElementGeometryDigest"]=json!(model);}
        let start_pose="6".repeat(64);let end_pose="7".repeat(64);
        fit["registeredObservedBodyPoseSha256"]=json!(start_pose);heldout["registeredObservedBodyPoseSha256"]=json!(end_pose);
        let obs=|p:Point|json!({"state":"observed-registered-metric","position":p,"maximumPositionErrorMetres":0.00001});
        fit["observedElementPose"]=json!({"vertices":local_points.map(|[x,y,z]|obs([x+3.,y,z+0.25])),"triangles":tri});
        heldout["observedElementPose"]=json!({"vertices":local_points.map(|[x,y,z]|obs([-y,x+3.,z+0.5])),"triangles":tri});
        let body_fit=json!({"observedFitPose":{"registeredPoseSha256":start_pose}});
        let body_heldout=json!({"observedHeldoutPose":{"registeredPoseSha256":end_pose}});
        let pin=|domain:&str,v:&Value,b:&mut Budget|json!({"evidenceRoot":v["evidenceRoot"],"sourceMediaSha256":v["sourceMediaSha256"],
            "recordDigest":digest(domain,v,b,&c).unwrap()});
        let mut grant=json!({"evidenceRoot":"original-intrinsic-body","registeredPoseSha256":opaque,"registeredTargetStateSha256":state,
            "characterForm":"form","component":"body","bareConfigurationSha256":cfg,
            "rigPoseReadback":{"equipmentGeometry":pin("K01-independent-carried-equipment-geometry/v1",&local,&mut b),
                "equipmentFit":pin("K01-original-carried-equipment-fit/v1",&fit,&mut b),
                "equipmentHeldout":pin("K01-independent-carried-equipment-posed-original/v1",&heldout,&mut b),
                "carriedEquipment":{"elementIdentity":"satchel","kind":"equipment","maximumVertices":24,"maximumFaces":24,"maximumPairs":64,
                    "maximumCoordinateErrorMetres":0.001,"maximumOrthogonalityError":1e-8}}});
        let mut req=json!({"frame":"world","retainedBodyAttachment":{"rigPoseReadback":{"fit":body_fit,"heldout":body_heldout,
            "carriedEquipment":{"local":local,"fit":fit,"heldout":heldout}}}});
        let q=std::f64::consts::FRAC_1_SQRT_2;
        let joint=|name:&str,parent:Value,t:Point,r:[f64;4]|json!({"id":name,"parent":parent,"translation":t,"rotation":r,"scale":[1.,1.,1.]});
        let root=|z:f64|joint("root",Value::Null,[0.,0.,z],[0.,0.,0.,1.]);
        let hand=|r:[f64;4]|joint("righthand",json!(0),[0.,0.,0.],r);
        let rest_hand=hand([0.,0.,0.,1.]);
        let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
        let rig=json!({"matrixConvention":"row-major","joints":[root(0.),rest_hand],"inverse_bind_matrices":[identity,identity],
            "components":[{"joint_indices":[[1],[0],[0]],"weights":[[1.],[1.],[1.]]}]});
        let skin=json!({"maximumVertices":16,"maximumFaces":32,"maximumJoints":2,"maximumInfluences":2,
            "maximumComponents":4,"maximumPoses":3,"maximumIterations":64,"maximumPairChecks":128,"maximumPolarIterations":32,
            "minimumEdgeLength":0.0001,"minimumDoubleArea":0.0001,"minimumScale":0.1,"maximumScale":2.,
            "weightTolerance":1e-8,"quaternionTolerance":1e-8,"matrixTolerance":1e-8,"inverseTolerance":1e-12,
            "polarTolerance":1e-10,"solverTolerance":1e-10,"minimumEdgeRatio":0.8,"maximumEdgeRatio":1.2,
            "minimumAreaRatio":0.8,"maximumAreaRatio":1.2,"maximumDualLinearDifference":0.0001});
        let poses=crate::owned_skin::retained_skin_transform_bank(&rig,&[json!({"joints":[root(0.25),rest_hand]}),
            json!({"joints":[root(0.5),hand([0.,0.,q,q])]})],&skin,&mut b,&c).unwrap();
        let body_a=local_points.map(|[x,y,z]|[x,y,z+0.25].map(Range::exact));
        let body_z=local_points.map(|[x,y,z]|[x,y,z+0.5].map(Range::exact));
        let read=|req:&Value,grant:&Value,b:&mut Budget|verify(req,grant,&rig,&poses,&rest_geo,&rest_source,&body_a,&body_z,&tri,b,&c);
        let result=read(&req,&grant,&mut b).unwrap();
        assert_eq!(result["state"],"retained-joint-carriage-replayed-and-independently-observed");
        assert_eq!(result["continuousEquippedMotionVerified"],false);
        let p=&result["independentlyPlacedEquipment"]["heldout"]["vertices"][0];
        assert!((p[1].as_f64().unwrap()-3.).abs()<1e-9);
        let mut contradicted=heldout.clone();
        contradicted["observedElementPose"]["vertices"][0]["position"][1]=json!(2.9);
        grant["rigPoseReadback"]["equipmentHeldout"]=pin("K01-independent-carried-equipment-posed-original/v1",&contradicted,&mut b);
        req["retainedBodyAttachment"]["rigPoseReadback"]["carriedEquipment"]["heldout"]=contradicted;
        assert_eq!(read(&req,&grant,&mut b).unwrap()["state"],"unresolved-carried-equipment-independent-original-does-not-match-mount");
    }
}
