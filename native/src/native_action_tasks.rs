//! Bound derivative actions over the existing durable scheduler. The open host
//! grant owns paths, trust, budgets and execution permission; native files and
//! UI requests carry only semantic selections and task identifiers.
use super::*;
use operative::tasks::{Artifact,Entry,Journal,Pin,Policy,Resources,SeedStream,SourceFile,TaskSpec};
use sha2::{Digest as HashDigest,Sha256};

fn hex(bytes:&[u8])->String{bytes.iter().map(|byte|format!("{byte:02x}")).collect()}
fn remaining(b:&Budget<'_>)->Result<Limits>{
    let mut limits=b.limits.clone();
    limits.work=limits.work.checked_sub(b.work).filter(|n|*n>0).ok_or("E_RESOURCE_EXHAUSTED: action task work")?;
    limits.read_bytes=limits.read_bytes.checked_sub(b.read_bytes).filter(|n|*n>0).ok_or("E_RESOURCE_EXHAUSTED: action task reads")?;
    Ok(limits)
}
fn progress(journal:&Journal,id:&str,b:&mut Budget<'_>)->Result<Value>{
    let mut state=journal.state(id,b)?;
    let checkpoint=state.as_object_mut().ok_or("E_TYPE: actual task state")?.remove("checkpoint").ok_or("E_INCOMPLETE: actual checkpoint")?;
    let result=json!({"protocol":"asterion.action-task/1","task":state["task"],"dependencies":state["dependencies"],
        "checkpoint":{"stage":checkpoint["stage"],"phase":checkpoint["phase"],"executionStatus":checkpoint["execution_status"],
            "artifacts":checkpoint["artifacts"].as_array().map(Vec::len).unwrap_or(0)},
        "canonicalPublication":false,"productAcceptance":"not established by scheduling"});
    b.output(&result)?;Ok(result)
}

impl NativeSession{
    pub(super) fn task_source_inputs(&self,b:&mut Budget<'_>)->Result<(Value,Vec<SourceFile>)>{
        let mut descriptors=Vec::new();let mut files=Vec::new();
        for((namespace,revision),reader)in &self.pinned_sources{
            let Some(path)=reader.restart_path()else{continue};
            if !self.incoming.iter().any(|directory|path.starts_with(directory.path())){continue;}
            let pin=reader.manifest().chunk_digest()?.to_string();let name=format!("original-input/{namespace}/{revision}");
            let authority=self.trust.keys.get(&NamespaceId::from_str(namespace)?).ok_or("E_AUTHORITY: selected original source trust")?;
            let metadata=json!({"name":name,"namespace":namespace,"revision":revision,"manifest":pin,"publicKeys":authority.iter().map(|key|hex(key)).collect::<Vec<_>>()});
            b.charge(1,0)?;let bytes=std::fs::metadata(path)?.len();
            files.push(SourceFile{name,role:"host-original-input".into(),media_type:"application/x-asterion".into(),path:path.to_owned(),bytes,
                receipt:json!({"kind":"actual-host-selected-input","source":metadata,"canonicalFactsEstablished":false})});
            descriptors.push(metadata);
        }
        Ok((json!(descriptors),files))
    }
    pub(super) fn restore_task_sources(&mut self,journal:&Journal,spec:&TaskSpec,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<()>{
        if !matches!(spec.context["schema"].as_str(),Some("asterion.action-task-context/1"|"asterion.direct-invocation-context/1"))||spec.context["caller"]!=self.caller||spec.context["receiver"]["namespace"]!=self.source.namespace()||
            spec.context["receiver"]["revision"]!=self.source.revision(){return Err("E_PERMISSION: original task input restoration scope".into());}
        let(_,initial)=journal.historical_checkpoint(&spec.id,Some(0),b)?;
        for descriptor in spec.context["inputFiles"].as_array().into_iter().flatten(){
            let namespace=operative::field(descriptor,"namespace")?;let revision=operative::field(descriptor,"revision")?;
            if self.source_at(namespace,revision).is_ok(){continue;}
            let pin=spec.pins.iter().find(|pin|pin.namespace==namespace&&pin.revision==revision&&descriptor["manifest"]==pin.manifest).ok_or("E_INTEGRITY: captured input differs from actual source pins")?;
            let mut selected=None;
            for record in &initial.artifacts{let artifact=journal.artifact_info(&spec.id,Some(0),record,b)?;
                if descriptor["name"]==artifact.name{if selected.is_some(){return Err("E_IDENTITY: duplicate captured original input".into());}selected=Some((record.clone(),artifact));}}
            let(record,artifact)=selected.ok_or("E_UNAVAILABLE: actual original input was not captured by task submission")?;
            if artifact.role!="host-original-input"||artifact.media_type!="application/x-asterion"{return Err("E_TYPE: captured native input file".into());}
            let receipt=journal.receipt(&spec.id,Some(0),Some(&record),b)?;
            if receipt["receipt"]["kind"]!="actual-host-selected-input"||receipt["receipt"]["source"]!=*descriptor{return Err("E_EVIDENCE: captured original source receipt".into());}
            let directory=tempfile::tempdir()?;let path=directory.path().join("input.asterion");
            let mut destination=std::fs::OpenOptions::new().create_new(true).write(true).open(&path)?;let mut digest=Sha256::new();let mut offset=0;
            while offset<artifact.bytes{use std::io::Write;let end=offset.saturating_add(65536).min(artifact.bytes);
                let bytes=journal.read_artifact_at(&spec.id,Some(0),&record,offset,end,b)?;b.charge(bytes.len()as u64+1,0)?;
                destination.write_all(&bytes)?;digest.update(&bytes);offset=end;}
            destination.sync_all()?;drop(destination);
            if format!("{:x}",digest.finalize())!=artifact.sha256{return Err("E_INTEGRITY: restored original source content hash".into());}
            let mut trust=self.trust.as_ref().clone();let owner=NamespaceId::from_str(namespace)?;
            for key in descriptor["publicKeys"].as_array().ok_or("E_AUTHORITY: exact captured input keys")?{
                let key=decode_hex::<32>(key.as_str().ok_or("E_TYPE: public source key")?)?;
                if trust.revoked.contains(&key){return Err("E_AUTHORITY: original input authority was revoked".into());}trust.keys.entry(owner).or_default().insert(key);
            }
            let reader=memory::open_reader(&path,Some(revision),false,&trust,self.resident_bytes()?,b)?;
            if reader.manifest().manifest.namespace.to_string()!=namespace||reader.manifest().chunk_digest()?.to_string()!=pin.manifest{return Err("E_INTEGRITY: restored original source manifest".into());}
            self.trust=Arc::new(trust);let reader=Arc::new(reader);self.dependencies.entry(namespace.into()).or_insert(reader.clone());
            self.pinned_sources.insert((namespace.into(),revision.into()),reader);self.dependency_paths.insert(namespace.into(),path);self.incoming.push(directory);
            self.resident_bytes()?;
        }
        for clip in spec.context["clips"].as_array().into_iter().flatten(){
            let key=(self.source.namespace().to_owned(),self.source.revision().to_owned(),operative::field(clip,"namespace")?.to_owned(),operative::field(clip,"revision")?.to_owned());
            if !self.clips.lock().map_err(|_|"E_INTERNAL: task input clip registry")?.contains_key(&key){self.attach_clip(clip,Arc::new(AtomicBool::new(cancel.load(Ordering::Acquire))))?;}
        }
        Ok(())
    }
    pub(super) fn capture_task_inputs(&self,request:&Value,b:&mut Budget<'_>)->Result<Value>{
        fn references(value:&Value,ids:&mut BTreeSet<String>,b:&mut Budget<'_>,depth:u32)->Result<()>{
            b.charge(1,0)?;if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: selected task input reference depth".into());}
            match value{Value::String(text)=>{b.charge((text.len()as u64).div_ceil(32)+1,0)?;if SemanticId::from_str(text).is_ok(){ids.insert(text.clone());}},
                Value::Object(values)=>for value in values.values(){references(value,ids,b,depth+1)?;},Value::Array(values)=>for value in values{references(value,ids,b,depth+1)?;},_=>{}}
            if ids.len()as u64*256>b.limits.memory_bytes/32{return Err("E_RESOURCE_EXHAUSTED: exact selected input closure".into());}Ok(())
        }
        let mut pending=BTreeSet::new();references(request,&mut pending,b,0)?;
        let mut seen=BTreeSet::new();let mut records=BTreeMap::new();let mut buffers=BTreeMap::new();let mut held=0u64;
        while let Some(id)=pending.pop_first(){if !seen.insert(id.clone()){continue;}
            if let Some(record)=self.generated.get(&id){
                self.retained_output_right(&id,&record["payload"],"local")?;
                self.check_output_retention(&record["payload"]["consumption"],"local",b.cancellation())?;
                let bytes=self.artifacts.get(&id);
                let extent=crate::native_program::value_bytes(record,b.limits.memory_bytes,0)?.checked_add(bytes.map(|data|data.captured_extent()).transpose()?.unwrap_or(0))
                    .and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: retained input closure extent")?;
                held=held.checked_add(extent).filter(|n|*n<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: durable original input closure requires its complete byte grant")?;
                b.charge(extent.div_ceil(16)+1,0)?;references(record,&mut pending,b,0)?;records.insert(id.clone(),record.clone());
                if let Some(bytes)=bytes{buffers.insert(id,bytes.descriptor());}
            }
        }
        Ok(json!({"schema":"asterion.task-inputs/1","namespace":self.source.namespace(),"revision":self.source.revision(),"records":records,"buffers":buffers,
            "authority":"retained noncanonical native input; original bytes captured by the opening host","canonicalPublication":false}))
    }
    pub(super) fn action_task_host(&self,b:&Budget<'_>)->Result<Value>{
        let configured=self.task_runtime.as_ref().ok_or("E_CAPABILITY: the opening host has not granted a durable task journal")?;
        let mut host=configured.clone();
        let mut sources=self.pinned_sources.clone();sources.insert((self.source.namespace().into(),self.source.revision().into()),self.source.reader.clone());
        let mut files=Vec::new();
        for((namespace,revision),reader)in sources{
            // Different immutable revisions of one owner can reside in
            // different physical packages. Namespace-level selection is
            // not a restart locator for every admitted revision.
            let Some(path)=reader.restart_path()else{
                if namespace==self.source.namespace()&&revision==self.source.revision(){
                    return Err("E_UNAVAILABLE: durable task receiver has no exact physical source".into());
                }
                // A private suffix cannot be reopened by a worker. If
                // the spec actually consumes it, exact admission fails.
                continue;
            };
            files.push(json!({"namespace":namespace,"revision":revision,"path":path}));
        }
        host["files"]=json!(files);host["budget"]=serde_json::to_value(remaining(b)?)?;
        host["trustedKeys"]=json!(self.trust.keys.iter().map(|(namespace,keys)|(namespace.to_string(),keys.iter().map(|key|hex(key)).collect::<Vec<_>>())).collect::<BTreeMap<_,_>>());
        host["revokedKeys"]=json!(self.trust.revoked.iter().map(|key|hex(key)).collect::<Vec<_>>());
        host["minimumEpochs"]=json!(self.trust.minimum_epoch.iter().map(|(namespace,epoch)|(namespace.to_string(),*epoch)).collect::<BTreeMap<_,_>>());
        Ok(host)
    }
    pub(super) fn writing_conversation_actions(&self,utterance:&str,selection:Option<&operative::NativeHandle>,b:&mut Budget<'_>)->Result<BTreeMap<String,Value>>{
        let mut actions=BTreeMap::new();
        if self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(7))||!self.compute||
            self.task_runtime.as_ref().is_none_or(|runtime|runtime["taskGrant"]!=true||runtime["executionAuthorized"]!=true){return Ok(actions);}
        let Some(selection)=selection else{return Ok(actions)};
        if selection.namespace!=self.source.namespace()||selection.revision!=self.source.revision(){return Ok(actions);}
        let persisted=self.source.record("objects",&selection.object,b)?;
        let Some(selected)=persisted.as_ref().or_else(||self.generated.get(&selection.object))else{return Ok(actions)};
        let (_,body)=operative::text::body(selected);
        if body["complete"]!=true||!body["text"].is_string()||!body["passages"].is_array()||
            !body["documentPlan"].is_object()||!body["narrativeMemory"].is_object(){return Ok(actions);}
        let exports=&self.source.reader.manifest().manifest.exports;
        let profile_id=exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual Writing profile")?.object.to_string();
        let profile=self.source.record("objects",&profile_id,b)?.ok_or("E_INCOMPLETE: signed Writing action catalog")?;
        for id in profile["payload"]["content"]["executable.production"].as_array().into_iter().flatten(){
            let id=id.as_str().ok_or("E_TYPE: actual Writing production card")?;
            let object=self.source.record("objects",id,b)?.ok_or("E_INCOMPLETE: signed Writing production card")?;
            for(name,action) in object["payload"]["actions"].as_object().into_iter().flatten(){
                b.charge(1,0)?;
                if action["conversationRevision"]!=true{continue;}
                let operation=operative::field(action,"taskOperation")?;
                let export=exports.get(operation).ok_or("E_INCOMPLETE: signed Writing revision task export")?;
                let record=self.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: actual Writing revision mechanism")?;
                let request=&record["payload"]["requestContract"];
                if record["payload"]["continuationProtocol"]!="asterion.continuation/1"||
                    request["effects"].as_array().is_none_or(|effects|!effects.is_empty())||
                    ["instruction","documentAction","documentSource","revisionEditSpans"].iter().any(|key|request["inputs"].get(*key).is_none()){
                    return Err("E_CAPABILITY: the selected Writing action has no exact bounded revision contract".into());
                }
                let schema=json!({"type":"object","properties":{"instruction":{"const":utterance},"documentAction":{"const":"revise-selected"}},
                    "required":["instruction","documentAction"],"additionalProperties":false});
                let key=operative::digest("native-writing-conversation-action",&json!({"object":id,"action":name,"source":&selection.object}))?;
                if actions.len()>=1024{return Err("E_RESOURCE_EXHAUSTED: bounded Writing conversation scope".into());}
                actions.insert(key,json!({"kind":"writing-revision","object":id,"action":name,"title":object["payload"]["title"],
                    "operation":operation,"derivative":"E07","input_schema":schema,"referents":[id,&selection.object]}));
            }
        }
        let bytes=crate::native_program::value_bytes(&serde_json::to_value(&actions)?,b.limits.memory_bytes,0)?;
        if bytes>b.limits.memory_bytes/16{return Err("E_RESOURCE_EXHAUSTED: complete Writing conversation scope".into());}
        b.charge(bytes.div_ceil(16)+1,0)?;
        Ok(actions)
    }
    fn action_task_binding(&self,q:&Value,b:&mut Budget<'_>)->Result<(PackageSnapshot,Value,Value,Value,String)>{
        let namespace=q["namespace"].as_str().unwrap_or(self.source.namespace());
        let revision=q["revision"].as_str().unwrap_or(self.source.revision());
        let source=PackageSnapshot::new(self.source_at(namespace,revision)?);
        let object=source.record("objects",operative::field(q,"object")?,b)?.ok_or("E_REFERENT: native task action object")?;
        let action=object["payload"]["actions"].get(operative::field(q,"action")?).ok_or("E_REFERENT: actual task action")?.clone();
        let operation=action["taskOperation"].as_str().or_else(||action["operation"].as_str()).or_else(||action.as_str()).ok_or("E_TYPE: actual task action operation")?.to_owned();
        let export=source.reader.manifest().manifest.exports.get(&operation).ok_or("E_CAPABILITY: action task requires an actual independently exported mechanism")?;
        let mechanism=source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_UNAVAILABLE: action task mechanism")?;
        if mechanism["payload"]["continuationProtocol"]!="asterion.continuation/1"||
            action.get("continuationProtocol").is_some_and(|protocol|protocol!="asterion.continuation/1"){
            return Err("E_CAPABILITY: action has no owned continuation implementation".into());
        }
        let extent=crate::native_program::value_bytes(&object,b.limits.memory_bytes,0)?.checked_add(crate::native_program::value_bytes(&mechanism,b.limits.memory_bytes,0)?)
            .filter(|n|*n<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: actual action declaration retention")?;
        b.charge(extent.div_ceil(32)+1,0)?;Ok((source,object,action,mechanism,operation))
    }
    fn action_task_owner_scope(&self,spec:&TaskSpec)->Result<()>{
        if spec.context["schema"]!="asterion.action-task-context/1"||spec.context["caller"]!=self.caller||
            spec.context["receiver"]["namespace"]!=self.source.namespace()||spec.context["receiver"]["revision"]!=self.source.revision(){
            return Err("E_PERMISSION: task belongs to another receiver, revision or host caller".into());
        }
        Ok(())
    }
    fn action_task_scope(&self,spec:&TaskSpec)->Result<()>{
        self.action_task_owner_scope(spec)?;
        for pin in &spec.pins{let reader=self.source_at(&pin.namespace,&pin.revision)?;
            if reader.manifest().chunk_digest()?.to_string()!=pin.manifest{return Err("E_STALE: task source manifest changed".into());}}
        Ok(())
    }
    pub(super) fn action_task(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let operation=q["operation"].as_str().unwrap_or("start");
        if operation=="prepare"{
            let(source,object,action,mechanism,_)=self.action_task_binding(q,b)?;
            let payload=&object["payload"];let defaults=mechanism["payload"].get("requestDefaults").or_else(||action.get("requestDefaults")).unwrap_or(&payload["inputDefaults"]);
            let(offers,mut cooperation)=self.action_cooperation(payload,b,&cancel)?;
            for slot in &mut cooperation{
                if slot["nativeRetainedSceneChoice"]==true{self.retained_scene_options(slot,b,cancel.clone())?;}
                if slot["nativeVectorResultChoice"]==true{self.vector_result_options(slot,b,cancel.clone())?;}
            }
            let value=json!({"taskPrompt":{"namespace":source.namespace(),"revision":source.revision(),"object":q["object"],"action":q["action"],
                "title":payload["title"],"instructionPlaceholder":payload["instructionPlaceholder"],
                "hideInstruction":payload["hideInstruction"]==true,"inputDefaults":defaults,
                "parameterControls":payload["parameterControls"],"inputSlots":payload["inputSlots"],"producerRole":payload["producerRole"],"producers":offers,"cooperationSlots":cooperation,"selection":self.view_state["selected"]}});
            b.output(&value)?;return Ok(value);
        }
        let mut host=self.action_task_host(b)?;
        let writable=matches!(operation,"start"|"run"|"pause"|"resume"|"cancel"|"recover");
        if writable&&host["taskGrant"]!=true{return Err("E_PERMISSION: host durable task write grant".into());}
        if operation=="run"&&(!self.compute||host["executionAuthorized"]!=true){return Err("E_PERMISSION: host has not authorized this execution phase".into());}
        let policy=host.get("schedulerPolicy").map(|v|serde_json::from_value::<Policy>(v.clone())).transpose()?.unwrap_or_default();
        let mut journal=Journal::open(operative::field(&host,"journal")?,policy.clone(),writable,b)?;
        if operation=="list"{
            let page=journal.list(q["after"].as_u64(),u32::try_from(q["limit"].as_u64().unwrap_or(16).min(u64::from(policy.queue_scan)))?,b)?;
            let mut rows=Vec::new();
            for row in page["tasks"].as_array().ok_or("E_TYPE: actual task page")?{
                let spec=journal.specification(operative::field(row,"id")?,b)?;
                if spec.context["schema"]=="asterion.action-task-context/1"&&spec.context["caller"]==self.caller&&
                    spec.context["receiver"]["namespace"]==self.source.namespace()&&spec.context["receiver"]["revision"]==self.source.revision()&&
                    q.get("object").is_none_or(|object|object==&spec.context["object"]){
                    rows.push(json!({"task":row,"object":spec.context["object"],"action":spec.context["action"],"instruction":spec.request["instruction"]}));
                }
            }
            let value=json!({"protocol":"asterion.action-task-list/1","tasks":rows,"after":page["after"],"complete":page["tasks"].as_array().is_some_and(Vec::is_empty)});
            b.output(&value)?;return Ok(value);
        }
        if operation=="start"{
            let(source,object,action,mechanism,name)=self.action_task_binding(q,b)?;
            let payload=&mechanism["payload"];
            let request_contract=payload.get("requestContract").or_else(||action.get("requestContract"));
            let contract:operative::contracts::Contract=serde_json::from_value(request_contract.ok_or("E_INCOMPLETE: owned task request contract")?.clone())?;
            if !contract.effects.is_empty(){return Err("E_PERMISSION: action task cannot claim canonical mutation effects".into());}
            let mut supplied=serde_json::Map::new();
            for defaults in [&object["payload"]["inputDefaults"],&payload["requestDefaults"],&action["requestDefaults"],&action["inputs"],&q["inputs"]]{
                if let Some(fields)=defaults.as_object(){for(name,value)in fields{supplied.insert(name.clone(),value.clone());}}
            }
            if let Some(fixed)=action["inputs"].as_object(){for(name,value)in fixed{
                if q["inputs"].get(name).is_some_and(|selected|selected!=value){return Err("E_PERMISSION: task input conflicts with its signed action binding".into());}
                supplied.insert(name.clone(),value.clone());
            }}
            self.bind_action_document(q,&mut supplied,&contract,b,&cancel)?;
            self.validate_action_cooperation(&object["payload"],&supplied,&contract,b,&cancel)?;
            let mut context=json!({"schema":"asterion.action-task-context/1","caller":self.caller,"receiver":{"namespace":self.source.namespace(),"revision":self.source.revision()},
                "object":q["object"],"action":q["action"],"selection":q.get("selection").unwrap_or(&self.view_state["selected"]),"task":q["taskContext"]});
            let creative=action["mode"]=="creative"||payload["mode"]=="creative";
            let seed=if let Some(seed)=supplied.get("seed").filter(|v|!v.is_null()){seed.clone()}else if creative{
                let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|e|format!("E_ENTROPY: {e}"))?;json!(seed)
            }else{json!(operative::digest("native-action-task-seed",&json!({"request":supplied,"context":context}))?)};
            supplied.insert("seed".into(),seed.clone());supplied.insert("namespace".into(),json!(source.namespace()));supplied.insert("revision".into(),json!(source.revision()));
            if contract.inputs.contains_key("selection"){supplied.insert("selection".into(),context["selection"].clone());}
            let request=Value::Object(contract.inputs.keys().map(|name|(name.clone(),supplied.remove(name).unwrap_or(Value::Null))).collect());
            operative::contracts::require_all(&contract.preconditions,&request,b)?;
            context["transientInputs"]=self.capture_task_inputs(&request,b)?;
            let(input_descriptors,input_files)=self.task_source_inputs(b)?;context["inputFiles"]=input_descriptors;
            context["clips"]=json!(self.clips.lock().map_err(|_|"E_INTERNAL: selected task clip registry")?.iter()
                .filter(|((receiver,revision,_,_),_)|receiver==self.source.namespace()&&revision==self.source.revision())
                .map(|((_,_,namespace,revision),policy)|Ok(json!({"namespace":namespace,"revision":revision,"manifestChunk":self.source_at(namespace,revision)?.manifest().chunk_digest()?.to_string(),"policy":policy})))
                .collect::<Result<Vec<_>>>()?);
            self.bind_experience_assignment(&mut context,&host,b)?;
            let source_export=&source.reader.manifest().manifest.exports[&name];
            let entry=Entry{namespace:source.namespace().into(),revision:source.revision().into(),operation:name,mechanism:source_export.object.to_string(),
                body:operative::field(&payload["body"],"chunk")?.into(),contract:source_export.contract.to_string(),closure:source_export.closure.to_string()};
            let mut selected=self.pinned_sources.clone();selected.insert((self.source.namespace().into(),self.source.revision().into()),self.source.reader.clone());
            let pins=selected.iter().map(|((namespace,revision),reader)|Ok(Pin{namespace:namespace.clone(),revision:revision.clone(),manifest:reader.manifest().chunk_digest()?.to_string(),
                roots:if reader.manifest().manifest.exports.is_empty(){reader.manifest().manifest.required_roots(false).iter().map(ToString::to_string).collect()}
                    else{reader.manifest().manifest.exports.values().map(|export|export.closure.to_string()).collect()}})).collect::<Result<Vec<_>>>()?;
            let resources:Resources=serde_json::from_value(host["resources"].clone())?;
            let mut requested=resources.limits();requested.depth=requested.depth.min(self.host_limits.depth);requested.branches=requested.branches.min(self.host_limits.branches);
            self.limits_for(&json!({"budget":requested}))?;
            if !resources.within(&policy.capacity){return Err("E_PERMISSION: action resources exceed host scheduler capacity".into());}
            let mut unique=[0u8;16];getrandom::fill(&mut unique).map_err(|e|format!("E_ENTROPY: {e}"))?;
            let id=format!("action-{}",hex(&unique));
            let spec=TaskSpec{protocol:"asterion.task/1".into(),id:id.clone(),entry,request,context,pins,
                streams:BTreeMap::from([("entry".into(),SeedStream{seed:operative::digest("native-action-task-stream",&seed)?,counter:0})]),
                numeric_policy:payload["contract"]["numeric_policy"].clone(),dependencies:Vec::new(),priority:0,resources,
                continuation_protocol:Some("asterion.continuation/1".into()),rebase:None};
            self.action_task_scope(&spec)?;journal.submit_with_inputs(spec,&input_files,&crate::native_tasks::NativeAdmission::new(&host)?,b)?;
            return progress(&journal,&id,b);
        }
        let id=operative::field(q,"task")?;
        let spec=journal.specification(id,b)?;self.action_task_owner_scope(&spec)?;
        if operation=="state"{return progress(&journal,id,b);}
        if matches!(operation,"pause"|"cancel"){
            journal.interrupt(id,operation,&json!({"source":"authorized derivative action","caller":self.caller}),operation=="cancel",b)?;
            return progress(&journal,id,b);
        }
        self.restore_task_sources(&journal,&spec,b,&cancel)?;self.action_task_scope(&spec)?;
        host=self.action_task_host(b)?;
        let admission=crate::native_tasks::NativeAdmission::new(&host)?;
        match operation{
            "resume"=>{journal.resume(id,&admission,b)?;progress(&journal,id,b)},
            "recover"=>{journal.recover_task(id,&admission,b)?;progress(&journal,id,b)},
            "run"=>{
                drop(journal);drop(spec);drop(admission);host["task"]=json!(id);host["operation"]=json!("run");host["budget"]=serde_json::to_value(remaining(b)?)?;
                let mut execute=|call:&operative::tasks::StageCall,live:Arc<AtomicBool>,available:&Limits,reads:Arc<operative::ReadMeter>|self.task_stage(&host,call,live,available,reads);
                crate::native_tasks::run_next_metered(&host,cancel,b,&mut execute)
            },
            "result"=>self.restore_action_task(&journal,&spec,q,b,&cancel),
            _=>Err("E_UNSUPPORTED: bound derivative task operation".into()),
        }
    }
    fn restore_action_task(&mut self,journal:&Journal,spec:&TaskSpec,q:&Value,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
        let restored=self.restore_task_invocation(journal,spec,q,b,cancel)?;
        self.accept_restored_production_metered(&restored,b,cancel)
    }
    pub(super) fn restore_task_invocation(&self,journal:&Journal,spec:&TaskSpec,q:&Value,b:&mut Budget<'_>,_cancel:&AtomicBool)->Result<RestoredProduction>{
        let state=journal.state(&spec.id,b)?;
        if state["task"]["status"]!="completed"{return Err("E_STATE: only completed immutable task outputs can enter a native result view".into());}
        let stage=q["stage"].as_u64();let(checkpoint_pin,mut checkpoint)=journal.historical_checkpoint(&spec.id,stage,b)?;
        if checkpoint.execution_status!="completed"{return Err("E_STATE: selected checkpoint has no complete conventional output".into());}
        let witnessed=journal.receipt(&spec.id,Some(checkpoint.stage),None,b)?;
        let mut invocation=witnessed["receipt"]["actual"].clone();
        if invocation["namespace"]!=spec.entry.namespace||invocation["revision"]!=spec.entry.revision||invocation["mechanism"]!=spec.entry.mechanism||
            witnessed["receipt"]["spec"]!=checkpoint.task_spec||invocation["taskBinding"]["task"]!=spec.id||invocation["taskBinding"]["stage"]!=checkpoint.stage{
            return Err("E_INTEGRITY: retained output execution origin differs from the authenticated task checkpoint".into());
        }
        let mut artifacts=BTreeMap::new();
        for id in &checkpoint.artifacts{let actual=journal.artifact_info(&spec.id,Some(checkpoint.stage),id,b)?;
            if artifacts.insert(actual.name.clone(),(id.clone(),actual)).is_some(){return Err("E_IDENTITY: duplicate retained task artifact name".into());}}
        let mut restore=Restore{journal,task:&spec.id,stage:checkpoint.stage,artifacts:&artifacts,budget:b,held:0,productions:Vec::new(),dependencies:Vec::new(),buffers:BTreeMap::new()};
        restore.state(&mut checkpoint.native_state,&spec.entry.namespace,&spec.entry.revision,&spec.entry.mechanism,
            &operative::digest("native-production-receipt",&invocation["receipt"])?,0)?;
        for dependency in invocation["dependencies"].as_array().into_iter().flatten(){if !restore.dependencies.contains(dependency){restore.dependencies.push(dependency.clone());}}
        invocation["productions"]=json!(std::mem::take(&mut restore.productions));invocation["dependencies"]=json!(std::mem::take(&mut restore.dependencies));
        let buffers=std::mem::take(&mut restore.buffers);drop(restore);
        invocation["result"]=checkpoint.native_state;
        invocation["taskCheckpoint"]=json!({"task":spec.id,"checkpoint":checkpoint_pin,"stage":checkpoint.stage,"recoveredActualBytes":true,"newExecution":false});
        Ok(RestoredProduction{invocation,buffers})
    }
}

struct Restore<'a,'b,'c>{journal:&'a Journal,task:&'a str,stage:u64,artifacts:&'a BTreeMap<String,(String,Artifact)>,
    budget:&'b mut Budget<'c>,held:u64,productions:Vec<Value>,dependencies:Vec<Value>,buffers:RestoredBuffers}
impl Restore<'_,'_,'_>{
    fn state(&mut self,state:&mut Value,namespace:&str,revision:&str,mechanism:&str,receipt:&str,depth:u32)->Result<()>{
        self.budget.charge(1,0)?;if depth>self.budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: recovered output depth".into());}
        if state.get("result").is_some()&&state.get("receipt").is_some()&&state.get("mechanism").is_some()&&state.get("namespace").is_some()&&state.get("revision").is_some(){
            let namespace=operative::field(state,"namespace")?.to_owned();let revision=operative::field(state,"revision")?.to_owned();let mechanism=operative::field(state,"mechanism")?.to_owned();
            let receipt=operative::digest("native-production-receipt",&state["receipt"])?;
            for dependency in state["dependencies"].as_array().into_iter().flatten(){if !self.dependencies.contains(dependency){self.dependencies.push(dependency.clone());}}
            self.state(&mut state["result"],&namespace,&revision,&mechanism,&receipt,depth+1)?;
            self.productions.push(json!({"namespace":namespace,"revision":revision,"mechanism":mechanism,"receiptDigest":receipt,
                "resultDigest":operative::digest("native-produced-state",&state["result"])?}));return Ok(());
        }
        if let Some(values)=state.get_mut("artifacts").and_then(Value::as_array_mut){for artifact in values{
            if artifact.get("bytes").is_some(){return Err("E_INTEGRITY: checkpoint output bypasses durable byte retention".into());}
            let name=operative::field(artifact,"taskArtifactName")?;let (record,actual)=self.artifacts.get(name).ok_or("E_PERMISSION: output artifact is outside the actual checkpoint closure")?;
            if name!=format!("{namespace}@{revision}/{}",operative::field(artifact,"id")?)||artifact["namespace"]!=namespace||artifact["revision"]!=revision||
                artifact["mime"]!=actual.media_type||artifact["sha256"]!=actual.sha256||artifact["size"].as_u64()!=Some(actual.bytes){return Err("E_INTEGRITY: retained artifact metadata differs from actual bytes".into());}
            let authority=self.journal.receipt(self.task,Some(self.stage),Some(record),self.budget)?;
            let authority=&authority["receipt"];
            let original_mechanism=artifact["originMechanism"].as_str().unwrap_or(mechanism);let original_receipt=artifact["originReceipt"].as_str().unwrap_or(receipt);
            if authority["namespace"]!=namespace||authority["revision"]!=revision||authority["mechanism"]!=original_mechanism||authority["executionReceipt"]!=original_receipt||
                authority["artifact"]!=artifact["id"]||authority["sha256"]!=actual.sha256||authority["construction"]!=artifact["construction"]{return Err("E_EVIDENCE: durable artifact producer authority mismatch".into());}
            let buffer=operative::tasks::HistoricalBuffer::capture(self.journal,self.task,self.stage,record,self.budget)?;
            let projected=buffer.resident_bytes()?.checked_add(8192).ok_or("E_LIMIT: restored artifact projection")?;
            self.held=self.held.checked_add(projected).filter(|n|*n<=self.budget.limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: recovered output bytes and descriptors")?;
            buffer.verify(self.budget)?;let descriptor=buffer.descriptor();
            self.buffers.insert((namespace.into(),revision.into(),operative::field(artifact,"id")?.into()),NativeBuffer::Checkpoint(Arc::new(buffer)));
            let fields=artifact.as_object_mut().ok_or("E_TYPE: retained artifact")?;
            for name in ["taskArtifactName","retainedBytes","namespace","revision","size","originMechanism","originReceipt"]{fields.remove(name);}
            fields.insert("bytes".into(),descriptor);
        }}
        match state{Value::Object(fields)=>for(name,value)in fields{if name!="artifacts"{self.state(value,namespace,revision,mechanism,receipt,depth+1)?;}},
            Value::Array(values)=>for value in values{self.state(value,namespace,revision,mechanism,receipt,depth+1)?;},_=>{}}
        Ok(())
    }
}


#[cfg(test)]
mod exact_restart_source_fixtures{
    use super::*;
    use crate::neutral::identity::{Genesis,RevisionManifest};

    #[test]
    fn spatial_restart_preserves_both_physical_motion_revision_bindings()->Result<()>{
        let receiver=tempfile::tempdir()?;let fit=tempfile::tempdir()?;let revised=tempfile::tempdir()?;
        let scene=receiver.path().join("scene.asterion");
        let fit_path=fit.path().join("motion-original.asterion");
        let revised_path=revised.path().join("motion-corrected.asterion");
        let receiver_ns=NamespaceId::mint()?;let motion_ns=NamespaceId::mint()?;
        let key=ed25519_dalek::SigningKey::from_bytes(&[37;32]);
        let public=key.verifying_key().to_bytes();
        let mut trust=TrustedKeys::default();
        for ns in [receiver_ns,motion_ns]{trust.keys.insert(ns,BTreeSet::from([public]));}
        let cancelled=AtomicBool::new(false);
        let write=|path:&Path,ns,profile,name:&str|->Result<String>{
            let mut writer=Writer::create(path,ReadLimits::default())?;
            let genesis=writer.put(ChunkKind::AUTHORITY,&Genesis::bind(ns,"recovery-fixture",&key)?.bytes()?)?;
            let mut manifest=RevisionManifest::new(ns,genesis,Some(profile))?;
            manifest.discovery=cbor::Value::text(name);
            let revision=manifest.digest()?.to_string();
            writer.commit(SignedManifest::sign(manifest,AuthorityScope::publication(ns,0),&key)?,
                |m|trust.authorize(m),&cancelled)?;
            Ok(revision)
        };
        write(&scene,receiver_ns,Profile::Executable(4),"receiver")?;
        let fit_pin=write(&fit_path,motion_ns,Profile::Knowledge(6),"original")?;
        let revised_pin=write(&revised_path,motion_ns,Profile::Knowledge(6),"corrected")?;
        assert_ne!(fit_pin,revised_pin);
        let trusted=BTreeMap::from([(receiver_ns.to_string(),vec![hex(&public)]),(motion_ns.to_string(),vec![hex(&public)])]);
        let limits=Limits{work:1_000_000_000,read_bytes:64<<20,memory_bytes:128<<20,..Limits::default()};
        let mut budget=Budget::new(limits.clone(),&cancelled);
        let options=json!({"trustedKeys":trusted,"budget":limits,"dependencies":[
            {"path":fit_path,"revision":fit_pin},{"path":revised_path,"revision":revised_pin}],
            "taskRuntime":{"journal":receiver.path().join("journal"),"worker":"spatial-restart-fixture",
                "resources":{"work":1_000_000,"memory_bytes":16<<20,"read_bytes":1<<20,"output_bytes":1<<20,
                    "wall_nanos":1_000_000_000,"cpu_nanos":1_000_000_000}}});
        let mut session=NativeSession::open_metered(&scene,&options,&mut budget)?;
        session.incoming.extend([fit,revised]);
        let admitted=session.action_task_host(&budget)?;
        let (descriptors,captures)=session.task_source_inputs(&mut budget)?;
        let admitted=admitted["files"].as_array().ok_or("actual task source roster")?;
        let descriptors=descriptors.as_array().ok_or("actual durable capture roster")?;
        assert_eq!(captures.len(),2);
        for (revision,path) in [(&fit_pin,&fit_path),(&revised_pin,&revised_path)]{
            let entry=admitted.iter().find(|row|row["namespace"]==motion_ns.to_string()&&row["revision"].as_str()==Some(revision.as_str()))
                .ok_or("actual exact motion revision transport")?;
            assert_eq!(entry["path"],json!(path));
            let descriptor=descriptors.iter().find(|row|row["revision"].as_str()==Some(revision.as_str())).ok_or("actual pinned capture")?;
            let source=captures.iter().find(|row|descriptor["name"].as_str()==Some(row.name.as_str())).ok_or("actual captured file")?;
            assert_eq!(&source.path,path);
            assert_eq!(source.bytes,std::fs::metadata(path)?.len());
        }
        Ok(())
    }
}
