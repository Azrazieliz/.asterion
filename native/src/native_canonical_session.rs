//! Indexed canonical owner actions through the existing native session.
//! The file's acquired resolver prepares exact semantics; the host retains
//! signing authority. No secret, raw path or write capability enters a callable
//! file mechanism. Allocation, records, aliases and counters share one head CAS.
use super::*;
use std::cell::RefCell;

impl NativeSession{
    pub(super) fn maintain_canonical(&mut self,context:&operative::conversation::Context,
        namespace:&str,expected:&str,action:&Value,budget:&mut Budget<'_>)->Result<Value>{
        if !self.edit||self.output_only||self.signing.is_none()||namespace!=self.source.namespace()||
            expected!=self.source.revision()||self.source.reader.manifest().manifest.profile!=Some(Profile::Knowledge(7))||
            action["contextId"]!=context.fingerprint()?||action["intent"]!=context.utterance||
            !matches!(action["operation"].as_str(),Some("add"|"update"|"retire")){
            return Err("E_PERMISSION: exact captured owner canonical maintenance authority".into());
        }
        let prior_memory=budget.limits.memory_bytes;
        let result=self.maintain_canonical_inner(expected,action,budget);
        budget.limits.memory_bytes=prior_memory;result
    }

    fn maintain_canonical_inner(&mut self,expected:&str,action:&Value,budget:&mut Budget<'_>)->Result<Value>{
        let cancel=budget.cancellation();let namespace=self.source.reader.manifest().manifest.namespace;
        if let Some(publication)=&self.publication{
            if operative::transactions::Journal::open_readonly(&publication.journal)?.current_bounded(budget)?!=publication.vector{
                return Err("E_CONFLICT: canonical common publication vector moved".into());
            }
        }
        let object=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual K07 export")?.object;
        let root=self.source.record("objects",&object.to_string(),budget)?.ok_or("E_INCOMPLETE: actual K07 profile")?;
        let root_memory=crate::native_program::value_bytes(&root,budget.limits.memory_bytes,0)?;
        let _root=self.reserve_external(root_memory)?;
        let available=self.available_memory()?;
        budget.limits.memory_bytes=budget.limits.memory_bytes.checked_sub(root_memory).map(|memory|memory.min(available))
            .filter(|memory|*memory>=8<<20).ok_or("E_RESOURCE_EXHAUSTED: canonical owner state and writer")?;
        let limits=edit::read_limits(budget.limits.memory_bytes/2)?;
        let storage_revision=if self.publication.is_some(){Some(memory::open_reader(&self.path,None,false,&self.trust,0,budget)?.revision())}else{None};
        let maximum=budget.limits.read_bytes.saturating_sub(budget.read_bytes)
            .min(budget.limits.work.saturating_sub(budget.work).saturating_sub(1).saturating_mul(64));
        let writer_ceiling=(limits.directory_entries as u64).checked_mul(512).and_then(|bytes|bytes.checked_add(65536)).ok_or("E_LIMIT: canonical writer directory")?;
        let writer_memory=self.reserve_external(writer_ceiling)?;
        let(mut writer,reads)=if let Some(storage)=storage_revision{
            Writer::append_branch_bounded(&self.path,limits,storage,expected.parse()?,|m|self.trust.authorize(m),maximum,cancel)?
        }else{Writer::append_bounded(&self.path,limits,expected.parse()?,|m|self.trust.authorize(m),maximum,cancel)?};
        budget.charge(reads.div_ceil(64)+1,reads)?;
        writer.inherit_semantic_admission(&self.source.reader)?;
        budget.limits.memory_bytes=budget.limits.memory_bytes.checked_sub(writer_ceiling).filter(|bytes|*bytes>=1<<20)
            .ok_or("E_RESOURCE_EXHAUSTED: canonical writer and live index state")?;
        let maintenance=crate::canonical_catalog::maintain(&mut writer,&root,action,namespace,budget)?;
        let (next_root,mut records,evidence,receipt)=match maintenance{
            crate::canonical_series::Maintenance::Unchanged(mut result)=>{
                result["revision"]=json!(expected);result["published"]=json!(false);result["budget"]=budget.receipt();return Ok(result);
            }
            crate::canonical_series::Maintenance::Changed{root,records,evidence,receipt}=>(root,records,evidence,receipt),
        };
        if records.contains_key(&object.to_string())||next_root["id"]!=object.to_string()||next_root["type"]!=root["type"]{
            return Err("E_IDENTITY: canonical entity cannot replace its owning profile".into());
        }
        records.insert(object.to_string(),next_root);
        let retained=records.values().try_fold(4096u64,|sum,record|->Result<u64>{
            sum.checked_add(crate::native_program::value_bytes(record,budget.limits.memory_bytes,0)?+512)
                .filter(|bytes|*bytes<=budget.limits.memory_bytes/3).ok_or_else(||"E_RESOURCE_EXHAUSTED: canonical retained publication records".into())})?;
        let _records=self.reserve_external(retained)?;budget.limits.memory_bytes=budget.limits.memory_bytes.checked_sub(retained).ok_or("E_RESOURCE_EXHAUSTED: canonical record encoding")?;
        let mut manifest=self.source.reader.manifest().manifest.clone();manifest.parents=vec![expected.parse()?];manifest.validation_receipts.clear();manifest.evidence_roots.extend(evidence);
        let mut writes=BTreeSet::new();let mut replacements=BTreeMap::new();
        let mut store=crate::canonical_series::Store{writer:&mut writer,budget:RefCell::new(budget)};
        let mut objects=MerkleMap{root:manifest.semantic_roots.get("objects").copied()};
        let previous_profile=objects.get(&store,&object.key())?.ok_or("E_INTEGRITY: canonical prior profile root")?;
        for(id,record)in &records{
            store.budget.borrow().check()?;let semantic:SemanticId=id.parse()?;
            if semantic.namespace!=namespace||record["id"]!=*id||record["kind"]!="Object"{
                return Err("E_IDENTITY: canonical native record ownership".into());
            }
            for(table,root)in &manifest.semantic_roots{
                if table!="objects"&&(MerkleMap{root:Some(*root)}).get(&store,&semantic.key())?.is_some(){
                    return Err("E_IDENTITY: canonical object collides with another semantic foundation".into());
                }
            }
            let old=objects.get(&store,&semantic.key())?;
            if let Some(hash)=old{
                let chunk=store.get(hash)?;
                let prior=decode_projection(&chunk.bytes,store.budget.borrow().limits.memory_bytes/2)?;
                crate::canonical_catalog::preserve_semantic_identity(Some(&prior),record)?;
            }
            let size=crate::native_program::value_bytes(record,store.budget.borrow().limits.memory_bytes,0)?;
            if size.checked_mul(4).is_none_or(|bytes|bytes>store.budget.borrow().limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: canonical record encoding workspace".into());}
            store.budget.borrow_mut().charge(size.div_ceil(16)+1,0)?;
            let bytes=cbor::encode(&native_value(record)?,Default::default())?;let hash=store.put(ChunkKind::OBJECT,&bytes)?;
            if let Some(old)=old{replacements.insert(old,ChunkRef{digest:hash,kind:ChunkKind::OBJECT,raw_bytes:bytes.len()as u64});}
            objects=objects.insert(&mut store,&semantic.key(),hash)?;writes.insert(id.clone());
        }
        manifest.semantic_roots.insert("objects".into(),objects.root.ok_or("E_INTEGRITY: canonical objects root")?);
        crate::canonical_catalog::refresh_changed_closures(&mut store,&mut manifest,&replacements,previous_profile)?;drop(store);
        let epoch=self.source.reader.manifest().signatures.iter().map(|signature|signature.scope.epoch).max().unwrap_or(0);
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: retained owner signing capability")?;
        let signed=SignedManifest::sign(manifest,AuthorityScope::publication(namespace,epoch),key)?;self.trust.authorize(&signed)?;
        let revision=signed.manifest.digest()?;
        let admission=json!({"protocol":"asterion.canonical-maintenance/1","namespace":namespace.to_string(),"baseline":expected,"candidate":revision.to_string(),
            "actionDigest":operative::digest("canonical-owner-action",action)?,"writes":writes,"canonicalReceipt":receipt,
            "identityChecks":"external-and-internal","referentialIntegrityChecked":true,"publication":"guarded-native-head","empiricalReleaseVerified":false});
        let joint_candidate=self.publication.as_ref().filter(|state|state.coherence.is_some()).map(|publication|{
            let common=publication.coherence.as_ref().unwrap_or(&Value::Null);
            let roots=signed.manifest.required_roots(true).into_iter().map(|root|root.to_string()).collect::<BTreeSet<_>>();
            json!({"status":"awaiting-joint-publication","namespace":namespace.to_string(),"revision":expected,"candidateRevision":revision.to_string(),"published":false,
                "canonicalMaintenance":receipt,"canonicalAdmission":admission,
                "answer":{"text":"The canonical change is retained with its exact allocation and indexes; the common publication decision is required."},
                "proposalFragment":{"parent":publication.vector,"heads":{(namespace.to_string()):revision.to_string()},"writes":{(namespace.to_string()):writes},
                    "retention_roots":roots,"coordinator":common["coordinator"],"baselineCommonDecision":common["commonDecisionDigest"],
                    "baselineHeads":common["heads"],"participant":publication.participant,"canonicalMaintenanceAdmission":admission}})
        });
        budget.charge(writer.directory_resident_bytes()?.checked_mul(4).and_then(|work|work.checked_add(65536)).ok_or("E_LIMIT: canonical locator publication work")?,0)?;
        let checking_memory=budget.limits.memory_bytes;
        writer.commit_checked(signed,|m|self.trust.authorize(m),cancel,|reference|{
            budget.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(checking_memory/2)
        })?;drop(writer);drop(writer_memory);
        if let Some(candidate)=joint_candidate{budget.output(&candidate)?;return Ok(candidate);}
        if let Some(publication)=&mut self.publication{
            let mut files=self.dependency_paths.clone();files.insert(namespace.to_string(),self.path.clone());
            publication.vector=crate::native_transactions::publish_local_bounded(&operative::transactions::Journal::open(&publication.journal)?,
                &publication.participant,publication.vector.clone(),&namespace.to_string(),&revision.to_string(),files,self.trust.as_ref().clone(),key,writes,budget)?;
        }
        self.pinned_sources.insert((namespace.to_string(),expected.to_owned()),self.source.reader.clone());
        let opened=match memory::open_reader(&self.path,Some(&revision.to_string()),false,&self.trust,0,budget){
            Ok(opened)=>opened,
            Err(error)=>return Ok(json!({"status":"committed","namespace":namespace.to_string(),"revision":revision.to_string(),"published":true,
                "canonicalMaintenance":receipt,"canonicalAdmission":admission,"sessionState":"reopen-required","inspectionError":error.to_string(),
                "answer":{"text":"The canonical change is committed. A fresh session is required to inspect its new revision."}})),
        };
        opened.inherit_semantic_admission(&self.source.reader)?;
        if opened.resident_bytes()?.checked_add(self.resident_bytes()?).and_then(|bytes|bytes.checked_add(self.external_memory.load(Ordering::Acquire)))
            .is_none_or(|bytes|bytes>self.host_limits.memory_bytes){
            return Ok(json!({"status":"committed","namespace":namespace.to_string(),"revision":revision.to_string(),"published":true,
                "canonicalMaintenance":receipt,"canonicalAdmission":admission,"sessionState":"reopen-required",
                "answer":{"text":"The canonical change is committed. Reopen this bounded session to inspect its new revision."}}));
        }
        self.source=PackageSnapshot::new(Arc::new(opened));
        self.scene_cache=Default::default();self.media_cache=Default::default();self.view_state["selected"]=Value::Null;
        self.resolved.clear();self.staged.clear();self.continuations.lock().map_err(|_|"E_INTERNAL: canonical continuation invalidation")?.clear();
        self.leases.lock().map_err(|_|"E_INTERNAL: canonical lease invalidation")?.invalidate_handles()?;
        let result=json!({"status":"committed","namespace":namespace.to_string(),"revision":revision.to_string(),"published":true,
            "canonicalMaintenance":receipt,"canonicalAdmission":admission,"budget":budget.receipt(),
            "answer":{"text":format!("{} {}: {}",receipt["state"].as_str().unwrap_or("Updated"),receipt["canonicalId"].as_str().unwrap_or(""),action["intent"].as_str().unwrap_or(""))}});
        budget.output(&result)?;Ok(result)
    }
}
