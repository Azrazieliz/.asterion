//! Compose independently measured overlapping open charts without averaging
//! or inventing geometry. Exact shared oriented faces have one output and two
//! original witnesses; independently verified extensions are copied exactly.
use super::{canonical_triangle,ExactPatch,MetricPosition};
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
        let mut probes=0usize;
        let mut extensions=0usize;
        let mut exact_shared=0usize;
        let mut refinements=0usize;
        let mut owners=vec![None;second.oriented.len()];
        let mut covers=vec![Vec::<usize>::new();first.oriented.len()];
        let mut complete=0usize;
        for (z,&tri) in second.oriented.iter().enumerate(){
            b.charge(96,c)?;
            let key=canonical_triangle(tri);
            if first.face_ids.contains_key(&canonical_triangle([tri[0],tri[2],tri[1]])){return Ok(None);}
            if let Some(&j)=first.face_ids.get(&key){
                owners[z]=Some(j);covers[j].push(z);continue;
            }
            let child=tri.map(exact_point);
            for (a,&support) in first.oriented.iter().enumerate(){
                b.charge(12,c)?;
                let parent=support.map(exact_point);
                if (0..3).any(|axis|{
                    let lo=parent.iter().map(|p|p[axis]).fold(f64::INFINITY,f64::min);
                    let hi=parent.iter().map(|p|p[axis]).fold(f64::NEG_INFINITY,f64::max);
                    child.iter().any(|p|p[axis]<lo||p[axis]>hi)
                }){continue;}
                if probes==threshold{return Ok(None);}
                probes+=1;
                let mut contained=true;
                for point in child{
                    if crate::native_geometry::exact_triangle_weights(point,parent,b,c)?.is_none(){contained=false;break;}
                }
                if contained&&owners[z].replace(a).is_some(){return Ok(None);}
            }
            if let Some(owner)=owners[z]{covers[owner].push(z);}else{extensions+=1;}
        }
        let mut oriented=Vec::new();
        // third component records whether the output is a genuine
        // subdivision of this particular retained original source face.
        let mut origins=Vec::<Vec<(usize,usize,bool)>>::new();
        for (a,children) in covers.iter().enumerate(){
            b.charge(48,c)?;
            if children.is_empty(){oriented.push(first.oriented[a]);origins.push(vec![(0,a,false)]);continue;}
            if probes==threshold{return Ok(None);}
            probes+=1;
            let source=first.oriented[a].map(exact_point);
            let coverage=children.iter().map(|&z|second.oriented[z].map(exact_point)).collect::<Vec<_>>();
            if !crate::native_geometry::exact_planar_partition(source,&coverage,b,c)?{return Ok(None);}
            complete+=1;
            let subdivided=children.len()!=1||canonical_triangle(first.oriented[a])!=canonical_triangle(second.oriented[children[0]]);
            if subdivided{refinements+=1;}else{exact_shared+=1;}
            for &z in children{
                oriented.push(second.oriented[z]);origins.push(vec![(0,a,subdivided),(1,z,false)]);
            }
        }
        if complete==0||extensions==0{return Ok(None);}
        for (z,owner) in owners.into_iter().enumerate(){
            b.charge(32,c)?;
            if owner.is_none(){
                oriented.push(second.oriented[z]);origins.push(vec![(1,z,false)]);
            }
        }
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
        let remaining=threshold.checked_sub(probes).ok_or("E_LIMIT: exact partial chart proof pair trace")?;
        if remaining==0{return Ok(None);}
        let observed_intersections=match tree.surface_intersections(&faces,remaining,1,b,c){
            Ok(v)=>v,
            Err(error) if error.to_string().starts_with("E_LIMIT: complete surface intersection proof exceeds its admitted pair bound")=>return Ok(None),
            Err(error)=>return Err(error),
        };
        let (tested,hits)=observed_intersections;
        if !hits.is_empty(){return Ok(None);}
        let mut face_provenance=Vec::new();
        for witnesses in origins{
            let mut actual=Vec::new();
            for (which,face,subdivided) in witnesses{
                b.charge(64,c)?;
                let input=[p,q][which];
                let evidence=&input["actualFaceEvidence"][face];
                let part=crate::native_program::value_bytes(evidence,b.max_bytes.saturating_sub(b.live_bytes),0)?;
                b.reserve(part.checked_add(1024).ok_or("E_LIMIT: exact merged chart face source incidence")?)?;
                actual.push(json!({"inputChart":which,"actualPatchFace":face,"sourceFitPair":input["sourceFitPair"],
                    "sourceFitBareSha256":input["sourceFitBareSha256"],"actualFaceEvidence":evidence,
                    "relation":if subdivided{"exact-oriented-partition-of-original"}else{"exact-original-triangle"}}));
            }
            face_provenance.push(json!(actual));
        }
        Ok(Some(json!({"state":"exact-partially-overlapping-measured-surface","geometry":{"vertices":vertices,"triangles":faces,
            "frame":first.frame,"units":"m","closed":false},"originalRegionSeed":first.region,"actualIndependentFaceSources":face_provenance,
            "exactSharedOrientedFaces":exact_shared,"independentlyRetessellatedPrimaryFaces":refinements,
            "actualUniqueExtensionFaces":extensions,"boundaryEdges":boundary,
            "actualSurfacePairsInspected":tested,"actualOrientedSupportProbes":probes,
            "actualCombinedProofPairWork":probes.checked_add(tested).ok_or("E_LIMIT: actual partial chart total work")?,
            "averagedCount":0,"inventedFaces":0,"retainsBothOriginalCharts":true})))
    })?;
    if let Some(result)=&result{
        b.reserve(crate::native_program::value_bytes(result,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
    }
    Ok(result)
}
