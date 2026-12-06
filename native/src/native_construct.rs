//! Host-authorized materialization into the neutral file. The callable host
//! boundary accepts real bytes and independently witnessed native content;
//! an untrusted file has no import exposing paths, signing or construction.
use crate::{native_session::{native_value,projection,decode_hex},neutral::{self,cbor,ChunkKind,ChunkRead,ChunkWrite,
    container::{Writer,Reader,ReadLimits,Codec},identity::{NamespaceId,SemanticId,Digest,Genesis,RevisionManifest,
    Profile,Export,DependencyPin,DependencyClass,AuthorityScope,SignedManifest,TrustedKeys},merkle::MerkleMap,
    closure::{ChunkRef,Closure,Edge}},operative,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},io::{Read,Seek,SeekFrom},path::{Path,PathBuf},str::FromStr,
    sync::atomic::{AtomicBool,Ordering}};
use sha2::{Digest as HashDigest,Sha256};

fn table_kind(table:&str)->Result<ChunkKind>{match table{
    "objects"=>Ok(ChunkKind::OBJECT),"assertions"=>Ok(ChunkKind::ASSERTION),
    "relations"=>Ok(ChunkKind::RELATION),"mechanisms"=>Ok(ChunkKind::MECHANISM),_=>Err("E_TYPE: semantic table".into())}}
fn roots(value:&Value)->Result<BTreeSet<Digest>>{
    if value.is_null(){return Ok(BTreeSet::new());}
    value.as_array().ok_or("E_TYPE: native root list")?.iter()
        .map(|x|Digest::from_str(x.as_str().ok_or("E_TYPE: root digest")?)).collect()
}
pub(crate) fn trust(q:&Value)->Result<TrustedKeys>{
    let mut trust=TrustedKeys::default();
    for (namespace,keys) in q["trustedKeys"].as_object().ok_or("E_AUTHORITY: publication trust roots")?{
        trust.keys.insert(NamespaceId::from_str(namespace)?,keys.as_array().ok_or("E_TYPE: owner keys")?.iter()
            .map(|key|decode_hex::<32>(key.as_str().ok_or("E_TYPE: public key")?)).collect::<Result<_>>()?);
    }
    if let Some(keys)=q["revokedKeys"].as_array(){for key in keys{trust.revoked.insert(decode_hex::<32>(key.as_str().ok_or("E_TYPE: revoked key")?)?);}}
    if let Some(epochs)=q["minimumEpochs"].as_object(){for(namespace,epoch)in epochs{trust.minimum_epoch.insert(namespace.parse()?,epoch.as_u64().ok_or("E_TYPE: authority epoch")?);}}
    Ok(trust)
}
fn semantic_references(v:&Value,out:&mut BTreeSet<String>){match v{
    Value::String(s)=>{if SemanticId::from_str(s).is_ok(){out.insert(s.clone());}},
    Value::Array(a)=>for x in a{semantic_references(x,out);},
    Value::Object(o)=>for x in o.values(){semantic_references(x,out);},_=>{}}}
fn stored_record(store:&impl ChunkRead,manifest:&RevisionManifest,id:&str)->Result<(String,Value,Digest)>{
    let semantic=SemanticId::from_str(id)?;
    if semantic.namespace!=manifest.namespace{return Err("E_SCOPE: foreign canonical record lookup".into());}
    let mut found=None;
    for(table,root)in &manifest.semantic_roots{
        if let Some(hash)=(MerkleMap{root:Some(*root)}).get(store,&semantic.key())?{
            if found.is_some(){return Err("E_IDENTITY: semantic ID occurs in multiple foundation tables".into());}
            let chunk=store.get(hash)?;if chunk.kind!=table_kind(table)?{return Err("E_INTEGRITY: stored semantic record kind".into());}
            let value=projection(&cbor::decode(&chunk.bytes,Default::default())?)?;
            if value["id"]!=id{return Err("E_INTEGRITY: stored semantic identity".into());}
            found=Some((table.clone(),value,hash));
        }
    }
    found.ok_or_else(||"E_INCOMPLETE: semantic dependency absent".into())
}
pub(crate) fn refresh_closures(store:&mut impl ChunkWrite,manifest:&mut RevisionManifest,cancel:&AtomicBool)->Result<()>{
    for(name,export)in &mut manifest.exports{
        let mut pending=BTreeSet::from([export.object.to_string()]);let mut seen=BTreeSet::new();let mut edges=Vec::new();
        while let Some(text)=pending.pop_first(){
            if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: export closure update".into());}
            if !seen.insert(text.clone()){continue;}
            if seen.len()>1_000_000{return Err("E_LIMIT: export semantic closure".into());}
            let id=SemanticId::from_str(&text)?;if id.namespace!=manifest.namespace{continue;}
            let mut found=false;
            for root in manifest.semantic_roots.values(){
                if let Some(hash)=(MerkleMap{root:Some(*root)}).get(store,&id.key())?{
                    let chunk=store.get(hash)?;let record=projection(&cbor::decode(&chunk.bytes,Default::default())?)?;
                    if text==export.object.to_string()&&chunk.kind==ChunkKind::MECHANISM{
                        let contract=record["payload"]["contract"].clone();
                        let _:operative::contracts::Contract=serde_json::from_value(contract.clone())?;
                        export.contract=store.put(ChunkKind::NATIVE,&cbor::encode(&native_value(&contract)?,Default::default())?)?;
                    }
                    edges.push(Edge{target:ChunkRef::from_chunk(&chunk),class:DependencyClass::Operative,scope:name.clone()});
                    semantic_references(&record,&mut pending);found=true;break;
                }
            }
            if !found{return Err(format!("E_INCOMPLETE: export semantic dependency {text}").into());}
        }
        export.closure=store.put(ChunkKind::CLOSURE,&Closure{operation:name.clone(),roots:edges}.bytes()?)?;
    }Ok(())
}
fn source_chunk(q:&Value,limits:ReadLimits)->Result<Vec<u8>>{
    let data=if let Some(path)=q["path"].as_str(){
        let mut f=std::fs::File::open(path)?;let offset=q["offset"].as_u64().unwrap_or(0);
        let length=q["length"].as_u64().unwrap_or(f.metadata()?.len().checked_sub(offset).ok_or("E_RANGE: chunk source")?);
        if length>limits.raw_record_bytes{return Err("E_LIMIT: source chunk admission".into());}
        f.seek(SeekFrom::Start(offset))?;let mut data=Vec::with_capacity(usize::try_from(length)?);
        f.take(length).read_to_end(&mut data)?;
        if data.len() as u64!=length{return Err("E_IO: truncated native source chunk".into());}data
    }else{
        let data=serde_json::from_value::<Vec<u8>>(q["bytes"].clone())?;
        if data.len() as u64>limits.raw_record_bytes{return Err("E_LIMIT: inline native chunk".into());}data
    };
    if format!("{:x}",Sha256::digest(&data))!=operative::field(q,"expectedSha256")?{return Err("E_INTEGRITY: acquired chunk changed".into());}Ok(data)
}
pub fn construct(q:&Value,cancel:&AtomicBool)->Result<Value>{
    if q["construct"]!=true||q["edit"]!=true{return Err("E_PERMISSION: explicit host construction grant".into());}
    let path=Path::new(operative::field(q,"path")?);let namespace=NamespaceId::from_str(operative::field(q,"namespace")?)?;
    let profile=Profile::parse(operative::field(q,"profile")?)?;let trust=trust(q)?;let limits=ReadLimits::default();
    let mut raw=Vec::new();std::fs::File::open(operative::field(q,"signingKeyFile")?)?.take(33).read_to_end(&mut raw)?;
    if raw.len()!=32{return Err("E_AUTHORITY: private signing capability extent".into());}
    let key=ed25519_dalek::SigningKey::from_bytes(raw.as_slice().try_into()?);raw.fill(0);
    if trust.revoked.contains(&key.verifying_key().to_bytes())||!trust.keys.get(&namespace).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes())){
        return Err("E_AUTHORITY: construction signing key is not trusted".into());
    }
    let expected=q["expectedRevision"].as_str().map(Digest::from_str).transpose()?;
    let existing=expected.map(|revision|Reader::open_revision(path,limits,revision,|m|trust.authorize(m))).transpose()?;
    if existing.as_ref().is_some_and(|r|r.manifest().manifest.namespace!=namespace||r.manifest().manifest.profile!=Some(profile)){
        return Err("E_AUTHORITY: update changes independent file identity/profile".into());
    }
    // A create is staged in the destination directory and is exposed by a
    // create-only hard link only after its complete commit is durable.
    let staging=if expected.is_none(){
        if path.exists(){return Err("E_CONFLICT: target already exists".into());}
        let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Some(parent.join(format!(".asterion-create-{}",NamespaceId::mint()?)))
    }else{None};
    let write_path=staging.as_deref().unwrap_or(path);
    let mut writer=if let Some(expected)=expected{Writer::append(path,limits,expected,|m|trust.authorize(m))?}else{Writer::create(write_path,limits)?};
    let outcome=(||{
        let genesis=if let Some(existing)=&existing{existing.manifest().manifest.genesis}else{
            let genesis=Genesis::bind(namespace,q["ownerLabel"].as_str().unwrap_or("independent file owner"),&key)?;
            writer.put(ChunkKind::AUTHORITY,&genesis.bytes()?)?
        };
        let mut manifest=existing.as_ref().map(|r|r.manifest().manifest.clone()).unwrap_or(RevisionManifest::new(namespace,genesis,Some(profile))?);
        manifest.parents=expected.into_iter().collect();
        for descriptor in q["chunks"].as_array().ok_or("E_TYPE: actual native chunk inputs")?{
            if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native materialization".into());}
            let chunk_kind=ChunkKind(u16::try_from(descriptor["kind"].as_u64().ok_or("E_TYPE: chunk kind")?)?);
            if !matches!(chunk_kind,ChunkKind::NATIVE|ChunkKind::OBJECT|ChunkKind::ASSERTION|ChunkKind::RELATION|ChunkKind::MECHANISM|ChunkKind::AUTHORITY|ChunkKind::CLOSURE){
                return Err("E_PERMISSION: caller cannot forge container indexes or manifests".into());
            }
            let data=source_chunk(descriptor,limits)?;let reference=writer.put_chunk(chunk_kind,&data,Codec::Raw)?;
            if descriptor.get("expectedDigest").is_some_and(|v|v!=reference.digest.to_string()){return Err("E_INTEGRITY: native digest mismatch".into());}
        }
        let mut records=BTreeMap::<String,(String,Value,Digest)>::new();
        for table in ["objects","assertions","relations","mechanisms"]{
            let values=q["records"][table].as_object().ok_or("E_TYPE: required four native record tables")?;
            let mut index=MerkleMap{root:manifest.semantic_roots.get(table).copied()};
            for (id,record) in values{
                if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native record construction".into());}
                let semantic=SemanticId::from_str(id)?;
                if semantic.namespace!=namespace||record["id"]!=*id||record["type"].as_str().is_none_or(str::is_empty)||record.get("payload").is_none(){
                    return Err("E_TYPE: native record identity/type/payload".into());
                }
                let expected_kind=match table{"objects"=>"Object","assertions"=>"Assertion","relations"=>"Relation",_=>"Mechanism"};
                if record["kind"]!=expected_kind{return Err("E_TYPE: semantic foundation kind".into());}
                for(other,root)in &manifest.semantic_roots{
                    if other!=table&&(MerkleMap{root:Some(*root)}).get(&writer,&semantic.key())?.is_some(){
                        return Err("E_IDENTITY: update changes an existing semantic foundation kind".into());
                    }
                }
                let bytes=cbor::encode(&native_value(record)?,Default::default())?;let hash=writer.put(table_kind(table)?,&bytes)?;
                index=index.insert(&mut writer,&semantic.key(),hash)?;
                if records.insert(id.clone(),(table.into(),record.clone(),hash)).is_some(){return Err("E_ID: ID occurs in multiple semantic tables".into());}
            }
            if let Some(root)=index.root{manifest.semantic_roots.insert(table.into(),root);}
        }
        // Retained records can be referenced by an update without copying or
        // degrading their original canonical representation.
        let mut lookup=|id:&str|->Result<(String,Value,Digest)>{
            if let Some(r)=records.get(id){return Ok(r.clone());}
            stored_record(&writer,&manifest,id)
        };
        let export_specs=q["exports"].as_object().ok_or("E_INCOMPLETE: native exports")?;
        let mut pending_exports=Vec::new();
        for(name,descriptor)in export_specs{
            let object=SemanticId::from_str(operative::field(descriptor,"object")?)?;
            if object.namespace!=namespace{return Err("E_AUTHORITY: foreign export".into());}
            let mut pending=BTreeSet::from([object.to_string()]);let mut seen=BTreeSet::new();let mut edges=BTreeMap::new();
            if let Some(roots)=descriptor["closureRoots"].as_array(){for root in roots{
                if let Some(id)=root["id"].as_str(){pending.insert(id.to_owned());}
                else{let reference=ChunkRef::from_value(&native_value(root)?)?;reference.verify(&writer.get(reference.digest)?)?;edges.insert(reference.digest,reference);}
            }}
            while let Some(id)=pending.pop_first(){
                if !seen.insert(id.clone()){continue;}
                if seen.len()>1_000_000{return Err("E_LIMIT: semantic closure extent".into());}
                let semantic=SemanticId::from_str(&id)?;if semantic.namespace!=namespace{continue;}
                let(table,value,hash)=lookup(&id)?;let chunk=writer.get(hash)?;if chunk.kind!=table_kind(&table)?{return Err("E_INTEGRITY: semantic closure kind".into());}
                edges.insert(hash,ChunkRef::from_chunk(&chunk));semantic_references(&value,&mut pending);
            }
            pending_exports.push((name.clone(),object,descriptor.clone(),edges.into_values().collect::<Vec<_>>()));
        }
        drop(lookup);
        for(name,object,descriptor,edges)in pending_exports{
            let contract=if let Some(hash)=descriptor["contract"].as_str(){Digest::from_str(hash)?}else{
                let contract:operative::contracts::Contract=serde_json::from_value(descriptor["contract"].clone())?;
                writer.put(ChunkKind::NATIVE,&cbor::encode(&native_value(&serde_json::to_value(contract)?)?,Default::default())?)?
            };
            writer.get(contract)?;
            let closure=if let Some(hash)=descriptor["closure"].as_str(){Digest::from_str(hash)?}else{
                let closure=Closure{operation:name.clone(),roots:edges.into_iter().map(|target|Edge{target,class:DependencyClass::Operative,scope:name.clone()}).collect()};
                writer.put(ChunkKind::CLOSURE,&closure.bytes()?)?
            };
            manifest.exports.insert(name,Export{object,contract,closure,policy:native_value(&descriptor["policy"])?});
        }
        manifest.owned_roots.extend(roots(&q["ownedRoots"])?);manifest.evidence_roots.extend(roots(&q["evidenceRoots"])?);
        manifest.validation_receipts.extend(roots(&q["validationReceipts"])?);
        if let Some(dependencies)=q["dependencies"].as_array(){
            manifest.dependencies=dependencies.iter().map(|d|Ok(DependencyPin{namespace:operative::field(d,"namespace")?.parse()?,revision:operative::field(d,"revision")?.parse()?,
                manifest_chunk:operative::field(d,"manifestChunk")?.parse()?,class:DependencyClass::from_code(d["class"].as_u64().ok_or("E_TYPE: dependency class")?)?,policy:native_value(&d["policy"])?})).collect::<Result<_>>()?;
        }
        if q.get("discovery").is_some(){manifest.discovery=native_value(&q["discovery"])?;}
        let export=manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: native profile export")?;
        // An update can submit only changed records. Admission still sees the
        // complete resulting profile closure, including unchanged native
        // resources and mechanisms retained in the persistent semantic maps.
        let mut pending=BTreeSet::from([export.object.to_string()]);let mut seen=BTreeSet::new();let mut admission_bytes=0usize;
        while let Some(id)=pending.pop_first(){
            if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native profile admission".into());}
            if !seen.insert(id.clone()){continue;}
            if seen.len()>1_000_000{return Err("E_LIMIT: profile semantic closure".into());}
            if SemanticId::from_str(&id)?.namespace!=namespace{continue;}
            if !records.contains_key(&id){let record=stored_record(&writer,&manifest,&id)?;
                admission_bytes=admission_bytes.checked_add(writer.get(record.2)?.bytes.len()).filter(|n|*n<=512<<20).ok_or("E_LIMIT: retained profile admission bytes")?;
                records.insert(id.clone(),record);
            }
            semantic_references(&records.get(&id).ok_or("E_INCOMPLETE: profile record")?.1,&mut pending);
        }
        let (_,root,_)=records.get(&export.object.to_string()).ok_or("E_INCOMPLETE: constructed profile root")?;
        let body=&root["payload"];
        let mut snapshot=json!({"profile":profile.to_string(),"namespace":namespace.to_string(),"revision":expected.map(|x|x.to_string()).unwrap_or_default(),
            "content":body["content"],"data":body["data"],"operations":body["operations"],"objects":{},"assertions":{},"relations":[],"mechanisms":{},"resources":{}});
        if let Some(data)=body["data"].as_object(){for(key,value)in data{if snapshot.get(key).is_none(){snapshot[key]=value.clone();}}}
        for(id,(table,record,_))in &records{
            if table=="relations"{snapshot[table].as_array_mut().ok_or("E_INTERNAL")?.push(record.clone());}
            else{snapshot[table][id]=record.clone();}
            if record["payload"]["chunks"].is_array()&&record["payload"]["size"].is_u64(){snapshot["resources"][id]=record["payload"].clone();}
        }
        let admission=crate::derivatives::validate(&snapshot,&json!({"method":"derivativeValidate"}))?;
        if admission["state"]!="structurally-admissible"{return Err(format!("E_INCOMPLETE: native profile {}",admission).into());}
        // Closure verification here checks real materialized bytes. It does
        // not assert production competence or substitute empirical release.
        let epoch=q["authorityEpoch"].as_u64().unwrap_or_else(||existing.as_ref().and_then(|r|r.manifest().signatures.iter().map(|s|s.scope.epoch).max()).unwrap_or(0));
        let signed=SignedManifest::sign(manifest,AuthorityScope::publication(namespace,epoch),&key)?;trust.authorize(&signed)?;
        neutral::closure::plan(&writer,&signed.manifest.required_roots(true),Default::default(),cancel)?;
        let revision=signed.manifest.digest()?;
        let object=signed.manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: native profile export")?.object.to_string();
        let manifest_chunk=signed.chunk_digest()?.to_string();
        writer.commit(signed,|m|trust.authorize(m),cancel)?;
        Ok(json!({"path":path,"namespace":namespace.to_string(),"revision":revision.to_string(),"profile":profile.to_string(),
            "object":object,"manifestChunk":manifest_chunk,
            "nativeProfileValid":true,"closureVerified":true,"profileAdmission":admission,
            "empiricalReleaseVerified":false,"implementationComplete":false}))
    })();
    drop(writer);
    match outcome{
        Ok(result)=>{
            if let Some(staging)=&staging{
                // hard_link is atomic create-only, so a concurrent destination
                // creator cannot be overwritten by this publication.
                if let Err(error)=std::fs::hard_link(staging,path){let _=std::fs::remove_file(staging);return Err(error.into());}
                std::fs::remove_file(staging)?;
                #[cfg(unix)] std::fs::File::open(path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?.sync_all()?;
            }Ok(result)
        }
        Err(error)=>{if let Some(staging)=staging{let _=std::fs::remove_file(staging);}Err(error)}
    }
}

fn file_hash(path:&Path,maximum:u64,cancel:&AtomicBool)->Result<(String,u64)>{
    let mut file=std::fs::File::open(path)?;let mut digest=Sha256::new();let mut total=0u64;let mut block=[0u8;65536];
    loop{
        if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: candidate byte verification".into());}
        let count=file.read(&mut block)?;if count==0{break;}
        total=total.checked_add(count as u64).filter(|n|*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: candidate byte grant")?;
        digest.update(&block[..count]);
    }Ok((format!("{:x}",digest.finalize()),total))
}
/// Stage a complete actual file before independent execution/quality review.
/// This function does not move the final target or claim empirical acceptance.
pub fn stage_candidate(q:&Value,cancel:&AtomicBool)->Result<Value>{
    if q["construct"]!=true||q["edit"]!=true{return Err("E_PERMISSION: host candidate construction grant".into());}
    let staging=Path::new(operative::field(q,"stagingPath")?);let target=Path::new(operative::field(q,"path")?);
    if staging==target||staging.exists(){return Err("E_CONFLICT: candidate staging must be a separate unused destination".into());}
    let trust=trust(q)?;
    if let Some(expected)=q["expectedRevision"].as_str(){
        let base=Path::new(operative::field(q,"baseFile")?);
        let reader=Reader::open_revision(base,ReadLimits::default(),expected.parse()?,|m|trust.authorize(m))?;
        if reader.manifest().manifest.namespace.to_string()!=operative::field(q,"namespace")?{return Err("E_AUTHORITY: candidate baseline namespace".into());}
        Writer::materialize(&reader,staging,ReadLimits::default(),true,|m|trust.authorize(m),cancel)?;
    }
    let mut request=q.clone();request["path"]=json!(staging);
    let mut result=construct(&request,cancel)?;
    let maximum=q["maximumCandidateBytes"].as_u64().unwrap_or(ReadLimits::default().closure_bytes);
    let(hash,bytes)=file_hash(staging,maximum,cancel)?;
    result["candidateFile"]=json!(staging);result["candidateSha256"]=json!(hash);result["candidateBytes"]=json!(bytes);
    result["targetPath"]=json!(target);result["state"]=json!("private_unpublished_candidate");result["published"]=json!(false);
    Ok(result)
}
/// Publish exactly the independently inspected bytes under a stable target
/// lock. The private candidate is retained for its review/evidence lineage.
pub fn publish_candidate(q:&Value,cancel:&AtomicBool)->Result<Value>{
    use std::io::Write;use fs2::FileExt;
    if q["construct"]!=true||q["edit"]!=true||q["publicationGrant"]!=true{return Err("E_PERMISSION: host candidate publication capability".into());}
    let source=Path::new(operative::field(q,"candidateFile")?);let target=Path::new(operative::field(q,"path")?);
    if source==target{return Err("E_TYPE: candidate and publication target must be separate".into());}
    let namespace=NamespaceId::from_str(operative::field(q,"namespace")?)?;
    let revision=Digest::from_str(operative::field(q,"revision")?)?;let trust=trust(q)?;
    let mut candidate=std::fs::OpenOptions::new().read(true).open(source)?;
    FileExt::try_lock_shared(&candidate)?;
    let reader=Reader::open(source,ReadLimits::default(),|m|trust.authorize(m))?;
    if reader.revision()!=revision||reader.manifest().manifest.namespace!=namespace||q["manifestChunk"]!=reader.manifest().chunk_digest()?.to_string(){
        return Err("E_STALE: reviewed candidate file identity changed".into());
    }
    reader.verify_closure(true,cancel)?;
    let parent=target.parent().filter(|path|!path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let filename=target.file_name().ok_or("E_PATH: final file name")?;
    let mut lock_name=filename.to_os_string();lock_name.push(".publication.lock");
    let lock=std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(parent.join(lock_name))?;
    FileExt::try_lock_exclusive(&lock)?;
    let expected=q["expectedRevision"].as_str().map(Digest::from_str).transpose()?;
    let target_lock=match std::fs::symlink_metadata(target){
        Ok(metadata)=>{
            if !metadata.file_type().is_file(){return Err("E_PATH: publication target must be an ordinary file".into());}
            let file=std::fs::OpenOptions::new().read(true).write(true).open(target)?;FileExt::try_lock_exclusive(&file)?;Some(file)
        }
        Err(error)if error.kind()==std::io::ErrorKind::NotFound=>None,
        Err(error)=>return Err(error.into()),
    };
    let existing=match std::fs::metadata(target){
        Ok(_)=>Some(Reader::open(target,ReadLimits::default(),|m|trust.authorize(m))?),
        Err(error)if error.kind()==std::io::ErrorKind::NotFound=>None,
        Err(error)=>return Err(error.into()),
    };
    match (expected,&existing){
        (None,None)=>{},
        (Some(old),Some(existing))if existing.revision()==old&&existing.manifest().manifest.namespace==namespace=>{
            if !reader.manifest().manifest.parents.contains(&old){return Err("E_CONFLICT: candidate does not extend expected published parent".into());}
            if reader.manifest().manifest.profile!=existing.manifest().manifest.profile||reader.manifest().manifest.genesis!=existing.manifest().manifest.genesis{
                return Err("E_AUTHORITY: candidate changes independent identity or derivative".into());
            }
        }
        _=>return Err("E_CONFLICT: target changed before candidate publication".into()),
    }
    let mut staged=tempfile::NamedTempFile::new_in(parent)?;let mut hash=Sha256::new();let mut block=[0u8;65536];let mut bytes=0u64;
    let maximum=q["maximumCandidateBytes"].as_u64().unwrap_or(ReadLimits::default().closure_bytes);
    loop{
        if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: candidate publication".into());}
        let count=candidate.read(&mut block)?;if count==0{break;}
        bytes=bytes.checked_add(count as u64).filter(|n|*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: candidate publication bytes")?;
        staged.write_all(&block[..count])?;hash.update(&block[..count]);
    }
    let digest=format!("{:x}",hash.finalize());
    if digest!=operative::field(q,"candidateSha256")?{return Err("E_INTEGRITY: independently reviewed candidate bytes changed".into());}
    staged.as_file().sync_all()?;
    if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: candidate publication promotion revoked".into());}
    trust.authorize(reader.manifest())?;
    if existing.is_some(){
        let (file,temporary)=staged.keep()?;drop(file);let outcome=operative::durable::replace(&temporary,target);
        if outcome.is_err(){let _=std::fs::remove_file(&temporary);}outcome?;
    }else{staged.persist_noclobber(target)?;operative::durable::sync_directory(parent)?;}
    drop(target_lock);
    let object=reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: candidate profile")?.object.to_string();
    Ok(json!({"path":target,"namespace":namespace.to_string(),"revision":revision.to_string(),"object":object,
        "manifestChunk":reader.manifest().chunk_digest()?.to_string(),"sha256":digest,"bytes":bytes,"published":true,
        "byteIdenticalToReviewedCandidate":true,"empiricalReleaseVerified":false,"review":q["review"]}))
}
