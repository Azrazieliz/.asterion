//! Measured alternate-pose correspondence on a retained Character body.
//! An inferred chart follows only its actual measured seam, never a guessed
//! interior rig. Independent observations are not used to fit either source.
use super::{count,positive,tuple,weighted_source,exact_seam,Piece,Point,Range};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

type Box3=[Range;3];
type Face=[Box3;3];
fn array(v:&Value)->Result<&[Value]>{v.as_array().map(Vec::as_slice).ok_or("E_BINDING: attached body pose array incidence".into())}
fn indices(v:&Value)->Result<[usize;3]>{
    let r=array(v)?;
    if r.len()!=3{return Err("E_BINDING: exact oriented measured body triangle".into());}
    Ok([count(&r[0])?,count(&r[1])?,count(&r[2])?])
}
fn edge(a:usize,z:usize)->[usize;2]{if a<z{[a,z]}else{[z,a]}}
fn complete<T>(row:[Option<T>;3])->Option<[T;3]>{let [a,z,q]=row;Some([a?,z?,q?])}
fn nondegenerate(points:Face)->bool{
    let a:[Range;3]=std::array::from_fn(|k|points[1][k].sub(points[0][k]));
    let z:[Range;3]=std::array::from_fn(|k|points[2][k].sub(points[0][k]));
    (0..3).any(|k|{let i=(k+1)%3;let j=(k+2)%3;let area=a[i].mul(z[j]).sub(a[j].mul(z[i]));
        area.defined&&(area.low>0.||area.high<0.)})
}
fn union_intersection(a:Box3,z:Box3)->Option<Box3>{
    let overlap:[Range;3]=std::array::from_fn(|k|Range::interval(a[k].low.max(z[k].low),a[k].high.min(z[k].high)));
    overlap.iter().all(|v|v.defined).then_some(overlap)
}
pub(super) struct Observation<'a>{
    root:&'a Value,pose:&'a Value,media:&'a Value,
    faces:BTreeSet<(usize,usize)>,
    boundary_vertices:BTreeMap<(usize,usize),Option<Box3>>,
    measured_edges:BTreeSet<(usize,[usize;2])>,
}
impl<'a> Observation<'a>{
    pub(super) fn read(record:&'a Value,grant:&'a Value,request:&Value,rest:&Value,pieces:&[Piece],assembled:&Value,
        b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let permit=&grant["poseObservation"];
        let _=super::super::digest_pin(&record["sourceMediaSha256"])?;
        let _=super::super::digest_pin(&record["registeredPoseSha256"])?;
        let key=|v:&Value|v.as_str().is_some_and(|s|!s.is_empty()&&s.len()<=256);
        if permit["schema"]!="asterion.character-attached-body-pose-policy/1"||
            record["schema"]!="asterion.character-attached-body-measured-pose/1"||
            record["partition"]!="heldout"||record["epistemic"]!="measured-metric-native-correspondence"||
            !key(&record["evidenceRoot"])||record["evidenceRoot"]==grant["evidenceRoot"]||
            record["evidenceRoot"]!=permit["evidenceRoot"]||record["sourceMediaSha256"]!=permit["sourceMediaSha256"]||
            record["registeredPoseSha256"]!=permit["registeredPoseSha256"]||record["registeredPoseSha256"]==grant["registeredPoseSha256"]||
            record["registeredRestPoseSha256"]!=grant["registeredPoseSha256"]||record["restCandidateDigest"]!=grant["candidateDigest"]||
            record["bareConfigurationSha256"]!=grant["bareConfigurationSha256"]||record["characterForm"]!=grant["characterForm"]||
            record["component"]!=grant["component"]||record["frame"]!=request["frame"]||record["units"]!="m"||
            !key(&record["sourceWork"])||!key(&record["captureLineage"])||
            super::super::body_rig::digest("K01-attached-body-heldout-pose/v1",record,b,c)?
                !=permit["observationDigest"].as_str().ok_or("E_SCOPE: exact attached alternate-pose digest")?{
            return Err("E_SCOPE: independent exact same-form alternate-pose evidence for this retained rest body".into());
        }
        // Do not admit a re-labeled source already used to complete or
        // validate this patch, even when it has a new evidence root.
        let pose_lineage=record["captureLineage"].as_str().ok_or("E_EVIDENCE: exact alternate pose capture lineage")?;
        let original_inputs=request["vertices"].as_array().into_iter().flatten()
            .chain(["occlusionCapture","shapeReference"].into_iter().filter_map(|key|request.get(key)).filter(|v|!v.is_null()))
            .chain(super::prior_completion_captures(request));
        for acquisition in original_inputs{
            b.charge(32,c)?;
            if ["evidenceRoot","sourceWork","sourceMediaSha256"].iter()
                .any(|k|!acquisition[*k].is_null()&&acquisition[*k]==record[*k])||
                acquisition["evidence"]==record["evidenceRoot"]{
                return Err("E_EVIDENCE: alternate pose reuses a hidden patch reconstruction observation".into());
            }
            if let Some(lineage)=acquisition.get("captureLineage").filter(|v|!v.is_null()){
                // Metric and occlusion records carry arrays of ancestor pins.
                // Comparing the array to a string would miss all shared roots.
                let lineage=lineage.as_array().ok_or("E_EVIDENCE: source capture lineage must contain actual ancestor pins")?;
                for original in lineage{
                    let original=original.as_str().ok_or("E_EVIDENCE: invalid source capture ancestor pin")?;
                    b.charge(u64::try_from(original.len().min(pose_lineage.len()))?+32,c)?;
                    if original==pose_lineage{
                        return Err("E_EVIDENCE: alternate pose reuses a hidden patch capture ancestor".into());
                    }
                }
            }
        }
        let max_error=positive(&permit["maximumPositionErrorMetres"])?;
        let original=array(&rest["components"])?;let charts=array(&record["components"])?;
        let extras=pieces.len().checked_sub(original.len()).ok_or("E_LIMIT: retained measured charts plus inferred patch")?;
        if charts.len()!=original.len()||extras==0||pieces.iter().skip(original.len()).any(|p|
            !matches!(p.family,"inferred-hidden-patch"|"independently-measured-registration-collar")){
            return Err("E_BINDING: alternate pose must keep original measured component incidence".into());
        }
        b.reserve(u64::try_from(charts.len())?.checked_mul(64).ok_or("E_LIMIT: alternate measured source chart storage")?)?;
        let mut positions=Vec::new();
        positions.try_reserve_exact(charts.len())?;
        for (part,observed) in original.iter().zip(charts){
            let rows=array(&observed["vertices"])?;
            if observed["component"]!=part["id"]||observed["triangles"]!=part["triangles"]||rows.len()!=array(&part["vertices"])?.len(){
                return Err("E_BINDING: alternate pose changed stable original component, vertex or oriented face addresses".into());
            }
            b.reserve(u64::try_from(rows.len())?.checked_mul(112).and_then(|v|v.checked_add(128))
                .ok_or("E_LIMIT: measured alternate-pose vertex enclosures")?)?;
            let mut observed_positions=Vec::new();
            observed_positions.try_reserve_exact(rows.len())?;
            for vertex in rows{
                b.charge(48,c)?;
                if vertex.is_null(){observed_positions.push(None);continue;}
                let error=positive(&vertex["maximumPositionErrorMetres"])?;
                if vertex["state"]!="observed-registered-metric"||error>max_error{
                    return Err("E_EVIDENCE: bounded independently observed alternate-pose vertex".into());
                }
                let point=tuple::<3>(&vertex["position"])?;
                let bounds=point.map(|v|Range::exact(v).add(Range::interval(-error,error)));
                if bounds.iter().any(|v|!v.defined){return Err("E_NUMERIC: alternate-pose evidence bound is not finite".into());}
                observed_positions.push(Some(bounds));
            }
            positions.push(observed_positions);
        }
        let mut result=Self{root:&record["evidenceRoot"],pose:&record["registeredPoseSha256"],media:&record["sourceMediaSha256"],
            faces:BTreeSet::new(),boundary_vertices:BTreeMap::new(),measured_edges:BTreeSet::new()};
        let components=array(&assembled["nativeBody"]["components"])?;
        let maps=array(&assembled["sourceMaps"])?;
        if components.len()!=maps.len(){return Err("E_INTEGRITY: alternate pose needs actual parallel stitched incidence".into());}
        for (part,(component,map)) in components.iter().zip(maps).enumerate(){
            let faces=array(&component["triangles"])?;let refs=array(&map["faceSources"])?;
            let corners=array(&component["vertices"])?;
            if faces.len()!=refs.len()||map["component"]!=component["id"]{
                return Err("E_INTEGRITY: actual oriented stitched face maps".into());
            }
            for (face,(triangle,source)) in faces.iter().zip(refs).enumerate(){
                b.charge(48,c)?;
                if source["sourceKind"]=="inferred-hidden-patch"||source["sourceKind"]==super::registration_collar::FAMILY{continue;}
                if source["sourceKind"]!="retained-measured-body"{return Err("E_INTEGRITY: actual measured alternate face scope".into());}
                let src=count(&source["sourcePatchIndex"])?;
                let original_face=count(&source["sourceFace"])?;
                let piece=pieces.get(src).filter(|p|p.family=="retained-measured-body")
                    .ok_or("E_INTEGRITY: original measured source to attached alternate face")?;
                let src_indices=*piece.faces.get(original_face).ok_or("E_INTEGRITY: original oriented measured face")?;
                let rows=positions.get(src).ok_or("E_INTEGRITY: alternate measured source positions")?;
                let Some(posed)=complete(src_indices.map(|k|rows[k]))else{continue;};
                if !nondegenerate(posed){continue;}
                let ids=indices(triangle)?;
                let src_points=src_indices.map(|v|piece.vertices[v]);
                let mut transported=[[Range::exact(0.);3];3];
                for (i,&id) in ids.iter().enumerate(){
                    let actual:Point=tuple(corners.get(id).ok_or("E_INTEGRITY: actual attached pose output corner")?)?;
                    let weights=exact_seam::source_corner_weights(actual,src_points,b,c)?
                        .ok_or("E_INTEGRITY: measured posed chart would leave its original affine incidence")?;
                    let values=weighted_source(weights.map(|[low,high]|Range::interval(low,high)),posed)?;
                    transported[i]=values.map(|[low,high]|Range::interval(low,high));
                }
                // Independent corners that disagree at a welded vertex
                // remain conflicted for every incident transported face.
                if !nondegenerate(transported){continue;}
                b.reserve(1024)?;
                for i in 0..3{
                    result.boundary_vertices.entry((part,ids[i])).and_modify(|previous|
                        *previous=previous.and_then(|prior|union_intersection(prior,transported[i])))
                        .or_insert(Some(transported[i]));
                    result.measured_edges.insert((part,edge(ids[i],ids[(i+1)%3])));
                }
                result.faces.insert((part,face));
            }
        }
        Ok(result)
    }
    pub(super) fn sample(&self,component:usize,face:usize,ids:[usize;3],coordinate:Point,child:[Range;3],inferred:bool)->Result<Value>{
        let mut used=[0;3];let mut len=0usize;
        for i in 0..3{if coordinate[i]>0.{used[len]=i;len+=1;}}
        let supported=if inferred{
            len==1||len==2&&self.measured_edges.contains(&(component,edge(ids[used[0]],ids[used[1]])))
        }else{self.faces.contains(&(component,face))};
        let unresolved=|state|json!({"state":state,"posedWorldPositionBoundsMetres":null,
            "registeredPoseSha256":self.pose,"sourceEvidenceRoot":self.root,"canonicalMutation":false});
        if !supported{return Ok(unresolved(if inferred{"unresolved-inferred-interior-or-unmeasured-seam-pose"}
            else{"unresolved-no-independently-measured-original-posed-face"}));}
        let mut corners=[[Range::exact(0.);3];3];
        for &i in &used[..len]{
            let Some(Some(observed))=self.boundary_vertices.get(&(component,ids[i]))else{
                return Ok(unresolved("unresolved-conflicting-or-unobserved-posed-seam-support"));
            };
            corners[i]=*observed;
        }
        Ok(json!({"state":if inferred{"inferred-locator-on-independently-measured-posed-seam"}
                else{"correspondence-on-independently-measured-posed-original-face"},
            "posedWorldPositionBoundsMetres":weighted_source(child,corners)?,"registeredPoseSha256":self.pose,
            "sourceEvidenceRoot":self.root,"sourceMediaSha256":self.media,
            "underlyingInferredAnatomyBecomesMeasured":false,"heldoutUsedForFitting":false,
            "unifiedRigBound":false,"canonicalMutation":false}))
    }
}
