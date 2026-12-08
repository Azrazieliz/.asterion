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
                "object":id,"construction":construction,"regions":regions,"choices":choices,"scope":"actual-native-component-and-face-label-fit","requiresReferenceViews":true});
            b.output(&result)?;return Ok(result);
        }
        if q["operation"]!="invoke"{return Err("E_OPERATION: retained surface correction".into());}
        let choice=choices.iter().find(|row|row["object"]==q["productionObject"]&&row["action"]==q["action"]).ok_or("E_PERMISSION: actual compatible surface producer")?;
        let selected=select_regions(&regions,&q["regions"],b)?;
        let originals=q["sources"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: independent original reference views are required for an evidence-based surface fit")?;
        let instruction=operative::field(q,"instruction")?.trim();if instruction.is_empty(){return Err("E_TYPE: describe the selected surface correction".into());}
        let scope=json!({"schema":"asterion.surface-correction/1","source":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":construction},"regions":selected});
        // Only actual selected originals are forwarded. The owned producer
        // acquires the camera and fit constraints; the native surface-edit
        // law derives locked vertices and seams, fits, and reimports GLB.
        let request=json!({"operation":"invoke","namespace":self.source.namespace(),"revision":self.source.revision(),"object":choice["object"],"action":choice["action"],
            "selection":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id,"surfaceRegions":selected},
            "inputs":{"instruction":instruction,"nativeInputs":{"source":originals},"nativeSurfaceCorrection":scope,"referenceCameras":[],"surfaceFit":null,
                "surfaceConstruction":null,"solidReconstruction":null,"nativeConstruction":null}});
        let provenance=json!({"source":id,"construction":construction,"regions":selected,"scope":"owned-native-surface-fit",
            "canonicalPublication":false});
        let mut result=self.action_form(&request,b,cancel)?;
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
