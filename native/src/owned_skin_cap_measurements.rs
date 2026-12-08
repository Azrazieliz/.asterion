//! Held-out cap interior correspondences carried by original registered pose
//! evidence. Resolve the material point from decoded topology, never a face
//! index, an export receipt or the cap constructor.
use super::{array,number,positive,vector,Point,Budget,Result,Value};
use crate::{native_geometry::exact_triangle_weights,owned_mechanics::interval::Range};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

pub(super) const SCHEMA:&str="asterion.registered-trim-cap-interior-pose/1";
pub(super) fn observe(component:&Value,pose:&Value,source_faces:&[[Point;3]],posed_faces:&[[Point;3]],
    cap_faces:&[usize],face_labels:&[Value],required:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let mut matched=BTreeSet::<(&str,&str)>::new();
    let mut materials=BTreeSet::<[u64;3]>::new();
    let mut measured_labels=BTreeSet::new();
    let mut reports=Vec::new();
    let mut maximum=0f64;
    let mut probes=0u64;
    for original in array(&pose["evidence"])?{
        b.charge(16,c)?;
        if original["schema"]!=SCHEMA||original["component"]!=component["id"]{continue;}
        let source=original["sourceSha256"].as_str().filter(|v|v.len()==64&&v.bytes().all(|n|n.is_ascii_digit()||(b'a'..=b'f').contains(&n)))
            .ok_or("E_EVIDENCE: exact registered trim cap original content digest")?;
        if original["pose"]!=pose["id"]||original["coordinateFrame"]!="component-local-metric"
            ||original["registration"]!="independent-metric-observation"{
            return Err("E_EVIDENCE: cap interior observation is not bound to the exact held-out pose and coordinate frame".into());
        }
        let rows=array(&original["samples"])?;
        if !(1..=1024).contains(&rows.len())||reports.len().checked_add(rows.len()).is_none_or(|n|n>4096){
            return Err("E_LIMIT: actual registered cap interior observation extent".into());
        }
        for row in rows{
            b.charge(256,c)?;b.reserve(2048)?;
            let id=row["id"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_EVIDENCE: persistent original cap sample identity")?;
            let role=row["faceLabel"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_BINDING: original cap sample needs its labeled material region")?;
            if !matched.insert((source,id)){return Err("E_EVIDENCE: duplicate original cap interior measurement".into());}
            let bind=vector::<3>(&row["bindPointMeters"])?;
            let bits=bind.map(|v|if v==0.{0}else{v.to_bits()});
            if !materials.insert(bits){return Err("E_EVIDENCE: repeated bind point cannot act as independent cap interior coverage".into());}
            let observed=vector::<3>(&row["measuredPointMeters"])?;
            let uncertainty=number(&row["registrationRadiusMeters"])?;
            let limit=positive(&row["maximumTotalErrorMeters"])?;
            if uncertainty<0.||uncertainty>=limit{return Err("E_EVIDENCE: cap registration uncertainty exhausts the admitted residual".into());}
            let mut found=None;
            for &face in cap_faces{
                b.charge(32,c)?;
                if face_labels[face]!=role{continue;}
                let tri=source_faces[face];
                if (0..3).any(|axis|bind[axis]<tri.iter().map(|p|p[axis]).fold(f64::INFINITY,f64::min)
                    ||bind[axis]>tri.iter().map(|p|p[axis]).fold(f64::NEG_INFINITY,f64::max)){continue;}
                probes=probes.checked_add(1).ok_or("E_LIMIT: original interior exact cap probes")?;
                if let Some(weights)=exact_triangle_weights(bind,tri,b,c)?{
                    if weights.iter().any(|w|w[0]<=0.)||found.replace((face,weights)).is_some(){
                        return Err("E_EVIDENCE: original cap measurement must resolve to one strict interior of decoded material".into());
                    }
                }
            }
            let (face,weights)=found.ok_or("E_EVIDENCE: original held-out material point does not lie on an actual decoded cap face")?;
            let mut l1=Range::exact(0.);
            let mut prediction=[[0.;2];3];
            for axis in 0..3{
                let coordinate=(0..3).fold(Range::exact(0.),|value,vertex|
                    value.add(Range::interval(weights[vertex][0],weights[vertex][1])
                        .mul(Range::exact(posed_faces[face][vertex][axis]))));
                let error=coordinate.sub(Range::exact(observed[axis]));
                if !error.defined{return Err("E_EXPORT: bounded decoded cap interior mismatch required".into());}
                prediction[axis]=[coordinate.low,coordinate.high];
                l1=l1.add(Range::exact(error.low.abs().max(error.high.abs())));
            }
            // L1 conservatively upper-bounds measured Euclidean residual.
            // Account for independent registration error without fitting to
            // these samples or allowing averaging to hide a failed sample.
            let total=l1.add(Range::exact(uncertainty));
            if !total.defined||total.high>limit{
                return Err("E_EXPORT: actual decoded cap interior misses a held-out registered posed sample".into());
            }
            maximum=maximum.max(total.high);measured_labels.insert(role);
            reports.push(json!({"id":id,"originalSha256":source,"faceLabel":role,"actualDecodedFace":face,
                "bindPointMeters":bind,"evaluatedPredictionBoundsMeters":prediction,"maximumResidualIncludingRegistrationMeters":total.high}));
        }
    }
    if required.iter().any(|label|!label.as_str().is_some_and(|label|measured_labels.contains(label))){
        return Err("E_EVIDENCE: missing required held-out interior measurements for a selected cap role".into());
    }
    if reports.is_empty(){return Ok(None);}
    Ok(Some(json!({"state":"independently-compared-measured-cap-interior","sampleCount":reports.len(),
        "maximumResidualIncludingRegistrationMeters":maximum,"exactMaterialIncidenceProbes":probes,
        "usedForFitting":false,"unsampledSurfaceAndBetweenPoseAgreementProved":false,"samples":reports})))
}
