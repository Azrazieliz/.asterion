//! Admission of actual native results is one transaction over retained host
//! state. All identities, bytes, lineage, rights and allocations are prepared
//! before any visible session/map changes. This never publishes a file.
use super::*;
use sha2::{Digest as HashDigest,Sha256};

type Pin=(String,String);
struct Target{
    reader:Arc<Reader>,objects:Arc<BTreeMap<String,Value>>,artifacts:Arc<BTreeMap<String,NativeBuffer>>,
}
struct Preparation<'a,'b,'c>{
    session:&'a NativeSession,invocation:&'a Value,budget:&'b mut Budget<'c>,
    maximum:u64,retained:u64,targets:BTreeMap<Pin,Target>,modes:BTreeSet<String>,restored:Option<&'a RestoredBuffers>,
}
impl Preparation<'_,'_,'_>{
    fn admit(&self,bytes:u64)->Result<()>{
        let maximum=self.maximum.min(self.session.available_memory()?);
        if self.retained.checked_add(bytes).is_none_or(|sum|sum>maximum){return Err("E_RESOURCE_EXHAUSTED: complete retained production transaction".into());}Ok(())
    }
    fn retain(&mut self,bytes:u64)->Result<()>{self.admit(bytes)?;self.retained+=bytes;Ok(())}
    fn extent(&self,value:&Value)->Result<u64>{crate::native_program::value_bytes(value,self.maximum,0)}
    fn digest(&mut self,domain:&str,value:&Value)->Result<String>{
        let(native,encoded)=crate::native_program::canonical_extent(value,self.maximum,0)?;
        let scratch=native.checked_mul(2).and_then(|bytes|bytes.checked_add(encoded.checked_mul(2)?)).and_then(|bytes|bytes.checked_add(4096)).ok_or("E_LIMIT: production fingerprint memory")?;
        self.admit(scratch)?;self.budget.charge(encoded.div_ceil(32)+1,0)?;operative::digest(domain,value)
    }
    fn target(&mut self,key:&Pin)->Result<()>{
        if self.targets.contains_key(key){return Ok(());}
        let reader=self.session.source_at(&key.0,&key.1)?;
        let previous=if key.0==self.session.source.namespace()&&key.1==self.session.source.revision(){Some(self.session)}
            else{self.session.output_views.get(key).map(Box::as_ref)};
        let (objects,artifacts)=if let Some(previous)=previous{(previous.generated.clone(),previous.artifacts.clone())}
            else{(Arc::new(BTreeMap::new()),Arc::new(BTreeMap::new()))};
        // A first mutation will copy the previous Arc map. Admit all of that
        // live copy up front; the old visible map remains intact until commit.
        let mut copy=16384u64.checked_add((key.0.len()+key.1.len())as u64).ok_or("E_LIMIT: retained target metadata")?;
        for(id,value)in objects.iter(){copy=copy.checked_add(self.extent(value)?).and_then(|bytes|bytes.checked_add(id.len()as u64+256)).ok_or("E_LIMIT: retained object copy")?;}
        for(id,bytes)in artifacts.iter(){copy=copy.checked_add(bytes.resident_bytes()?).and_then(|bytes|bytes.checked_add(id.len()as u64+256)).ok_or("E_LIMIT: retained artifact copy")?;}
        self.retain(copy)?;self.budget.charge(copy.div_ceil(64)+1,0)?;
        self.targets.insert(key.clone(),Target{reader,objects,artifacts});Ok(())
    }
    fn remember(&mut self,key:&Pin,id:&str,value:Value,bytes:Option<NativeBuffer>)->Result<()>{
        let target=self.targets.get(key).ok_or("E_INTERNAL: prepared target missing")?;
        let snapshot=PackageSnapshot::new(target.reader.clone());
        let original=self.budget.limits.memory_bytes;
        self.budget.limits.memory_bytes=self.maximum.min(self.session.available_memory()?).checked_sub(self.retained)
            .filter(|bytes|*bytes>=65536).ok_or("E_RESOURCE_EXHAUSTED: retained production source-read scratch")?;
        let canonical=snapshot.record("objects",id,self.budget);
        self.budget.limits.memory_bytes=original;
        if canonical?.is_some(){return Err("E_CONFLICT: output cannot replace a canonical identity".into());}
        if let Some(previous)=target.objects.get(id){
            let scratch=self.extent(previous)?;self.admit(scratch)?;
            let mut semantic=previous.clone();if let Some(payload)=semantic["payload"].as_object_mut(){payload.remove("consumption");payload.remove("outputRights");}
            if semantic!=value{return Err("E_CONFLICT: output cannot replace retained construction state".into());}
            if let Some(bytes)=&bytes{if !target.artifacts.get(id).map(|prior|prior.same(bytes,self.budget)).transpose()?.unwrap_or(false){return Err("E_CONFLICT: retained artifact bytes differ".into());}}
            return Ok(());
        }
        let dependencies=&self.invocation["dependencies"];
        let extra=self.extent(dependencies)?.checked_add(4096).ok_or("E_LIMIT: output provenance memory")?;
        self.retain(extra)?;
        let mut value=value;
        value["payload"]["consumption"]=dependencies.clone();
        value["payload"]["outputRights"]=json!({"modes":self.modes,"capturedAt":self.session.now,
            "originRevision":key.1,"effect":"retain-already-computed-output"});
        let target=self.targets.get_mut(key).ok_or("E_INTERNAL: prepared target missing")?;
        Arc::make_mut(&mut target.objects).insert(id.to_owned(),value);
        if let Some(bytes)=bytes{Arc::make_mut(&mut target.artifacts).insert(id.to_owned(),bytes);}
        Ok(())
    }
    fn stage(&mut self,invocation:&Value,depth:u32,nested:bool)->Result<Value>{
        self.budget.charge(1,0)?;
        if depth>self.budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: nested production depth".into());}
        let key=(operative::field(invocation,"namespace")?.to_owned(),operative::field(invocation,"revision")?.to_owned());
        let result=invocation.get("result").ok_or("E_TYPE: actual native production result")?;
        if nested{
            let fingerprint=self.digest("native-produced-state",result)?;
            let receipt_digest=self.digest("native-production-receipt",&invocation["receipt"])?;
            if !self.invocation["productions"].as_array().into_iter().flatten().any(|receipt|
                receipt["resultDigest"]==fingerprint&&receipt["namespace"]==key.0&&receipt["revision"]==key.1&&
                receipt["mechanism"]==invocation["mechanism"]&&receipt["receiptDigest"]==receipt_digest){
                return Err("E_INTEGRITY: nested production was not observed by the native runtime".into());
            }
        }
        self.target(&key)?;
        let mut ids=BTreeSet::new();let mut artifact_handles=Vec::new();let mut object_handles=Vec::new();let mut nested_views=Vec::new();
        for artifact in result["artifacts"].as_array().into_iter().flatten(){
            self.budget.check()?;let id=operative::field(artifact,"id")?;let native_id:SemanticId=id.parse()?;
            if native_id.namespace.to_string()!=key.0{return Err("E_AUTHORITY: output namespace".into());}
            if !ids.insert(id.to_owned()){return Err("E_ID: duplicate output identity".into());}
            // The retained resource, the returned handle and serde's assembly
            // temporaries coexist. Admit their actual variable-size fields
            // before any of those copies are constructed.
            let mime_extent=self.extent(&artifact["mime"])?;
            let metadata=self.extent(&artifact["construction"])?.checked_add(self.extent(&artifact["filename"])?).and_then(|bytes|bytes.checked_add(mime_extent))
                .and_then(|bytes|bytes.checked_mul(3)).and_then(|bytes|bytes.checked_add(12288+id.len()as u64*4))
                .ok_or("E_LIMIT: produced artifact metadata")?;
            let retained=self.restored.and_then(|values|values.get(&(key.0.clone(),key.1.clone(),id.into()))).cloned();
            let(data,digest)=if let Some(NativeBuffer::Checkpoint(buffer))=retained{
                if buffer.descriptor()!=artifact["bytes"]{return Err("E_EVIDENCE: restored production descriptor has no exact host-created byte capability".into());}
                self.retain(buffer.resident_bytes()?.checked_add(metadata).ok_or("E_LIMIT: retained byte source metadata")?)?;
                let digest=buffer.sha256().to_owned();(NativeBuffer::Checkpoint(buffer),digest)
            }else{
                let projected=artifact["bytes"].get("nativeBytes").unwrap_or(&artifact["bytes"]);
                let octets=projected.as_array().ok_or("E_TYPE: actual produced native bytes")?;
                self.retain((octets.len()as u64).checked_add(metadata).ok_or("E_LIMIT: produced artifact extent")?)?;
                self.budget.charge(octets.len()as u64+1,0)?;
                let mut data=Vec::new();data.try_reserve_exact(octets.len())?;let mut hash=Sha256::new();
                for block in octets.chunks(65536){self.budget.check()?;let start=data.len();
                    for value in block{data.push(u8::try_from(value.as_u64().ok_or("E_TYPE: produced octet")?)?);}hash.update(&data[start..]);}
                (NativeBuffer::Inline(data),format!("{:x}",hash.finalize()))
            };
            if artifact.get("sha256").is_some_and(|value|value!=&digest){return Err("E_INTEGRITY: actual production export bytes".into());}
            let mime=operative::field(artifact,"mime")?;
            let value=json!({"id":id,"kind":"Object","type":"native:resource","payload":{"mime":mime,"size":data.len(),"sha256":digest,
                "filename":artifact["filename"],"state":"candidate","construction":artifact["construction"],"originRevision":key.1}});
            artifact_handles.push(json!({"id":id,"resource":id,"namespace":key.0,"revision":key.1,"mime":mime,
                "size":data.len(),"sha256":digest,"filename":artifact["filename"],"outputView":key.0!=self.session.source.namespace()||key.1!=self.session.source.revision()||self.session.output_only}));
            self.remember(&key,id,value,Some(data))?;
        }
        for object in result["objects"].as_array().into_iter().flatten(){
            self.budget.charge(1,0)?;let id=operative::field(object,"id")?;let native_id:SemanticId=id.parse()?;
            if native_id.namespace.to_string()!=key.0||object["kind"]!="Object"||!object["payload"].is_object(){return Err("E_TYPE: actual produced native object".into());}
            if !ids.insert(id.to_owned()){return Err("E_ID: duplicate output identity".into());}
            let extent=self.extent(object)?;self.retain(extent.checked_add(8192+id.len()as u64*3).ok_or("E_LIMIT: produced object metadata")?)?;
            self.budget.charge(extent.div_ceil(64)+1,0)?;
            self.remember(&key,id,object.clone(),None)?;
        }
        for id in &ids{
            let record=self.targets.get(&key).and_then(|target|target.objects.get(id)).ok_or("E_INTERNAL: prepared object unavailable")?;
            object_handles.push(json!({"id":id,"object":id,"namespace":key.0,"revision":key.1,"type":record["type"],
                "outputView":key.0!=self.session.source.namespace()||key.1!=self.session.source.revision()||self.session.output_only,"state":"retained-native-production"}));
        }
        for row in result["outputs"].as_array().into_iter().flatten(){
            if row["production"]["result"].is_object(){
                let retained=self.stage(&row["production"],depth+1,true)?;
                self.retain(4096)?;nested_views.push(json!({"index":row["index"],"production":retained}));
            }else{
                let id=row.as_str().or_else(||row["object"].as_str()).ok_or("E_TYPE: actual production output object or nested result")?;
                if row.get("namespace").is_some_and(|namespace|namespace!=&key.0)||row.get("revision").is_some_and(|revision|revision!=&key.1){return Err("E_AUTHORITY: output reference differs from its actual producer".into());}
                if !self.targets.get(&key).is_some_and(|target|target.objects.contains_key(id)){return Err("E_REFERENT: production output has no actual retained object".into());}
                self.retain(4096+id.len()as u64)?;
                nested_views.push(json!({"namespace":key.0,"revision":key.1,"object":id,
                    "outputView":key.0!=self.session.source.namespace()||key.1!=self.session.source.revision()||self.session.output_only,"state":"retained-native-production"}));
            }
        }
        let mut output=serde_json::Map::new();
        if let Some(fields)=result.as_object(){for(name,value)in fields{
            if matches!(name.as_str(),"artifacts"|"objects")||(name=="outputs"&&!nested_views.is_empty()){continue;}
            let extent=self.extent(value)?.checked_add(name.len()as u64+512).ok_or("E_LIMIT: result projection")?;self.retain(extent)?;
            output.insert(name.clone(),value.clone());
        }}else{self.retain(self.extent(result)?+512)?;output.insert("observation".into(),result.clone());}
        self.retain(self.extent(&invocation["receipt"])?+4096)?;
        let mut output=Value::Object(output);output["artifacts"]=json!(artifact_handles);output["objects"]=json!(object_handles);
        if !nested_views.is_empty(){output["outputs"]=json!(nested_views);}
        output["namespace"]=json!(key.0);output["revision"]=json!(key.1);output["invocation"]=invocation["receipt"].clone();output["published"]=json!(false);
        Ok(output)
    }
}

impl NativeSession{
    pub(super) fn accept_production_metered(&mut self,invocation:&Value,budget:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
        self.accept_production_resources_metered(invocation,None,budget,cancel)
    }
    pub(super) fn accept_restored_production_metered(&mut self,restored:&RestoredProduction,budget:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
        let mut bytes=4096u64;for((namespace,revision,id),buffer)in &restored.buffers{bytes=bytes.checked_add(buffer.resident_bytes()?)
            .and_then(|n|n.checked_add((namespace.len()+revision.len()+id.len())as u64+512)).ok_or("E_LIMIT: authenticated retained byte capability map")?;}
        let _buffers=self.reserve_external(bytes)?;
        let mut result=self.accept_production_resources_metered(&restored.invocation,Some(&restored.buffers),budget,cancel)?;
        if let Some(checkpoint)=restored.invocation.get("taskCheckpoint"){result["taskCheckpoint"]=checkpoint.clone();}Ok(result)
    }
    fn accept_production_resources_metered(&mut self,invocation:&Value,restored:Option<&RestoredBuffers>,budget:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
        self.check_output_retention(&invocation["dependencies"],"local",cancel)?;
        let input=crate::native_program::value_bytes(invocation,self.available_memory()?.min(budget.limits.memory_bytes),0)?;
        let _input=self.reserve_external(input)?;
        let maximum=self.available_memory()?.min(budget.limits.memory_bytes.saturating_sub(input));
        if maximum<65536{return Err("E_RESOURCE_EXHAUSTED: complete production retention grant".into());}
        let mut modes:BTreeSet<String>=["local","export","share"].into_iter().map(str::to_owned).collect();
        for dependency in invocation["dependencies"].as_array().into_iter().flatten(){
            let permitted=dependency["retention"].as_array().ok_or("E_TYPE: observed output retention")?;
            // There are exactly three host retention rights. Never allocate a
            // set from an unbounded caller-supplied list of unknown strings.
            for value in permitted{if !value.is_string(){return Err("E_TYPE: output retention mode".into());}}
            modes.retain(|mode|permitted.iter().any(|value|value.as_str()==Some(mode.as_str())));
        }
        let original_memory=budget.limits.memory_bytes;budget.limits.memory_bytes=maximum;
        let prepared=(||->Result<_>{
            let mut preparation=Preparation{session:self,invocation,budget:&mut *budget,maximum,retained:0,targets:BTreeMap::new(),modes,restored};
            let mut output=preparation.stage(invocation,0,false)?;
            output["retentionAccounting"]=json!({"scope":"invocation-and-retention-before-return-encoding","observed":preparation.budget.receipt()});
            preparation.budget.output(&output)?;
            Ok((output,preparation.targets))
        })();
        budget.limits.memory_bytes=original_memory;
        let (output,mut targets)=prepared?;
        // Preconstruct missing view sessions before the atomic visibility step.
        let mut new_views=BTreeMap::new();
        for(key,target)in &targets{
            if key.0==self.source.namespace()&&key.1==self.source.revision(){continue;}
            if !self.output_views.contains_key(key){new_views.insert(key.clone(),Box::new(self.retained_output_session(target.reader.clone())));}
        }
        let authority=self.leases.clone();let book=authority.lock().map_err(|_|"E_INTERNAL: production retention authority")?;
        let now=if self.live_clock{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()}else{self.now};
        validate_retention(&invocation["dependencies"],"local",now,&book)?;budget.check()?;
        // There are no source reads, semantic checks or fallible callbacks
        // after this point. A rejected target has not changed any visible map.
        let own=(self.source.namespace().to_owned(),self.source.revision().to_owned());
        if let Some(target)=targets.remove(&own){self.generated=target.objects;self.artifacts=target.artifacts;}
        self.output_views.extend(new_views);
        for(key,target)in targets{
            // Every foreign target was already present or inserted above.
            let view=self.output_views.get_mut(&key).expect("prepared retained production target");
            view.generated=target.objects;view.artifacts=target.artifacts;
        }
        Ok(output)
    }
}

pub(super) fn validate_retention(dependencies:&Value,retention:&str,now:u64,book:&operative::leases::LeaseBook)->Result<()>{
    if dependencies.is_null(){return Ok(());}
    for dependency in dependencies.as_array().ok_or("E_TYPE: captured output dependency receipts")?{
        let lease=book.authorize(operative::field(dependency,"lease")?,operative::field(dependency,"caller")?,operative::field(dependency,"leaseOperation")?,now)?;
        if dependency["namespace"]!=lease.namespace||dependency["revision"]!=lease.revision||dependency["lease_epoch"].as_u64()!=Some(lease.epoch)||
            dependency["generation"].as_u64()!=Some(book.generation())||!lease.retention.contains(retention){
            return Err("E_PERMISSION: output retention, revision or revoked handle scope".into());
        }
    }Ok(())
}
