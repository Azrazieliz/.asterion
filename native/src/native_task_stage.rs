//! Live native task execution and durable retention of actual file outputs.
use super::*;
use operative::tasks::OwnedBytes;

#[derive(Clone)]
struct OutputOrigin{namespace:String,revision:String,mechanism:String,receipt:String}
#[derive(Default)]
struct PriorRetained{envelopes:BTreeSet<String>,artifacts:BTreeSet<String>}
fn retained_digest(domain:&str,value:&Value,budget:&mut Budget<'_>)->Result<String>{
    let(native,encoded)=crate::native_program::canonical_extent(value,budget.limits.memory_bytes,0)?;
    if native.checked_add(encoded.checked_mul(2).ok_or("E_LIMIT: retained provenance encoding")?).is_none_or(|bytes|bytes>budget.limits.memory_bytes){
        return Err("E_RESOURCE_EXHAUSTED: exact retained provenance comparison".into());
    }
    budget.charge(encoded.div_ceil(16)+1,0)?;operative::digest(domain,value)
}
impl PriorRetained{
    fn observe(&mut self,state:&Value,origin:&OutputOrigin,call:&operative::tasks::StageCall,journal:&operative::tasks::Journal,budget:&mut Budget<'_>,depth:u32)->Result<()>{
        budget.charge(1,0)?;if depth>budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: authenticated prior output depth".into());}
        if state.get("result").is_some()&&state.get("receipt").is_some()&&state.get("mechanism").is_some()&&state.get("namespace").is_some()&&state.get("revision").is_some()&&
            (state["result"].get("artifacts").is_some_and(Value::is_array)||state["result"].get("objects").is_some_and(Value::is_array)){
            let source=OutputOrigin{namespace:operative::field(state,"namespace")?.into(),revision:operative::field(state,"revision")?.into(),
                mechanism:operative::field(state,"mechanism")?.into(),receipt:retained_digest("native-production-receipt",&state["receipt"],budget)?};
            self.observe(&state["result"],&source,call,journal,budget,depth+1)?;
            self.envelopes.insert(retained_digest("native-task-retained-envelope",state,budget)?);
        }else{
            if let Some(artifacts)=state.get("artifacts").and_then(Value::as_array){for artifact in artifacts{
                if artifact.get("bytes").is_some(){return Err("E_INTEGRITY: prior native output escaped durable byte retention".into());}
                let name=operative::field(artifact,"taskArtifactName")?;
                let (record,actual)=call.artifacts.iter().find(|(_,value)|value.name==name).ok_or("E_EVIDENCE: prior artifact absent from authenticated checkpoint closure")?;
                if name!=format!("{}@{}/{}",origin.namespace,origin.revision,operative::field(artifact,"id")?)||artifact["namespace"]!=origin.namespace||artifact["revision"]!=origin.revision||
                    artifact["mime"]!=actual.media_type||artifact["sha256"]!=actual.sha256||artifact["size"].as_u64()!=Some(actual.bytes){
                    return Err("E_INTEGRITY: prior task artifact does not match the retained byte descriptor".into());
                }
                let receipt=journal.receipt(&call.spec.id,Some(call.prior.stage),Some(record),budget)?;let receipt=&receipt["receipt"];
                let mechanism=artifact["originMechanism"].as_str().unwrap_or(&origin.mechanism);let execution=artifact["originReceipt"].as_str().unwrap_or(&origin.receipt);
                if receipt["namespace"]!=origin.namespace||receipt["revision"]!=origin.revision||receipt["mechanism"]!=mechanism||receipt["executionReceipt"]!=execution||
                    receipt["artifact"]!=artifact["id"]||receipt["sha256"]!=actual.sha256||receipt["construction"]!=artifact["construction"]{
                    return Err("E_EVIDENCE: actual prior artifact execution authority mismatch".into());
                }
                self.artifacts.insert(retained_digest("native-task-retained-artifact",artifact,budget)?);
            }}
            match state{Value::Object(values)=>for(name,value)in values{if name!="artifacts"{self.observe(value,origin,call,journal,budget,depth+1)?;}},
                Value::Array(values)=>for value in values{self.observe(value,origin,call,journal,budget,depth+1)?;},_=>{}}
        }
        if (self.envelopes.len()+self.artifacts.len())as u64*256>budget.limits.memory_bytes/16{return Err("E_RESOURCE_EXHAUSTED: authenticated prior output index".into());}Ok(())
    }
}
struct Retention<'a,'b>{outputs:BTreeMap<String,OwnedBytes>,bytes:u64,inline_bytes:u64,maximum_bytes:u64,maximum_inline_bytes:u64,
    binding:Option<&'a operative::tasks::TaskReadBinding>,productions:&'a[Value],prior:&'a PriorRetained,budget:&'a mut Budget<'b>}
impl Retention<'_,'_>{
    fn retain(&mut self,state:&mut Value,origin:&OutputOrigin,depth:u32)->Result<()>{
        use sha2::Digest as _;
        self.budget.charge(1,0)?;if depth>self.budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: nested native task output depth".into());}
        if let Some(envelope)=state.as_object().filter(|object|object.contains_key("result")&&object.contains_key("receipt")&&object.contains_key("mechanism")&&object.contains_key("namespace")&&object.contains_key("revision")&&
            (object["result"].get("artifacts").is_some_and(Value::is_array)||object["result"].get("objects").is_some_and(Value::is_array))){
            // Only the exact earlier envelope, including all native objects,
            // literal metadata and retained byte handles, inherits its actual
            // producer authority from the journal-authenticated checkpoint.
            if self.prior.envelopes.contains(&retained_digest("native-task-retained-envelope",state,self.budget)?){return Ok(());}
            let result_digest=operative::digest("native-produced-state",&envelope["result"])?;
            let receipt_digest=operative::digest("native-production-receipt",&envelope["receipt"])?;
            let observed=self.productions.iter().any(|entry|entry["resultDigest"]==result_digest&&entry["receiptDigest"]==receipt_digest&&
                entry["namespace"]==envelope["namespace"]&&entry["revision"]==envelope["revision"]&&entry["mechanism"]==envelope["mechanism"]);
            if !observed{return Err("E_EVIDENCE: nested task producer was not an actual observed native production".into());}
            let source=OutputOrigin{namespace:operative::field(state,"namespace")?.into(),revision:operative::field(state,"revision")?.into(),
                mechanism:operative::field(state,"mechanism")?.into(),receipt:receipt_digest};
            return self.retain(&mut state["result"],&source,depth+1);
        }
        if let Some(artifacts)=state.get_mut("artifacts").and_then(Value::as_array_mut){
            for artifact in artifacts{
                // A reference to a prior durable artifact has no fresh payload.
                // Its identity is separately checked by the journal's retained
                // artifact closure. It must not be re-created from a descriptor.
                if artifact.get("bytes").is_none_or(|value|!(value.is_array()||value.get("nativeBytes").is_some()||value.get("taskStream").is_some())){
                    if !self.prior.artifacts.contains(&retained_digest("native-task-retained-artifact",artifact,self.budget)?){
                        return Err("E_EVIDENCE: retained artifact descriptor was not present in the authenticated prior checkpoint".into());
                    }
                    continue;
                }
                let id=operative::field(artifact,"id")?.to_owned();let semantic=SemanticId::from_str(&id)?;
                if semantic.namespace.to_string()!=origin.namespace{return Err("E_AUTHORITY: native task artifact belongs to another unobserved producer".into());}
                let mime=operative::field(artifact,"mime")?.to_owned();let declared=operative::field(artifact,"sha256")?.to_owned();
                let name=format!("{}@{}/{}",origin.namespace,origin.revision,id);
                if artifact["bytes"].get("taskStream").is_some(){
                    let binding=self.binding.ok_or("E_PERMISSION: native stream requires the actual live task binding")?;
                    let stream=binding.produced(&artifact["bytes"],&origin.namespace,&origin.revision,self.budget)?;
                    let length=stream.bytes();
                    if stream.sha256()!=declared{return Err("E_INTEGRITY: returned stream hash differs from actual codec bytes".into());}
                    if let Some(previous)=self.outputs.get(&name){
                        if previous.media_type!=mime||previous.stream.as_ref().is_none_or(|prior|prior.bytes()!=length||prior.sha256()!=declared){return Err("E_IDENTITY: conflicting actual stream for one output handle".into());}
                    }else{
                        self.bytes=self.bytes.checked_add(length).filter(|bytes|*bytes<=self.maximum_bytes).ok_or("E_RESOURCE_EXHAUSTED: aggregate retained stream output grant")?;
                        let receipt=json!({"namespace":origin.namespace,"revision":origin.revision,"mechanism":origin.mechanism,
                            "artifact":id,"sha256":declared,"construction":artifact["construction"],"executionReceipt":origin.receipt});
                        self.outputs.insert(name.clone(),OwnedBytes{name:name.clone(),role:"native-export".into(),media_type:mime,bytes:Vec::new(),stream:Some(stream),receipt});
                    }
                    let object=artifact.as_object_mut().ok_or("E_TYPE: actual streamed artifact")?;object.remove("bytes");
                    object.insert("size".into(),json!(length));object.insert("taskArtifactName".into(),json!(name));
                    object.insert("retainedBytes".into(),json!(true));object.insert("namespace".into(),json!(origin.namespace));object.insert("revision".into(),json!(origin.revision));
                    object.insert("originMechanism".into(),json!(origin.mechanism));object.insert("originReceipt".into(),json!(origin.receipt));continue;
                }
                let values=artifact["bytes"].get("nativeBytes").unwrap_or(&artifact["bytes"]).as_array().ok_or("E_TYPE: actual task artifact octets")?;
                let length=values.len()as u64;
                if !self.outputs.contains_key(&name)&&self.bytes.checked_add(length).is_none_or(|bytes|bytes>self.maximum_bytes)||self.inline_bytes.checked_add(length).is_none_or(|bytes|bytes>self.maximum_inline_bytes){return Err("E_RESOURCE_EXHAUSTED: durable task output byte grant".into());}
                self.budget.charge(length.checked_mul(2).ok_or("E_LIMIT: retained output work")?.div_ceil(16)+1,0)?;
                let mut bytes=Vec::new();bytes.try_reserve_exact(values.len())?;let mut digest=sha2::Sha256::new();
                for block in values.chunks(65536){self.budget.check()?;let start=bytes.len();
                    for value in block{bytes.push(u8::try_from(value.as_u64().ok_or("E_TYPE: native task octet")?)?);}digest.update(&bytes[start..]);
                }
                let sha256=format!("{:x}",digest.finalize());if sha256!=declared{return Err("E_INTEGRITY: native task exported bytes".into());}
                if let Some(previous)=self.outputs.get(&name){
                    if previous.stream.is_some()||previous.bytes!=bytes||previous.media_type!=mime{return Err("E_IDENTITY: one native output handle has conflicting actual task bytes".into());}
                }else{
                    self.bytes=self.bytes.checked_add(length).ok_or("E_LIMIT: retained task byte accounting")?;
                    self.inline_bytes=self.inline_bytes.checked_add(length).ok_or("E_LIMIT: retained inline task byte accounting")?;
                    let receipt=json!({"namespace":origin.namespace,"revision":origin.revision,"mechanism":origin.mechanism,
                        "artifact":id,"sha256":sha256,"construction":artifact["construction"],"executionReceipt":origin.receipt});
                    self.outputs.insert(name.clone(),OwnedBytes{name:name.clone(),role:"native-export".into(),media_type:mime,bytes,stream:None,receipt});
                }
                let object=artifact.as_object_mut().ok_or("E_TYPE: actual native artifact record")?;object.remove("bytes");
                object.insert("size".into(),json!(length));object.insert("taskArtifactName".into(),json!(name));
                object.insert("retainedBytes".into(),json!(true));object.insert("namespace".into(),json!(origin.namespace));object.insert("revision".into(),json!(origin.revision));
                object.insert("originMechanism".into(),json!(origin.mechanism));object.insert("originReceipt".into(),json!(origin.receipt));
            }
        }
        match state{
            Value::Object(object)=>for(key,value)in object{if key!="artifacts"{self.retain(value,origin,depth+1)?;}},
            Value::Array(values)=>for value in values{self.retain(value,origin,depth+1)?;},_=>{},
        }Ok(())
    }
}

impl NativeSession{
    pub(super) fn task_stage(&self,host:&Value,call:&operative::tasks::StageCall,cancel:Arc<AtomicBool>,available:&Limits)->Result<operative::tasks::StageOutcome>{
        use operative::tasks::{StageStatus,StageOutcome,TaskReadBinding,Policy};
        let mut requested=call.resources.limits().intersection(available);requested.depth=requested.depth.min(self.host_limits.depth);requested.branches=requested.branches.min(self.host_limits.branches);
        let limits=self.limits_for(&json!({"budget":requested}))?;
        let retained=call.host_resident_bytes()?.checked_add(crate::native_program::value_bytes(host,limits.memory_bytes,0)?)
            .filter(|bytes|*bytes<=limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: captured task and host request retention")?;
        let policy=host.get("schedulerPolicy").map(|value|serde_json::from_value::<Policy>(value.clone())).transpose()?.unwrap_or_default();
        let binding=TaskReadBinding::for_call_limited(PathBuf::from(operative::field(host,"journal")?),policy,call,limits.memory_bytes-retained,&limits)?;
        let mut retained=retained.checked_add(binding.resident_bytes()?).filter(|bytes|*bytes<=limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: task read capability retention")?;
        let stream=if call.prior.streams.contains_key("entry"){"entry"}else{call.prior.streams.keys().next().ok_or("E_CONTEXT: recorded task seed stream")?};
        let direct=super::direct_experience::is_direct(&call.spec);
        let seed=match super::direct_experience::operation_seed(call)?{Some(seed)=>seed,None=>call.operation_seed(stream)?};
        let mut calls=self.router(cancel.clone());calls.restrict(limits.clone());let mut restored_input_work=0;
        // Original media selected in the current host may be transient. The
        // authorized action submission captured its complete immutable bytes
        // in the actual task specification, so process restart never depends
        // on a deleted upload path or a previous session's mutable maps.
        if matches!(call.spec.context["schema"].as_str(),Some("asterion.action-task-context/1"|"asterion.direct-invocation-context/1")){
            let captured=&call.spec.context["transientInputs"];
            if captured["schema"]!="asterion.task-inputs/1"||captured["namespace"]!=call.spec.context["receiver"]["namespace"]||
                captured["revision"]!=call.spec.context["receiver"]["revision"]{return Err("E_INTEGRITY: captured task input scope".into());}
            let namespace=operative::field(captured,"namespace")?;let revision=operative::field(captured,"revision")?;
            let source=PackageSnapshot::new(self.source_at(namespace,revision)?);
            let mut grant=limits.clone();grant.memory_bytes=limits.memory_bytes.checked_sub(retained).ok_or("E_RESOURCE_EXHAUSTED: captured input reconstruction workspace")?;
            let mut budget=Budget::with_reads(grant,&cancel,calls.reads.clone());let mut records=BTreeMap::new();let mut buffers=BTreeMap::new();let mut memory=0u64;
            let restored=(||->Result<()>{
            for(id,record)in captured["records"].as_object().ok_or("E_TYPE: captured task input objects")?{
                if SemanticId::from_str(id)?.namespace.to_string()!=namespace||record["id"]!=*id||record["kind"]!="Object"||source.record("objects",id,&mut budget)?.is_some(){
                    return Err("E_AUTHORITY: retained task input cannot replace canonical native state".into());
                }
                self.check_output_retention(&record["payload"]["consumption"],"local",&cancel)?;
                let extent=crate::native_program::value_bytes(record,limits.memory_bytes,0)?;
                memory=memory.checked_add(extent+1024).filter(|n|*n<=limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: restored task input objects")?;
                records.insert(id.clone(),record.clone());
            }
            for(id,value)in captured["buffers"].as_object().ok_or("E_TYPE: captured task input buffers")?{
                let metadata=records.get(id).ok_or("E_REFERENT: retained task input buffer has no actual object")?;
                if value.get("taskCheckpointBuffer").is_some(){
                    let journal=operative::tasks::Journal::open(operative::field(host,"journal")?,
                        host.get("schedulerPolicy").map(|v|serde_json::from_value::<Policy>(v.clone())).transpose()?.unwrap_or_default(),false,&mut budget)?;
                    let buffer=operative::tasks::HistoricalBuffer::reopen(&journal,value,&mut budget)?;
                    if metadata["payload"]["size"].as_u64()!=Some(buffer.bytes())||metadata["payload"]["sha256"]!=buffer.sha256(){
                        return Err("E_INTEGRITY: captured byte capability differs from its actual native object".into());}
                    memory=memory.checked_add(buffer.resident_bytes()?).filter(|n|*n<=limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: restored byte capability retention")?;
                    buffers.insert(id.clone(),NativeBuffer::Checkpoint(Arc::new(buffer)));continue;
                }
                let values=value["nativeBytes"].as_array().ok_or("E_TYPE: actual retained task input octets")?;
                memory=memory.checked_add(values.len()as u64+1024).filter(|n|*n<=limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: restored task input bytes")?;
                budget.charge(values.len()as u64+1,0)?;let mut bytes=Vec::new();bytes.try_reserve_exact(values.len())?;
                for block in values.chunks(65536){budget.check()?;for value in block{bytes.push(u8::try_from(value.as_u64().ok_or("E_TYPE: retained original octet")?)?);}}
                use sha2::Digest as _;
                if metadata["payload"]["size"].as_u64()!=Some(bytes.len()as u64)||metadata["payload"]["sha256"]!=format!("{:x}",sha2::Sha256::digest(&bytes)){
                    return Err("E_INTEGRITY: captured original media differs from its retained native resource".into());
                }
                buffers.insert(id.clone(),NativeBuffer::Inline(bytes));
            }
            Ok(())
            })();
            restored.map_err(|error|operative::sandbox::with_failed_work(error,budget.work,calls.reads.used()))?;
            restored_input_work=budget.work;
            retained=retained.checked_add(memory).filter(|bytes|*bytes<=limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: restored original input retention")?;
            calls.transients.insert((namespace.into(),revision.into()),TaskObjects{records:Arc::new(records),buffers:Arc::new(buffers)});
        }
        let pins=call.spec.pins.iter().map(|pin|(pin.namespace.clone(),pin.revision.clone())).collect::<BTreeSet<_>>();
        for pin in &call.spec.pins{let source=self.source_at(&pin.namespace,&pin.revision)?;
            if source.manifest().chunk_digest()?.to_string()!=pin.manifest{return Err("E_STALE: live task manifest differs from its captured pin".into());}}
        calls.sources.retain(|pin,_|pins.contains(pin));calls.task_read=Some(Arc::new(binding.clone()));
        // A separate, narrow host capability survives nested owned calls. It
        // exposes no parent inputs, artifacts or task control to those files.
        // Its full allocation/receipt-copy reservation is deducted before VM
        // admission, including during crash recovery from the prior receipt.
        let continuation_reservation=limits.memory_bytes/8;
        let mut recovery_limits=limits.clone();recovery_limits.memory_bytes=limits.memory_bytes.checked_sub(retained)
            .filter(|n|*n>=continuation_reservation).ok_or("E_RESOURCE_EXHAUSTED: mechanism continuation recovery workspace")?;
        recovery_limits.work=recovery_limits.work.checked_sub(restored_input_work).ok_or("E_RESOURCE_EXHAUSTED: mechanism recovery after input restoration")?;
        let mut recovery=Budget::with_reads(recovery_limits,&cancel,calls.reads.clone());
        let recovered=super::mechanism_continuation::Registry::restore(host,call,continuation_reservation/3,&mut recovery);
        let continuations=Arc::new(recovered.map_err(|error|operative::sandbox::with_failed_work(error,
            restored_input_work.saturating_add(recovery.work),calls.reads.used()))?);
        restored_input_work=restored_input_work.checked_add(recovery.work).ok_or("E_LIMIT: input and mechanism state recovery work")?;
        drop(recovery);
        retained=retained.checked_add(continuation_reservation).filter(|n|*n<limits.memory_bytes)
            .ok_or("E_RESOURCE_EXHAUSTED: retained mechanism state and task inputs")?;
        calls.mechanism_continuations=Some(continuations.clone());
        let mut inputs=if call.spec.continuation_protocol.is_some(){json!({"protocol":"asterion.continuation/1","request":call.spec.request,"context":call.spec.context,
            "task":{"id":call.spec.id,"stage":call.stage,"idempotenceKey":call.idempotence_key},"nativeState":call.prior.native_state,"continuation":call.prior.continuation,
            "streams":call.prior.streams,"artifacts":binding.describe(),"operationSeed":seed})}else{call.spec.request.clone()};
        if !inputs.is_object(){return Err("E_TYPE: captured native task inputs must be a named record".into());}
        if call.spec.continuation_protocol.is_none()&&!direct{
            for(name,value)in [("namespace",json!(call.spec.entry.namespace)),("revision",json!(call.spec.entry.revision)),("seed",json!(seed))]{
                if inputs.get(name).is_none_or(Value::is_null){inputs[name]=value;}
            }
        }
        let input_bytes=crate::native_program::value_bytes(&inputs,limits.memory_bytes,0)?;
        let mut execution=limits.clone();execution.memory_bytes=limits.memory_bytes.checked_sub(retained).and_then(|bytes|bytes.checked_sub(input_bytes))
            .filter(|bytes|*bytes>=1<<20).ok_or("E_RESOURCE_EXHAUSTED: task invocation and retained input memory")?;
        execution.work=limits.work.checked_sub(restored_input_work).ok_or("E_RESOURCE_EXHAUSTED: input restoration work")?.saturating_mul(3)/4;
        // The restored input windows already paid this meter. Tightening
        // execution limits must not replace it with a fresh full read grant.
        let restored_reads=calls.reads.clone();calls.restrict(execution.clone());calls.reads=restored_reads;
        let input_digest=operative::digest("task-bound-native-input",&inputs)?;
        // Optional reuse has a small independent ceiling, while its actual
        // reads share the same aggregate meter as the invocation. A declined
        // lookup cannot consume the full task grant or reset it on fallback.
        let mut cache_limits=execution.clone();cache_limits.work=execution.work.min(limits.work/16);
        cache_limits.read_bytes=execution.read_bytes/8;cache_limits.memory_bytes=execution.memory_bytes/4;
        let mut lookup=Budget::with_reads(cache_limits,&cancel,calls.reads.clone());
        let cached=self.task_cache_lookup(host,call,&inputs,&calls,&mut lookup);
        let lookup_work=lookup.work;drop(lookup);
        let cached=cached.map_err(|error|operative::sandbox::with_failed_work(error,
            restored_input_work.saturating_add(lookup_work),calls.reads.used()))?;
        let reused=cached.is_some();
        let mut invocation=if let Some(invocation)=cached{invocation}else{
            let native_work=execution.work.checked_sub(lookup_work).filter(|work|*work>=2).ok_or_else(||
                operative::sandbox::with_failed_work("E_RESOURCE_EXHAUSTED: task execution after cache inspection".into(),
                    restored_input_work.saturating_add(lookup_work),calls.reads.used()))?;
            let actual=if call.spec.entry.namespace==self.source.namespace()&&call.spec.entry.revision==self.source.revision(){
                calls.invoke(&call.spec.entry.namespace,&call.spec.entry.revision,&call.spec.entry.operation,&inputs,Some(&json!(seed)),cancel.clone(),native_work,execution.memory_bytes)
            }else{
                let request=json!({"namespace":call.spec.entry.namespace,"revision":call.spec.entry.revision,"operation":call.spec.entry.operation,"inputs":inputs,"seed":seed});
                calls.call_value_bounded(1,&request,native_work,execution.memory_bytes,&cancel).map(|(mut invocation,work)|{
                    invocation["accounting"]["work"]=json!(work);invocation
                })
            };
            actual.map_err(|error|{
                let spent=operative::sandbox::failed_work(error.as_ref()).map_or(native_work,|(work,_)|work);
                operative::sandbox::with_failed_work(error,restored_input_work.saturating_add(lookup_work).saturating_add(spent),calls.reads.used())
            })?
        };
        let native_work=if reused{0}else{match invocation["accounting"]["work"].as_u64(){Some(work)=>work,None=>
            invocation["receipt"]["fuel"].as_u64().ok_or("E_EVIDENCE: task fuel receipt")?
                .checked_add(invocation["receipt"]["hostWork"].as_u64().ok_or("E_EVIDENCE: task host work receipt")?).ok_or("E_LIMIT: task work")?}};
        let mut work=lookup_work.checked_add(native_work).and_then(|work|work.checked_add(restored_input_work)).ok_or("E_LIMIT: task work including input restoration and cache inspection")?;
        let mut store_work=0;
        if !reused{
            let result_memory=crate::native_program::value_bytes(&invocation,limits.memory_bytes,0)?;
            if let Some(memory)=execution.memory_bytes.checked_sub(result_memory).filter(|bytes|*bytes>=16<<20){
                let mut cache_limits=execution.clone();cache_limits.work=(limits.work.saturating_sub(work)/4).min(limits.work/16);
                cache_limits.read_bytes=limits.read_bytes.saturating_sub(calls.reads.used())/4;cache_limits.memory_bytes=memory/2;
                let mut store=Budget::with_reads(cache_limits,&cancel,calls.reads.clone());
                let stored=self.task_cache_store(host,call,&inputs,&calls,&invocation,&mut store);
                let stored=stored.map_err(|error|operative::sandbox::with_failed_work(error,work.saturating_add(store.work),calls.reads.used()))?;
                if let Some(key)=stored{
                    invocation["cache"]=json!({"status":"stored-actual-pure-result","key":key,"newNativeExecution":true});
                }
                store_work=store.work;work=work.checked_add(store_work).ok_or("E_LIMIT: task cache storage work")?;
            }
        }
        drop(inputs);
        let read_bytes=calls.reads.used();
        invocation["taskBinding"]=json!({"task":call.spec.id,"stage":call.stage,"idempotenceKey":call.idempotence_key,"inputsDigest":input_digest,
            "seedStream":stream,"counter":call.prior.streams[stream].counter,"operationSeed":seed,"continuationProtocol":call.spec.continuation_protocol});
        let prepared=(||->Result<(u64,u64)>{
            self.check_output_retention(&invocation["dependencies"],"local",&cancel)?;
            let returned=crate::native_program::value_bytes(&invocation,limits.memory_bytes,0)?;
            let available=limits.memory_bytes.checked_sub(retained).and_then(|bytes|bytes.checked_sub(returned)).filter(|bytes|*bytes>65536)
                .ok_or("E_RESOURCE_EXHAUSTED: task result and retained checkpoint memory")?;
            Ok((returned,available))
        })();
        let(returned,available)=prepared.map_err(|error|operative::sandbox::with_failed_work(error,work,read_bytes))?;
        let mut post_limits=limits.clone();post_limits.work=post_limits.work.checked_sub(work).ok_or("E_RESOURCE_EXHAUSTED: task native work accounting")?;post_limits.memory_bytes=available;
        post_limits.read_bytes=post_limits.read_bytes.checked_sub(read_bytes).ok_or("E_RESOURCE_EXHAUSTED: task read accounting")?;
        let mut post=Budget::new(post_limits,&cancel);
        let outcome=(||->Result<StageOutcome>{
        post.charge(returned.div_ceil(16)+1,0)?;
        let mut result=invocation.as_object_mut().ok_or("E_INTERNAL: actual native invocation envelope")?.remove("result").ok_or("E_INCOMPLETE: actual native task result")?;
        invocation["resultDigest"]=json!(operative::digest("native-produced-state",&result)?);
        let origin=OutputOrigin{namespace:call.spec.entry.namespace.clone(),revision:call.spec.entry.revision.clone(),mechanism:call.spec.entry.mechanism.clone(),
            receipt:operative::digest("native-production-receipt",&invocation["receipt"])?};
        let outputs={
            let productions=invocation["productions"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            let mut prior=PriorRetained::default();
            if call.prior.stage>0{
                let journal=operative::tasks::Journal::open(operative::field(host,"journal")?,
                    host.get("schedulerPolicy").map(|v|serde_json::from_value::<Policy>(v.clone())).transpose()?.unwrap_or_default(),false,&mut post)?;
                let receipt=journal.receipt(&call.spec.id,Some(call.prior.stage),None,&mut post)?;let actual=&receipt["receipt"]["actual"];
                if actual["namespace"]!=call.spec.entry.namespace||actual["revision"]!=call.spec.entry.revision||actual["mechanism"]!=call.spec.entry.mechanism{
                    return Err("E_INTEGRITY: prior task execution source".into());
                }
                let previous=OutputOrigin{namespace:call.spec.entry.namespace.clone(),revision:call.spec.entry.revision.clone(),mechanism:call.spec.entry.mechanism.clone(),
                    receipt:retained_digest("native-production-receipt",&actual["receipt"],&mut post)?};
                prior.observe(&call.prior.native_state,&previous,call,&journal,&mut post,0)?;
                prior.observe(&call.prior.continuation,&previous,call,&journal,&mut post,0)?;
            }
            let mut retention=Retention{outputs:BTreeMap::new(),bytes:0,inline_bytes:0,maximum_bytes:limits.output_bytes,maximum_inline_bytes:available/2,
                binding:Some(&binding),productions,prior:&prior,budget:&mut post};
            retention.retain(&mut result,&origin,0)?;retention.outputs.into_values().collect::<Vec<_>>()
        };
        let native_state;let continuation;let phase;let status;let retained_artifacts;
        if call.spec.continuation_protocol.is_some(){
            if result["protocol"]!="asterion.continuation/1"{return Err("E_PROTOCOL: file-owned continuation response".into());}
            status=match operative::field(&result,"status")?{"yielded"=>StageStatus::Yielded,"paused"=>StageStatus::Paused,"completed"=>StageStatus::Completed,"failed"=>StageStatus::Failed,
                _=>return Err("E_PROTOCOL: explicit native stage status".into())};
            phase=operative::field(&result,"phase")?.to_owned();
            let fields=result.as_object_mut().ok_or("E_TYPE: continuation response")?;
            native_state=fields.remove("nativeState").ok_or("E_INCOMPLETE: actual file-owned continuation state")?;
            continuation=fields.remove("continuation").ok_or("E_INCOMPLETE: explicit native continuation value")?;
            retained_artifacts=serde_json::from_value::<BTreeSet<String>>(fields.remove("retainedArtifacts").unwrap_or_else(||json!([])))?;
        }else{status=StageStatus::Completed;native_state=result;continuation=Value::Null;phase="computed-unaccepted-native-result".into();retained_artifacts=BTreeSet::new();}
        invocation["mechanismContinuations"]=continuations.checkpoint(&mut post)?;
        let work=work.checked_add(post.work).ok_or("E_LIMIT: complete task work")?;
        let read_bytes=read_bytes.checked_add(post.read_bytes).ok_or("E_LIMIT: task execution and retained provenance reads")?;
        invocation["accounting"]=json!({"work":work,"readBytes":read_bytes,"nativeExecutionWork":native_work,"cacheInspectionWork":lookup_work,
            "cacheStorageWork":store_work,"restoredInputWork":restored_input_work,"postprocessingWork":post.work,"streamedOutputBytes":binding.streamed_bytes(),"retention":"actual bytes with independent source authority"});
        Ok(StageOutcome{status,phase,native_state,continuation,streams:call.advanced_streams(stream)?,outputs,retained_artifacts,receipt:invocation,pure:true,work,read_bytes})
        })();
        outcome.map_err(|error|operative::sandbox::with_failed_work(error,work.saturating_add(post.work),read_bytes.saturating_add(post.read_bytes)))
    }
}

#[cfg(test)]
mod retention_tests{
    use super::*;
    use sha2::Digest as _;
    fn origin(namespace:&str,revision:&str)->OutputOrigin{OutputOrigin{namespace:namespace.into(),revision:revision.into(),
        mechanism:format!("{namespace}:00000000-0000-4000-8000-000000000001"),receipt:"a".repeat(64)}}
    fn resource(namespace:&str,bytes:&[u8])->Value{json!({"id":format!("{namespace}:00000000-0000-4000-8000-000000000002"),"mime":"application/octet-stream",
        "bytes":{"nativeBytes":bytes},"sha256":format!("{:x}",sha2::Sha256::digest(bytes)),"construction":{"kind":"unit-fixture-byte-copy"}})}
    #[test]
    fn nested_production_retains_actual_bytes_and_its_independent_authority(){
        let owner=NamespaceId::mint().unwrap().to_string();let producer=NamespaceId::mint().unwrap().to_string();let revision="b".repeat(64);
        let result=json!({"artifacts":[resource(&producer,&[0,1,128,255])]});let receipt=json!({"abi":operative::sandbox::ABI,"body":"c".repeat(64),"fuel":17,"hostWork":23});
        let mechanism=format!("{producer}:00000000-0000-4000-8000-000000000001");
        let observed=vec![json!({"namespace":producer,"revision":revision,"mechanism":mechanism,
            "resultDigest":operative::digest("native-produced-state",&result).unwrap(),"receiptDigest":operative::digest("native-production-receipt",&receipt).unwrap()})];
        let mut state=json!({"outputs":[{"production":{"namespace":producer,"revision":revision,"mechanism":mechanism,"result":result,"receipt":receipt}}]});
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
        let prior=PriorRetained::default();let mut retained=Retention{outputs:BTreeMap::new(),bytes:0,inline_bytes:0,maximum_bytes:1024,maximum_inline_bytes:1024,binding:None,productions:&observed,prior:&prior,budget:&mut budget};
        retained.retain(&mut state,&origin(&owner,&"d".repeat(64)),0).unwrap();
        assert_eq!(retained.outputs.len(),1);let actual=retained.outputs.values().next().unwrap();
        assert_eq!(actual.bytes,vec![0,1,128,255]);assert_eq!(actual.receipt["namespace"],producer);
        let metadata=&state["outputs"][0]["production"]["result"]["artifacts"][0];
        assert!(metadata.get("bytes").is_none());assert_eq!(metadata["retainedBytes"],true);assert_eq!(metadata["size"],4);
        assert_eq!(metadata["taskArtifactName"],actual.name);
    }
    #[test]
    fn an_unobserved_producer_envelope_cannot_claim_foreign_output_authority(){
        let owner=NamespaceId::mint().unwrap().to_string();let producer=NamespaceId::mint().unwrap().to_string();
        let mut state=json!({"production":{"namespace":producer,"revision":"b".repeat(64),"mechanism":"forged","receipt":{},"result":{"artifacts":[resource(&producer,&[1])]}}});
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
        let prior=PriorRetained::default();let mut retained=Retention{outputs:BTreeMap::new(),bytes:0,inline_bytes:0,maximum_bytes:1024,maximum_inline_bytes:1024,binding:None,productions:&[],prior:&prior,budget:&mut budget};
        assert!(retained.retain(&mut state,&origin(&owner,&"d".repeat(64)),0).unwrap_err().to_string().starts_with("E_EVIDENCE"));assert!(retained.outputs.is_empty());
    }
    #[test]
    fn task_retention_rejects_altered_payload_and_exhausted_output_grant(){
        let owner=NamespaceId::mint().unwrap().to_string();let mut changed=json!({"artifacts":[resource(&owner,&[1,2,3])]});changed["artifacts"][0]["bytes"]["nativeBytes"][1]=json!(7);
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
        let prior=PriorRetained::default();let mut retained=Retention{outputs:BTreeMap::new(),bytes:0,inline_bytes:0,maximum_bytes:1024,maximum_inline_bytes:1024,binding:None,productions:&[],prior:&prior,budget:&mut budget};
        assert!(retained.retain(&mut changed,&origin(&owner,&"e".repeat(64)),0).unwrap_err().to_string().starts_with("E_INTEGRITY"));
        let mut actual=json!({"artifacts":[resource(&owner,&[1,2,3])]});retained.maximum_bytes=2;
        assert!(retained.retain(&mut actual,&origin(&owner,&"e".repeat(64)),0).unwrap_err().to_string().starts_with("E_RESOURCE_EXHAUSTED"));
        assert!(retained.outputs.is_empty());
    }
    #[test]
    fn authenticated_previous_envelope_is_immutable_and_does_not_recreate_its_bytes(){
        let namespace=NamespaceId::mint().unwrap().to_string();let revision="b".repeat(64);
        let mut previous=json!({"namespace":namespace,"revision":revision,"mechanism":format!("{namespace}:00000000-0000-4000-8000-000000000001"),
            "receipt":{"actual":"prior native execution"},"result":{"objects":[{"id":"retained-native-object","payload":{"value":7}}],"artifacts":[]}});
        let mut prior=PriorRetained::default();prior.envelopes.insert(operative::digest("native-task-retained-envelope",&previous).unwrap());
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
        let mut retention=Retention{outputs:BTreeMap::new(),bytes:0,inline_bytes:0,maximum_bytes:1024,maximum_inline_bytes:1024,binding:None,productions:&[],prior:&prior,budget:&mut budget};
        retention.retain(&mut previous,&origin(&namespace,&revision),0).unwrap();assert!(retention.outputs.is_empty());
        previous["result"]["objects"][0]["payload"]["value"]=json!(8);
        assert!(retention.retain(&mut previous,&origin(&namespace,&revision),0).unwrap_err().to_string().starts_with("E_EVIDENCE"));
    }
}
