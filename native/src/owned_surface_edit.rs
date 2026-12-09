//! E03 local edit law: derive interior geometry from native face semantics,
//! guard the true boundary and carry every untouched native atom unchanged.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};
#[path="owned_surface_topology_edit.rs"]pub(crate) mod topology_edit;
#[path="owned_surface_target_retriangulation.rs"]mod target_retriangulation;
#[path="owned_surface_local_collapse.rs"]mod local_collapse;
#[path="owned_surface_edge_split.rs"]mod edge_split;
#[path="owned_surface_semantic_refinement.rs"]mod semantic_refinement;
#[path="owned_surface_boundary_weld.rs"]mod boundary_weld;
#[path="owned_surface_halfspace_trim.rs"]mod halfspace_trim;
#[path="owned_surface_contained_void.rs"]mod contained_void;

pub(crate) fn inspect_closed_topology(faces:&[[usize;3]],b:&mut Budget,c:&AtomicBool)->Result<[usize;3]>{
    b.with_live_scope(|b|{
        b.reserve(u64::try_from(faces.len())?.checked_mul(24).ok_or("E_LIMIT: closed topology index workspace")?)?;
        let mut original=Vec::<[u64;3]>::new();original.try_reserve_exact(faces.len())?;
        for &[a,z,w] in faces{
            b.charge(8,c)?;original.push([u64::try_from(a)?,u64::try_from(z)?,u64::try_from(w)?]);
        }
        contained_void::prove_closed_count(&original,None,b,c)
    })
}


fn rows<'a>(v:&'a Value,k:&str)->Result<&'a[Value]>{
    Ok(v[k].as_array().ok_or("E_TYPE: actual scoped surface array")?)
}
fn id<'a>(v:&'a Value,key:&str)->Result<&'a str>{
    // lifetime reborrows the value independently of the schema key
    v[key].as_str().filter(|s|!s.is_empty()).ok_or_else(||"E_TYPE: exact scoped surface identity".into())
}
fn vertex(v:&Value,n:usize)->Result<usize>{
    let i=usize::try_from(v.as_u64().ok_or("E_TYPE: actual scoped surface vertex")?)?;
    if i>=n{Err("E_RANGE: scoped native surface incidence".into())}else{Ok(i)}
}
fn build(asset:&Value,scope:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<Vec<bool>>>{
    let mut requested=BTreeMap::new();
    for row in rows(scope,"regions")?{
        b.charge(32,c)?;
        let name=id(row,"component")?;
        let labels=if row["faceLabels"].is_null(){None}else{
            let mut labels=BTreeSet::new();
            for label in rows(row,"faceLabels")?{
                let key=label.as_str().filter(|s|!s.is_empty()).ok_or("E_TYPE: actual semantic surface label")?;
                b.charge(u64::try_from(key.len())?.checked_add(8).ok_or("E_LIMIT: scoped label work")?,c)?;
                if !labels.insert(key){return Err("E_SCOPE: duplicate selected surface label".into());}
            }
            if labels.is_empty(){return Err("E_SCOPE: local surface edit has no selected face label".into());}
            Some(labels)
        };
        if requested.insert(name,labels).is_some(){return Err("E_SCOPE: duplicate region component".into());}
    }
    if requested.is_empty(){return Err("E_SCOPE: actual E03 edit target required".into());}
    let mut seen=BTreeSet::new();
    let mut domains=Vec::new();
    for part in rows(asset,"components")?{
        let name=id(part,"id")?;let n=rows(part,"vertices")?.len();
        let indices=rows(part,"triangles")?;
        let labels=rows(part,"faceLabels")?;
        if indices.len()!=labels.len()||!seen.insert(name){return Err("E_INTEGRITY: exact native part/label incidence required".into());}
        let mut inside=vec![false;n];let mut outside=vec![false;n];
        if let Some(selected)=requested.remove(name){
            let mut matched=BTreeSet::new();
            for (face,label) in indices.iter().zip(labels){
                let label=label.as_str().ok_or("E_TYPE: exact face label on retained geometry")?;
                let chosen=selected.as_ref().is_none_or(|set|set.contains(label));
                if chosen{matched.insert(label);}
                let face=face.as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual face vertices for scoped edit")?;
                b.charge(u64::try_from(label.len())?.checked_add(32).ok_or("E_LIMIT: scoped face work")?,c)?;
                for atom in face{
                    let i=vertex(atom,n)?;
                    if chosen{inside[i]=true;}else{outside[i]=true;}
                }
            }
            if selected.as_ref().is_some_and(|expected|expected!=&matched){
                return Err("E_SCOPE: requested face labels are absent from actual topology".into());
            }
        }
        let mut editable=inside.into_iter().zip(outside).map(|(i,o)|i&&!o).collect::<Vec<_>>();
        // UV duplicates share the same topological vertex. If any alias
        // belongs to a protected region, none of its aliases may move.
        let topo=rows(part,"topologyVertices")?;
        if topo.len()!=n{return Err("E_INTEGRITY: touched surface lacks complete native topology correspondence".into());}
        let mut locked=BTreeSet::new();
        for (i,key) in topo.iter().enumerate(){b.charge(8,c)?;
            if !editable[i]{locked.insert(key.as_u64().ok_or("E_TYPE: actual topological index")?);}
        }
        for (i,key) in topo.iter().enumerate(){b.charge(8,c)?;if locked.contains(&key.as_u64().ok_or("E_TYPE: actual topological index")?){editable[i]=false;}}
        domains.push(editable);
    }
    if !requested.is_empty()||!domains.iter().flatten().any(|v|*v){
        return Err("E_SCOPE: no actual native interior vertices in selected surface regions".into());
    }
    Ok(domains)
}

fn material_edits(source:&Value,scope:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let regions=rows(scope,"regions")?;
    let edits=rows(scope,"materialEdits")?;
    let parts=rows(source,"components")?;
    let materials=rows(source,"materials")?;
    if regions.is_empty()||edits.len()!=regions.len()||edits.len()>parts.len(){
        return Err("E_SCOPE: one scoped material correction per selected component".into());
    }
    let mut allowance=BTreeMap::new();
    for region in regions{
        b.charge(16,c)?;
        let labels=if region["faceLabels"].is_null(){None}else{
            let mut selected=BTreeSet::new();
            for label in rows(region,"faceLabels")?{
                let label=label.as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual material face label")?;
                b.charge(u64::try_from(label.len())?.checked_add(8).ok_or("E_LIMIT: material label work")?,c)?;
                if !selected.insert(label){return Err("E_SCOPE: repeated material face label".into());}
            }
            if selected.is_empty(){return Err("E_SCOPE: empty material region".into());}
            Some(selected)
        };
        if allowance.insert(id(region,"component")?,labels).is_some(){
            return Err("E_SCOPE: duplicate selected material component".into());
        }
    }
    let mut index=BTreeMap::new();
    for (i,part) in parts.iter().enumerate(){
        b.charge(16,c)?;
        if index.insert(id(part,"id")?,i).is_some(){return Err("E_INTEGRITY: exact native component identity".into());}
    }
    let mut result=source.clone();
    let mut receipts=Vec::new();
    let unit=|v:&Value|v.as_f64().filter(|v|v.is_finite()&&(0. ..=1.).contains(v)).is_some();
    for edit in edits{
        b.charge(64,c)?;
        let name=id(edit,"component")?;
        let labels=allowance.remove(name).ok_or("E_SCOPE: unauthorized or repeated material component")?;
        let i=*index.get(name).ok_or("E_SCOPE: unknown actual material component")?;
        let part=&parts[i];
        let fallback=usize::try_from(part["material"].as_u64().ok_or("E_TYPE: actual original material identity")?)?;
        let (mut face_materials,selected)=if labels.is_some()||!part["faceMaterials"].is_null(){
            let count=rows(part,"triangles")?.len();
            let face_labels=rows(part,"faceLabels")?;
            if count==0||face_labels.len()!=count{return Err("E_INTEGRITY: exact native material face incidence".into());}
            b.reserve(u64::try_from(count)?.checked_mul(96).ok_or("E_LIMIT: private material face assignments")?)?;
            let old=if part["faceMaterials"].is_null(){None}else{
                Some(part["faceMaterials"].as_array().filter(|r|r.len()==count).ok_or("E_INTEGRITY: complete original material face assignments")?)
            };
            let mut faces=Vec::with_capacity(count);let mut selected=Vec::new();let mut seen=BTreeSet::new();
            for (face,value) in face_labels.iter().enumerate(){
                let label=value.as_str().ok_or("E_TYPE: original native material face label")?;
                b.charge(u64::try_from(label.len())?.checked_add(8).ok_or("E_LIMIT: material face work")?,c)?;
                let material=if let Some(old)=old{usize::try_from(old[face].as_u64().ok_or("E_TYPE: original face material index")?)?}else{fallback};
                if material>=materials.len(){return Err("E_INTEGRITY: original face material index absent".into());}
                faces.push(material);
                if labels.as_ref().is_none_or(|set|set.contains(label)){seen.insert(label);selected.push(face);}
            }
            if labels.as_ref().is_some_and(|set|set!=&seen){return Err("E_SCOPE: selected material face label absent".into());}
            (faces,selected)
        }else{(vec![],vec![])};
        let edit_fields=edit.as_object().ok_or("E_TYPE: scoped native material edit object")?;
        let mut derivatives=BTreeMap::new();
        let wanted=if face_materials.is_empty(){BTreeSet::from([fallback])}else{selected.iter().map(|&face|face_materials[face]).collect()};
        for original in wanted{
            let material=materials.get(original).ok_or("E_SCOPE: actual original material index")?;
            let extent=crate::native_program::value_bytes(material,b.max_bytes.saturating_sub(b.live_bytes),0)?;
            b.charge(extent,c)?;b.reserve(extent.checked_mul(3).and_then(|v|v.checked_add(2048)).ok_or("E_LIMIT: local material derivative")?)?;
            let mut copied=material.clone();
            for (key,value) in edit_fields{
                let native=match key.as_str(){
                    "component"=>continue,
                    "baseColor" if value.as_array().is_some_and(|v|v.len()==4&&v.iter().all(unit))=>"base_color",
                    "metallic"|"roughness" if unit(value)=>key.as_str(),
                    _=>return Err("E_TYPE: only explicitly admitted finite base color, metallic and roughness may change".into()),
                };
                copied[native]=value.clone();
            }
            if &copied==material{continue;}
            let catalog=result["materials"].as_array_mut().ok_or("E_TYPE: native material catalog")?;
            let new_index=catalog.len();catalog.push(copied);
            derivatives.insert(original,new_index);
        }
        if derivatives.is_empty(){return Err("E_SCOPE: material correction must change a selected material field".into());}
        let mut changed_faces=Vec::new();
        if face_materials.is_empty(){
            result["components"][i]["material"]=json!(derivatives[&fallback]);
        }else{
            for face in selected{
                b.charge(1,c)?;
                if let Some(&next)=derivatives.get(&face_materials[face]){
                    changed_faces.push(face);face_materials[face]=next;
                }
            }
            result["components"][i]["faceMaterials"]=json!(face_materials);
        }
        let legacy=part["faceMaterials"].is_null()&&labels.is_none();
        let single=if legacy{derivatives.get(&fallback).copied()}else{None};
        receipts.push(json!({"component":name,"materialRemap":derivatives.into_iter().collect::<Vec<_>>(),
            "priorMaterial":single.map(|_|fallback),"material":single,
            "scope":if labels.is_some(){"exact-face-labels"}else{"whole-component"},"changedFaceIndices":changed_faces}));

    }
    Ok(json!({"asset":result,"changedVertices":0,"materialChanges":receipts,
        "untargetedState":"exactly-retained","authority":"pinned-prior-native-surface"}))
}

fn push(component:&mut Value,key:&str,value:Value)->Result<()>{
    component[key].as_array_mut().ok_or("E_TYPE: actual editable surface attribute array")?.push(value);Ok(())
}
fn simplex_attribute<const N:usize>(part:&Value,key:&str,vertices:[usize;3])->Result<[f64;N]>{
    let rows=rows(part,key)?;let mut result=[0.;N];
    for vertex in vertices{
        let row=rows.get(vertex).and_then(Value::as_array).filter(|v|v.len()==N).ok_or("E_SHAPE: complete scoped vertex data")?;
        for axis in 0..N{result[axis]+=row[axis].as_f64().filter(|v|v.is_finite()).ok_or("E_TYPE: finite actual scoped vertex data")?/3.;}
    }
    if result.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: valid scoped barycentric attribute".into());}
    Ok(result)
}
fn local_refinement(source:&Value,scope:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let maximum=usize::try_from(scope["maximumInsertedVertices"].as_u64().filter(|v|*v>0)
        .ok_or("E_TYPE: bounded selected refinement extent")?)?;
    let mut scopes=BTreeMap::<&str,Option<BTreeSet<&str>>>::new();
    for row in rows(scope,"regions")?{
        let component=id(row,"component")?;
        let labels=if row["faceLabels"].is_null(){None}else{
            let mut labels=BTreeSet::new();
            for label in rows(row,"faceLabels")?{
                b.charge(1,c)?;let label=label.as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual selected face label")?;
                if !labels.insert(label){return Err("E_SCOPE: repeated local refinement face label".into());}
            }
            if labels.is_empty(){return Err("E_SCOPE: local refinement needs selected faces".into());}
            Some(labels)
        };
        if scopes.insert(component,labels).is_some(){return Err("E_SCOPE: repeated local refinement component".into());}
    }
    let parts=rows(source,"components")?;let mut result=source.clone();
    let mut inserted=0usize;let mut receipts=Vec::new();
    for (pi,part) in parts.iter().enumerate(){
        let name=id(part,"id")?;
        let Some(labels)=scopes.remove(name)else{continue;};
        if part["morphTargets"].as_array().is_some_and(|v|!v.is_empty())||
           part["morph_targets"].as_array().is_some_and(|v|!v.is_empty())||!part["tangents"].is_null()||
           !part["colors"].is_null()||!part["texcoords"].is_null()||!part["uvSets"].is_null(){
            return Err("E_CAPABILITY: scoped refinement must preserve the additional actual vertex attribute domains".into());
        }
        let count=rows(part,"vertices")?.len();let faces=rows(part,"triangles")?;
        let face_labels=rows(part,"faceLabels")?;let old_faces=rows(part,"sourceFaces")?;
        let topology=rows(part,"topologyVertices")?;let uv_ids=rows(part,"uvVertices")?;
        if topology.len()!=count||uv_ids.len()!=count||face_labels.len()!=faces.len()||old_faces.len()!=faces.len(){
            return Err("E_INTEGRITY: exact native source, face and atlas incidence".into());}
        let next=|rows:&[Value]|->Result<usize>{let mut latest=0usize;
            for x in rows{latest=latest.max(usize::try_from(x.as_u64().ok_or("E_TYPE: exact native correspondence id")?)?);}
            latest.checked_add(1).ok_or_else(||"E_LIMIT: actual new correspondence identity".into())};
        let(mut next_geometry,mut next_uv)=(next(topology)?,next(uv_ids)?);
        let mut next_topology=topology.clone();
        let mut output_faces=Vec::<[usize;3]>::new();let mut output_labels=Vec::new();let mut lineage=Vec::new();
        let face_materials=if part["faceMaterials"].is_null(){None}else{
            Some(part["faceMaterials"].as_array().filter(|v|v.len()==faces.len()).ok_or("E_INTEGRITY: complete scoped refinement face materials")?)
        };
        let mut new_face_materials=Vec::new();
        let mut charts=Vec::new();let mut seen=BTreeSet::new();let mut expected_first=0usize;let mut edits=Vec::new();let mut retained_faces=Vec::new();
        let old_weights=rows(part,"weights")?;let old_joints=rows(part,"joint_indices")?;
        let skin=!old_weights.is_empty()||!old_joints.is_empty();
        if skin&&(old_weights.len()!=count||old_joints.len()!=count){return Err("E_SHAPE: actual skinned vertex evidence".into());}
        for chart in rows(part,"uvCharts")?{
            let first=usize::try_from(chart["firstFace"].as_u64().ok_or("E_TYPE: exact original atlas face offset")?)?;
            let n=usize::try_from(chart["faceCount"].as_u64().ok_or("E_TYPE: actual atlas chart face count")?)?;
            let limit=first.checked_add(n).filter(|z|*z<=faces.len()&&n>0&&first==expected_first).ok_or("E_INTEGRITY: original UV chart face partition")?;
            expected_first=limit;
            let start=output_faces.len();let mut chart_sources=Vec::new();
            let original_chart_faces=rows(chart,"sourceFaces")?;
            if original_chart_faces.len()!=n{return Err("E_INTEGRITY: complete chart source face identities".into());}
            for face in first..limit{
                b.charge(64,c)?;
                let label=face_labels[face].as_str().ok_or("E_TYPE: exact original native face role")?;
                let row=faces[face].as_array().filter(|v|v.len()==3).ok_or("E_SHAPE: actual scoped triangle")?;
                let indices=[vertex(&row[0],count)?,vertex(&row[1],count)?,vertex(&row[2],count)?];
                if labels.as_ref().is_some_and(|labels|!labels.contains(label)){
                    retained_faces.push([face,output_faces.len()]);
                    output_faces.push(indices);output_labels.push(face_labels[face].clone());lineage.push(old_faces[face].clone());
                    chart_sources.push(original_chart_faces[face-first].clone());
                    if let Some(old)=face_materials{new_face_materials.push(old[face].clone());}
                    continue;
                }
                seen.insert(label);
                inserted=inserted.checked_add(1).filter(|n|*n<=maximum).ok_or("E_LIMIT: selected topology refinement exceeds actual owned extent")?;
                b.reserve(8192)?;
                let output=&mut result["components"][pi];let id=rows(output,"vertices")?.len();
                let position=simplex_attribute::<3>(part,"vertices",indices)?;
                let uv=simplex_attribute::<2>(part,"uv",indices)?;
                let mut n=simplex_attribute::<3>(part,"normals",indices)?;
                let norm=n[0].hypot(n[1]).hypot(n[2]);if !norm.is_finite()||norm<=0.{return Err("E_NUMERIC: selected refinement normal is unresolved".into());}
                for x in &mut n{*x/=norm;}
                push(output,"vertices",json!(position))?;push(output,"uv",json!(uv))?;push(output,"normals",json!(n))?;
                push(output,"topologyVertices",json!(next_geometry))?;next_topology.push(json!(next_geometry));
                push(output,"uvVertices",json!(next_uv))?;
                next_geometry=next_geometry.checked_add(1).ok_or("E_LIMIT: local topology ids")?;
                next_uv=next_uv.checked_add(1).ok_or("E_LIMIT: local UV ids")?;
                let mut source_weights=BTreeMap::<u64,f64>::new();
                for index in indices{
                    for term in rows(part,"sourceVertexWeights")?.get(index).and_then(Value::as_array).ok_or("E_INTEGRITY: actual source vertex weights")?{
                        b.charge(8,c)?;b.reserve(64)?;
                        let pair=term.as_array().filter(|v|v.len()==2).ok_or("E_TYPE: native source vertex weight row")?;
                        let identity=pair[0].as_u64().ok_or("E_TYPE: native source vertex id")?;
                        let value=pair[1].as_f64().filter(|v|v.is_finite()&&*v>=0.).ok_or("E_TYPE: native source vertex weight")?;
                        *source_weights.entry(identity).or_default()+=value/3.;
                    }
                }
                push(output,"sourceVertexWeights",json!(source_weights.into_iter().collect::<Vec<_>>()))?;
                if skin{
                    let mut influence=BTreeMap::<u64,f64>::new();
                    for i in indices{
                        let ids=old_joints[i].as_array().ok_or("E_SHAPE: actual joint ids")?;
                        let strengths=old_weights[i].as_array().filter(|v|v.len()==ids.len()).ok_or("E_SHAPE: aligned actual joint strengths")?;
                        for (joint,weight) in ids.iter().zip(strengths){
                            b.charge(8,c)?;b.reserve(64)?;
                            let joint=joint.as_u64().ok_or("E_TYPE: scoped native joint id")?;
                            let weight=weight.as_f64().filter(|v|v.is_finite()&&*v>=0.).ok_or("E_TYPE: scoped joint influence")?;
                            *influence.entry(joint).or_default()+=weight/3.;
                        }
                    }
                    push(output,"joint_indices",json!(influence.keys().copied().collect::<Vec<_>>()))?;
                    push(output,"weights",json!(influence.values().copied().collect::<Vec<_>>()))?;
                }
                let begin=output_faces.len();
                output_faces.extend([[indices[0],indices[1],id],[indices[1],indices[2],id],[indices[2],indices[0],id]]);
                for _ in 0..3{
                    output_labels.push(face_labels[face].clone());lineage.push(old_faces[face].clone());
                    chart_sources.push(original_chart_faces[face-first].clone());
                    if let Some(old)=face_materials{new_face_materials.push(old[face].clone());}
                }
                edits.push(json!({"sourceFace":face,"faces":[begin,begin+1,begin+2],"insertedVertex":id}));
            }
            let mut updated=chart.clone();updated["firstFace"]=json!(start);updated["faceCount"]=json!(output_faces.len()-start);
            updated["sourceFaces"]=Value::Array(chart_sources);
            charts.push(updated);
        }
        if expected_first!=faces.len()||labels.as_ref().is_some_and(|requested|requested!=&seen)||edits.is_empty(){
            return Err("E_SCOPE: exact selected source faces and chart coverage required".into());
        }
        let output=&mut result["components"][pi];
        output["topologyFaces"]=json!(output_faces.iter().map(|f|(*f).map(|i|&next_topology[i])).collect::<Vec<_>>());
        output["triangles"]=json!(output_faces);output["faceLabels"]=Value::Array(output_labels);
        output["sourceFaces"]=Value::Array(lineage);output["uvCharts"]=Value::Array(charts);
        if face_materials.is_some(){output["faceMaterials"]=Value::Array(new_face_materials);}
        receipts.push(json!({"component":name,"operation":"interior-face-star-subdivision","edits":edits,
            "retainedFaceIndicesBeforeAfter":retained_faces}));
    }
    if !scopes.is_empty()||inserted==0{return Err("E_SCOPE: no actual native faces selected for refinement".into());}
    let updated=rows(&result,"components")?.iter().map(|component|json!({"id":component["id"],
        "topologyVertices":component["topologyVertices"],"uvVertices":component["uvVertices"],
        "sourceVertexWeights":component["sourceVertexWeights"],"sourceFaces":component["sourceFaces"],"charts":component["uvCharts"]})).collect::<Vec<_>>();
    result["extras"]["asterionSurfaceCorrespondence"]=json!({"schema":"asterion.editable-surface-correspondence/1","components":updated});
    Ok(json!({"asset":result,"changedVertices":0,"topologyChanges":receipts,"insertedVertices":inserted,
        "untargetedState":"positions, vertex identities and unselected face incidence retained; selected component face order remapped",
        "authority":"pinned-prior-native-surface"}))
}

pub(crate) fn verify_decoded_cut_attachments(cut:&Value,part:&Value,positions:&[Value],ids:&[Vec<usize>],weights:&[Vec<f64>],
    joints:&[Value],b:&mut Budget,c:&AtomicBool)->Result<()>{
    if cut["schema"]=="asterion.native-convex-solid-trim/1"{
        for plane in rows(cut,"planes")?{
            halfspace_trim::observe_decoded_cap_skin(plane,part,positions,ids,weights,joints,b,c)?;
        }
    }else{
        halfspace_trim::observe_decoded_cap_skin(cut,part,positions,ids,weights,joints,b,c)?;
    }
    Ok(())
}

pub(crate) fn verify_decoded_cut_normals(cut:&Value,part:&Value,positions:&[Value],normals:&[Value],indices:&[Value],
    b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    halfspace_trim::observe_decoded_normal_preservation(cut,part,positions,normals,indices,b,c)
}

pub(crate) fn verify_reopened_trim(cut:&Value,component:&Value,positions:&[Value],indices:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if cut["schema"]==contained_void::plane_boolean::SCHEMA{
        contained_void::plane_boolean::verify(cut,component,positions,indices,b,c)
    }else if cut["schema"]==contained_void::rectilinear::SCHEMA{
        contained_void::rectilinear::verify(cut,component,positions,indices,b,c)
    }else if cut["schema"]=="asterion.native-contained-solid-difference/1"{
        contained_void::verify_reopened(cut,component,positions,indices,b,c)
    }else if cut["schema"]=="asterion.native-convex-solid-trim/1"{
        halfspace_trim::verify_reopened_convex(cut,component,positions,indices,b,c)
    }else{halfspace_trim::verify_reopened(cut,component,positions,indices,b,c)}
}
pub fn apply(request:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let source=&request["source"];let scope=&request["scope"];
    if scope["schema"]!="asterion.surface-correction/1"{return Err("E_TYPE: admitted local E03 surface correction schema".into());}
    let size=crate::native_program::value_bytes(source,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let extra=crate::native_program::value_bytes(scope,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(size.checked_mul(4).and_then(|n|n.checked_add(extra.checked_mul(2)?)).and_then(|n|n.checked_add(8192))
        .ok_or("E_LIMIT: scoped surface working trees")?)?;
    if scope["mode"]=="material"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: localized material revision does not import a geometry proposal".into());}
        return material_edits(source,scope,b,c);
    }
    if scope["mode"]=="simplify-patch"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: local geometric simplification cannot import replacement geometry".into());}
        return local_collapse::simplify(source,scope,&request["surfaceRequirements"],b,c);
    }
    if scope["mode"]=="boolean-planar-solid"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: exact original-plane Boolean does not import replacement geometry".into());}
        return contained_void::plane_boolean::apply(source,scope,&request["surfaceRequirements"],&request["rigRequirements"],b,c);
    }
    if scope["mode"]=="boolean-rectilinear-solid"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: exact rectilinear solid difference cannot import replacement geometry".into());}
        return contained_void::rectilinear::apply(source,scope,&request["surfaceRequirements"],&request["rigRequirements"],b,c);
    }
    if scope["mode"]=="subtract-contained-solid"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: contained solid difference cannot import replacement geometry".into());}
        return contained_void::apply(source,scope,&request["surfaceRequirements"],&request["rigRequirements"],b,c);
    }
    if scope["mode"]=="trim-convex-solid"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: convex solid trim cannot import replacement geometry".into());}
        return halfspace_trim::apply_convex(source,scope,&request["surfaceRequirements"],&request["rigRequirements"],b,c);
    }
    if scope["mode"]=="trim-halfspace"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: exact half-space trim cannot import replacement geometry".into());}
        return halfspace_trim::apply(source,scope,&request["surfaceRequirements"],&request["rigRequirements"],&request["ownedRigFitPolicy"],b,c);
    }
    if scope["mode"]=="weld-boundaries"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: exact boundary welding cannot import replacement geometry".into());}
        return boundary_weld::apply(source,scope,&request["surfaceRequirements"],b,c);
    }
    if scope["mode"]=="split-edge"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: exact edge splitting cannot import replacement geometry".into());}
        return edge_split::apply(source,scope,&request["surfaceRequirements"],b,c);
    }
    if scope["mode"]=="retriangulate"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: local diagonal replacement cannot import replacement geometry".into());}
        if !scope["retriangulationTargets"].is_null(){
            if !scope["edgeFlips"].is_null(){return Err("E_CONFLICT: target triangulation and explicit flip sequence are independent edit requests".into());}
            return target_retriangulation::apply(source,scope,&request["surfaceRequirements"],b,c);
        }
        return topology_edit::flip(source,scope,&request["surfaceRequirements"],b,c);
    }
    if scope["mode"]=="refine"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: local subdivision cannot import replacement geometry".into());}
        return local_refinement(source,scope,b,c);
    }
    if !scope["mode"].is_null()&&scope["mode"]!="geometry"{return Err("E_TYPE: exact scoped surface operation mode".into());}
    let domains=build(source,scope,b,c)?;
    let parts=rows(source,"components")?;
    let proposal=&request["proposal"];
    if proposal.is_null(){
        let mut protected=Vec::new();let mut seams=Vec::new();
        for(part,domain)in parts.iter().zip(&domains){
            let name=id(part,"id")?;
            let mut aliases=BTreeMap::<u64,Vec<usize>>::new();
            for ((index,allow),identity) in domain.iter().enumerate().zip(rows(part,"topologyVertices")?){
                b.charge(32,c)?;
                aliases.entry(identity.as_u64().ok_or("E_TYPE: actual topological index")?).or_default().push(index);
                if !allow{protected.push(json!({"component":name,"vertex":index}));}}
            for group in aliases.values().filter(|g|g.len()>1){
                b.charge(u64::try_from(group.len())?.checked_mul(16).ok_or("E_LIMIT: retained UV seams")?,c)?;
                seams.push(group.iter().map(|j|json!({"component":name,"vertex":j})).collect::<Vec<_>>());
            }
        }
        return Ok(json!({"protected":protected,"seams":seams,"selectedCount":domains.iter().flatten().filter(|v|**v).count()}));
    }
    let revised=rows(proposal,"components")?;
    if revised.len()!=parts.len(){return Err("E_SCOPE: a local edit cannot alter the independent component universe".into());}
    b.charge(size,c)?;let mut result=source.clone();
    let mut changed=0usize;
    let independent=scope["requireIndependentlyObservedVertices"]==true;
    let point_support=if independent{Some(rows(request,"pointSupport")?)}else{None};
    for (i,((before,after),editable))in parts.iter().zip(revised).zip(&domains).enumerate(){
        if before["id"]!=after["id"]{return Err("E_SCOPE: local edit cannot change component identity or order".into());}
        let support=if let Some(source)=point_support{
            b.charge(u64::try_from(source.len())?.checked_mul(16).ok_or("E_LIMIT: actual scoped ray result lookup")?,c)?;
            let mut matching=source.iter().filter(|entry|entry["component"]==before["id"]);
            let selected=matching.next().ok_or("E_EVIDENCE: selected geometry has no independent point support result")?;
            if matching.next().is_some(){return Err("E_EVIDENCE: ambiguous selected geometry ray proof".into());}
            let support=rows(selected,"vertices")?;
            if support.len()!=editable.len(){return Err("E_EVIDENCE: incomplete scoped surface point support".into());}
            Some(support)
        }else{None};
        for key in ["vertices","normals"]{
            let prior=rows(before,key)?;let new=rows(after,key)?;
            if prior.len()!=editable.len()||new.len()!=editable.len(){return Err("E_SCOPE: exact local vertex and normal incidence required".into());}
            for (j,can_edit) in editable.iter().enumerate(){
                b.charge(32,c)?;
                let a=prior[j].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual original surface vector")?;
                let z=new[j].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual fitted surface vector")?;
                if !can_edit{
                    if key=="vertices"&&a.iter().zip(z).any(|(x,y)|x.as_f64()!=y.as_f64()){
                        return Err("E_SCOPE: actual fitter changed an unaffected native position".into());
                    }
                    // Unchanged surface normals remain byte-for-byte, even
                    // if the geometric fit recomputed a whole normal array.
                    continue;
                }
                if z.iter().any(|v|v.as_f64().is_none_or(|x|!x.is_finite())){return Err("E_NUMERIC: finite edited surface vector".into());}
                if key=="vertices"&&a.iter().zip(z).any(|(x,y)|x.as_f64()!=y.as_f64()){
                    if support.is_some_and(|rows|rows[j]["vertex"].as_u64()!=Some(j as u64)||rows[j]["state"]!="heldout-point-supported"){
                        return Err("E_EVIDENCE: scoped geometry revision changes a point without independently held-out geometric support".into());
                    }
                    changed+=1;
                }
                result["components"][i][key][j]=new[j].clone();
            }
        }
    }
    Ok(json!({"asset":result,"changedVertices":changed,"untargetedState":"exactly-retained","authority":"pinned-prior-native-surface"}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_label_local_edit_protects_shared_boundary_and_unchanged_material_structure(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<22);
        let source=json!({"components":[{"id":"cloth","vertices":[[0,0,0],[1,0,0],[0,1,0],[0,-1,0]],
            "normals":[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],"triangles":[[0,1,2],[1,0,3]],
            "faceLabels":["hem","bodice"],"topologyVertices":[0,1,2,3],"material":7}],"joints":[{"id":"root"}]});
        let scope=json!({"schema":"asterion.surface-correction/1","regions":[{"component":"cloth","faceLabels":["hem"]}]});
        let scope_output=apply(&json!({"source":source,"scope":scope,"proposal":null}),&mut b,&cancel).unwrap();
        assert_eq!(scope_output["protected"],json!([{"component":"cloth","vertex":0},{"component":"cloth","vertex":1},{"component":"cloth","vertex":3}]));
        let mut fitted=source.clone();
        fitted["components"][0]["vertices"][2][2]=json!(0.1);
        fitted["components"][0]["normals"][0][1]=json!(0.1);
        fitted["components"][0]["material"]=json!(2);
        let edited=apply(&json!({"source":source,"scope":scope,"proposal":fitted}),&mut b,&cancel).unwrap();
        assert_eq!(edited["changedVertices"],1);
        assert_eq!(edited["asset"]["components"][0]["normals"][0],json!([0,0,1]));
        assert_eq!(edited["asset"]["components"][0]["material"],7);
        fitted["components"][0]["vertices"][0][2]=json!(0.1);
        assert!(apply(&json!({"source":source,"scope":scope,"proposal":fitted}),&mut b,&cancel).is_err());
    }

    #[test]
    fn component_material_correction_does_not_change_other_users_of_the_same_material(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<22);
        let source=json!({"components":[{"id":"cloth","material":0,"vertices":[[0,0,0]]},
            {"id":"strap","material":0,"vertices":[[1,0,0]]}],
            "materials":[{"base_color":[1.,1.,1.,1.],"metallic":0.,"roughness":0.6,"detailPin":"preserved"}]});
        let mut request=json!({"source":source,"proposal":null,"scope":{"schema":"asterion.surface-correction/1","mode":"material",
            "regions":[{"component":"cloth","faceLabels":null}],"materialEdits":[{"component":"cloth","roughness":0.2}]}});
        let output=apply(&request,&mut b,&c).unwrap();
        assert_eq!(output["asset"]["components"][0]["material"],1);
        assert_eq!(output["asset"]["components"][1],request["source"]["components"][1]);
        assert_eq!(output["asset"]["materials"][0],request["source"]["materials"][0]);
        assert_eq!(output["asset"]["materials"][1]["detailPin"],"preserved");
        request["scope"]["regions"][0]["faceLabels"]=json!(["hem"]);
        assert!(apply(&request,&mut b,&c).is_err());
    }


    #[test]
    fn scoped_refinement_splits_only_the_exact_native_face_and_retains_its_seams_and_source(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<22);
        let source=json!({"components":[{"id":"cloth","vertices":[[0,0,0],[1,0,0],[0,1,0],[0,-1,0]],
            "normals":[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],"triangles":[[0,1,2],[1,0,3]],
            "uv":[[0,0],[1,0],[0,1],[0,-1]],"faceLabels":["hem","bodice"],"topologyVertices":[0,1,2,3],
            "uvVertices":[0,1,2,3],"sourceVertexWeights":[[[0,1]],[[1,1]],[[2,1]],[[3,1]]],
            "sourceFaces":[[0],[1]],"uvCharts":[{"firstFace":0,"faceCount":2,"sourceFaces":[0,1]}],"weights":[],"joint_indices":[]}],
            "extras":{}});
        let scope=json!({"schema":"asterion.surface-correction/1","mode":"refine","maximumInsertedVertices":1,
            "regions":[{"component":"cloth","faceLabels":["hem"]}]});
        let output=apply(&json!({"source":source,"scope":scope,"proposal":null}),&mut b,&c).unwrap();
        let geometry=&output["asset"]["components"][0];
        assert_eq!(output["insertedVertices"],1);
        assert_eq!(geometry["triangles"],json!([[0,1,4],[1,2,4],[2,0,4],[1,0,3]]));
        assert_eq!(geometry["topologyVertices"],json!([0,1,2,3,4]));
        assert_eq!(geometry["uvCharts"][0]["sourceFaces"],json!([0,0,0,1]));
        assert_eq!(output["topologyChanges"][0]["retainedFaceIndicesBeforeAfter"],json!([[1,3]]));
    }

}
