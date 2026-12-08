//! Signed E09 human actions select semantic goals and already authorized
//! original sources. Host targets, keys and independent policy are never
//! editable form inputs or values passed into an owned file mechanism.
use super::*;

impl NativeSession{
    pub(in crate::native_session) fn creator_conversation_actions(&self,utterance:&str,b:&mut Budget<'_>)->Result<BTreeMap<String,Value>>{
        if self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(9))||!self.compute||!self.edit||self.signing.is_none()||
            self.task_runtime.as_ref().is_none_or(|runtime|runtime["creator"]["executionAuthorized"]!=true||runtime["creator"]["constructionGrant"]!=true){return Ok(BTreeMap::new());}
        let configuration=self.creator_configuration()?;let profile=self.creator_profile(b)?;let mut result=BTreeMap::new();
        let targets=configuration["targets"].as_object().ok_or("E_PERMISSION: actual construction destination choices")?;
        let evidence=configuration["evidence"].as_object().map(|rows|rows.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        for id in profile["payload"]["content"]["executable.production"].as_array().into_iter().flatten(){
            let id=id.as_str().ok_or("E_TYPE: actual Creator production object")?;
            let object=self.source.record("objects",id,b)?.ok_or("E_INCOMPLETE: actual Creator action object")?;
            for(name,action)in object["payload"]["actions"].as_object().into_iter().flatten(){
                b.charge(1,0)?;if action["hostOperation"]!="nativeCreator"{continue;}
                let derivative=operative::field(action,"derivative")?;let operation=operative::field(action,"operation")?;
                if profile["payload"]["data"]["portableProviderOperations"][derivative].as_array().is_none_or(|rows|!rows.iter().any(|entry|entry==operation))||
                    !self.source.reader.manifest().manifest.exports.contains_key(operation){return Err("E_INCOMPLETE: captured Creator action has no actual owned provider".into());}
                let selected=targets.iter().filter(|(key,target)|target["derivatives"].as_array().is_some_and(|rows|rows.iter().any(|value|value==derivative))&&
                    action["inputs"]["target"].as_str().is_none_or(|fixed|fixed==key.as_str())).map(|(key,_)|key.clone()).collect::<Vec<_>>();
                if selected.is_empty(){continue;}
                let schema=json!({"type":"object","properties":{"target":{"enum":selected},"identity":{"type":"string","minLength":1,"maxLength":1024},
                    "mode":{"enum":["original","reconstruction"]},"instruction":{"const":utterance},
                    "evidence":if evidence.is_empty(){json!({"const":[]})}else{json!({"type":"array","items":{"enum":evidence},"minItems":0,"maxItems":evidence.len().min(256)})}},
                    "required":["target","identity","mode","instruction","evidence"],"additionalProperties":false});
                let key=operative::digest("native-creator-conversation-action",&json!({"object":id,"action":name}))?;
                let descriptor=json!({"object":id,"action":name,"title":object["payload"]["title"],"derivative":derivative,"operation":operation,
                    "input_schema":schema,"referents":[id],"targets":selected.iter().map(|key|json!({"key":key,"title":targets[key]["title"],
                        "identity":targets[key]["identity"],"canonicalIdentity":targets[key]["canonicalIdentity"]})).collect::<Vec<_>>(),
                    "evidence":evidence.iter().map(|key|json!({"key":key,"title":configuration["evidence"][key]["title"],"canonicalAssetId":configuration["evidence"][key]["canonicalAssetId"]})).collect::<Vec<_>>()});
                if result.len()>=1024{return Err("E_RESOURCE_EXHAUSTED: bounded captured construction action scope".into());}
                result.insert(key,descriptor);
            }
        }
        for(key,action)in self.collection_conversation_actions(utterance,b)?{
            if result.insert(key,action).is_some(){return Err("E_IDENTITY: captured construction action identity collision".into());}
        }
        let extent=crate::native_program::value_bytes(&serde_json::to_value(&result)?,b.limits.memory_bytes,0)?;
        if extent>b.limits.memory_bytes/16{return Err("E_RESOURCE_EXHAUSTED: complete captured construction scope".into());}b.charge(extent.div_ceil(16)+1,0)?;Ok(result)
    }

    pub(in crate::native_session) fn creator_action(&mut self,source:&PackageSnapshot,object:&Value,action:&Value,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if source.namespace()!=self.source.namespace()||source.revision()!=self.source.revision()||action["hostOperation"]!="nativeCreator"{
            return Err("E_PERMISSION: a contextual foreign action cannot obtain the host's native construction authority".into());
        }
        let configuration=self.creator_configuration()?;let profile=self.creator_profile(b)?;
        let operation=operative::field(action,"operation")?;let derivative=operative::field(action,"derivative")?;Profile::parse(derivative)?;
        if profile["payload"]["data"]["portableProviderOperations"][derivative].as_array().is_none_or(|rows|!rows.iter().any(|entry|entry==operation)){
            return Err("E_PERMISSION: the signed action does not name this E09 revision's actual derivative constructor".into());
        }
        let targets=configuration["targets"].as_object().ok_or("E_PERMISSION: exact host construction targets absent")?.iter()
            .filter(|(_,target)|target["derivatives"].as_array().is_some_and(|rows|rows.iter().any(|entry|entry==derivative)))
            .map(|(key,target)|(key.clone(),target.clone())).collect::<BTreeMap<_,_>>();
        if targets.is_empty(){return Err("E_PERMISSION: no currently authorized destination for this actual derivative".into());}
        if q["operation"]=="prepare"{
            let mut controls=vec![json!({"id":"target","label":"Destination","type":"choice","options":targets.iter().map(|(key,target)|json!({"value":key,"label":target["title"].as_str().unwrap_or(key)})).collect::<Vec<_>>(),"default":targets.keys().next()}),
                json!({"id":"identity","label":"Name or existing canonical identity","type":"text","default":""}),
                json!({"id":"mode","label":"Construction","type":"choice","options":[{"value":"original","label":"Create original knowledge or intelligence"},{"value":"reconstruction","label":"Reconstruct from the selected evidence"}],"default":"original"})];
            if let Some(evidence)=configuration["evidence"].as_object(){for(key,source)in evidence{
                controls.push(json!({"id":format!("evidence:{key}"),"label":source["title"].as_str().unwrap_or(key),"type":"boolean","default":false,
                    "source":{"canonicalAssetId":source["canonicalAssetId"],"mime":source["mime"],"bytes":source["bytes"],"nativeResource":source["resource"]}}));
            }}
            let mut result=json!({"actionPrompt":{"execution":"single","hostOperation":"nativeCreator","namespace":source.namespace(),"revision":source.revision(),"object":q["object"],"action":q["action"],
                "title":object["payload"]["title"],"instructionPlaceholder":"Describe the new file or the change to reconstruct from the selected original evidence.",
                "inputDefaults":{},"parameterControls":controls,"inputSlots":[],"cooperationSlots":[],"selection":self.view_state["selected"],
                "derivative":derivative,"ownedOperation":operation,"authoritativeTargetSelection":true}});
            b.output(&result)?;result["budget"]=b.receipt();return Ok(result);
        }
        if q["operation"]!="invoke"{return Err("E_OPERATION: native Creator human action".into());}
        let supplied=q["inputs"].as_object().ok_or("E_TYPE: actual native Creator form inputs")?;
        if supplied.keys().any(|key|!matches!(key.as_str(),"target"|"identity"|"mode"|"instruction"|"evidence"|"seed")&&!key.starts_with("evidence:")){
            return Err("E_PERMISSION: a construction action accepts only semantic goals and actual evidence selections".into());
        }
        let selected=supplied.get("target").and_then(Value::as_str).or_else(||if targets.len()==1{targets.keys().next().map(String::as_str)}else{None})
            .ok_or("E_AMBIGUOUS: choose the actual authorized target for this file")?;
        let target=targets.get(selected).ok_or("E_PERMISSION: selected target is outside the actual derivative grant")?;
        if action["inputs"]["target"].as_str().is_some_and(|fixed|fixed!=selected){return Err("E_PERMISSION: construction target conflicts with the signed action".into());}
        let identity=supplied.get("identity").and_then(Value::as_str).filter(|name|!name.trim().is_empty()).or_else(||target["identity"].as_str())
            .ok_or("E_TYPE: actual new or existing entity identity required")?;
        if target["canonicalIdentity"].as_str().is_some_and(|canonical|canonical!=identity){return Err("E_IDENTITY: construction cannot rename the granted canonical entity".into());}
        let mode=supplied.get("mode").and_then(Value::as_str).unwrap_or("original");
        let instruction=supplied.get("instruction").and_then(Value::as_str).ok_or("E_TYPE: actual construction goal")?;
        let mut selected_evidence=BTreeSet::new();
        if let Some(values)=supplied.get("evidence").and_then(Value::as_array){for value in values{selected_evidence.insert(value.as_str().ok_or("E_TYPE: exact authorized evidence key")?.to_owned());}}
        for(key,value)in supplied{if let Some(source)=key.strip_prefix("evidence:"){if value==true{selected_evidence.insert(source.into());}}}
        for source in &selected_evidence{if configuration["evidence"].get(source).is_none(){return Err("E_PERMISSION: selected original is outside the opening host evidence grant".into());}}
        let mut objective=target["objectiveDefaults"].clone();if !objective.is_object(){return Err("E_PERMISSION: the host has not bound the actual target's native contract and export policy".into());}
        objective["namespace"]=target["namespace"].clone();objective["identity"]=json!(identity);objective["goals"]=json!({"instruction":instruction});objective["original"]=json!(mode=="original");
        let mut request=json!({"target":selected,"derivative":derivative,"identity":identity,"mode":mode,"objective":objective,"evidence":selected_evidence,
            "obligations":target["obligations"],"operation":operation});
        if let Some(fitter)=action.get("reconstructionOperation").filter(|value|value.is_string()){request["reconstructionOperation"]=fitter.clone();}
        request["seed"]=supplied.get("seed").filter(|value|!value.is_null()).cloned().unwrap_or(json!(operative::digest("native-creator-action-seed",&json!({
            "source":source.namespace(),"revision":source.revision(),"object":q["object"],"action":q["action"],"request":request}))?));
        let job=format!("creator-{}",&operative::digest("native-creator-action-job",&json!({"source":source.namespace(),"revision":source.revision(),"request":request}))?[..40]);
        self.creator(&json!({"operation":"start","job":job,"request":request}),b,cancel)
    }

    /// Host-only attenuation for an actual registered, published target. The
    /// Android embedding opens another ordinary NativePackage in its current
    /// app, with compute/inspection authority and public trust roots only.
    pub(in crate::native_session) fn constructed_view(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let namespace=operative::field(q,"namespace")?;let revision=operative::field(q,"revision")?;
        let preview=self.candidate_preview.as_ref().filter(|target|target.source.namespace()==namespace&&target.source.revision()==revision);
        let target=preview.map(Box::as_ref).or_else(||self.registered_views.get(namespace).map(Box::as_ref)).ok_or("E_PERMISSION: the host has not admitted this actual constructed file view")?;
        if target.source.revision()!=revision{return Err("E_STALE: constructed file view has a different actual revision".into());}
        let mut options=trust_options(&target.trust);options["compute"]=json!(target.compute);options["edit"]=json!(false);options["revision"]=json!(revision);
        options["caller"]=json!("constructed-file-inspection");options["budget"]=serde_json::to_value(target.host_limits.intersection(&self.host_limits))?;
        let mut result=json!({"namespace":namespace,"revision":revision,"path":target.path,"hostOptions":options,
            "object":target.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual created profile")?.object.to_string(),
            "profile":target.source.reader.manifest().manifest.profile.map(|profile|profile.to_string()),"readOnly":true,"independentFile":true,"privateCandidate":preview.is_some(),"published":preview.is_none()});
        b.output(&result)?;result["budget"]=b.receipt();Ok(result)
    }
}
