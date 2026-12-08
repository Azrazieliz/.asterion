//! Compose independently measured overlapping open charts without averaging
//! or inventing geometry. Exact shared oriented faces have one output and two
//! original witnesses; independently verified extensions are copied exactly.
use super::{canonical_triangle,ExactPatch,MetricPosition,MetricTriangle};
use crate::{native_geometry::Bvh,owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

fn exact_point(point:MetricPosition)->[f64;3]{point.map(f64::from_bits)}
fn shell(faces:&[[usize;3]],vertices:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<usize>>{
    let mut edges=BTreeMap::<[usize;2],Vec<(usize,bool)>>::new();
    let mut links=vec![Vec::<[usize;2]>::new();vertices];
    for (fi,tri) in faces.iter().enumerate(){
        for j in 0..3{
            b.charge(96,c)?;b.reserve(128)?;
            let [a,z,q]=[tri[j],tri[(j+1)%3],tri[(j+2)%3]];
            edges.entry([a.min(z),a.max(z)]).or_default().push((fi,a<z));
            links[a].push([z,q]);
        }
    }
    let mut adjacent=vec![Vec::new();faces.len()];
    let mut boundaries=0usize;
    for uses in edges.values(){
        b.charge(24,c)?;
        match uses.as_slice(){
            [(a,one),(z,two)] if one!=two=>{
                adjacent[*a].push(*z);adjacent[*z].push(*a);
            },
            [_]=>boundaries+=1,
            _=>return Ok(None),
        }
    }
    if boundaries<3{return Ok(None);}
    let mut visited=BTreeSet::new();let mut queue=vec![0];
    while let Some(at)=queue.pop(){
        b.charge(24,c)?;
        if visited.insert(at){queue.extend(adjacent[at].iter().copied());}
    }
    if visited.len()!=faces.len(){return Ok(None);}
    // Each vertex link must be a single path (boundary) or cycle
    // (interior). Incidental touching point fans are never joined.
    for link in &links{
        let degree=b.with_live_scope(|b|->Result<Option<usize>>{
            let mut adjacency=BTreeMap::<usize,Vec<usize>>::new();
            for [a,z] in link{
                b.charge(32,c)?;b.reserve(256)?;
                adjacency.entry(*a).or_default().push(*z);adjacency.entry(*z).or_default().push(*a);
            }
            if adjacency.is_empty()||adjacency.values().any(|edges|edges.len()>2){return Ok(None);}
            let ends=adjacency.values().filter(|edges|edges.len()==1).count();
            if ends!=0&&ends!=2{return Ok(None);}
            let mut visited=BTreeSet::new();let mut queue=vec![*adjacency.keys().next().ok_or("E_INTEGRITY: actual linked cap junction")?];
            while let Some(at)=queue.pop(){
                b.charge(24,c)?;
                if visited.insert(at){queue.extend(adjacency[&at].iter().copied());}
            }
            Ok((visited.len()==adjacency.len()).then_some(ends))
        })?;
        if degree.is_none(){return Ok(None);}
    }
    Ok(Some(boundaries))
}
pub(super) fn stitch(first:&ExactPatch<'_>,second:&ExactPatch<'_>,p:&Value,q:&Value,
    threshold:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    if threshold==0||first.root==second.root||first.media==second.media||first.frame!=second.frame||first.region!=second.region{
        return Ok(None);
    }
    let Some(extent)=first.oriented.len().checked_add(second.oriented.len()).filter(|n|*n<=65536)else{return Ok(None);};
    let result=b.with_live_scope(|b|->Result<Option<Value>>{
        b.reserve(u64::try_from(extent)?.checked_mul(3072).ok_or("E_LIMIT: exact partial measured chart storage")?)?;
        let mut keys=BTreeMap::<MetricTriangle,usize>::new();
        let mut origins=Vec::<Vec<(usize,usize)>>::new();
        let mut oriented=Vec::new();
        let mut shared=0usize;
        for (domain,s) in [first,second].into_iter().enumerate(){
            for (f,&tri) in s.oriented.iter().enumerate(){
                b.charge(96,c)?;
                let key=canonical_triangle(tri);
                let reversed=canonical_triangle([tri[0],tri[2],tri[1]]);
                if keys.contains_key(&reversed){return Ok(None);}
                if let Some(&j)=keys.get(&key){
                    if domain!=1{return Ok(None);}
                    origins[j].push((domain,f));shared+=1;
                }else{
                    keys.insert(key,origins.len());
                    origins.push(vec![(domain,f)]);oriented.push(tri);
                }
            }
        }
        // Full duplicate groups already retain stronger full-incidence
        // witness. This path adds at least one independently observed face.
        if shared==0||shared>=second.oriented.len(){return Ok(None);}
        let mut indices=BTreeMap::new();let mut vertices=Vec::new();let mut faces=Vec::new();
        for tri in &oriented{
            let mut face=[0;3];
            for (i,point) in tri.iter().enumerate(){
                b.charge(32,c)?;
                face[i]=*indices.entry(*point).or_insert_with(||{let i=vertices.len();vertices.push(exact_point(*point));i});
            }
            faces.push(face);
        }
        let Some(boundary)=shell(&faces,vertices.len(),b,c)?else{return Ok(None);};
        let metric=faces.iter().map(|f|f.map(|i|vertices[i])).collect::<Vec<_>>();
        let tree=Bvh::build(metric.len(),8,|i|Ok(metric[i]),b,c)?;
        let observed_intersections=match tree.surface_intersections(&faces,threshold,1,b,c){
            Ok(v)=>v,
            Err(error) if error.to_string().starts_with("E_LIMIT: complete surface intersection proof exceeds its admitted pair bound")=>return Ok(None),
            Err(error)=>return Err(error),
        };
        let (tested,hits)=observed_intersections;
        if !hits.is_empty(){return Ok(None);}
        let mut face_provenance=Vec::new();
        for witnesses in origins{
            let mut actual=Vec::new();
            for (which,face) in witnesses{
                b.charge(64,c)?;
                let input=[p,q][which];
                let evidence=&input["actualFaceEvidence"][face];
                let part=crate::native_program::value_bytes(evidence,b.max_bytes.saturating_sub(b.live_bytes),0)?;
                b.reserve(part.checked_add(1024).ok_or("E_LIMIT: exact merged chart face source incidence")?)?;
                actual.push(json!({"inputChart":which,"actualPatchFace":face,"sourceFitPair":input["sourceFitPair"],
                    "sourceFitBareSha256":input["sourceFitBareSha256"],"actualFaceEvidence":evidence}));
            }
            face_provenance.push(json!(actual));
        }
        Ok(Some(json!({"state":"exact-partially-overlapping-measured-surface","geometry":{"vertices":vertices,"triangles":faces,
            "frame":first.frame,"units":"m","closed":false},"originalRegionSeed":first.region,"actualIndependentFaceSources":face_provenance,
            "exactSharedOrientedFaces":shared,"actualUniqueExtensionFaces":second.oriented.len()-shared,"boundaryEdges":boundary,
            "actualSurfacePairsInspected":tested,"averagedCount":0,"inventedFaces":0,"retainsBothOriginalCharts":true})))
    })?;
    if let Some(result)=&result{
        b.reserve(crate::native_program::value_bytes(result,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
    }
    Ok(result)
}
