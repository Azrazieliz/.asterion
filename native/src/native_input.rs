//! Actual selected-original capture inside one host invocation's complete
//! resource grant. The temporary file is immutable, independent evidence;
//! retaining it does not assert canonical facts or acquire a model.
use super::*;
use ed25519_dalek::Signer;
use sha2::{Digest as HashDigest,Sha256};
use neutral::identity::{Genesis,RevisionManifest};

fn same_source(before:&std::fs::Metadata,after:&std::fs::Metadata)->Result<bool>{
    if before.len()!=after.len()||before.modified()?!=after.modified()?{return Ok(false);}
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt;
        if before.dev()!=after.dev()||before.ino()!=after.ino()||before.ctime()!=after.ctime()||before.ctime_nsec()!=after.ctime_nsec(){return Ok(false);}
    }
    Ok(true)
}

fn original_receipt(q:&Value,bytes:u64,mime:&str)->Result<Option<Value>>{
    let Some(receipt)=q.get("sourceReceipt")else{return Ok(None)};
    if receipt["contract"]!="asterion.nexus-corpus/1"||receipt["sourceKind"]!="NEXUS"||
        receipt["claimsCanonicalTruth"]!=false||receipt["originalBytes"]!=bytes||receipt["mime"]!=mime||
        receipt["originalSha256"]!=q["expectedSha256"]{
        return Err("E_INTEGRITY: exact Nexus original receipt and admitted bytes differ".into());
    }
    for field in ["assetId","assetRevision","metadataRevision","providerPackage","snapshotId","snapshotRevision","taxonomyRevision","purpose"]{
        let value=operative::field(receipt,field)?;
        if value.is_empty()||value.len()>8192{return Err("E_TYPE: bounded original source identity".into());}
    }
    decode_hex::<32>(operative::field(receipt,"providerSigner")?)?;
    decode_hex::<32>(operative::field(receipt,"originalSha256")?)?;
    for field in ["canonicalAssociations","observations","ratings","corrections","sourceGroups"]{
        if !receipt[field].is_array(){return Err("E_TYPE: separate canonical metadata and source observations required".into());}
    }
    if receipt["sourceGroups"].as_array().is_none_or(Vec::is_empty)||!receipt["metadata"].is_object(){
        return Err("E_EVIDENCE: original media lineage and metadata required".into());
    }
    original_live(Some(receipt))?;Ok(Some(receipt.clone()))
}
fn original_live(receipt:Option<&Value>)->Result<()>{
    if let Some(receipt)=receipt{
        let expiry=receipt["expiresAtEpochMs"].as_u64().ok_or("E_AUTHORITY: original grant expiry")?;
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
        if now>=expiry as u128{return Err("E_REVOKED: Nexus original read grant expired during preparation".into());}
    }Ok(())
}

impl NativeSession{
    pub(super) fn import_resource(&mut self,q:&Value,budget:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
        let path=Path::new(operative::field(q,"path")?);let mime=operative::field(q,"mime")?;
        let admitted=["image/png","image/apng","image/jpeg","image/webp","image/gif","image/tiff","model/gltf-binary",
            "audio/wav","audio/flac","audio/ogg","audio/mpeg","video/mp4","video/webm","application/zip","text/plain",
            "application/pdf","application/octet-stream","application/vnd.openxmlformats-officedocument.wordprocessingml.document"];
        if !admitted.contains(&mime){return Err("E_TYPE: conventional input media type".into());}
        budget.charge(1,0)?;
        let mut input=std::fs::File::open(path)?;let before=input.metadata()?;let expected=before.len();
        if q.get("expectedBytes").is_some_and(|bytes|bytes.as_u64()!=Some(expected)){
            return Err("E_INTEGRITY: selected original descriptor extent differs from its grant".into());
        }
        let original=original_receipt(q,expected,mime)?;
        let maximum=q["maximumBytes"].as_u64().unwrap_or(8u64<<30);
        if !before.is_file()||expected>maximum||expected>budget.limits.read_bytes.saturating_sub(budget.read_bytes){
            return Err("E_RESOURCE_EXHAUSTED: selected original type/extent/read grant".into());
        }
        let available=budget.limits.memory_bytes.min(self.available_memory()?);
        let block_bytes=(1u64<<20).min(available/64);
        if block_bytes<4096{return Err("E_RESOURCE_EXHAUSTED: selected original streaming buffer".into());}
        let chunks_count=expected.div_ceil(block_bytes);
        let request_memory=crate::native_program::value_bytes(q,available,0)?.checked_mul(3).ok_or("E_LIMIT: input request workspace")?;
        let trust_memory=registration::trust_bytes(&self.trust)?;
        // Keep only bounded chunk references and the one source block. Their
        // JSON/native encodings coexist during construction of the resource.
        let retained=chunks_count.checked_mul(4096).and_then(|bytes|bytes.checked_add(request_memory))
            .and_then(|bytes|bytes.checked_add(trust_memory)).and_then(|bytes|bytes.checked_add(block_bytes+65536))
            .filter(|bytes|*bytes<=available/2).ok_or("E_RESOURCE_EXHAUSTED: selected original reference/authority retention")?;
        let working=available-retained;
        let directory=tempfile::tempdir()?;let file=directory.path().join("input.asterion");
        budget.charge(6_400_000,0)?;
        let namespace=NamespaceId::mint()?;let id=SemanticId::mint(namespace)?;
        let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|error|format!("E_ENTROPY: {error}"))?;
        let signing=ed25519_dalek::SigningKey::from_bytes(&seed);seed.fill(0);
        let mut trust=self.trust.as_ref().clone();trust.keys.entry(namespace).or_default().insert(signing.verifying_key().to_bytes());
        let mut writer=input_store::InputWriter::create(&file,budget,working)?;
        let genesis=crate::native_storage::genesis(namespace,"host-selected input evidence",&signing,writer.budget())?;
        let genesis=writer.put(ChunkKind::AUTHORITY,&genesis)?;
        let mut manifest=RevisionManifest::new(namespace,genesis,None)?;
        let mut chunks=Vec::new();chunks.try_reserve_exact(usize::try_from(chunks_count)?)?;
        let mut hash=Sha256::new();let mut size=0u64;let mut block=vec![0u8;usize::try_from(block_bytes)?];
        while size<expected{
            original_live(original.as_ref())?;
            let count=usize::try_from((expected-size).min(block_bytes))?;
            writer.budget().charge((count as u64).div_ceil(16)+1,count as u64)?;
            input.read_exact(&mut block[..count])?;hash.update(&block[..count]);
            let digest=writer.put(ChunkKind::NATIVE,&block[..count])?;
            chunks.push(json!({"chunk":digest.to_string(),"kind":ChunkKind::NATIVE.0,"bytes":count}));size+=count as u64;
        }
        writer.budget().charge(1,1)?;let mut extra=[0u8;1];
        if input.read(&mut extra)?!=0||!same_source(&before,&input.metadata()?)?{return Err("E_CONFLICT: selected original changed while captured".into());}
        drop(block);drop(input);
        let sha256=format!("{:x}",hash.finalize());
        original_live(original.as_ref())?;
        if q.get("expectedSha256").is_some_and(|expected|expected!=&sha256){return Err("E_INTEGRITY: incoming evidence digest changed".into());}
        let provenance=if let Some(receipt)=&original{json!({"kind":"nexus_original","sourceDigest":sha256,"receipt":receipt,
            "authorityStatus":"transport-bound observation; canonical claims require the pinned canonical authority","claimsCanonicalTruth":false})}
            else{json!({"kind":"host_selected_input","sourceDigest":sha256,"claimsCanonicalTruth":false})};
        let record=json!({"id":id.to_string(),"kind":"Object","type":"native:resource","payload":{"mime":mime,"size":size,"sha256":sha256,"chunks":chunks,
            "filename":q["filename"],"epistemic":"observed","provenance":provenance}});
        let native=native_value(&record)?;let bytes=cbor::encode(&native,Default::default())?;
        let digest=writer.put(ChunkKind::OBJECT,&bytes)?;drop(bytes);drop(native);drop(record);
        let index=MerkleMap{root:None}.insert(&mut writer,&id.key(),digest)?;
        manifest.semantic_roots.insert("objects".into(),index.root.ok_or("E_INTERNAL: input index")?);
        let signed=crate::native_storage::sign(manifest,AuthorityScope::publication(namespace,0),&signing,writer.budget())?;
        let revision=crate::native_storage::revision(&signed.manifest,writer.budget())?;
        let source=writer.finish(signed,&trust,cancel)?;
        budget.charge(6_400_000,0)?;
        let lease=operative::leases::Lease{id:format!("input:{}",id.local.iter().map(|byte|format!("{byte:02x}")).collect::<String>()),namespace:namespace.to_string(),
            revision:revision.to_string(),caller:self.source.namespace().into(),purpose:q["purpose"].as_str().unwrap_or("host-selected production input").into(),
            operations:BTreeSet::from(["query".into()]),selectors:vec![operative::leases::Selector{object:id.to_string(),path:String::new()}],effects:BTreeSet::new(),
            not_before:self.now,expires:u64::MAX,cost:u64::MAX,retention:BTreeSet::from(["local".into(),"export".into()]),delegate:false,epoch:0,parent:None,issuer:namespace.to_string()};
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|byte|format!("{byte:02x}")).collect::<String>();
        let proof=json!({"publicKey":hex(&signing.verifying_key().to_bytes()),"signature":hex(&signing.sign(fingerprint.as_bytes()).to_bytes())});
        let policy=json!({"title":q["filename"],"object":id.to_string(),"purpose":lease.purpose,"activeLease":lease.id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}});
        let retained_source=source.resident_bytes()?.checked_add(registration::trust_bytes(&trust)?)
            .and_then(|bytes|bytes.checked_add(65536+path.as_os_str().len()as u64)).ok_or("E_LIMIT: incoming source registry")?;
        let policy_memory=crate::native_program::value_bytes(&policy,available,0)?.checked_mul(8).ok_or("E_LIMIT: incoming policy workspace")?;
        if retained_source.checked_add(policy_memory).and_then(|bytes|bytes.checked_add(request_memory)).is_none_or(|bytes|bytes>available){
            return Err("E_RESOURCE_EXHAUSTED: actual selected input native retention".into());
        }
        let book=self.leases.lock().map_err(|_|"E_INTERNAL: input lease book")?;
        let mut clips=self.clips.lock().map_err(|_|"E_INTERNAL: input clip table")?;
        let generation=book.generation();
        let mut result=json!({"namespace":namespace.to_string(),"revision":revision.to_string(),"object":id.to_string(),"resource":id.to_string(),"mime":mime,"size":size,"sha256":sha256,
            "native_type":"native:resource","lease":lease.id,"lease_epoch":lease.epoch,"generation":generation,"selector":"",
            "filename":q["filename"],"manifestChunk":source.manifest().chunk_digest()?.to_string(),"state":"observed_input","receiverUnchanged":true,
            "retainedNativeBytes":source.commit().committed_end});
        budget.output(&result)?;budget.check()?;
        clips.insert((self.source.namespace().into(),self.source.revision().into(),namespace.to_string(),revision.to_string()),policy);drop(clips);drop(book);
        self.trust=Arc::new(trust);self.dependencies.insert(namespace.to_string(),source.clone());
        self.pinned_sources.insert((namespace.to_string(),revision.to_string()),source);self.dependency_paths.insert(namespace.to_string(),file);
        self.incoming.push(directory);result["budget"]=budget.receipt();Ok(result)
    }

    /// Explicit end of a temporary preparation lifetime. Authoritative files
    /// and retained task copies are never eligible. A host invokes this only
    /// after a prepared observation or task has captured its required closure.
    pub(super) fn release_input(&mut self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let namespace=operative::field(q,"namespace")?;let revision=operative::field(q,"revision")?;
        NamespaceId::from_str(namespace)?;Digest::from_str(revision)?;b.charge(1,0)?;
        if namespace==self.source.namespace()||self.registered_views.contains_key(namespace){return Err("E_PERMISSION: only temporary original input may be released".into());}
        let Some(path)=self.dependency_paths.get(namespace).cloned()else{
            return Ok(json!({"released":true,"namespace":namespace,"revision":revision,"alreadyAbsent":true}));
        };
        let position=self.incoming.iter().position(|directory|path.parent()==Some(directory.path()))
            .ok_or("E_PERMISSION: input is not an owned temporary preparation file")?;
        let reader=self.dependencies.get(namespace).ok_or("E_INTEGRITY: temporary input registry")?;
        if reader.revision().to_string()!=revision||reader.manifest().manifest.profile.is_some(){return Err("E_STALE: temporary input revision changed".into());}
        if Arc::strong_count(reader)>2{return Err("E_PENDING: temporary input still has a live native reader; retry after its operation ends".into());}
        self.clips.lock().map_err(|_|"E_INTERNAL: original input clip registry")?.retain(|(_,_,owner,pin),_|owner!=namespace||pin!=revision);
        self.leases.lock().map_err(|_|"E_INTERNAL: original input handle registry")?.invalidate_handles()?;
        self.pinned_sources.remove(&(namespace.to_owned(),revision.to_owned()));self.dependencies.remove(namespace);self.dependency_paths.remove(namespace);
        let owner=NamespaceId::from_str(namespace)?;Arc::make_mut(&mut self.trust).keys.remove(&owner);
        self.incoming.remove(position).close()?;
        Ok(json!({"released":true,"namespace":namespace,"revision":revision,"canonicalWrite":false,"originalLibraryBytesDeleted":false}))
    }
}
