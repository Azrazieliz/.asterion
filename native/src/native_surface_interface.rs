//! E03 contextual fit correction. The actual enrolled surface fitter, not
//! this view, derives boundary protection, UV alias constraints and geometry.
use super::*;

fn region_options(asset:&Value,b:&mut Budget<'_>)->Result<Value>{
    let parts=asset["components"].as_array().filter(|v|!v.is_empty()).ok_or("E_INTEGRITY: actual native surface components")?;
    let mut identities=BTreeSet::new();
    let mut result=Vec::new();
    let mut projected=0u64;
    for part in parts{
        b.charge(1,0)?;b.check()?;
        let id=operative::field(part,"id")?;
        if id.is_empty()||!identities.insert(id){return Err("E_INTEGRITY: native component identity".into());}
        let vertices=part["vertices"].as_array().ok_or("E_TYPE: actual surface vertices")?;
        let triangles=part["triangles"].as_array().ok_or("E_TYPE: actual surface triangles")?;
        let labels=part["faceLabels"].as_array().filter(|rows|rows.len()==triangles.len()).ok_or("E_INTEGRITY: actual face label incidence")?;
        if part["topologyVertices"].as_array().is_none_or(|rows|rows.len()!=vertices.len()){return Err("E_INTEGRITY: actual native topology correspondence".into());}
        projected=projected.checked_add((id.len() as u64).checked_add(8192).ok_or("E_LIMIT: component metadata")?).ok_or("E_LIMIT: native surface region projection")?;
        if projected>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: complete native component/face selection metadata".into());}
        let mut counts=BTreeMap::<&str,u64>::new();
        for row in labels{
            let label=row.as_str().filter(|s|!s.is_empty()).ok_or("E_TYPE: actual face label")?;
            b.charge(label.len()as u64+1,0)?;
            if !counts.contains_key(label){
                projected=projected.checked_add((label.len() as u64).checked_add(512).ok_or("E_LIMIT: face label metadata")?).ok_or("E_LIMIT: native surface region projection")?;
                if projected>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: complete native component/face selection metadata".into());}
            }
            let count=counts.entry(label).or_insert(0);*count=count.checked_add(1).ok_or("E_LIMIT: face label count")?;
        }
        result.push(json!({"component":id,"label":part["name"].as_str().unwrap_or(id),"triangleCount":triangles.len(),"vertexCount":vertices.len(),
            "faceLabels":counts.into_iter().map(|(label,count)|json!({"label":label,"triangleCount":count})).collect::<Vec<_>>()}));
    }
    Ok(Value::Array(result))
}
fn select_regions(choices:&Value,request:&Value,b:&mut Budget<'_>)->Result<Value>{
    let rows=request.as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: select actual surface regions")?;
    let options=choices.as_array().ok_or("E_INTEGRITY: native surface region choices")?;
    let mut selected=BTreeSet::new();let mut result=Vec::new();
    for row in rows{
        b.charge(1,0)?;
        let id=operative::field(row,"component")?;
        if !selected.insert(id){return Err("E_SCOPE: repeated component selection".into());}
        let part=options.iter().find(|p|p["component"]==id).ok_or("E_REFERENT: selected component absent from actual native surface")?;
        let face_labels=if row["faceLabels"].is_null(){Value::Null}else{
            let labels=row["faceLabels"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: select an actual native face label")?;
            let admitted=part["faceLabels"].as_array().ok_or("E_INTEGRITY: native face label metadata")?;
            let mut seen=BTreeSet::new();let mut valid=Vec::new();
            for label in labels{
                let label=label.as_str().ok_or("E_TYPE: selected actual face label")?;
                b.charge(admitted.len()as u64+1,0)?;
                if !seen.insert(label)||!admitted.iter().any(|r|r["label"]==label){return Err("E_SCOPE: selected label is not an actual unique surface label".into());}
                valid.push(json!(label));
            }Value::Array(valid)
        };
        result.push(json!({"component":id,"faceLabels":face_labels}));
    }
    Ok(Value::Array(result))
}
impl NativeSession{
    pub(super) fn retained_surface_correction(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if self.output_only||self.foreign_request(q)||q["hostView"]==true||q["outputView"]==true||
            q["namespace"]!=self.source.namespace()||q["revision"]!=self.source.revision(){return Err("E_PERMISSION: open the exact local 3D producer".into());}
        if self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(3))||!self.compute{
            return Ok(json!({"available":false,"reason":"no-local-3d-compute-grant"}));
        }
        let id=operative::field(q,"object")?;
        let Some(record)=self.generated.get(id)else{return Ok(json!({"available":false,"reason":"not-a-retained-surface-result"}));};
        let native=&record["payload"];
        if record["type"]!="media:mesh"||native["role"]!="executable.results"||native["nativeStateRetained"]!=true{return Ok(json!({"available":false}));}
        let construction=operative::field(native,"construction")?;
        let resource=operative::field(native,"resource")?;
        let retained=self.generated.get(construction).ok_or("E_INCOMPLETE: actual retained surface construction")?;
        let body=&retained["payload"];
        if retained["type"]!="owned:E03-construction"||body["exportVerification"]["state"]!="verified-structure"||!body["surfaceProducer"].is_string(){
            return Ok(json!({"available":false,"reason":"no-structurally-observed-retained-surface"}));
        }
        let info=self.resource_info_bounded(resource,b)?;
        if !self.artifacts.contains_key(resource)||info["construction"]!=construction||info["mime"]!="model/gltf-binary"{return Err("E_INTEGRITY: actual retained surface artifact pin".into());}
        for(identity,payload)in [(id,native),(construction,body),(resource,&info)]{
            self.retained_output_right(identity,payload,"local")?;self.check_output_retention(&payload["consumption"],"local",&cancel)?;
        }
        let operation=operative::field(body,"surfaceProducer")?;
        let _projection=self.reserve_external(b.limits.memory_bytes/8)?;
        let regions=region_options(&body["asset"],b)?;
        let root=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: native producer profile")?;
        let root=self.source.record("objects",&root.object.to_string(),b)?.ok_or("E_INCOMPLETE: native profile record")?;
        let mut choices=Vec::new();
        for object in root["payload"]["content"]["executable.production"].as_array().into_iter().flatten(){
            b.charge(1,0)?;
            let object=object.as_str().ok_or("E_TYPE: actual production object")?;
            let declaration=self.source.record("objects",object,b)?.ok_or("E_REFERENT: actual surface action")?;
            for(action,signed)in declaration["payload"]["actions"].as_object().into_iter().flatten(){
                if signed["operation"]!=operation||signed["taskOperation"].is_string(){continue;}
                let binding=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":object,"action":action});
                let(_,_,signed,mechanism,actual)=self.ordinary_action_binding(&binding,b,&cancel)?;
                let contract:operative::contracts::Contract=serde_json::from_value(mechanism["payload"]["contract"].clone())?;
                if actual!=operation||!contract.effects.is_empty()||!["nativeSurfaceCorrection","nativeInputs","instruction","referenceCameras","surfaceFit"].iter().all(|role|contract.inputs.contains_key(*role)){continue;}
                if signed["inputs"].as_object().is_some_and(|fields|["nativeSurfaceCorrection","nativeInputs","instruction","referenceCameras","surfaceFit","surfaceConstruction","solidReconstruction","rigAcquisition","nativeConstruction"].iter().any(|role|fields.contains_key(*role))){continue;}
                let Some(slot)=declaration["payload"]["inputSlots"].as_array().into_iter().flatten().find(|row|row["id"]=="source"&&row["multiple"]==true)else{continue;};
                let mut slot=slot.clone();slot["required"]=json!(true);slot["label"]=json!("Independent reference views for the selected surface");
                choices.push(json!({"object":object,"action":action,"title":declaration["payload"]["title"],"sourceSlot":slot}));
            }
        }
        if q["operation"]=="prepare"{
            let result=json!({"available":!choices.is_empty(),"namespace":self.source.namespace(),"revision":self.source.revision(),
                "object":id,"construction":construction,"regions":regions,"choices":choices,"scope":"actual-native-component-and-face-label-fit","requiresReferenceViews":true,"requestModes":["geometry","material","refine"],"modeAdmission":"actual-signed-producer-and-returned-scope-verification"});
            b.output(&result)?;return Ok(result);
        }
        if q["operation"]!="invoke"{return Err("E_OPERATION: retained surface correction".into());}
        let choice=choices.iter().find(|row|row["object"]==q["productionObject"]&&row["action"]==q["action"]).ok_or("E_PERMISSION: actual compatible surface producer")?;
        let selected=select_regions(&regions,&q["regions"],b)?;
        let mode=q["mode"].as_str().unwrap_or("geometry");
        let instruction=operative::field(q,"instruction")?.trim();if instruction.is_empty(){return Err("E_TYPE: describe the selected surface correction".into());}
        let mut scope=json!({"schema":"asterion.surface-correction/1","source":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":construction},"regions":selected});
        let native_inputs=match mode{
            "geometry"=>{
                let originals=q["sources"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: independent original reference views are required for an evidence-based surface fit")?;
                if !q["materialEdits"].is_null()||!q["maximumInsertedVertices"].is_null(){return Err("E_SCOPE: geometry fitting cannot silently apply another correction mode".into());}
                json!({"source":originals})
            },
            "material"=>{
                if q["sources"].as_array().is_some_and(|v|!v.is_empty())||!q["maximumInsertedVertices"].is_null(){return Err("E_SCOPE: material correction must not substitute reference geometry".into());}
                let rows=selected.as_array().ok_or("E_TYPE: actual selected components")?;
                let edits=q["materialEdits"].as_array().filter(|v|v.len()==rows.len()).ok_or("E_SCOPE: one explicit material correction per selected complete component")?;
                let mut expected=BTreeSet::new();
                for row in rows{if !row["faceLabels"].is_null()||!expected.insert(operative::field(row,"component")?){return Err("E_SCOPE: material correction cannot broaden a face-label cut".into());}}
                for edit in edits{
                    b.charge(1,0)?;let component=operative::field(edit,"component")?;
                    if !expected.remove(component)||edit.as_object().is_none_or(|m|m.len()<2||m.keys().any(|key|!matches!(key.as_str(),"component"|"baseColor"|"metallic"|"roughness"))){return Err("E_SCOPE: exact selected material fields and component".into());}
                    let unit=|v:&Value|v.as_f64().is_some_and(|n|n.is_finite()&&(0. ..=1.).contains(&n));
                    if edit.get("baseColor").is_some_and(|v|v.as_array().is_none_or(|v|v.len()!=4||!v.iter().all(unit)))||
                        ["metallic","roughness"].iter().any(|key|edit.get(*key).is_some_and(|v|!unit(v))){return Err("E_RANGE: finite native material values in the admitted unit interval".into());}
                }
                scope["mode"]=json!("material");scope["materialEdits"]=q["materialEdits"].clone();json!({})
            },
            "refine"=>{
                if q["sources"].as_array().is_some_and(|v|!v.is_empty())||!q["materialEdits"].is_null(){return Err("E_SCOPE: native face refinement must not substitute reference geometry or material".into());}
                let bound=q["maximumInsertedVertices"].as_u64().filter(|v|*v>0).ok_or("E_TYPE: bounded selected refinement extent")?;
                let mut count=0u64;
                for row in selected.as_array().ok_or("E_TYPE: selected regions")?{
                    let part=regions.as_array().and_then(|v|v.iter().find(|p|p["component"]==row["component"])).ok_or("E_SCOPE: actual selected component")?;
                    if row["faceLabels"].is_null(){count=count.checked_add(part["triangleCount"].as_u64().ok_or("E_INTEGRITY: selected face count")?).ok_or("E_LIMIT: refinement extent")?;}
                    else{for label in row["faceLabels"].as_array().ok_or("E_TYPE: selected face labels")?{
                        let n=part["faceLabels"].as_array().and_then(|v|v.iter().find(|p|p["label"]==*label)).and_then(|p|p["triangleCount"].as_u64()).ok_or("E_INTEGRITY: selected face incidence")?;
                        count=count.checked_add(n).ok_or("E_LIMIT: refinement extent")?;
                    }}
                }
                if count==0||count>bound{return Err("E_RESOURCE_EXHAUSTED: selected native faces exceed the explicit refinement limit".into());}
                scope["mode"]=json!("refine");scope["maximumInsertedVertices"]=json!(bound);json!({})
            },
            _=>return Err("E_TYPE: exact native surface correction mode".into()),
        };
        // The signed owned producer alone applies the edit and reimports the
        // actual GLB. The interface verifies its returned scope and actual
        // retained state; it never implements its own fitting/subdivision.
        let request=json!({"operation":"invoke","namespace":self.source.namespace(),"revision":self.source.revision(),"object":choice["object"],"action":choice["action"],
            "selection":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id,"surfaceRegions":selected},
            "inputs":{"instruction":instruction,"nativeInputs":native_inputs,"nativeSurfaceCorrection":scope,"referenceCameras":[],"surfaceFit":null,
                "surfaceConstruction":null,"solidReconstruction":null,"nativeConstruction":null}});
        let provenance=json!({"source":id,"construction":construction,"regions":selected,"scope":"owned-native-surface-correction",
            "mode":mode,"canonicalPublication":false});
        let construction=construction.to_owned();
        let mut result=self.action_form(&request,b,cancel)?;
        let prior=&self.generated.get(&construction).ok_or("E_INTEGRITY: retained original surface")?["payload"];
        let current=&self.generated.get(operative::field(&result,"construction")?).ok_or("E_INTEGRITY: actual corrected surface")?["payload"];
        let proof=&current["surfaceCorrection"];
        if current["exportVerification"]["state"]!="verified-structure"||proof["source"]!=scope["source"]||proof["regions"]!=selected{
            return Err("E_INTEGRITY: actual owned surface correction and decoded structure verification required".into());
        }
        let old=&prior["asset"];let new=&current["asset"];
        let extent=crate::native_program::value_bytes(old,b.limits.memory_bytes,0)?.checked_add(crate::native_program::value_bytes(new,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: actual surface comparison")?;
        b.charge(extent.div_ceil(16)+1,0)?;
        if mode=="material"{
            if proof["untargetedState"]!="exactly-retained"||proof["changedVertices"]!=0||
                proof["materialChanges"].as_array().is_none_or(|v|v.len()!=selected.as_array().map_or(0,Vec::len)){
                return Err("E_INTEGRITY: actual scoped material change witness".into());
            }
            let old_parts=old["components"].as_array().ok_or("E_INTEGRITY: prior native components")?;
            let new_parts=new["components"].as_array().filter(|v|v.len()==old_parts.len()).ok_or("E_INTEGRITY: corrected native components")?;
            let old_materials=old["materials"].as_array().ok_or("E_INTEGRITY: original native material catalog")?;
            let new_materials=new["materials"].as_array().filter(|v|v.len()==old_materials.len()+selected.as_array().map_or(0,Vec::len)).ok_or("E_INTEGRITY: appended private material revisions")?;
            if !new_materials.starts_with(old_materials){return Err("E_SCOPE: original shared material changed".into());}
            for (a,z) in old_parts.iter().zip(new_parts){
                let edit=q["materialEdits"].as_array().and_then(|v|v.iter().find(|v|v["component"]==a["id"]));
                if let Some(edit)=edit{
                    let keys=a.as_object().ok_or("E_INTEGRITY: prior component fields")?;
                    let target=z.as_object().filter(|v|v.len()==keys.len()).ok_or("E_INTEGRITY: corrected component fields")?;
                    if keys.iter().any(|(key,value)|key!="material"&&target.get(key)!=Some(value)){return Err("E_SCOPE: material correction modified native geometry or other fields".into());}
                    let old_index=usize::try_from(a["material"].as_u64().ok_or("E_INTEGRITY: prior material index")?)?;
                    let index=usize::try_from(z["material"].as_u64().ok_or("E_INTEGRITY: new material index")?)?;
                    let material=new_materials.get(index).filter(|_|index>=old_materials.len()).ok_or("E_SCOPE: actual selected private material")?;
                    let original=old_materials.get(old_index).ok_or("E_INTEGRITY: original selected material")?;
                    if material==original{return Err("E_SCOPE: material edit did not actually change the selected material".into());}
                    for (field,key) in [("baseColor","base_color"),("metallic","metallic"),("roughness","roughness")]{
                        if let Some(value)=edit.get(field){if material.get(key)!=Some(value){return Err("E_INTEGRITY: actual selected material value differs".into());}}
                    }
                    if !proof["materialChanges"].as_array().is_some_and(|rows|rows.iter().any(|row|row["component"]==a["id"]&&row["priorMaterial"]==old_index&&row["material"]==index)){return Err("E_INTEGRITY: material mapping differs from actual native result".into());}
                }else if a!=z{return Err("E_SCOPE: unselected native component changed".into());}
            }
        }else if mode=="refine"{
            let count=proof["insertedVertices"].as_u64().filter(|v|*v>0&&*v<=scope["maximumInsertedVertices"].as_u64().unwrap_or(0)).ok_or("E_INTEGRITY: actual inserted native vertex extent")?;
            let old_parts=old["components"].as_array().ok_or("E_INTEGRITY: prior native components")?;
            let new_parts=new["components"].as_array().filter(|v|v.len()==old_parts.len()).ok_or("E_INTEGRITY: refined native components")?;
            let edits=proof["topologyChanges"].as_array().filter(|v|v.len()==selected.as_array().map_or(0,Vec::len)).ok_or("E_INTEGRITY: actual refined component mappings")?;
            let mut inserted=0u64;
            for(a,z)in old_parts.iter().zip(new_parts){
                if selected.as_array().is_some_and(|v|v.iter().any(|r|r["component"]==a["id"])){
                    let before=a["vertices"].as_array().ok_or("E_INTEGRITY: original vertex extent")?;
                    let after=z["vertices"].as_array().filter(|v|v.starts_with(before)).ok_or("E_SCOPE: refinement changed existing native vertices")?;
                    inserted=inserted.checked_add((after.len()-before.len())as u64).ok_or("E_LIMIT: actual refinement extent")?;
                    if !edits.iter().any(|row|row["component"]==a["id"]&&row["operation"]=="interior-face-star-subdivision"){return Err("E_INTEGRITY: actual native face subdivision evidence".into());}
                }else if a!=z{return Err("E_SCOPE: refinement changed an unselected native component".into());}
            }
            if inserted!=count{return Err("E_INTEGRITY: actual refinement extent differs from its owned witness".into());}
        }
        result["surfaceCorrectionEvidence"]=proof.clone();
        result["correction"]=provenance;b.output(&result)?;Ok(result)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn selection_is_resolved_against_actual_component_and_label_incidence(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(Limits::default(),&cancel);
        let regions=json!([{"component":"cloth","faceLabels":[{"label":"hem"},{"label":"body"}]}]);
        assert_eq!(select_regions(&regions,&json!([{"component":"cloth","faceLabels":["hem"]}]),&mut b).unwrap(),json!([{"component":"cloth","faceLabels":["hem"]}]));
        assert!(select_regions(&regions,&json!([{"component":"cloth","faceLabels":["invented"]}]),&mut b).is_err());
        assert!(select_regions(&regions,&json!([{"component":"other","faceLabels":null}]),&mut b).is_err());
    }
}
