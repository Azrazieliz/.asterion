//! Ordinary derivative actions use the same signed declarations and retained
//! native results as the web host. A form does not grant compute, foreign
//! access or canonical effects; those remain the opening host's capabilities.
use super::*;

fn picked_editable_geometry(session:&NativeSession,source:&PackageSnapshot,q:&Value,b:&mut Budget<'_>)->Result<(Value,Value)>{
    if source.namespace()!=session.source.namespace()||source.revision()!=session.source.revision()||session.output_only{
        return Err("E_SCOPE: picked surface finish belongs to this exact local editable file".into());
    }
    let selection=&session.view_state["selected"];
    if q.get("selection").is_some_and(|value|value!=selection)||session.foreign_request(selection)||
        selection["revision"]!=session.source.revision()||selection["namespace"]!=session.source.namespace()||
        selection["outputView"]==true{
        return Err("E_SCOPE: select a surface in this exact opened model before changing its finish".into());
    }
    let id=operative::field(selection,"object")?;
    let node=selection["node"].as_u64().ok_or("E_SCOPE: pick a visible surface on the model")?;
    let primitive=selection["primitive"].as_u64().ok_or("E_SCOPE: pick actual geometry, not an empty preview")?;
    let retained=session.generated.get(id).ok_or("E_REFERENT: selected editable model is not retained")?;
    let asset=&retained["payload"];
    session.retained_output_right(id,asset,"local")?;
    if retained["type"]!="media:mesh"||asset["mime"]!="model/gltf-binary"||asset["originalRepresentationRetained"]!=true||
        asset["glbSurfaceFinishControl"]!=q["object"]{
        return Err("E_SCOPE: selected result does not own the requested contextual finish action".into());
    }
    let scene=asset["scene"].as_u64().ok_or("E_BINDING: editable result has no exact original scene selection")?;
    let resource=operative::field(asset,"resource")?;
    let document=session.generated.get(resource).ok_or("E_REFERENT: immutable edited scene resource")?;
    session.retained_output_right(resource,&document["payload"],"local")?;
    if document["payload"]["consumption"]!=asset["consumption"]{
        return Err("E_BINDING: selected model and artifact do not share the same retained authority".into());
    }
    let info=session.resource_info_bounded(resource,b)?;
    let sha=info["sha256"].as_str().filter(|s|s.len()==64).ok_or("E_BINDING: actual retained original mesh digest")?;
    if info["sha256"]!=asset["revisedScene"]||info["mime"]!=asset["mime"]{
        return Err("E_CONFLICT: selected surface's exact resource has changed".into());
    }
    b.charge(256+u64::try_from(id.len()+resource.len())?,0)?;
    Ok((json!({"namespace":source.namespace(),"revision":source.revision(),"object":resource}),
        json!({"node":node,"primitive":primitive,"scene":scene,"sourceSha256":sha})))
}

fn cooperation_handle(offer:&Value)->Value{
    let mut value=serde_json::Map::new();
    for key in ["namespace","revision","operation","lease","lease_epoch","generation","selector","binding"]{
        if let Some(field)=offer.get(key){value.insert(key.into(),field.clone());}
    }Value::Object(value)
}
fn vocal_selection(voice:&Value,selection:&Value)->Result<Option<(u64,u64,Value)>>{
    let Some(window)=selection.get("vocalSampleWindow")else{return Ok(None);};
    let path=selection["nativePath"].as_str().filter(|path|path.strip_prefix("/performance/units/")
        .and_then(|index|index.parse::<usize>().ok()).is_some()).ok_or("E_SCOPE: selected exact retained phoneme")?;
    let unit=voice["payload"].pointer(path).ok_or("E_REFERENT: selected exact retained phoneme")?;
    let a=unit["startSample"].as_u64().ok_or("E_TYPE: exact retained phoneme start")?;
    let z=unit["endSample"].as_u64().filter(|z|*z>a).ok_or("E_TYPE: exact retained phoneme end")?;
    if window["start"]!=a||window["end"]!=z{return Err("E_CONFLICT: explicit timing differs from the selected exact phoneme".into());}
    Ok(Some((a,z,window["currentRequestedHz"].clone())))
}

fn vector_card_title(value:&Value,fallback:&str)->String{
    let title=value.as_str().unwrap_or("").trim();
    if title.is_empty(){fallback.into()}else{title.chars().take(96).collect()}
}

impl NativeSession{
    pub(super) fn retained_scene_options(&self,slot:&mut Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<()>{
        if slot["semanticRole"]!="asterion:spatial/retained-scene"||slot["multiple"]!=false||
            slot["requiresQuery"]!=true{return Err("E_BINDING: actual editable 3D scene selector".into());}
        let memory=b.limits.memory_bytes;let mut retained=0u64;
        let allow_measured=slot["nativeOnlyMeasuredOptics"]==true;
        for offer in slot["offers"].as_array_mut().ok_or("E_TYPE: saved editable 3D scene offers")?{
            let mut options=Vec::new();let mut unique=BTreeSet::new();
            let mut q=cooperation_handle(offer);
            q["operation"]=json!("scan");q["kind"]=json!("objects");q["limit"]=json!(8);
            q["filter"]=json!({"op":"eq","left":{"path":"/type"},"right":{"literal":"owned:E03-editable-scene-reference"}});
            for _ in 0..8{
                let available=memory.checked_sub(retained).ok_or("E_LIMIT: retained 3D result choices")?;
                let response=b.with_memory_cap(available,|b|self.query_metered_retained(&q,b,cancel.clone(),"local"))?;
                let extent=crate::native_program::value_bytes(&response,available,0)?;
                for row in response["records"].as_array().ok_or("E_TYPE: saved editable 3D results")?{
                    b.charge(1,0)?;
                    let item=&row["payload"];
                    let measured=allow_measured&&matches!(item["representation"].as_str(),Some("native-inspectable-metric-scene"|"native-inspectable-affine-optical-scene"|"native-inspectable-ideal-mirror"|"native-inspectable-uv-conductor"|"native-inspectable-dielectric-slab"|"native-inspectable-participating-medium"))&&
                        item["conventionalExportAvailable"]==false;
                    if item["representation"]!="editable-metric-scene"&&!measured{continue;}
                    let Some(id)=item["construction"].as_str().filter(|id|id.starts_with(&format!("{}:",offer["namespace"].as_str().unwrap_or(""))))
                        else{continue;};
                    if !unique.contains(id){
                        retained=retained.checked_add(2048+id.len()as u64).filter(|v|v.checked_add(extent).is_some_and(|n|n<=memory))
                            .ok_or("E_LIMIT: actual retained scene result options")?;
                        unique.insert(id.to_owned());
                        options.push(json!({"object":id,"title":vector_card_title(&item["title"],&format!("Saved editable scene {}",options.len()+1))}));
                    }
                }
                if response["complete"]==true{break;}
                q["cursor"]=response["next"].clone();
            }
            offer["retainedSceneOptions"]=json!(options);
        }
        Ok(())
    }

    pub(super) fn vector_result_options(&self,slot:&mut Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<()> {
        if slot["semanticRole"]!="asterion:artwork/planar-drawing-source"||slot["multiple"]!=false
            ||slot["requiresQuery"]!=true{return Err("E_BINDING: native editable-vector result selection".into());}
        let maximum=slot["maximumCanvasPixels"].as_u64().ok_or("E_LIMIT: editable vector canvas pixels")?;
        let offers=slot["offers"].as_array_mut().ok_or("E_TYPE: editable drawing source offers")?;
        let mut live=0u64;let memory=b.limits.memory_bytes;
        for offer in offers{
            let mut rows=Vec::new();let mut cursor=Value::Null;let mut complete=false;
            let mut query=cooperation_handle(offer);
            query["kind"]=json!("objects");query["operation"]=json!("scan");query["limit"]=json!(8);
            query["filter"]=json!({"op":"and","terms":[
                {"op":"eq","left":{"path":"/type"},"right":{"literal":"media:image"}},
                {"op":"eq","left":{"path":"/payload/analyticConstruction"},"right":{"literal":true}},
                {"op":"eq","left":{"path":"/payload/parts"},"right":{"literal":[]}}]});
            // Native query and its normal clipped lease settlement remain the
            // authority. Never insert a result by scanning under E01 self.
            for _ in 0..8{
                query["cursor"]=cursor;
                let available=memory.checked_sub(live).ok_or("E_LIMIT: retained vector result summaries")?;
                let response=b.with_memory_cap(available,|b|self.query_metered_retained(&query,b,cancel.clone(),"local"))?;
                let page=response["records"].as_array().ok_or("E_TYPE: actual editable-result page")?;
                let page_extent=crate::native_program::value_bytes(&response,available,0)?;
                for record in page{
                    b.charge(1,0)?;
                    let data=&record["payload"];
                    let Some(object)=data["construction"].as_str()else{continue;};
                    if data["nativeConstruction"]["schema"]!="asterion.analytic-drawing-state/1"||
                        data["width"].as_u64().zip(data["height"].as_u64()).and_then(|(w,h)|w.checked_mul(h))
                            .is_none_or(|pixels|pixels==0||pixels>maximum){continue;}
                    let Some(layers)=data["layers"].as_array()else{continue;};
                    let reserve=(layers.len()as u64).checked_mul(448).and_then(|n|n.checked_add(8192))
                        .ok_or("E_LIMIT: editable layer labels")?;
                    live=live.checked_add(reserve).filter(|n|n.checked_add(page_extent).is_some_and(|v|v<=memory))
                        .ok_or("E_RESOURCE_EXHAUSTED: editable layer choices")?;
                    let mut controls=Vec::new();
                    for (at,layer) in layers.iter().enumerate(){
                        b.charge(1,0)?;
                        if layer["independentPlanar"]!=true||layer.get("transform").is_some_and(|x|!x.is_null())
                            ||layer["layers"].as_array().is_some_and(|x|!x.is_empty()){continue;}
                        let label=layer["regions"].get(0).or_else(||layer["paths"].get(0))
                            .and_then(|path|path.get("role")).unwrap_or(&layer["id"]);
                        controls.push(json!({"value":at+1,"label":vector_card_title(label,&format!("Layer {}",at+1))}));
                    }
                    if !controls.is_empty(){
                        rows.push(json!({"object":object,"title":vector_card_title(&data["title"],&format!("Saved drawing {}",rows.len()+1)),
                            "layers":controls}));
                    }else{live=live.saturating_sub(reserve);}
                }
                complete=response["complete"]==true;
                if complete{break;}
                cursor=response["next"].clone();
            }
            offer["vectorDrawingOptions"]=json!(rows);
            offer["vectorDrawingRosterComplete"]=json!(complete);
        }Ok(())
    }

    fn prior_vector_options(&self,operation:&str,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let mut options=vec![json!({"label":"Create a new animation","value":""})];
        let mut seen=BTreeSet::new();let mut cursor=Value::Null;let mut live=8192u64;
        let memory=b.limits.memory_bytes;
        let mut query=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),
            "operation":"scan","kind":"objects","limit":8,
            "filter":{"op":"and","terms":[{"op":"eq","left":{"path":"/type"},"right":{"literal":"media:animation"}},
                {"op":"eq","left":{"path":"/payload/vectorProducer"},"right":{"literal":operation}}]}});
        let mut accept=|record:&Value,b:&mut Budget<'_>|->Result<()>{
            b.charge(1,0)?;
            let data=&record["payload"];
            if record["type"]!="media:animation"||data["vectorProducer"]!=operation{return Ok(());}
            let id=operative::field(record,"id")?;let construction=operative::field(data,"construction")?;
            self.retained_output_right(id,data,"local")?;
            if !seen.contains(construction){
                live=live.checked_add(2048+construction.len()as u64).filter(|n|*n<=memory/8)
                    .ok_or("E_RESOURCE_EXHAUSTED: exact prior animation choices")?;
                seen.insert(construction.to_owned());
                options.push(json!({"label":vector_card_title(&data["title"],&format!("Retained animation {}",options.len())),
                    "value":construction}));
            }Ok(())
        };
        // Prefer currently retained ordinary results, then exact saved ones.
        for record in self.generated.values().take(512){accept(record,b)?;}
        for _ in 0..8{
            query["cursor"]=cursor;
            let response=b.with_memory_cap(memory.saturating_sub(memory/8),|b|self.query_metered(&query,b,cancel.clone()))?;
            for record in response["records"].as_array().ok_or("E_TYPE: actual saved vector animations")?{accept(record,b)?;}
            if response["complete"]==true{break;}
            cursor=response["next"].clone();
        }
        Ok(json!({"id":"previousVectorAnimation","label":"Reopen an animation","type":"choice","default":"","options":options}))
    }
}

impl NativeSession{
    pub(super) fn action_cooperation(&self,payload:&Value,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<(Vec<Value>,Vec<Value>)>{
        let declared=payload["cooperationSlots"].as_array();
        if !payload["producerRole"].is_string()&&declared.is_none_or(Vec::is_empty){return Ok((Vec::new(),Vec::new()));}
        let available=self.contextual_clips_metered(cancel,b)?.into_iter().flat_map(|clip|clip["offers"].as_array().cloned().unwrap_or_default())
            .filter(|offer|offer["bindingStatus"]=="bound").collect::<Vec<_>>();
        let producers=available.iter().filter(|offer|payload["producerRole"].is_string()&&offer["semanticRole"]==payload["producerRole"]).cloned().collect();
        let mut slots=Vec::new();let mut ids=BTreeSet::new();
        for declaration in declared.into_iter().flatten(){
            b.charge(1,0)?;let id=operative::field(declaration,"id")?;let role=operative::field(declaration,"semanticRole")?;
            if id.is_empty()||role.is_empty()||!ids.insert(id.to_owned())||!declaration["multiple"].is_boolean(){return Err("E_TYPE: unique declared native cooperation slot".into());}
            let required=declaration.get("requiredContract").map(|value|serde_json::from_value::<operative::contracts::Contract>(value.clone())).transpose()?;
            let fingerprint=required.as_ref().map(operative::contracts::Contract::fingerprint).transpose()?;
            let mut slot=declaration.clone();slot["requiredFingerprint"]=json!(fingerprint);
            let related=declaration.get("requiredRelatedContracts").filter(|value|!value.is_null()).map(|value|value.as_object().ok_or("E_TYPE: related cooperation requirements")).transpose()?;
            let mut selected=Vec::new();
            for primary in available.iter().filter(|offer|offer["semanticRole"]==role&&
                declaration["operation"].as_str().is_none_or(|name|offer["operation"]==name)&&
                declaration["requiredProfile"].as_str().is_none_or(|profile|offer["profile"]==profile)&&
                fingerprint.as_ref().is_none_or(|required|offer["binding"]["requirement"]==*required)&&
                (declaration["requiresQuery"]!=true||offer["grantedOperations"].as_array().is_some_and(|operations|operations.iter().any(|operation|operation=="query")))){
                let mut offer=primary.clone();let mut complete=true;
                if role=="asterion:character/spatialSceneSource"{
                    let operation=operative::field(primary,"operation")?;
                    let subtitle=if let Some(variant)=operation.strip_prefix("character.surface.measured-rig-variant-"){
                        format!("Measured rig {}",variant)
                    }else{match operation{
                        "character.surface.read-adjusted-reconstruction"=>"Adjusted anatomy",
                        "character.surface.read-editable-reconstruction"=>"Reconstructed anatomy",
                        "character.surface.read-reconstructed-rig"=>"Reconstructed rig",
                        "character.surface.read-composed-rig-appearance"=>"Composed rig and appearance",
                        _=>"Measured rig and appearance",
                    }.to_owned()};
                    let label=primary["title"].as_str().filter(|title|!title.is_empty()).unwrap_or("Character");
                    b.charge((label.len()+subtitle.len())as u64+1,0)?;
                    offer["title"]=json!(format!("{label} · {subtitle}"));
                }
                if role=="asterion:character/portableDiffuseView"{
                    let subtitle=match operative::field(primary,"operation")?{
                        "character.surface.export-adjusted-reconstruction"=>"Adjusted diffuse GLB",
                        "character.surface.export-editable-reconstruction"=>"Original diffuse GLB",
                        _=>continue,
                    };
                    let label=primary["title"].as_str().filter(|title|!title.is_empty()).unwrap_or("Character");
                    b.charge((label.len()+subtitle.len())as u64+1,0)?;
                    offer["title"]=json!(format!("{label} · {subtitle}"));
                }
                for(name,requirement)in related.into_iter().flatten(){
                    b.charge(1,0)?;
                    if name.is_empty()||primary.get(name).is_some()||name=="drivers"||name=="related"{return Err("E_TYPE: related cooperation handle key collides with primary scope".into());}
                    let contract:operative::contracts::Contract=serde_json::from_value(requirement["requiredContract"].clone())?;
                    let wanted=contract.fingerprint()?;
                    let matches=available.iter().filter(|candidate|candidate["namespace"]==primary["namespace"]&&candidate["revision"]==primary["revision"]&&
                        candidate["semanticRole"]==requirement["semanticRole"]&&candidate["binding"]["requirement"]==wanted&&
                        requirement["operation"].as_str().is_none_or(|operation|candidate["operation"]==operation)).collect::<Vec<_>>();
                    // Ambiguous verifier choices need a narrower signed
                    // requirement; selection order is not authority.
                    if matches.len()!=1{complete=false;break;}
                    offer[name]=cooperation_handle(matches[0]);
                }
                if complete{selected.push(offer);}
            }
            slot["offers"]=json!(selected);
            b.output(&slot)?;slots.push(slot);
        }Ok((producers,slots))
    }
    pub(super) fn validate_action_cooperation(&self,payload:&Value,inputs:&serde_json::Map<String,Value>,contract:&operative::contracts::Contract,
            b:&mut Budget<'_>,cancel:&AtomicBool)->Result<()>{
        if payload["cooperationSlots"].as_array().is_none_or(Vec::is_empty){return Ok(());}
        let(_,slots)=self.action_cooperation(payload,b,cancel)?;
        for slot in slots{
            let id=operative::field(&slot,"id")?;
            if !contract.inputs.contains_key(id){return Err("E_INCOMPLETE: native cooperation slot is not an actual mechanism input".into());}
            let value=inputs.get(id).unwrap_or(&Value::Null);let selected=if slot["multiple"]==true{
                if value.is_null(){Vec::new()}else{value.as_array().ok_or("E_TYPE: multiple native operation selections")?.iter().collect::<Vec<_>>()}
            }else if value.is_null(){Vec::new()}else{vec![value]};
            if slot["required"]==true&&selected.is_empty(){return Err("E_INCOMPLETE: required native cooperation is not selected".into());}
            let offered=slot["offers"].as_array().ok_or("E_INTERNAL: actual cooperation offers")?;
            if selected.len()>offered.len()||slot["maximumSelections"].as_u64().is_some_and(|maximum|selected.len()as u64>maximum){return Err("E_SCOPE: native cooperation selection extent".into());}
            let mut seen=BTreeSet::new();
            for selection in selected{
                let fields=selection.as_object().ok_or("E_TYPE: native cooperation handle")?;
                let related=slot["requiredRelatedContracts"].as_object();
                if fields.keys().any(|key|!matches!(key.as_str(),"namespace"|"revision"|"operation"|"lease"|"lease_epoch"|"generation"|"selector"|"binding"|"drivers")&&!related.is_some_and(|requirements|requirements.contains_key(key))){
                    return Err("E_PERMISSION: a cooperation choice cannot add producer inputs or host authority".into());
                }
                let key=(operative::field(selection,"namespace")?,operative::field(selection,"revision")?,operative::field(selection,"operation")?);
                if !seen.insert(key){return Err("E_IDENTITY: duplicate native cooperation selection".into());}
                let found=offered.iter().any(|offer|["namespace","revision","operation","lease","lease_epoch","generation","binding"].iter()
                    .all(|field|selection.get(*field).is_some()&&selection[*field]==offer[*field])&&
                    selection.get("selector").is_none_or(|selector|selector.as_str().is_some_and(|value|value==offer["selector"].as_str().unwrap_or("")))&&
                    related.into_iter().flatten().all(|(name,_)|selection.get(name).is_some()&&selection[name]==offer[name]));
                if !found{return Err("E_REVOKED: selected native cooperation is unavailable, stale or not exactly compatible".into());}
                if let Some(drivers)=selection.get("drivers"){
                    if slot["semanticRole"]!="asterion:motion/sample-times"||drivers.as_array().is_none_or(|rows|rows.iter().any(|id|id.as_str().is_none_or(str::is_empty))){
                        return Err("E_TYPE: selected source-owned Motion driver identifiers".into());
                    }
                }
                b.charge(crate::native_program::value_bytes(selection,b.limits.memory_bytes,0)?.div_ceil(32)+1,0)?;
            }
        }Ok(())
    }
    pub(super) fn bind_action_document(&self,q:&Value,inputs:&mut serde_json::Map<String,Value>,contract:&operative::contracts::Contract,
            b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()> {
        if !contract.inputs.contains_key("documentSource")||inputs.get("documentAction").and_then(Value::as_str)!=Some("revise-selected"){return Ok(());}
        let selection=q.get("selection").unwrap_or(&self.view_state["selected"]);
        let record=self.text_record(selection,b,cancel.clone())?;let(root,body)=operative::text::body(&record);
        let size=crate::native_program::value_bytes(&record,b.limits.memory_bytes,0)?;let _retained=self.reserve_external(size)?;
        if body["complete"]!=true||!body["text"].is_string()||!body["passages"].is_array()||!body["documentPlan"].is_object()||!body["narrativeMemory"].is_object(){
            return Err("E_SCOPE: select an actual complete retained document for structural revision".into());
        }
        let mut handle=serde_json::Map::new();
        for key in ["namespace","revision","object","lease","lease_epoch","generation","selector","binding","hostView","outputView"]{
            if let Some(value)=selection.get(key){handle.insert(key.into(),value.clone());}}
        handle.entry("namespace").or_insert_with(||json!(self.source.namespace()));
        handle.entry("revision").or_insert_with(||json!(self.source.revision()));
        let handle=Value::Object(handle);
        if inputs.get("documentSource").is_some_and(|value|!value.is_null()&&*value!=handle){return Err("E_CONFLICT: explicit document source differs from actual selected document".into());}
        let mut selected_units=Vec::new();
        if let Some(range)=selection.get("textRange"){
            let range:operative::text::Selection=serde_json::from_value(range.clone())?;
            let(start,end,units)=operative::text::absolute_revision_range(&record,&range,b)?;
            selected_units=units;
            if contract.inputs.contains_key("revisionEditSpans"){
                let spans=json!([{"start":start,"end":end,"source":range.text}]);
                if inputs.get("revisionEditSpans").is_some_and(|value|!value.is_null()&&value.as_array().is_none_or(|rows|!rows.is_empty())&&*value!=spans){
                    return Err("E_CONFLICT: explicit edit ranges differ from the selected exact native text".into());
                }
                inputs.insert("revisionEditSpans".into(),spans);
            }
        }
        if inputs.get("documentRevisionUnits").is_some_and(|value|value.as_array().is_none_or(|rows|!rows.is_empty())&&*value!=json!(selected_units)){
            return Err("E_CONFLICT: explicit revision units differ from selected actual text".into());}
        inputs.insert("documentSource".into(),handle);inputs.insert("documentSourcePointer".into(),json!(root));
        inputs.insert("documentRevisionUnits".into(),json!(selected_units));
        // The entire retained document is read through its unchanged scope.
        // Selecting a passage creates neither canonical edit nor wider leases.
        Ok(())
    }
    fn action_record(&self,source:&PackageSnapshot,kind:&str,id:&str,q:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        if source.namespace()==self.source.namespace()&&source.revision()==self.source.revision(){
            return source.record(kind,id,b)?.ok_or_else(||"E_REFERENT: native action declaration".into());
        }
        let mut request=json!({"namespace":source.namespace(),"revision":source.revision(),"operation":"get","kind":kind,"id":id});
        for key in ["lease","lease_epoch","generation"]{if let Some(value)=q.get(key){request[key]=value.clone();}}
        let result=self.query_metered(&request,b,cancel.clone())?;
        let records=result["records"].as_array().filter(|rows|rows.len()==1).ok_or("E_PERMISSION: native action declaration is not readable in this scope")?;
        Ok(records[0].clone())
    }
    fn ordinary_action_binding(&self,q:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<(PackageSnapshot,Value,Value,Value,String)>{
        let namespace=q["namespace"].as_str().unwrap_or(self.source.namespace());
        let revision=q["revision"].as_str().unwrap_or(self.source.revision());
        let source=PackageSnapshot::new(self.source_at(namespace,revision)?);
        let object=self.action_record(&source,"objects",operative::field(q,"object")?,q,b,cancel)?;
        let action=object["payload"]["actions"].get(operative::field(q,"action")?).ok_or("E_REFERENT: actual native action")?.clone();
        let operation=action["operation"].as_str().or_else(||action.as_str()).ok_or("E_TYPE: actual action operation")?.to_owned();
        let export=source.reader.manifest().manifest.exports.get(&operation).ok_or("E_CAPABILITY: derivative action needs its actual exported mechanism")?;
        let mechanism=self.action_record(&source,"mechanisms",&export.object.to_string(),q,b,cancel)?;
        if action["taskOperation"].is_string()||mechanism["payload"]["continuationProtocol"]=="asterion.continuation/1"{
            return Err("E_CAPABILITY: resumable action uses its authenticated task interface".into());
        }
        let extent=crate::native_program::value_bytes(&object,b.limits.memory_bytes,0)?.checked_add(crate::native_program::value_bytes(&mechanism,b.limits.memory_bytes,0)?)
            .filter(|value|*value<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: ordinary action declaration retention")?;
        b.charge(extent.div_ceil(32)+1,0)?;Ok((source,object,action,mechanism,operation))
    }
    pub(super) fn action_form(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let(source,object,action,mechanism,operation)=self.ordinary_action_binding(q,b,&cancel)?;
        if action["hostOperation"]=="nativeCreator"{return self.creator_action(&source,&object,&action,q,b,cancel);}
        if action["hostOperation"]=="nativeCollection"{return self.collection_action(&source,&object,&action,q,b,cancel);}
        let declared=crate::native_program::value_bytes(&object,b.limits.memory_bytes,0)?.checked_add(crate::native_program::value_bytes(&mechanism,b.limits.memory_bytes,0)?)
            .and_then(|value|value.checked_mul(2)).ok_or("E_LIMIT: retained action declarations")?;
        let _declared=self.reserve_external(declared)?;
        let contract:operative::contracts::Contract=serde_json::from_value(mechanism["payload"]["contract"].clone())?;
        // Production and contextual computation cannot acquire owner mutation
        // powers through a button or user-supplied action name.
        if !contract.effects.is_empty(){return Err("E_PERMISSION: owner changes require their canonical conversation/transaction path".into());}
        let payload=&object["payload"];let mut supplied=serde_json::Map::new();
        for defaults in [&mechanism["payload"]["inputDefaults"],&payload["inputDefaults"],&action["inputs"]]{
            if let Some(fields)=defaults.as_object(){for(name,value)in fields{supplied.insert(name.clone(),value.clone());}}
        }
        if q["operation"]=="prepare"{
            let(offers,mut cooperation)=self.action_cooperation(payload,b,&cancel)?;
            for slot in &mut cooperation{
                if slot["nativeVectorResultChoice"]==true{self.vector_result_options(slot,b,cancel.clone())?;}
                if slot["nativeRetainedSceneChoice"]==true{self.retained_scene_options(slot,b,cancel.clone())?;}
            }
            let mut controls=payload["parameterControls"].clone();
            if payload["nativeVectorPrevious"]==true{
                controls.as_array_mut().ok_or("E_TYPE: native vector animation controls")?
                    .push(self.prior_vector_options(&operation,b,cancel.clone())?);
            }
            if action["selectedRetainedGeometrySurface"]==true{let _=picked_editable_geometry(self,&source,q,b)?;}
            if action["selectedRetainedVocalTake"]==true{
                let selected=&self.view_state["selected"];
                if !self.foreign_request(selected){if let Some(voice)=selected["object"].as_str().and_then(|id|self.generated.get(id)){
                    if let Some((a,z,hz))=vocal_selection(voice,selected)?{
                        supplied.insert("startSample".into(),json!(a));supplied.insert("endSample".into(),json!(z));
                        if let Some(fields)=controls.as_array_mut(){
                            fields.retain(|field|field["id"]=="targetHz");
                            if let Some(value)=hz.as_f64().filter(|value|value.is_finite()&&*value>0.){
                                supplied.insert("targetHz".into(),json!(value));
                                if let Some(field)=fields.first_mut(){field["default"]=json!(value);}
                            }
                        }
                    }
                }}
            }
            let result=json!({"actionPrompt":{"execution":"single","namespace":source.namespace(),"revision":source.revision(),"object":q["object"],"action":q["action"],
                "title":payload["title"],"instructionPlaceholder":payload["instructionPlaceholder"],"hideInstruction":payload["hideInstruction"]==true,"inputDefaults":supplied,"contract":contract,
                "parameterControls":controls,"inputSlots":payload["inputSlots"],"producerRole":payload["producerRole"],"producers":offers,"cooperationSlots":cooperation,
                "selection":self.view_state["selected"]}});
            b.output(&result)?;return Ok(result);
        }
        if q["operation"]!="invoke"{return Err("E_OPERATION: ordinary derivative action".into());}
        let actual=q["inputs"].as_object().ok_or("E_TYPE: ordinary action named inputs")?;
        for(name,value)in actual{supplied.insert(name.clone(),value.clone());}
        // Signed action bindings select fixed identities/versions. Form edits
        // supply controls but cannot silently retarget those fixed inputs.
        if let Some(fixed)=action["inputs"].as_object(){for(name,value)in fixed{
            if actual.get(name).is_some_and(|selected|selected!=value){return Err("E_PERMISSION: input conflicts with the signed action binding".into());}
            supplied.insert(name.clone(),value.clone());
        }}
        if action["selectedRetainedGeometrySurface"]==true{
            if !contract.inputs.contains_key("geometrySource")||!contract.inputs.contains_key("pickedSurface")||!contract.inputs.contains_key("roughness"){
                return Err("E_BINDING: scoped finish action has no matching signed computation inputs".into());
            }
            let (resource,surface)=picked_editable_geometry(self,&source,q,b)?;
            for (name,value) in [("geometrySource",resource),("pickedSurface",surface)]{
                if actual.get(name).is_some_and(|supplied|!supplied.is_null()&&supplied!=&value){
                    return Err("E_CONFLICT: only the actual current picked geometry can be adjusted".into());
                }
                supplied.insert(name.into(),value);
            }
        }
        if action["selectedRetainedSoundStem"]==true||action["selectedRetainedSoundEvent"]==true{
            if source.namespace()!=self.source.namespace()||source.revision()!=self.source.revision()||!contract.inputs.contains_key("mixSource"){
                return Err("E_SCOPE: stem correction belongs to the actual local Sound closure".into());
            }
            let selected=q.get("selection").unwrap_or(&self.view_state["selected"]);
            if self.foreign_request(selected)||selected["outputView"]==true||selected.get("revision").is_some_and(|r|r!=self.source.revision()){
                return Err("E_SCOPE: select a stem retained by this exact Sound revision".into());
            }
            let id=operative::field(selected,"object")?;
            let retained=self.generated.get(id).ok_or("E_REFERENT: select a retained Sound output")?;
            self.retained_output_right(id,&retained["payload"],"local")?;
            if retained["type"]!="media:audio"{return Err("E_SCOPE: select an actual retained Sound output".into());}
            if action["selectedRetainedSoundStem"]==true&&!retained["payload"]["sourceRole"].is_string(){
                return Err("E_SCOPE: select an isolated stem, not the complete mix".into());
            }
            if action["selectedRetainedSoundEvent"]==true{
                if !contract.inputs.contains_key("eventId"){return Err("E_TYPE: actual Sound event correction input".into());}
                let path=selected["nativePath"].as_str().filter(|path|["/score/events/","/nativeScore/score/events/"].iter()
                    .any(|base|path.strip_prefix(*base).and_then(|index|index.parse::<usize>().ok()).is_some()))
                    .ok_or("E_SCOPE: select one actual retained score event")?;
                let event=retained["payload"].pointer(path).and_then(|row|row["id"].as_str()).ok_or("E_REFERENT: exact retained score event")?;
                b.charge(path.len()as u64+event.len()as u64+1,0)?;
                if supplied.get("eventId").is_some_and(|value|!value.is_null()&&value!=event){
                    return Err("E_CONFLICT: explicit Sound event differs from the selected retained event".into());
                }
                supplied.insert("eventId".into(),json!(event));
            }
            b.charge(id.len()as u64+1,0)?;
            let handle=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id});
            if supplied.get("mixSource").is_some_and(|value|!value.is_null()&&*value!=handle){
                return Err("E_CONFLICT: explicit stem differs from the selected output".into());
            }
            supplied.insert("mixSource".into(),handle);
        }
        if action["selectedRetainedVocalTake"]==true{
            if source.namespace()!=self.source.namespace()||source.revision()!=self.source.revision()||!contract.inputs.contains_key("voiceSource"){
                return Err("E_SCOPE: vocal correction belongs to the actual local Voice closure".into());
            }
            let selected=q.get("selection").unwrap_or(&self.view_state["selected"]);
            if self.foreign_request(selected)||selected["outputView"]==true||selected.get("revision").is_some_and(|r|r!=self.source.revision()){
                return Err("E_SCOPE: select a vocal take retained by this exact Voice revision".into());
            }
            let id=operative::field(selected,"object")?;
            let retained=self.generated.get(id).ok_or("E_REFERENT: select a retained vocal take")?;
            self.retained_output_right(id,&retained["payload"],"local")?;
            if retained["type"]!="media:audio"||!retained["payload"]["performance"].is_object(){
                return Err("E_SCOPE: selected output is not an actual retained vocal take".into());
            }
            b.charge(id.len()as u64+1,0)?;
            let handle=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id});
            if supplied.get("voiceSource").is_some_and(|value|!value.is_null()&&*value!=handle){
                return Err("E_CONFLICT: explicit vocal take differs from the selected output".into());
            }
            if let Some((a,z,_))=vocal_selection(retained,selected)?{
                for (field,frame) in [("startSample",a),("endSample",z)]{
                    if actual.get(field).is_some_and(|value|!value.is_null()&&value.as_u64()!=Some(frame)){
                        return Err("E_CONFLICT: explicit vocal timing differs from the selected sample window".into());
                    }
                    supplied.insert(field.into(),json!(frame));
                }
            }
            supplied.insert("voiceSource".into(),handle);
        }
        self.validate_action_cooperation(payload,&supplied,&contract,b,&cancel)?;
        let creative=action["mode"]=="creative"||mechanism["payload"]["mode"]=="creative";
        let context=json!({"schema":"asterion.action-context/1","caller":self.caller,"receiver":{"namespace":self.source.namespace(),"revision":self.source.revision()},
            "owner":{"namespace":source.namespace(),"revision":source.revision()},"object":q["object"],"action":q["action"],
            "selection":q.get("selection").unwrap_or(&self.view_state["selected"]),"task":q["task"]});
        let seed=if let Some(seed)=supplied.get("seed").filter(|value|!value.is_null()){seed.clone()}else if creative{
            let mut bytes=[0u8;32];getrandom::fill(&mut bytes).map_err(|error|format!("E_ENTROPY: {error}"))?;json!(bytes)
        }else{json!(operative::digest("native-ordinary-action-seed",&json!({"inputs":supplied,"context":context}))?)};
        let mut invocation=json!({"namespace":source.namespace(),"revision":source.revision(),"operation":operation,"inputs":supplied,
            "creative":creative,"seed":seed,"selection":context["selection"],"task":context["task"]});
        for key in ["lease","lease_epoch","generation"]{if let Some(value)=q.get(key){invocation[key]=value.clone();}}
        let mut result=self.derivative_invoke(&invocation,b,cancel)?;
        result["actionResult"]=json!({"context":context,"operation":operation,
            "canonicalPublication":result["operationalMemory"]["publication"]["published"]==true,"operativeContentChanged":false});
        if let Some(offer)=self.native_scene_save_offer(&result){
            b.charge(64,0)?;result["nativeSceneSaveOffer"]=offer;
        }
        b.output(&result)?;Ok(result)
    }
    pub(super) fn derivative_invoke(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let extent=crate::native_program::value_bytes(q,b.limits.memory_bytes,0)?.checked_mul(2).and_then(|value|value.checked_add(8192)).ok_or("E_LIMIT: actual derivative input binding")?;
        let _inputs=self.reserve_external(extent)?;b.charge(extent.div_ceil(32)+1,0)?;
        let mut invocation=q.clone();
        if invocation.get("seed").is_none_or(Value::is_null){
            if let Some(seed)=q["inputs"].get("seed").filter(|value|!value.is_null()){invocation["seed"]=seed.clone();}
        }
        if q["creative"]==true&&invocation.get("seed").is_none_or(Value::is_null){
            let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|error|format!("E_ENTROPY: {error}"))?;invocation["seed"]=json!(seed);
        }
        let namespace=q["namespace"].as_str().unwrap_or(self.source.namespace()).to_owned();
        let revision=q["revision"].as_str().unwrap_or(self.source.revision()).to_owned();
        let source=self.source_at(&namespace,&revision)?;
        let operation=operative::field(q,"operation")?;
        let export=source.manifest().manifest.exports.get(operation);
        let id=export.map(|value|value.object.to_string()).unwrap_or_else(||operation.to_owned());
        let snapshot=PackageSnapshot::new(source);
        let record=snapshot.record("mechanisms",&id,b)?.ok_or("E_UNAVAILABLE: derivative operation")?;
        let contract:operative::contracts::Contract=serde_json::from_value(record["payload"]["contract"].clone())?;
        let mut supplied=invocation.get("inputs").and_then(Value::as_object).cloned().ok_or("E_TYPE: derivative named inputs")?;
        for(name,value)in [("namespace",json!(namespace)),("revision",json!(revision)),("seed",invocation["seed"].clone()),
            ("task",q["task"].clone()),("selection",q["selection"].clone())]{
            if contract.inputs.contains_key(name)&&supplied.get(name).is_none_or(Value::is_null){supplied.insert(name.into(),value);}
        }
        invocation["inputs"]=Value::Object(contract.inputs.keys().map(|name|(name.clone(),supplied.remove(name).unwrap_or(Value::Null))).collect());
        operative::contracts::require_all(&contract.preconditions,&invocation["inputs"],b)?;
        let binding_accounting=b.receipt();
        if self.direct_experience_enabled(&invocation){
            let binding=json!({"contract":contract.id,"roles":contract.inputs.keys().collect::<Vec<_>>(),"namespace":namespace,"revision":revision,
                "seed":invocation["seed"],"inputsDigest":operative::digest("derivative-bound-native-input",&invocation["inputs"])? ,"accounting":binding_accounting});
            let mut retained=self.observe_direct_invocation(&invocation,b,cancel)?;
            retained["inputBinding"]=binding;return Ok(retained);
        }
        let mut result=self.invoke_metered(&invocation,b,cancel.clone())?;
        result["hostInputBinding"]=json!({"contract":contract.id,"roles":contract.inputs.keys().collect::<Vec<_>>(),"namespace":namespace,"revision":revision,
            "seed":invocation["seed"],"inputsDigest":operative::digest("derivative-bound-native-input",&invocation["inputs"])? ,"accounting":binding_accounting});
        let mut retained=self.accept_production_metered(&result,b,&cancel)?;retained["inputBinding"]=result["hostInputBinding"].clone();Ok(retained)
    }
}
