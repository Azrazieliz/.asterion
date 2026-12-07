//! Actual candidate materialization and promotion. Learned proposals never
//! authorize host paths, change the owner, or bypass the independent review.
use super::*;
use sha2::{Digest as HashDigest,Sha256};

fn file_digest(path:&Path,maximum:u64,b:&mut Budget<'_>)->Result<(String,u64)>{
    let metadata=std::fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file()||metadata.len()>maximum{return Err("E_RESOURCE_EXHAUSTED: ordinary learning artifact within the granted extent required".into());}
    let mut input=File::open(path)?;let mut total=0u64;let mut hash=Sha256::new();let mut block=[0u8;65536];
    loop{
        b.check()?;let available=maximum.saturating_sub(total).min(block.len()as u64);
        // The extra byte distinguishes an exact grant from a silently
        // truncated file. Every read is charged before the syscall.
        let count=usize::try_from(available.max(1))?;b.charge(count as u64+1,count as u64)?;
        let read=input.read(&mut block[..count])?;if read==0{break;}
        total=total.checked_add(read as u64).filter(|n|*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: learning artifact grew beyond its grant")?;
        hash.update(&block[..read]);
    }
    if total!=metadata.len(){return Err("E_CONFLICT: learning artifact changed extent during observation".into());}
    Ok((format!("{:x}",hash.finalize()),total))
}

fn permitted(plan:&Value,table:&str,id:&str,old:Option<&Value>,next:&Value)->bool{
    if old==Some(next){return true;}
    let allowed=&plan["changePolicy"]["records"][table];
    if allowed.as_array().is_some_and(|ids|ids.iter().any(|value|value==id)){return true;}
    old.is_none()&&plan["changePolicy"]["newTypes"][table].as_array()
        .is_some_and(|types|types.contains(&next["type"]))
}

impl NativeSession{
    fn learning_inspect_candidate(&self,path:&Path,request:&Value,b:&mut Budget<'_>)->Result<Value>{
        let reader=memory::open_reader(path,None,false,&self.trust,0,b)?;let manifest=&reader.manifest().manifest;
        let baseline=&self.source.reader.manifest().manifest;
        if manifest.namespace!=baseline.namespace||manifest.profile!=baseline.profile||manifest.genesis!=baseline.genesis||
            manifest.parents!=vec![self.source.reader.revision()]{return Err("E_INTEGRITY: recovered learning candidate identity or exact parent differs".into());}
        let memory=b.limits.memory_bytes/4;let cancel=b.cancellation();let mut actual_writes=BTreeSet::new();
        for table in ["objects","assertions","relations","mechanisms"]{
            let expected=request["records"][table].as_object().ok_or("E_TYPE: exact emitted record table")?;
            let old=MerkleMap{root:baseline.semantic_roots.get(table).copied()};let new=MerkleMap{root:manifest.semantic_roots.get(table).copied()};
            // Both directions are required: a candidate may neither hide an
            // extra update nor silently remove an existing semantic record.
            for(source,map,other,other_map)in [(&*self.source.reader,old.clone(),&reader,new.clone()),(&reader,new.clone(),&*self.source.reader,old.clone())]{
                let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;
                {let checked=source.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);
                    source.verify_semantic_index(table,&checked,maximum,usize::try_from(memory)?,cancel)?;}
                let mut cursor=None;
                loop{
                    let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;
                    let page={let checked=source.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);
                        map.range(&checked,&[],None,cursor.as_ref(),256,maximum,cancel)?};
                    for(raw,hash)in page.entries{
                        let other_hash={let checked=other.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);other_map.get(&checked,&raw)?};
                        if other_hash==Some(hash){continue;}
                        if raw.len()!=32{return Err("E_INTEGRITY: actual candidate semantic key".into());}
                        let id=SemanticId{namespace:NamespaceId(raw[..16].try_into()?),local:raw[16..].try_into()?};id.validate()?;
                        let record=expected.get(&id.to_string()).ok_or("E_INTEGRITY: recovered candidate contains an undeclared update or removal")?;
                        let encoded=cbor::encode(&native_value(record)?,Default::default())?;
                        let kind=match table{"objects"=>ChunkKind::OBJECT,"assertions"=>ChunkKind::ASSERTION,"relations"=>ChunkKind::RELATION,_=>ChunkKind::MECHANISM};
                        let expected_hash=Digest::chunk(kind,&encoded);
                        let final_hash={let checked=reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);new.get(&checked,&raw)?};
                        if final_hash!=Some(expected_hash){return Err("E_INTEGRITY: recovered candidate differs from the exact emitted operative record".into());}
                        actual_writes.insert(id.to_string());
                    }
                    match page.next{Some(next)=>cursor=Some(next),None=>break}
                }
            }
            for(id,record)in expected{
                let semantic:SemanticId=id.parse()?;let kind=match table{"objects"=>ChunkKind::OBJECT,"assertions"=>ChunkKind::ASSERTION,"relations"=>ChunkKind::RELATION,_=>ChunkKind::MECHANISM};
                let hash=Digest::chunk(kind,&cbor::encode(&native_value(record)?,Default::default())?);
                let actual={let checked=reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);new.get(&checked,&semantic.key())?};
                if actual!=Some(hash){return Err("E_INTEGRITY: staged candidate omitted or changed an emitted native record".into());}
            }
        }
        let exports=request["exports"].as_object().ok_or("E_TYPE: actual emitted callable exports")?;
        for(name,export)in &manifest.exports{
            if let Some(expected)=exports.get(name){
                let contract=if let Some(hash)=expected["contract"].as_str(){hash.parse()?}else{Digest::chunk(ChunkKind::NATIVE,&cbor::encode(&native_value(&expected["contract"])?,Default::default())?)};
                if export.object.to_string()!=operative::field(expected,"object")?||export.contract!=contract||projection(&export.policy)?!=expected["policy"]{
                    return Err("E_INTEGRITY: staged operative export differs from the emitted contract or policy".into());
                }
            }else if baseline.exports.get(name)!=Some(export){return Err("E_INTEGRITY: staged candidate introduced an undeclared callable export".into());}
        }
        if exports.keys().any(|name|!manifest.exports.contains_key(name))||baseline.exports.keys().any(|name|!manifest.exports.contains_key(name)){
            return Err("E_INTEGRITY: staged candidate removed a required callable export".into());
        }
        let mut owned=baseline.owned_roots.clone();for root in request["ownedRoots"].as_array().ok_or("E_TYPE: actual owned roots")?{owned.insert(root.as_str().ok_or("E_TYPE: owned root")?.parse()?);}
        if manifest.owned_roots!=owned||manifest.evidence_roots!=baseline.evidence_roots||manifest.dependencies!=baseline.dependencies||manifest.discovery!=baseline.discovery||
            manifest.type_root!=baseline.type_root||manifest.contract_root!=baseline.contract_root||!manifest.validation_receipts.is_empty(){
            return Err("E_INTEGRITY: staged candidate changed an undeclared ownership, evidence or dependency root".into());
        }
        let maximum=b.limits.read_bytes.saturating_sub(b.read_bytes);
        {let checked=reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(memory)},cancel);
            neutral::closure::plan(&checked,&manifest.required_roots(true),neutral::closure::Limits{bytes:maximum,memory_bytes:memory,include_replay:true,..Default::default()},cancel)?;}
        let(hash,bytes)=file_digest(path,request["maximumCandidateBytes"].as_u64().ok_or("E_RESOURCE: candidate extent")?,b)?;
        Ok(json!({"candidateFile":path,"candidateSha256":hash,"candidateBytes":bytes,"namespace":manifest.namespace.to_string(),"revision":reader.revision().to_string(),
            "manifestChunk":reader.manifest().chunk_digest()?.to_string(),"object":manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual candidate profile")?.object.to_string(),
            "profile":manifest.profile.ok_or("E_TYPE: candidate profile")?.to_string(),"state":"private_unpublished_candidate","published":false,"nativeProfileValid":true,
            "closureVerified":true,"empiricalReleaseVerified":false,"observedWrites":actual_writes}))
    }
    fn learning_transfer(&self,work:&Work,configuration:&Value,native:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Vec<Value>>{
        let mut chunks=Vec::new();let maximum=configuration["maximumChunkBytes"].as_u64().filter(|n|*n>0).ok_or("E_RESOURCE: native transfer buffer grant")?;
        let mut seen=BTreeSet::new();
        for asset in native["assetTransfers"].as_array().into_iter().flatten(){
            let handle=&asset["resource"];let descriptor=&asset["descriptor"];
            let intrinsic=handle["namespace"]==self.source.namespace()&&handle["revision"]==self.source.revision();
            if !intrinsic&&configuration["assets"].get(operative::field(asset,"name")?)!=Some(asset){
                return Err("E_PERMISSION: new acquisition spans require an exact host-granted immutable asset".into());
            }
            if handle.as_object().is_none_or(|fields|fields.keys().any(|key|!matches!(key.as_str(),"namespace"|"revision"|"object"|"lease"|"lease_epoch"|"generation"|"selector"))){
                return Err("E_PERMISSION: candidate cannot introduce a wider transfer capability".into());
            }
            let mut query=handle.clone();query["id"]=handle["object"].clone();query["operation"]=json!("resourceInfo");
            let info=self.query_metered(&query,b,cancel.clone())?;
            if info["revision"]!=handle["revision"]||info["info"]["size"]!=descriptor["bytes"]||info["info"]["sha256"]!=descriptor["sha256"]||info["info"]["chunks"]!=descriptor["chunks"]{
                return Err("E_STALE: actual owned transfer differs from the emitted descriptor".into());
            }
            let mut offset=0u64;let mut complete=Sha256::new();
            for reference in descriptor["chunks"].as_array().ok_or("E_TYPE: actual acquired native spans")?{
                let size=reference["bytes"].as_u64().filter(|n|*n>0&&*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: acquired parameter span")?;
                if reference["kind"]!=ChunkKind::NATIVE.0||offset.checked_add(size).is_none_or(|end|descriptor["bytes"].as_u64().is_none_or(|total|end>total)){
                    return Err("E_INTEGRITY: acquired resource chunk coverage".into());
                }
                let held=size.checked_mul(2).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: acquired native span buffers")?;
                if held>b.limits.memory_bytes/3{return Err("E_RESOURCE_EXHAUSTED: acquired native span working set".into());}
                let _buffer=self.reserve_external(held)?;let mut bytes=Vec::new();bytes.try_reserve_exact(usize::try_from(size)?)?;
                while (bytes.len()as u64)<size{
                    let start=offset+bytes.len()as u64;let end=(offset+size).min(start+(b.limits.memory_bytes/512).clamp(1,1<<20));
                    query["operation"]=json!("readResource");query["start"]=json!(start);query["end"]=json!(end);
                    let part=self.query_metered(&query,b,cancel.clone())?;
                    if part["revision"]!=handle["revision"]||part["start"]!=start||part["end"]!=end{return Err("E_STALE: source transfer range changed".into());}
                    let raw:Vec<u8>=serde_json::from_value(part["bytes"].get("nativeBytes").unwrap_or(&part["bytes"]).clone())?;
                    if raw.len()as u64!=end-start{return Err("E_INTEGRITY: actual transfer octet extent".into());}bytes.extend_from_slice(&raw);
                }
                let digest=Digest::chunk(ChunkKind::NATIVE,&bytes);if reference["chunk"]!=digest.to_string(){return Err("E_INTEGRITY: acquired span native digest".into());}
                b.charge(size,0)?;let sha=format!("{:x}",Sha256::digest(&bytes));complete.update(&bytes);
                let path=work.root.join(format!("asset-{digest}"));
                if path.exists(){let(hash,extent)=file_digest(&path,size,b)?;if hash!=sha||extent!=size{return Err("E_INTEGRITY: retained acquired span differs on recovery".into());}}
                else{work.admit_growth(size.checked_mul(2).ok_or("E_LIMIT: acquired span storage")?,b)?;operative::durable::create_immutable(&path,&bytes)?;}
                if seen.insert(digest){chunks.push(json!({"kind":ChunkKind::NATIVE.0,"path":path,"length":size,"expectedSha256":sha,"expectedDigest":digest.to_string()}));}
                offset=offset.checked_add(size).ok_or("E_LIMIT: acquired span offset")?;
            }
            if Some(offset)!=descriptor["bytes"].as_u64()||descriptor["sha256"]!=format!("{:x}",complete.finalize()){
                return Err("E_INTEGRITY: full acquired resource byte identity".into());
            }
        }Ok(chunks)
    }

    pub(super) fn learning_materialize(&self,work:&Work,configuration:&Value,plan:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()> {
        let proposal=&state["proposal"]["result"];let native=&proposal["nativeCandidate"];
        let profile=self.source.reader.manifest().manifest.profile.ok_or("E_TYPE: owned learning derivative")?.to_string();
        let root_id=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: owning profile export")?.object.to_string();
        if proposal["sourceRevision"]!=state["baseline"]||proposal["canonicalWrite"]!=false||native["portableClosure"]!=true||
            native["namespace"]!=self.source.namespace()||native["derivative"]!=profile||native["profile_id"]!=root_id{
            return Err("E_AUTHORITY: learned closure must extend this exact independent owner, profile and revision".into());
        }
        if ["native_entries","native_codecs","production_plans","owned_models","provider_models","resolver"].iter().any(|key|native.get(*key).is_some()){
            return Err("E_INCOMPLETE: actual callable native bodies cannot be deferred to a host domain builder".into());
        }
        let mut records=native["records"].clone();
        if records.as_object().is_none_or(|tables|tables.len()!=4||["objects","assertions","relations","mechanisms"].iter().any(|name|!tables.contains_key(*name))){
            return Err("E_TYPE: actual four native record foundations required".into());
        }
        let original=self.source.record("objects",&root_id,b)?.ok_or("E_INCOMPLETE: actual source profile")?;
        let root=records["objects"].get_mut(&root_id).ok_or("E_INCOMPLETE: portable candidate omits its real profile")?;
        if root["type"]!="asterion:profile"||root["payload"]!=json!({"content":native["content"],"data":native["data"],"operations":native["operations"]})||
            native["exports"]["asterion.profile"]["object"]!=root_id{
            return Err("E_INTEGRITY: compiled profile and export projection disagree".into());
        }
        // Operational memory and its owner consent are retained exactly. They
        // cannot be rewritten by a candidate which is learning from them.
        for field in ["experienceJournal","experiencePolicy"]{
            if let Some(value)=original["payload"]["data"].get(field){root["payload"]["data"][field]=value.clone();}
            else if let Some(data)=root["payload"]["data"].as_object_mut(){data.remove(field);}
        }
        let mut writes=BTreeSet::new();
        for table in ["objects","assertions","relations","mechanisms"]{
            for(id,next)in records[table].as_object().ok_or("E_TYPE: candidate native table")?{
                let previous=self.source.record(table,id,b)?;
                if !permitted(plan,table,id,previous.as_ref(),next){return Err("E_PERMISSION: operative candidate changes a record outside the exact granted development scope".into());}
                if previous.as_ref()!=Some(next){writes.insert(id.clone());}
                if table=="objects"{crate::native_session::protect_operational_memory(previous.as_ref(),next)?;}
            }
        }
        for protected in plan["changePolicy"]["preserve"].as_array().ok_or("E_PERMISSION: frozen protected owner selectors required")?{
            let table=operative::field(protected,"table")?;let id=operative::field(protected,"id")?;let pointer=operative::field(protected,"pointer")?;
            let previous=self.source.record(table,id,b)?.ok_or("E_EVIDENCE: protected owner source absent")?;
            let next=records.get(table).and_then(|rows|rows.get(id)).unwrap_or(&previous);
            if previous.pointer(pointer).is_none()||previous.pointer(pointer)!=next.pointer(pointer){return Err("E_PERMISSION: learned candidate changes protected owner knowledge".into());}
        }
        if writes.is_empty(){return Err("E_INCOMPLETE: learned candidate has no operative change".into());}
        let request_digest=operative::digest("learning-materialization",&json!({"baseline":state["baseline"],"plan":state["planDigest"],"native":native,"records":records}))?;
        let stage=work.root.join(format!("candidate-{request_digest}.asterion"));let receipt_path=work.root.join(format!("candidate-{request_digest}.json"));
        let maximum=configuration["maximumCandidateBytes"].as_u64().filter(|n|*n>0).ok_or("E_RESOURCE: actual candidate extent grant")?;
        if receipt_path.exists(){
            let envelope=operative::transactions::read_json_bounded(&receipt_path,work.maximum,b)?;
            verify_statement(&self.trust,self.source.namespace(),"learning-materialization-receipt",&envelope["body"],&envelope["proof"])?;
            let body=&envelope["body"];
            if body["requestDigest"]!=request_digest||body["candidate"]["candidateFile"]!=json!(stage){return Err("E_INTEGRITY: retained candidate materialization receipt scope".into());}
            let(hash,size)=file_digest(&stage,maximum,b)?;
            if body["candidate"]["candidateSha256"]!=hash||body["candidate"]["candidateBytes"]!=size{return Err("E_INTEGRITY: retained private candidate changed after checkpoint".into());}
            state["candidate"]=body["candidate"].clone();state["writes"]=body["candidate"]["observedWrites"].clone();return Ok(());
        }
        let mut chunks=self.learning_transfer(work,configuration,native,b,cancel)?;
        for emitted in native["chunks"].as_array().ok_or("E_TYPE: emitted native executable chunks")?{
            if emitted.get("path").is_some()||emitted.get("hostMaterialized").is_some(){return Err("E_PERMISSION: candidate cannot manufacture an ambient source path".into());}
            if let Some(span)=emitted.get("acquisitionSpan"){
                if proposal["acquisitionPerformed"]!=true||proposal["sourceRevision"]!=state["baseline"]||emitted["kind"]!=ChunkKind::NATIVE.0{
                    return Err("E_PERMISSION: acquired spans require the actual owner-bound numerical acquisition result".into());
                }
                let path=acquisition_storage::span_path(&work.root,span)?;let size=span["bytes"].as_u64().ok_or("E_TYPE: acquired native span extent")?;
                let(hash,bytes)=file_digest(&path,size,b)?;
                if bytes!=size||span["sha256"]!=hash{return Err("E_INTEGRITY: acquired immutable span changed before candidate materialization".into());}
                chunks.push(json!({"kind":ChunkKind::NATIVE.0,"path":path,"length":size,"expectedSha256":hash,"expectedDigest":span["nativeDigest"]}));continue;
            }
            let mut emitted=emitted.clone();if emitted["bytes"].get("nativeBytes").is_some(){emitted["bytes"]=emitted["bytes"]["nativeBytes"].clone();}chunks.push(emitted);
        }
        let limits=self.cycle_limits(configuration,b)?;let _working=self.reserve_external(limits.memory_bytes)?;
        let mut request=json!({"construct":true,"edit":true,"namespace":self.source.namespace(),"profile":profile,"path":self.path,
            "baseFile":self.path,"expectedRevision":state["baseline"],"stagingPath":stage,"maximumCandidateBytes":maximum,
            "records":records,"chunks":chunks,"exports":native["exports"],"ownedRoots":native["ownedRoots"],
            "evidenceRoots":[],"validationReceipts":[],"budget":limits});
        self.learning_trust(&mut request);
        let intent_path=work.root.join(format!("intent-{request_digest}.json"));
        let intent=json!({"namespace":self.source.namespace(),"baseline":state["baseline"],"requestDigest":request_digest,"stagingPath":stage});
        if intent_path.exists(){
            let envelope=operative::transactions::read_json_bounded(&intent_path,work.maximum,b)?;
            verify_statement(&self.trust,self.source.namespace(),"learning-materialization-intent",&envelope["body"],&envelope["proof"])?;
            if envelope["body"]!=intent{return Err("E_INTEGRITY: retained materialization intent differs".into());}
        }else{
            if stage.exists(){return Err("E_PERMISSION: existing staging has no signed owner materialization intent".into());}
            let envelope=json!({"body":intent,"proof":proof(self.signing.as_ref().ok_or("E_AUTHORITY")?,"learning-materialization-intent",&intent)?});
            let bytes=operative::canonical(&envelope)?;work.admit_growth((bytes.len()as u64).checked_mul(2).ok_or("E_LIMIT: materialization intent storage")?,b)?;
            b.charge(bytes.len()as u64,0)?;operative::durable::create_immutable(&intent_path,&bytes)?;
        }
        // This legacy writer does not return a total-operation receipt yet.
        // Charge its entire explicit admitted slice; never infer zero work.
        work.admit_growth(maximum.checked_mul(2).ok_or("E_LIMIT: candidate staging storage")?,b)?;
        if stage.exists(){
            match memory::open_reader(&stage,None,false,&self.trust,0,b){
                Ok(_)=>{},Err(error)=>{
                    let code=error.to_string();if !matches!(code.split(':').next(),Some("E_CONTAINER"|"E_TRUNCATED"|"E_RECOVERY"|"E_INTEGRITY")){return Err(error);}
                    // This exact private path is named by the signed intent.
                    // Keep the interrupted bytes as a bounded forensic input,
                    // then reconstruct from the unchanged authenticated parent.
                    let(hash,_)=file_digest(&stage,maximum,b)?;let retained=work.root.join(format!("interrupted-{request_digest}-{hash}.asterion"));
                    if retained.exists(){return Err("E_CONFLICT: repeated corrupt staging bytes require an explicit recovery decision".into());}
                    operative::durable::replace(&stage,&retained)?;
                }
            }
        }
        if stage.exists(){
            let retained=memory::open_reader(&stage,None,false,&self.trust,0,b)?;
            if retained.revision()==self.source.reader.revision(){
                drop(retained);let mut resumed=request.clone();resumed["path"]=json!(stage);
                b.charge(limits.work,limits.read_bytes)?;crate::native_construct::construct_owned(&resumed,cancel,self.signing.as_ref().ok_or("E_AUTHORITY: retained owner signer")?)?;
            }
        }else{
            b.charge(limits.work,limits.read_bytes)?;
            crate::native_construct::stage_candidate_owned(&request,cancel,self.signing.as_ref().ok_or("E_AUTHORITY: retained owner signer")?)?;
        }
        let candidate=self.learning_inspect_candidate(&stage,&request,b)?;
        if candidate["state"]!="private_unpublished_candidate"||candidate["published"]!=false||candidate["namespace"]!=self.source.namespace()||candidate["revision"]==state["baseline"]{
            return Err("E_INTEGRITY: actual private signed candidate admission".into());
        }
        let body=json!({"requestDigest":request_digest,"candidate":candidate,"writes":writes});
        let envelope=json!({"body":body,"proof":proof(self.signing.as_ref().ok_or("E_AUTHORITY")?,"learning-materialization-receipt",&body)?});
        let bytes=operative::canonical(&envelope)?;if bytes.len()as u64>work.maximum{return Err("E_RESOURCE_EXHAUSTED: candidate receipt checkpoint extent".into());}
        work.admit_growth((bytes.len()as u64).checked_mul(2).ok_or("E_LIMIT: materialization receipt storage")?,b)?;
        b.charge(bytes.len()as u64,0)?;operative::durable::create_immutable(&receipt_path,&bytes)?;
        state["candidate"]=body["candidate"].clone();state["writes"]=body["candidate"]["observedWrites"].clone();Ok(())
    }

    fn learning_trust(&self,request:&mut Value){
        request["trustedKeys"]=json!(self.trust.keys.iter().map(|(namespace,keys)|(namespace.to_string(),keys.iter().map(|key|hex(key)).collect::<Vec<_>>())).collect::<BTreeMap<_,_>>());
        request["revokedKeys"]=json!(self.trust.revoked.iter().map(|key|hex(key)).collect::<Vec<_>>());
        request["minimumEpochs"]=json!(self.trust.minimum_epoch.iter().map(|(namespace,epoch)|(namespace.to_string(),*epoch)).collect::<BTreeMap<_,_>>());
    }

    fn learning_stage_branch(&self,candidate:&Value,witness:&Value,baseline:&str,b:&mut Budget<'_>)->Result<String>{
        let reader=memory::open_reader(Path::new(operative::field(candidate,"candidateFile")?),Some(operative::field(candidate,"revision")?),false,&self.trust,0,b)?;
        let reader_memory=reader.resident_bytes()?;let _reader=self.reserve_external(reader_memory)?;
        let storage=memory::open_reader(&self.path,None,false,&self.trust,reader_memory,b)?.revision();
        let memory=b.limits.memory_bytes.checked_sub(reader_memory).filter(|n|*n>=8<<20).ok_or("E_RESOURCE_EXHAUSTED: reviewed branch and existing writer")?;
        let limits=edit::read_limits(memory/2)?;let ceiling=(limits.directory_entries as u64).checked_mul(512).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: branch writer metadata")?;
        let _writer=self.reserve_external(ceiling)?;let cancel=b.cancellation();let maximum=b.limits.read_bytes.saturating_sub(b.read_bytes);
        let(mut writer,reads)=Writer::append_branch_bounded(&self.path,limits,storage,baseline.parse()?,|manifest|self.trust.authorize(manifest),maximum,cancel)?;
        b.charge(reads.div_ceil(32)+1,reads)?;writer.inherit_semantic_admission(&self.source.reader)?;
        let available=memory.checked_sub(ceiling).filter(|n|*n>=1<<20).ok_or("E_RESOURCE_EXHAUSTED: branch closure copying")?;
        let maximum=b.limits.read_bytes.saturating_sub(b.read_bytes);
        let materialized={let checked=reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(available/2)},cancel);
            neutral::closure::plan(&checked,&reader.manifest().manifest.required_roots(true),neutral::closure::Limits{
                bytes:maximum,memory_bytes:available/2,include_replay:true,..Default::default()},cancel)?};
        for(reference,extent)in &materialized.chunks{
            b.charge(extent.raw_bytes.div_ceil(16)+1,extent.raw_bytes)?;let bytes=reader.get_bounded(*reference,available/2,cancel)?;extent.verify(&bytes)?;
            b.charge(extent.raw_bytes.div_ceil(16)+1,0)?;if writer.put(bytes.kind,&bytes.bytes)?!=*reference{return Err("E_INTEGRITY: reviewed branch changed during native copy".into());}
        }
        drop(materialized);
        let encoded=cbor::encode(&native_value(witness)?,Default::default())?;b.charge(encoded.len()as u64,0)?;
        let witness_digest=writer.put(ChunkKind::NATIVE,&encoded)?;
        b.charge(writer.directory_resident_bytes()?.checked_mul(4).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: branch locator publication")?,0)?;
        writer.commit_checked(reader.manifest().clone(),|manifest|self.trust.authorize(manifest),cancel,|reference|{
            b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(available/2)
        })?;
        Ok(witness_digest.to_string())
    }

    pub(super) fn learning_promote(&mut self,_work:&Work,configuration:&Value,plan:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()> {
        if configuration["automaticPublication"]!=true{state["pending"]=json!("Independent review completed; the exact candidate awaits its owner publication grant.");return Ok(());}
        let candidate=state["candidate"].clone();let owner=self.source.namespace().to_owned();let baseline=operative::field(state,"baseline")?.to_owned();
        let revision=operative::field(&candidate,"revision")?.to_owned();let key=self.signing.as_ref().ok_or("E_AUTHORITY: actual owner publication signer")?.clone();
        let body=json!({"namespace":owner,"baseline":baseline,"candidate":revision,"policyDigest":operative::digest("release-policy",&plan["releasePolicy"])?,
            "scope":plan["scope"],"automaticPublication":true});
        let transaction=if let Some(publication)=&self.publication{
            if publication.coherence.is_some(){operative::digest("learning-promotion",&json!({"cycle":state["id"],"ownerGrant":body,"parent":state["publicationParent"]}))?}
            else{operative::digest("local-publication",&json!({"participant":publication.participant,"parent":state["publicationParent"],"namespace":owner,"revision":revision}))?}
        }else{operative::digest("learning-promotion",&json!({"cycle":state["id"],"ownerGrant":body}))?};
        let heads=json!({(owner.clone()):revision});
        let witness=self.cycle_authority(configuration,plan,state,"promotionWitness",b,json!({"ownerGrant":{"body":body,"proof":proof(&key,"evolution-publication-grant",&body)?},
            "transaction":transaction,"heads":heads}))?;
        verify_statement(&self.trust,operative::field(&witness,"issuer")?,"transaction-witness",&witness["statement"],&witness["proof"])?;
        if witness["statement"]["candidate"]!=revision||witness["statement"]["baseline"]!=baseline||witness["statement"]["heads"]!=heads{
            return Err("E_INTEGRITY: protected promotion witness differs from actual target".into());
        }
        let maximum=configuration["maximumCandidateBytes"].as_u64().ok_or("E_RESOURCE: candidate publication extent")?;
        let(path_hash,path_bytes)=file_digest(Path::new(operative::field(&candidate,"candidateFile")?),maximum,b)?;
        if candidate["candidateSha256"]!=path_hash||candidate["candidateBytes"]!=path_bytes{return Err("E_INTEGRITY: reviewed candidate bytes changed before publication".into());}
        // A common-vector file appends the exact reviewed logical branch;
        // unrelated physical branches and historical revisions stay present.
        let published=if let Some(publication)=&self.publication{
            let journal=operative::transactions::Journal::open_readonly(&publication.journal)?;
            let actual=journal.current_bounded(b)?;
            if actual.heads.get(&owner)==Some(&revision){
                if actual.transaction.as_deref()!=Some(&transaction){return Err("E_CONFLICT: candidate was published by another common decision; rebind the actual decision".into());}
                self.publication.as_mut().ok_or("E_INTERNAL: common publication")?.vector=actual;
                json!({"published":true,"namespace":owner,"revision":revision,"recoveredAfterPublication":true,"reviewedLogicalClosurePreserved":true})
            }else{
                if actual!=publication.vector||serde_json::to_value(&actual)?!=state["publicationParent"]||actual.heads.get(&owner)!=Some(&baseline){return Err("E_CONFLICT: common publication baseline changed before learned promotion".into());}
                let witness_digest=self.learning_stage_branch(&candidate,&witness,&baseline,b)?;
                let checks=vec![json!({"op":"eq","left":{"path":"/checks/independentEvaluation"},"right":{"literal":true}}),
                    json!({"op":"eq","left":{"path":"/checks/frozenPolicy"},"right":{"literal":true}}),
                    json!({"op":"eq","left":{"path":"/checks/freshSealedAllocation"},"right":{"literal":true}}),
                    json!({"op":"eq","left":{"path":"/checks/protectedCompetence"},"right":{"literal":true}}),
                    json!({"op":"eq","left":{"path":"/checks/ownerAuthorized"},"right":{"literal":true}})];
                let publication=self.publication.as_ref().ok_or("E_INTERNAL: common publication")?;
                if publication.coherence.is_some(){
                    state["pending"]=json!("The exact reviewed branch is retained for the existing common head-vector coordinator.");
                    state["publication"]=json!({"state":"awaiting-joint-publication","published":false,"candidate":candidate,
                        "proposalFragment":{"transaction":transaction,"parent":publication.vector,"heads":heads,"writes":{(owner.clone()):state["writes"]},
                            "witnesses":[witness_digest],"obligations":checks,"retention_roots":[witness_digest],
                            "witness":witness,"participant":publication.participant,"coherence":publication.coherence}});return Ok(());
                }
                let mut files=self.dependency_paths.clone();files.insert(owner.clone(),self.path.clone());
                let writes:BTreeSet<String>=serde_json::from_value(state["writes"].clone())?;
                let vector=crate::native_transactions::publish_local_witnessed_bounded(&operative::transactions::Journal::open(&publication.journal)?,
                    &publication.participant,publication.vector.clone(),&owner,&revision,files,self.trust.as_ref().clone(),&key,writes,
                    BTreeSet::from([witness_digest]),BTreeSet::from([operative::field(&witness,"issuer")?.to_owned()]),checks,b)?;
                self.publication.as_mut().ok_or("E_INTERNAL: common publication")?.vector=vector;
                json!({"published":true,"namespace":owner,"revision":revision,"reviewedLogicalClosurePreserved":true,"independentWitnessRetained":true,"transaction":transaction})
            }
        }else{
        let current=memory::open_reader(&self.path,None,false,&self.trust,0,b)?;
        if current.revision().to_string()==revision{
            if current.manifest().chunk_digest()?.to_string()!=operative::field(&candidate,"manifestChunk")?{return Err("E_INTEGRITY: recovered promoted manifest identity".into());}
            let(hash,bytes)=file_digest(&self.path,maximum,b)?;
            if hash!=path_hash||bytes!=path_bytes{return Err("E_INTEGRITY: recovered publication differs from the independently reviewed bytes".into());}
            json!({"published":true,"revision":revision,"namespace":owner,"recoveredAfterPublication":true,"byteIdenticalToReviewedCandidate":true})
        }else{
            if current.revision().to_string()!=baseline{return Err("E_CONFLICT: independently reviewed owner baseline moved before publication".into());}
            drop(current);
            let limits=self.cycle_limits(configuration,b)?;let _memory=self.reserve_external(limits.memory_bytes)?;
            let mut request=json!({"construct":true,"edit":true,"publicationGrant":true,"candidateFile":candidate["candidateFile"],"path":self.path,
                "namespace":owner,"revision":revision,"manifestChunk":candidate["manifestChunk"],"candidateSha256":path_hash,
                "expectedRevision":baseline,"maximumCandidateBytes":maximum,"review":witness,"budget":limits});self.learning_trust(&mut request);
            b.charge(limits.work,limits.read_bytes)?;crate::native_construct::publish_candidate(&request,cancel)?
        }};
        state["phase"]=json!("published");state["canonicalPublication"]=json!(true);state["publication"]=published;
        self.pinned_sources.insert((owner.clone(),baseline),self.source.reader.clone());
        match memory::open_reader(&self.path,Some(&revision),false,&self.trust,0,b){
            Ok(reader)=>{
                reader.inherit_semantic_admission(&self.source.reader)?;
                if reader.resident_bytes()?.checked_add(self.resident_bytes()?).and_then(|size|size.checked_add(self.external_memory.load(Ordering::Acquire))).is_some_and(|size|size<=self.host_limits.memory_bytes){
                    self.source=PackageSnapshot::new(Arc::new(reader));self.scene_cache=Default::default();self.media_cache=Default::default();self.resolved.clear();self.staged.clear();
                    self.view_state["selected"]=Value::Null;self.continuations.lock().map_err(|_|"E_INTERNAL: learning continuation invalidation")?.clear();
                    self.leases.lock().map_err(|_|"E_INTERNAL: learning handle invalidation")?.invalidate_handles()?;
                }else{state["publication"]["sessionState"]=json!("reopen-required");}
            }
            Err(error)=>{state["publication"]["sessionState"]=json!("reopen-required");state["publication"]["inspectionError"]=json!(error.to_string());}
        }Ok(())
    }
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn frozen_record_scope_does_not_authorize_another_owner_fact(){
        let plan=json!({"changePolicy":{"records":{"objects":["owned-program"]},"newTypes":{"objects":["owned:abstraction"]}}});
        let old=json!({"type":"owner:selection","payload":{"value":"approved"}});let changed=json!({"type":"owner:selection","payload":{"value":"different"}});
        assert!(permitted(&plan,"objects","selection",Some(&old),&old));
        assert!(!permitted(&plan,"objects","selection",Some(&old),&changed));
        assert!(permitted(&plan,"objects","new-abstraction",None,&json!({"type":"owned:abstraction"})));
        assert!(!permitted(&plan,"objects","existing-abstraction",Some(&old),&json!({"type":"owned:abstraction"})));
    }
}
