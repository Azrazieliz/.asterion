//! Exact acquired tensors become temporary native inputs to the existing
//! E09 full-file compiler. Only actual emitted chunks reach the candidate;
//! work paths and owner signing capabilities never enter file-owned inputs.
use super::*;
use ed25519_dalek::Signer;
use sha2::{Digest as HashDigest,Sha256};
use crate::neutral::identity::{Genesis,RevisionManifest};

/// A constructor may select an admitted original, but may not turn a local
/// hash match or license claim into new source authority.
fn verify_asset_transfer_binding(expected:Option<&Value>,asset:&Value,own:bool)->Result<()> {
    let observed=asset["origin"]=="observed-input"||expected.is_some_and(|v|v["origin"]=="observed-input");
    if own&&!observed{return Ok(());}
    let expected=expected.ok_or("E_PERMISSION: constructor requested an ungranted acquired/media input")?;
    for field in ["resource","descriptor","origin","model","profile","state","acquisition","lineage","evidence"]{
        if expected.get(field)!=asset.get(field){return Err("E_INTEGRITY: constructor changed the actual acquired input provenance or bytes".into());}
    }
    if observed{
        if asset["claimsCanonicalTruth"]!=false||expected["claimsCanonicalTruth"]!=false{
            return Err("E_AUTHORITY: original media transfer cannot assert canonical truth".into());
        }
        for field in ["canonicalAssetId","rightsReceipt","memoryRights","provenance","groups"]{
            if expected.get(field)!=asset.get(field){
                return Err("E_INTEGRITY: constructor changed original media identity, rights or source provenance".into());
            }
        }
    }
    Ok(())
}

struct Store<'a,'b>{inner:input_store::InputWriter<'a,'b>,work:&'a Work,puts:u64}
impl ChunkRead for Store<'_,'_>{
    fn get(&self,hash:Digest)->Result<neutral::Chunk>{self.inner.get(hash)}
    fn get_bounded(&self,hash:Digest,memory:u64,cancel:&AtomicBool)->Result<neutral::Chunk>{self.inner.get_bounded(hash,memory,cancel)}
}
impl ChunkWrite for Store<'_,'_>{
    fn put(&mut self,kind:ChunkKind,bytes:&[u8])->Result<Digest>{
        self.work.admit_growth((bytes.len()as u64).checked_add(neutral::container::RECORD_BYTES).ok_or("E_LIMIT: private input write extent")?,self.inner.budget())?;
        self.puts=self.puts.checked_add(1).ok_or("E_LIMIT: actual input write count")?;self.inner.put(kind,bytes)
    }
}
impl Store<'_,'_>{
    fn finish(mut self,manifest:SignedManifest,trust:&TrustedKeys,cancel:&AtomicBool)->Result<Arc<Reader>>{
        let encoded={let memory=self.inner.budget().limits.memory_bytes;let cell=std::cell::RefCell::new(self.inner.budget());
            let charge=|work|cell.borrow_mut().charge(work,0);manifest.workspace_bytes(memory/16,&charge)?;manifest.bytes_metered(&charge)?};
        let growth=self.puts.checked_add(1).and_then(|n|n.checked_mul(192)).and_then(|n|n.checked_add(8192))
            .and_then(|n|n.checked_add(encoded.len()as u64)).ok_or("E_LIMIT: private input commit storage")?;drop(encoded);
        self.work.admit_growth(growth,self.inner.budget())?;self.inner.finish(manifest,trust,cancel)
    }
}
fn actual_span(path:&Path,reference:&Value,b:&mut Budget<'_>)->Result<Vec<u8>>{
    let size=reference["bytes"].as_u64().filter(|n|*n>0&&*n<=b.limits.memory_bytes/16).ok_or("E_RESOURCE_EXHAUSTED: bounded actual parameter span")?;
    let metadata=std::fs::symlink_metadata(path)?;if !metadata.file_type().is_file()||metadata.len()!=size{return Err("E_INTEGRITY: acquired span file or extent changed".into());}
    let mut bytes=Vec::new();bytes.try_reserve_exact(usize::try_from(size)?)?;let mut file=std::fs::File::open(path)?;let mut block=[0u8;65536];let mut sha=Sha256::new();
    while (bytes.len()as u64)<size{
        b.check()?;let count=usize::try_from((size-bytes.len()as u64).min(block.len()as u64))?;b.charge(count as u64*3+1,count as u64)?;
        file.read_exact(&mut block[..count])?;sha.update(&block[..count]);bytes.extend_from_slice(&block[..count]);
    }
    b.charge(1,1)?;let mut extra=[0u8;1];if file.read(&mut extra)?!=0||format!("{:x}",sha.finalize())!=operative::field(reference,"sha256")?||
        Digest::chunk(ChunkKind::NATIVE,&bytes).to_string()!=operative::field(reference,"nativeDigest")?{return Err("E_INTEGRITY: acquired span bytes differ from the actual optimizer checkpoint".into());}
    Ok(bytes)
}
fn hex(bytes:&[u8])->String{bytes.iter().map(|byte|format!("{byte:02x}")).collect()}

fn exact_graph(value:&Value,expected:&Value,b:&mut Budget<'_>)->Result<bool>{
    let bytes=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;
    b.charge(bytes.div_ceil(8)+1,0)?;
    if value["version"]==1&&value["origin"]=="asterion-developed"&&value["nodes"].is_array(){
        if ["version","origin","inputs","nodes","outputs"].iter().all(|field|value[*field]==expected[*field]){
            let actual=value["parameters"].as_object().ok_or("E_TYPE: actual emitted graph parameters")?;let wanted=expected["parameters"].as_object().ok_or("E_TYPE: expected acquired graph parameters")?;
            if actual.keys().collect::<BTreeSet<_>>()==wanted.keys().collect::<BTreeSet<_>>()&&wanted.iter().all(|(name,source)|
                ["dtype","shape","bytes","sha256","chunks"].iter().all(|field|actual[name][*field]==source[*field])){return Ok(true);}
        }
    }
    Ok(false)
}
fn callable_graph(program:&Value,kernel:&str,expected:&Value,b:&mut Budget<'_>)->Result<bool>{
    // These are the locations actually consumed by native_kernels and
    // owned_decode. An equal graph in comments, a catalog or an uncalled
    // native-program function does not constitute an executable acquisition.
    match kernel{
        "tensor.program"=>exact_graph(program,expected,b),
        "tensor.flow"=>exact_graph(&program["field"],expected,b),
        "sequence.encode" if program["encode_only"]!=true=>exact_graph(&program["encoder"],expected,b),
        "sequence.decode"=>Ok(exact_graph(&program["forward"],expected,b)?||exact_graph(&program["encoder"],expected,b)?),
        _=>Ok(false),
    }
}
fn reconcile_graphs(native:&Value,graphs:&Value,assets:&Value,b:&mut Budget<'_>)->Result<()> {
    let mechanisms=native["records"]["mechanisms"].as_object().ok_or("E_TYPE: actual constructed mechanisms")?;
    let operations=native["operations"].as_object().ok_or("E_TYPE: actual constructed operation bindings")?;
    for acquired in graphs.as_object().ok_or("E_TYPE: actual acquired graph catalog")?.values(){
        let mut expected=acquired["program"].clone();
        for value in expected["parameters"].as_object_mut().ok_or("E_TYPE: actual acquired graph parameters")?.values_mut(){
            let asset=operative::field(value,"ownedAsset")?;*value=assets.get(asset).ok_or("E_INCOMPLETE: actual graph parameter asset")?["descriptor"].clone();
        }
        let mut found=false;
        for(id,mechanism)in mechanisms{
            if !operations.values().any(|value|value==id){continue;}
            let kernel=mechanism["payload"]["nativeKernel"].as_str().or_else(||{
                native["construction"]["proposal"]["mechanisms"].as_array()?.iter().find_map(|row|
                    (native["identities"].get(row["key"].as_str()?)?==id).then(||row["kernel"].as_str()).flatten())
            }).ok_or("E_INCOMPLETE: actual callable kernel binding is absent from the constructed source")?;
            let program=operative::field(&mechanism["payload"],"program")?;
            let actual=native["records"]["objects"].get(program).ok_or("E_INCOMPLETE: callable acquired graph has no owned program")?;
            if callable_graph(&actual["payload"],kernel,&expected,b)?{found=true;break;}
        }
        if !found{return Err("E_INCOMPLETE: full-file construction did not connect an actual acquired topology to an owned callable mechanism".into());}
    }Ok(())
}

#[cfg(test)]mod future_callable_acquisition{
    use super::*;
    #[test]fn an_unused_matching_graph_cannot_count_as_a_callable_acquired_mechanism(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits{work:1_000_000,read_bytes:0,output_bytes:1<<20,memory_bytes:8<<20,branches:1000,depth:32},&cancel);
        let graph=json!({"version":1,"origin":"asterion-developed","inputs":{"x":{"shape":[1]}},
            "parameters":{"w":{"dtype":"f32le","shape":[1],"bytes":4,"sha256":"actual-fixture-sha","chunks":[]}},
            "nodes":[{"id":"y","op":"mul","inputs":["x","w"],"attrs":{},"shape":[1]}],"outputs":{"value":"y"}});
        assert!(callable_graph(&graph,"tensor.program",&graph,&mut b).unwrap());
        assert!(!callable_graph(&json!({"unused":graph}),"native.program",&graph,&mut b).unwrap());
        assert!(!callable_graph(&json!({"unused":graph}),"tensor.flow",&graph,&mut b).unwrap());
        assert!(callable_graph(&json!({"field":graph}),"tensor.flow",&graph,&mut b).unwrap());
        let mut changed=graph.clone();changed["nodes"][0]["op"]=json!("add");
        assert!(!callable_graph(&changed,"tensor.program",&graph,&mut b).unwrap());
    }
}

impl NativeSession{
    fn acquired_descriptors(&self,work:&Work,state:&Value,parameters:&Value,b:&mut Budget<'_>)->Result<BTreeMap<String,(Value,Value)>>{
        let checkpoint=&state["acquisitionCheckpoint"];
        let storage=acquisition_storage::Storage::open(&work.root,work.storage,Some(checkpoint),b)?;storage.admit_metadata(b.limits.memory_bytes/16)?;
        let mut descriptors=BTreeMap::new();let mut retained=0u64;
        for(name,source)in parameters.as_object().ok_or("E_TYPE: actual acquired topology parameters")?{
            b.branch()?;let result=if source["trainable"]==true{
                let saved=checkpoint["parameters"].get(name).ok_or("E_INCOMPLETE: actual completed native parameter absent")?;
                if saved["step"].as_u64().is_none_or(|n|n==0)||saved["acquisition"]["updates"].as_u64().is_none_or(|n|n==0)||saved["acquisition"]["evidence"].as_array().is_none_or(Vec::is_empty)||saved["acquisition"]["objectives"].as_array().is_none_or(Vec::is_empty){
                    return Err("E_EVIDENCE: initialized topology is not actually acquired intelligence".into());
                }
                let(descriptor,_)=storage.descriptor(&saved["tensor"],&source["shape"],"f32le",4,b)?;(descriptor,saved["acquisition"].clone())
            }else{
                if !source["chunks"].is_array()||source["acquisition"]["updates"].as_u64().is_none_or(|n|n==0){return Err("E_EVIDENCE: frozen parent lacks its actual acquired bytes".into());}
                let mut descriptor=source.clone();for key in ["trainable","acquisition","originModel","owned_name","initializer"]{descriptor.as_object_mut().ok_or("E_TYPE: acquired parent")?.remove(key);}
                (descriptor,source["acquisition"].clone())
            };
            retained=retained.checked_add(crate::native_program::value_bytes(&result.0,b.limits.memory_bytes,0)?).and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: acquired native descriptor set")?;
            if retained>b.limits.memory_bytes/16{return Err("E_RESOURCE_EXHAUSTED: actual acquired descriptor set".into());}descriptors.insert(name.clone(),result);
        }Ok(descriptors)
    }
    fn acquired_input(&mut self,work:&Work,state:&Value,parameters:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<(Value,Value)>{
        let descriptors=self.acquired_descriptors(work,state,parameters,b)?;
        let namespace=NamespaceId::from_str(operative::field(state,"inputNamespace")?)?;let owner=namespace.to_string();
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: private acquired-input signing capability")?.clone();
        let mut trust=self.trust.as_ref().clone();trust.keys.entry(namespace).or_default().insert(key.verifying_key().to_bytes());
        let model=operative::digest("native-owned-acquisition-artifact",&json!({"architecture":state["proposal"]["result"]["architectureProposal"]["architecture"],"checkpoint":state["acquisitionCheckpoint"]}))?;
        let path=work.root.join("acquired-inputs.asterion");let maximum=b.limits.memory_bytes.min(self.available_memory()?)/2;
        let _working=self.reserve_external(maximum)?;
        let reader=if path.exists(){
            let metadata=std::fs::symlink_metadata(&path)?;if !metadata.file_type().is_file(){return Err("E_PERMISSION: private acquired input must be an ordinary native file".into());}
            let saved=b.limits.memory_bytes;b.limits.memory_bytes=maximum;let result=memory::open_reader(&path,None,false,&trust,0,b);b.limits.memory_bytes=saved;Arc::new(result?)
        }else{
            // A unique temporary path is removed on failed construction. A
            // completed signed input is linked without replacing an earlier
            // immutable acquisition result; original spans remain untouched.
            let temporary=tempfile::Builder::new().prefix("acquired-input-").tempfile_in(&work.root)?;
            let temporary=temporary.into_temp_path();std::fs::remove_file(&temporary)?;
            work.admit_growth(neutral::container::HEADER_BYTES,b)?;
            let inner=input_store::InputWriter::create(&temporary,b,maximum)?;let mut store=Store{inner,work,puts:0};
            let genesis=crate::native_storage::genesis(namespace,"temporary actual owned acquisition input",&key,store.inner.budget())?;
            let genesis=store.put(ChunkKind::AUTHORITY,&genesis)?;let mut manifest=RevisionManifest::new(namespace,genesis,None)?;
            let mut index=MerkleMap{root:None};let mut resources=serde_json::Map::new();
            for(name,(descriptor,acquisition))in &descriptors{
                store.inner.budget().branch()?;let mut complete=Sha256::new();let mut extent=0u64;
                for reference in descriptor["chunks"].as_array().ok_or("E_TYPE: actual acquired parameter chunk coverage")?{
                    let hash=Digest::from_str(operative::field(reference,"chunk")?)?;
                    let bytes=if parameters[name]["trainable"]==true{
                        let references=state["acquisitionCheckpoint"]["parameters"][name]["tensor"]["nativeSpans"].as_array().ok_or("E_INTEGRITY: actual acquired span list")?;
                        let span=references.iter().find(|span|span["nativeDigest"]==hash.to_string()).ok_or("E_INTEGRITY: actual acquired parameter chunk lacks its source span")?;
                        actual_span(&acquisition_storage::span_path(&work.root,span)?,span,store.inner.budget())?
                    }else{
                        let actual=self.source.reader.reference(hash)?;
                        if actual.kind!=ChunkKind::NATIVE||actual.raw_bytes!=reference["bytes"].as_u64().ok_or("E_TYPE: actual parent chunk bytes")?{return Err("E_INTEGRITY: actual acquired parent chunk differs".into());}
                        store.inner.budget().charge(actual.raw_bytes.div_ceil(16)+1,actual.raw_bytes)?;
                        self.source.reader.get_bounded(hash,maximum/8,cancel)?.bytes
                    };
                    if reference["kind"]!=ChunkKind::NATIVE.0||reference["bytes"]!=bytes.len()as u64||store.put(ChunkKind::NATIVE,&bytes)?!=hash{return Err("E_INTEGRITY: acquired native input chunk changed".into());}
                    store.inner.budget().charge(bytes.len()as u64+1,0)?;complete.update(&bytes);extent=extent.checked_add(bytes.len()as u64).ok_or("E_LIMIT: complete acquired resource extent")?;
                }
                if descriptor["bytes"]!=extent||descriptor["sha256"]!=format!("{:x}",complete.finalize()){return Err("E_INTEGRITY: actual native input does not cover its complete acquired tensor".into());}
                let id=SemanticId::mint(namespace)?;
                let record=json!({"id":id.to_string(),"kind":"Object","type":"owned:acquired-parameter-input","payload":{"mime":"application/octet-stream",
                    "size":descriptor["bytes"],"sha256":descriptor["sha256"],"chunks":descriptor["chunks"],"dtype":"f32le","shape":descriptor["shape"],
                    "model":model,"parameter":name,"acquisition":acquisition,"canonicalWrite":false,"independentAcceptance":false}});
                let bytes=cbor::encode(&native_value(&record)?,Default::default())?;let hash=store.put(ChunkKind::OBJECT,&bytes)?;index=index.insert(&mut store,&id.key(),hash)?;
                resources.insert(name.clone(),json!(id.to_string()));
            }
            manifest.semantic_roots.insert("objects".into(),index.root.ok_or("E_INCOMPLETE: actual acquired native inputs")?);
            manifest.discovery=native_value(&json!({"acquisitionInput":{"model":model,"producer":self.source.namespace(),"revision":self.source.revision(),"resources":resources}}))?;
            let manifest=crate::native_storage::sign(manifest,AuthorityScope::publication(namespace,0),&key,store.inner.budget())?;
            let reader=store.finish(manifest,&trust,cancel)?;
            b.check()?;std::fs::hard_link(&temporary,&path)?;operative::durable::sync_directory(&work.root)?;reader
        };
        let metadata=projection(&reader.manifest().manifest.discovery)?;
        if reader.manifest().manifest.namespace!=namespace||reader.manifest().manifest.profile.is_some()||metadata["acquisitionInput"]["model"]!=model||
            metadata["acquisitionInput"]["producer"]!=self.source.namespace()||metadata["acquisitionInput"]["revision"]!=self.source.revision(){return Err("E_INTEGRITY: recovered acquired input belongs to another actual acquisition".into());}
        let resources=metadata["acquisitionInput"]["resources"].as_object().ok_or("E_TYPE: actual acquired input resource bindings")?;
        if resources.keys().collect::<BTreeSet<_>>()!=descriptors.keys().collect::<BTreeSet<_>>(){return Err("E_INTEGRITY: recovered acquired input parameter set differs".into());}
        let snapshot=PackageSnapshot::new(reader.clone());let revision=reader.revision().to_string();
        for(name,object)in resources{
            let row=snapshot.record("objects",object.as_str().ok_or("E_TYPE: acquired native object")?,b)?.ok_or("E_INCOMPLETE: actual acquired native resource")?;
            let descriptor=&descriptors[name].0;let payload=&row["payload"];
            if row["type"]!="owned:acquired-parameter-input"||payload["size"]!=descriptor["bytes"]||payload["sha256"]!=descriptor["sha256"]||payload["chunks"]!=descriptor["chunks"]||
                payload["shape"]!=descriptor["shape"]||payload["dtype"]!="f32le"||payload["acquisition"]!=descriptors[name].1||payload["model"]!=model||payload["parameter"]!=*name{
                return Err("E_INTEGRITY: recovered acquired bytes or actual update lineage differs".into());
            }
        }
        let lease=operative::leases::Lease{id:format!("acquisition-input-{model}"),namespace:owner.clone(),revision:revision.clone(),caller:self.source.namespace().into(),
            purpose:"actual acquired parameters for independent native file construction".into(),operations:BTreeSet::from(["query".into()]),
            selectors:resources.values().map(|id|Ok(operative::leases::Selector{object:id.as_str().ok_or("E_TYPE: acquired object")?.into(),path:String::new()})).collect::<Result<_>>()?,
            effects:BTreeSet::new(),not_before:self.now,expires:u64::MAX,cost:u64::MAX,retention:BTreeSet::from(["local".into(),"export".into()]),delegate:false,epoch:0,parent:None,issuer:owner.clone()};
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let proof=json!({"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(fingerprint.as_bytes()).to_bytes())});
        let policy=json!({"title":"Actual acquired parameter input","purpose":lease.purpose,"activeLease":lease.id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}});
        let generation=self.leases.lock().map_err(|_|"E_INTERNAL: acquisition input lease book")?.generation();let mut assets=serde_json::Map::new();
        for(name,(descriptor,acquisition))in &descriptors{
            let handle=json!({"namespace":owner,"revision":revision,"object":resources[name],"lease":lease.id,"lease_epoch":lease.epoch,"generation":generation,"selector":""});
            assets.insert(format!("{model}/{name}"),json!({"origin":"asterion-developed","state":"trained_candidate","model":model,"profile":state["request"]["derivative"],
                "resource":handle,"descriptor":descriptor,"acquisition":acquisition,"lineage":[state["baseline"]],"evidence":acquisition["evidence"],
                "sourceProposal":operative::digest("native-owned-architecture",&state["proposal"]["result"]["architectureProposal"]["architecture"])?,
                "inputAuthority":"immutable-host-granted-acquisition-artifact","independentAcceptance":[]}));
        }
        let reader_memory=reader.resident_bytes()?;
        let policy_memory=crate::native_program::value_bytes(&policy,b.limits.memory_bytes,0)?;
        let trust_memory=(trust.keys.values().map(BTreeSet::len).sum::<usize>()as u64).checked_mul(512).ok_or("E_LIMIT: actual acquired input trust retention")?;
        let footprint=crate::native_program::value_bytes(&Value::Object(assets.clone()),b.limits.memory_bytes,0)?.checked_mul(3)
            .and_then(|n|n.checked_add(reader_memory)).and_then(|n|n.checked_add(policy_memory.checked_mul(3)?))
            .and_then(|n|n.checked_add(trust_memory)).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: complete acquired input registration")?;
        drop(_working);
        if footprint>b.limits.memory_bytes||footprint>self.available_memory()?{return Err("E_RESOURCE_EXHAUSTED: actual acquired input retained host state".into());}
        let mut book=self.leases.lock().map_err(|_|"E_INTERNAL: acquisition input lease book")?;
        b.charge(6_400_000,0)?;book.admit(lease.clone(),&proof,|body,proof|verify_statement(&trust,&owner,"lease-authority",body,proof))?;
        book.authorize(&lease.id,self.source.namespace(),"query",self.now)?;drop(book);
        self.clips.lock().map_err(|_|"E_INTERNAL: acquired input clip table")?.insert((self.source.namespace().into(),self.source.revision().into(),owner.clone(),revision.clone()),policy);
        self.trust=Arc::new(trust);self.dependencies.insert(owner.clone(),reader.clone());self.pinned_sources.insert((owner.clone(),revision),reader);self.dependency_paths.insert(owner,path);
        let mut graphs=serde_json::Map::new();let architecture=&state["proposal"]["result"]["architectureProposal"]["architecture"];
        for(name,source)in architecture["programs"].as_object().ok_or("E_TYPE: actual acquired graph entries")?{
            let mut program=source.clone();for(parameter,value)in program["parameters"].as_object_mut().ok_or("E_TYPE: actual acquired graph parameters")?{*value=json!({"ownedAsset":format!("{model}/{parameter}")});}
            graphs.insert(format!("{model}/{name}"),json!({"program":program,"contract":architecture["boundaries"][name],"model":model,
                "architecture":operative::digest("native-owned-architecture",architecture)?,"entry":name,"state":"trained_candidate","source":architecture["source"]}));
        }Ok((Value::Object(assets),Value::Object(graphs)))
    }

    pub(in crate::native_session) fn copy_corpus_assets(&self,work:&Work,native:&mut Value,admitted:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()> {
        let mut chunks=Vec::new();let mut copied=BTreeSet::new();let transfers=native["assetTransfers"].as_array().ok_or("E_TYPE: actual full-file asset transfers")?;
        for asset in transfers{
            let name=operative::field(asset,"name")?;let handle=&asset["resource"];let descriptor=&asset["descriptor"];
            let own=handle["namespace"]==self.source.namespace()&&handle["revision"]==self.source.revision();
            verify_asset_transfer_binding(admitted.get(name),asset,own)?;
            let mut query=handle.clone();query["id"]=handle["object"].clone();query["operation"]=json!("resourceInfo");let info=self.query_metered(&query,b,cancel.clone())?;
            if info["info"]["size"]!=descriptor["bytes"]||info["info"]["sha256"]!=descriptor["sha256"]||info["info"]["chunks"]!=descriptor["chunks"]||
                descriptor.get("mime").is_some_and(|mime|*mime!=info["info"]["mime"]){
                return Err("E_STALE: actual constructed asset transfer changed".into());
            }
            let mut offset=0u64;let mut complete=Sha256::new();
            for reference in descriptor["chunks"].as_array().ok_or("E_TYPE: actual transfer chunks")?{
                let size=reference["bytes"].as_u64().filter(|n|*n>0&&*n<=b.limits.memory_bytes/32).ok_or("E_RESOURCE_EXHAUSTED: actual construction transfer span")?;
                let hash=operative::field(reference,"chunk")?;Digest::from_str(hash)?;
                if reference["kind"]!=ChunkKind::NATIVE.0{return Err("E_TYPE: actual native learned/media parameter bytes".into());}
                let _buffer=self.reserve_external(size.checked_mul(3).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: retained transfer span")?)?;
                let mut bytes=Vec::new();bytes.try_reserve_exact(usize::try_from(size)?)?;
                while (bytes.len()as u64)<size{
                    let start=offset+bytes.len()as u64;let end=(offset+size).min(start+(b.limits.memory_bytes/512).clamp(1,1<<20));
                    query["operation"]=json!("readResource");query["start"]=json!(start);query["end"]=json!(end);let result=self.query_metered(&query,b,cancel.clone())?;
                    if result["revision"]!=handle["revision"]||result["start"]!=start||result["end"]!=end{return Err("E_STALE: actual acquired transfer read changed".into());}
                    let raw:Vec<u8>=serde_json::from_value(result["bytes"].get("nativeBytes").unwrap_or(&result["bytes"]).clone())?;
                    if raw.len()as u64!=end-start{return Err("E_INTEGRITY: acquired transfer extent".into());}bytes.extend_from_slice(&raw);
                }
                b.charge(size.checked_mul(3).ok_or("E_LIMIT: transfer digest work")?,0)?;
                if Digest::chunk(ChunkKind::NATIVE,&bytes).to_string()!=hash{return Err("E_INTEGRITY: transferred acquired chunk identity".into());}
                complete.update(&bytes);let sha=format!("{:x}",Sha256::digest(&bytes));let path=work.root.join(format!("candidate-span-{hash}"));
                if path.exists(){let reference=json!({"sha256":sha,"nativeDigest":hash,"bytes":size});if actual_span(&path,&reference,b)?!=bytes{return Err("E_INTEGRITY: retained construction span changed".into());}}
                else{work.admit_growth(size.checked_mul(2).ok_or("E_LIMIT: transfer staging storage")?,b)?;input_store::retain_output(b,size)?;operative::durable::create_immutable(&path,&bytes)?;}
                if copied.insert(hash.to_owned()){chunks.push(json!({"kind":ChunkKind::NATIVE.0,"acquisitionCandidateSpan":{"sha256":sha,"nativeDigest":hash,"bytes":size}}));}
                offset=offset.checked_add(size).ok_or("E_LIMIT: actual transfer offset")?;
            }
            if Some(offset)!=descriptor["bytes"].as_u64()||descriptor["sha256"]!=format!("{:x}",complete.finalize()){return Err("E_INTEGRITY: complete constructed asset byte coverage".into());}
        }
        let original=native["chunks"].as_array_mut().ok_or("E_TYPE: actual constructed closure chunks")?;
        if original.iter().any(|chunk|chunk.get("path").is_some()||chunk.get("acquisitionSpan").is_some()||chunk.get("acquisitionCandidateSpan").is_some()){
            return Err("E_PERMISSION: file-owned compiler cannot provide private host paths or acquired-span capabilities".into());
        }
        original.extend(chunks);native["assetTransfers"]=json!([]);Ok(())
    }

    pub(super) fn assemble_corpus_candidate(&mut self,work:&Work,configuration:&Value,state:&mut Value,profile:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()> {
        let request=&state["request"];let operation=operative::field(request,"constructionOperation")?;let derivative=operative::field(request,"derivative")?;
        if profile["payload"]["data"]["portableProviderOperations"][derivative].as_array().is_none_or(|rows|!rows.iter().any(|name|name==operation)){
            return Err("E_PERMISSION: actual complete derivative compiler is not owned by File Creator".into());
        }
        let(_,enrollment)=self.corpus_enrollment(profile,operative::field(request,"acquisitionOperation")?,b)?;let parents=self.corpus_parents(profile,b)?;
        let checked=crate::owned_graph::admit(&state["proposal"]["result"]["architectureProposal"],&enrollment,&configuration["graphAcquisition"],&parents,b)?;
        if state["acquisitionCheckpoint"]["step"]!=checked.recipe["steps"]||state["acquisition"]["result"]["complete"]!=true{return Err("E_INCOMPLETE: actual acquisition curriculum has not completed".into());}
        let(assets,graphs)=self.acquired_input(work,state,&checked.parameters,b,cancel)?;let mut media=state["mediaAssets"].clone();
        for value in media.as_object_mut().ok_or("E_TYPE: actual original source inputs")?.values_mut(){value["resource"]=scoped(&value["resource"],configuration)?;}
        let inputs=json!({"evidence":state["evidence"],"objective":request["constructionObjective"],"seed":request["seed"],"revision":self.source.revision(),
            "deterministic":true,"acquiredAssets":assets,"acquiredGraphs":graphs,"mediaAssets":media,
            "fittedKnowledge":state["fitting"].get("fittedKnowledge").cloned().unwrap_or(json!({})),
            "reconstruction":state.get("fitting").filter(|value|value.is_object()).cloned().unwrap_or(json!({}))});
        let retained=crate::native_program::value_bytes(&inputs,b.limits.memory_bytes,0)?.checked_mul(2).ok_or("E_LIMIT: actual native full-file construction inputs")?;
        let _inputs=self.reserve_external(retained)?;let output=self.invoke_metered(&json!({"operation":operation,"revision":self.source.revision(),"inputs":inputs,"seed":request["seed"]}),b,cancel.clone())?;
        self.check_output_retention(&output["dependencies"],"export",cancel)?;
        if output["result"]["sourceRevision"]!=self.source.revision()||output["result"]["state"]!="unaccepted-native-closure"||output["result"]["canonicalWrite"]!=false||
            output["result"]["nativeCandidate"]["namespace"]!=request["namespace"]||output["result"]["nativeCandidate"]["derivative"]!=derivative||output["result"]["nativeCandidate"]["portableClosure"]!=true{
            return Err("E_INTEGRITY: actual full-file compiler changed target ownership or product state".into());
        }
        let mut native=output["result"]["nativeCandidate"].clone();let emitted=native["assetTransfers"].as_array().ok_or("E_TYPE: actual constructed asset closure")?
            .iter().filter_map(|asset|asset["name"].as_str()).collect::<BTreeSet<_>>();
        if assets.as_object().ok_or("E_TYPE: actual new acquired inputs")?.keys().any(|name|!emitted.contains(name.as_str())){
            return Err("E_INCOMPLETE: actual complete derivative construction omitted a newly acquired operative parameter".into());
        }
        reconcile_graphs(&native,&graphs,&assets,b)?;
        self.creator_reconstruction_consumed(&native,state.get("fitting"),&state["evidence"],b)?;
        let mut admitted=assets.clone();for(name,value)in media.as_object().ok_or("E_TYPE: actual source media catalog")?{
            if admitted.as_object_mut().ok_or("E_TYPE: actual acquired input catalog")?.insert(name.clone(),value.clone()).is_some(){return Err("E_CONFLICT: original resource and acquired parameter identity collide".into());}
        }
        self.copy_corpus_assets(work,&mut native,&admitted,b,cancel)?;
        native["architectureAcquisition"]=json!({"sourceProposal":state["proposal"]["result"]["architectureProposal"],"actualGraphInputs":graphs,
            "nativeSteps":state["acquisitionCheckpoint"]["step"],"evidence":state["acquisitionCheckpoint"]["samples"],"numericalPolicy":state["acquisitionCheckpoint"]["numericalPolicy"],
            "actualCompilerReceipt":output["receipt"],"reconstruction":state["fitting"],"reconstructionReceipt":state["fittingReceipt"],
            "sourceEvidence":state["evidence"],"independentAcceptance":"pending","canonicalWrite":false});
        state["candidate"]=native;Ok(())
    }
    pub(super) fn corpus_candidate(&self,work:&Work,state:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        let size=crate::native_program::value_bytes(&state["candidate"],b.limits.memory_bytes,0)?;let _candidate=self.reserve_external(size.checked_mul(3).ok_or("E_LIMIT: actual candidate projection")?)?;
        let mut candidate=state["candidate"].clone();
        for chunk in candidate["chunks"].as_array_mut().ok_or("E_TYPE: actual constructed candidate chunks")?{
            if let Some(span)=chunk.get("acquisitionCandidateSpan"){
                let digest=operative::field(span,"nativeDigest")?;Digest::from_str(digest)?;let path=work.root.join(format!("candidate-span-{digest}"));
                actual_span(&path,span,b)?;
                *chunk=json!({"kind":ChunkKind::NATIVE.0,"path":path,"length":span["bytes"],"expectedSha256":span["sha256"],"expectedDigest":span["nativeDigest"],"hostMaterialized":true});
            }
        }
        if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native acquired candidate handoff".into());}
        let mut result=json!({"job":state["id"],"sourceRevision":state["baseline"],"derivative":state["request"]["derivative"],"nativeCandidate":candidate,
            "constructionObjective":state["request"]["constructionObjective"],"requestDigest":state["requestDigest"],
            "state":"unaccepted-native-closure","canonicalWrite":false,"acquisitionPerformed":true,"accepted":false,"qualityVerified":false,"sealedTruthConsumed":false});
        b.output(&result)?;result["budget"]=b.receipt();Ok(result)
    }
}

#[cfg(test)]
mod original_transfer_cases{
    use super::*;
    #[test]fn matching_payload_does_not_authorize_relabelling_the_original_or_its_rights(){
        let own=json!({"resource":{"namespace":"creator","revision":"exact","object":"depth"},"descriptor":{"bytes":3,"sha256":"exact","mime":"image/png"},
            "origin":"observed-input","state":"materialized-evidence","claimsCanonicalTruth":false,"evidence":["exact"],
            "canonicalAssetId":"calibrated-depth","rightsReceipt":"train-only","memoryRights":{"learn":true,"remember":false},
            "provenance":{"sources":["exact"]},"groups":["frozen-camera"]});
        assert!(verify_asset_transfer_binding(Some(&own),&own,true).is_ok());
        assert!(verify_asset_transfer_binding(None,&own,true).is_err());
        for field in ["canonicalAssetId","rightsReceipt","memoryRights","provenance","groups","claimsCanonicalTruth","origin"]{
            let mut changed=own.clone();changed[field]=json!("changed");
            assert!(verify_asset_transfer_binding(Some(&own),&changed,true).is_err());
        }
        let mut changed=own.clone();changed["descriptor"]["mime"]=json!("image/jpeg");
        assert!(verify_asset_transfer_binding(Some(&own),&changed,true).is_err());
    }
}
