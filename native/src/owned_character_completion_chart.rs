//! Reparameterize an actual observed metric Character differential through
//! independently known chart incidence. Synthetic seams and chart gaps do
//! not become a reference shape.
use super::{count,positive,tuple,Budget,Result,Value};
use crate::{native_geometry::{exact_triangle_weights,orientation_2d,Bvh},owned_mechanics::interval::Range};
use serde_json::json;
use std::{cmp::Ordering,collections::BTreeSet,sync::atomic::AtomicBool};
type Point=[f64;3];

fn chart(v:&Value)->Result<Point>{let [a,z]=tuple::<2>(v)?;Ok([a,z,0.])}
fn exact_faces(rows:&[Value],vertices:&[Point],b:&mut Budget,c:&AtomicBool)->Result<Vec<[usize;3]>>{
    let mut result=Vec::new();result.try_reserve_exact(rows.len())?;
    let mut found=BTreeSet::new();
    for row in rows{
        b.charge(96,c)?;
        let ids=row.as_array().filter(|v|v.len()==3).ok_or("E_BINDING: exact differential chart face incidence")?;
        let index=|i:usize|->Result<usize>{Ok(usize::try_from(ids[i].as_u64().ok_or("E_BINDING: actual chart vertex index")?)?)};
        let indices=[index(0)?,index(1)?,index(2)?];
        let mut key=indices;key.sort_unstable();
        if key[0]==key[1]||key[1]==key[2]||key[2]>=vertices.len()||!found.insert(key)
            ||orientation_2d(indices.map(|i|[vertices[i][0],vertices[i][1]]),b,c)?==Ordering::Equal{
            return Err("E_EVIDENCE: exact nondegenerate independently scoped chart faces".into());
        }
        result.push(indices);
    }
    Ok(result)
}
fn reparameterized_point(weights:[[f64;2];3],points:[Point;3])->[Range;3]{
    std::array::from_fn(|axis|(0..3).fold(Range::exact(0.),|before,i|before.add(
        Range::interval(weights[i][0],weights[i][1]).mul(Range::exact(points[i][axis])))))
}
#[derive(Clone,Copy)]
struct Enclosure{hull:[Range;3],common:[Range;3]}
fn combined(a:Enclosure,z:[Range;3],limit:f64)->Result<Enclosure>{
    let hull=std::array::from_fn(|k|Range::interval(a.hull[k].low.min(z[k].low),a.hull[k].high.max(z[k].high)));
    let common=std::array::from_fn(|k|Range::interval(a.common[k].low.max(z[k].low),a.common[k].high.min(z[k].high)));
    if (0..3).any(|k|!common[k].defined||!z[k].defined||
        !hull[k].defined||Range::exact(hull[k].high).sub(Range::exact(hull[k].low)).high>limit){
        return Err("E_UNIDENTIFIED: actual reference donors disagree on the transported differential point".into());
    }
    Ok(Enclosure{hull,common})
}

pub(super) fn project(source:&Value,target:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Point>,Value)>{
    if policy["schema"]!="asterion.character-reference-chart-refinement-policy/1"||
        policy["chartIdentity"].as_str().is_none_or(|v|v.is_empty())||
        source["chartIdentity"]!=policy["chartIdentity"]||target["chartIdentity"]!=policy["chartIdentity"]{
        return Err("E_BINDING: reparameterization requires the exact same enrolled source and target chart identity".into());
    }
    let limit=positive(policy,"maximumMetricProjectionUncertaintyMetres")?;
    let search=count(policy,"maximumCandidatePairs")?;
    let required=|owner:&Value,key:&str|owner.get(key).is_some_and(|v|v.as_array().is_some_and(|v|!v.is_empty()));
    if !required(source,"vertices")||!required(source,"faces")||!required(target,"vertices")||!required(target,"faces"){
        return Err("E_EVIDENCE: actual nonempty observed and target chart domains".into());
    }
    let source_vertices=super::rows(source,"vertices")?;
    let faces=super::rows(source,"faces")?;
    let target_vertices=super::rows(target,"vertices")?;
    let target_faces=super::rows(target,"faces")?;
    if source_vertices.len()>count(policy,"maximumSourceVertices")?||faces.len()>count(policy,"maximumSourceFaces")?{
        return Err("E_LIMIT: actual enrolled reference chart source extent".into());
    }
    let output=b.with_live_scope(|b|->Result<(Vec<Point>,Value)>{
        let scratch=source_vertices.len().checked_add(target_vertices.len()).and_then(|n|n.checked_mul(512))
            .and_then(|n|n.checked_add(faces.len().checked_add(target_faces.len())?.checked_mul(384)?))
            .ok_or("E_LIMIT: simultaneous transported and original differential chart correspondence")?;
        b.reserve(u64::try_from(scratch)?)?;
        let mut source_chart=Vec::new();let mut geometry=Vec::new();let mut all=BTreeSet::new();
        for row in source_vertices{
            b.charge(128,c)?;
            if row["epistemic"]!="measured-metric"||row["sourceMediaSha256"]!=source["sourceMediaSha256"]
                ||!all.insert(row["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_BINDING: actual original differential source vertex")?){
                return Err("E_EVIDENCE: every metric donor must be independently measured and pinned to the original chart".into());
            }
            source_chart.push(chart(&row["chart"])?);geometry.push(tuple::<3>(&row["position"])?);
        }
        let mut target_chart=Vec::new();
        for row in target_vertices{b.charge(32,c)?;target_chart.push(chart(&row["chart"])?);}
        let original=exact_faces(faces,&source_chart,b,c)?;
        let target_faces=exact_faces(target_faces,&target_chart,b,c)?;
        let tree=Bvh::build(original.len(),8,|i|Ok(original[i].map(|j|source_chart[j])),b,c)?;
        // Nonmanifold chart overlaps/collinear crossing are not samples. The
        // actual donor chart must have independently clear triangle areas.
        let (tested,findings)=tree.surface_intersections(&original,search,1,b,c)?;
        if !findings.is_empty(){return Err("E_EVIDENCE: original reference chart overlaps or has ambiguous ownership".into());}
        let mut used=tested;
        let mut transported=vec![None::<Enclosure>;target_chart.len()];
        let mut witnesses=Vec::new();
        for face in &target_faces{
            b.charge(64,c)?;
            let child=face.map(|id|target_chart[id]);
            let mut proof=None;
            tree.visit_containing(child,|id,b|{
                used=used.checked_add(1).filter(|v|*v<=search).ok_or("E_LIMIT: actual reference chart candidate comparisons")?;
                let donor=original[id];
                let triangle=donor.map(|v|source_chart[v]);
                // Borrow the single admitted observer budget for the
                // three exact barycentric memberships in sequence.
                let a=exact_triangle_weights(child[0],triangle,b,c)?;
                let z=exact_triangle_weights(child[1],triangle,b,c)?;
                let q=exact_triangle_weights(child[2],triangle,b,c)?;
                let [Some(a),Some(z),Some(q)]=[a,z,q]else{return Ok(true);};
                if proof.is_some(){return Err("E_EVIDENCE: complete target chart triangle has ambiguous original interior donors".into());}
                let metric=donor.map(|v|geometry[v]);
                let supported=[a,z,q].map(|v|reparameterized_point(v,metric));
                for (i,&index) in face.iter().enumerate(){
                    let actual=supported[i];
                    transported[index]=Some(if let Some(prev)=transported[index]{combined(prev,actual,limit)?}
                        else{combined(Enclosure{hull:actual,common:actual},actual,limit)?});
                }
                proof=Some(json!({"sourceTriangle":id,"originalVertexOrdinals":donor,"exactWeightEnclosures":[a,z,q]}));
                Ok(true)
            },b,c)?;
            b.reserve(1024)?;
            witnesses.push(proof.ok_or("E_UNIDENTIFIED: a new target chart face crosses unverified or absent reference material coverage")?);
        }
        let mut positions=Vec::new();positions.try_reserve_exact(transported.len())?;
        let mut worst=0f64;
        for row in transported{
            b.charge(128,c)?;
            let row=row.ok_or("E_EVIDENCE: unused target vertex cannot acquire hidden reference shape")?;
            for bound in row.hull{
                let width=Range::exact(bound.high).sub(Range::exact(bound.low));
                if !width.defined||width.high>limit{return Err("E_NUMERIC: original reference projection uncertainty".into());}
                worst=worst.max(width.high);
            }
            positions.push(row.common.map(|bound|bound.low*0.5+bound.high*0.5));
        }
        Ok((positions,json!({"schema":"asterion.character-exact-observed-chart-refinement/1",
            "sourceChart":policy["chartIdentity"],"targetFaceDonors":witnesses,"coordinateUncertaintyUpperMetres":worst,
            "originalFacesModified":false,"crossesUnverifiedReferenceFold":false,"originalMetricGeometryAcquiredByThisOperation":false})))
    })?;
    let receipt_bytes=crate::native_program::value_bytes(&output.1,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(receipt_bytes.checked_add(u64::try_from(output.0.capacity())?.checked_mul(24).ok_or("E_LIMIT: transferred reference geometry")?)
        .ok_or("E_LIMIT: retained reparameterized differential and exact membership")?)?;
    Ok(output)
}

#[cfg(test)]
mod future_original_chart_refinement_fixtures{
    use super::*;
    #[test]
    fn actual_refinement_retains_parent_differential_but_cannot_guess_a_crossing_fold()->Result<()>{
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<25);
        let original_vertex=|id:&str,chart,position|json!({"id":id,"chart":chart,"position":position,
            "epistemic":"measured-metric","sourceMediaSha256":"a".repeat(64)});
        let mut reference=json!({"chartIdentity":"right-sleeve:metric-chart","sourceMediaSha256":"a".repeat(64),
            "vertices":[original_vertex("a",[0.,0.],[0.,0.,0.]),original_vertex("b",[1.,0.],[1.,0.,1.]),
                original_vertex("c",[0.,1.],[0.,1.,2.])],"faces":[[0,1,2]]});
        let mut target=json!({"chartIdentity":"right-sleeve:metric-chart",
            "vertices":[{"chart":[0.,0.]},{"chart":[1.,0.]},{"chart":[0.,1.]},{"chart":[0.5,0.]}],
            "faces":[[0,3,2],[3,1,2]]});
        let policy=json!({"schema":"asterion.character-reference-chart-refinement-policy/1","chartIdentity":"right-sleeve:metric-chart",
            "maximumMetricProjectionUncertaintyMetres":1e-10,"maximumCandidatePairs":128,
            "maximumSourceVertices":8,"maximumSourceFaces":8});
        let (positions,proof)=project(&reference,&target,&policy,&mut b,&cancel)?;
        // Independent formula z=u+2v; target index 3 did not exist in the
        // actual measured source table and keeps exact original face ancestry.
        for (actual,expected) in positions[3].into_iter().zip([0.5,0.,0.5]){
            assert!((actual-expected).abs()<2e-15);
        }
        assert_eq!(proof["targetFaceDonors"][0]["sourceTriangle"],0);
        reference["vertices"].as_array_mut().unwrap().push(original_vertex("d",[1.,1.],[1.,1.,8.]));
        reference["faces"]=json!([[0,1,2],[1,3,2]]);
        target["vertices"][3]["chart"]=json!([1.,1.]);
        target["faces"]=json!([[0,1,3],[0,3,2]]);
        assert!(project(&reference,&target,&policy,&mut b,&cancel).is_err());
        Ok(())
    }
}
