//! Host registration of a real, independently owned constructed file.
//! Opening, closure inspection, authority checks and retained view admission
//! share the requesting invocation's meter. No source mechanism can enter
//! this owner boundary, and registration itself never publishes a revision.
use super::*;
use ed25519_dalek::Signer;

pub(super) fn trust_bytes(trust:&TrustedKeys)->Result<u64>{
    let entries=trust.keys.values().try_fold(0u64,|sum,keys|sum.checked_add(keys.len()as u64)
        .ok_or("E_LIMIT: registration trust keys"))?;
    (trust.keys.len()as u64).checked_mul(256)
        .and_then(|bytes|entries.checked_mul(128).and_then(|keys|bytes.checked_add(keys)))
        .and_then(|bytes|bytes.checked_add((trust.revoked.len()as u64).checked_mul(128)?))
        .and_then(|bytes|bytes.checked_add((trust.minimum_epoch.len()as u64).checked_mul(192)?))
        .and_then(|bytes|bytes.checked_add(4096)).ok_or_else(||"E_LIMIT: registration trust retention".into())
}

/// Derive disposable recognition postings only from the actual K01 identity
/// and exact signed K07 vocabulary. An asserted artwork tag is not intrinsic
/// appearance, and absent K01 assertions are not negative evidence.
pub(super) fn derive_character_attributes(character:&Value,taxonomy:&Value,reference:&Value,budget:&mut Budget<'_>)->Result<Value>{
    let identity=&character["identity"];
    let Some(value)=identity.get("taxonomyIds") else{return Ok(json!({}));};
    if value.is_null(){return Ok(json!({}));}
    let ids=value.as_array().filter(|items|items.len()<=1024).ok_or("E_RESOURCE: bounded signed K01 identity taxonomy IDs")?;
    let mut by_family=BTreeMap::<String,BTreeSet<String>>::new();
    for item in ids{
        budget.charge(1,0)?;
        let id=item.as_str().or_else(||item["id"].as_str()).ok_or("E_TYPE: signed K01 identity taxonomy ID")?;
        if id.len()>1024||id.is_empty(){return Err("E_ID: signed K01 identity taxonomy ID extent".into());}
        // The identity card may list its own CH and SE references alongside
        // terms. A registry reference is not an appearance attribute.
        if id==identity["canonicalForm"].as_str().unwrap_or("")||id.starts_with("SE"){continue;}
        let term=taxonomy["terms"].get(id).ok_or("E_RELATION: K01 identity references an unknown K07 taxonomy ID")?;
        let family=operative::field(term,"family")?;
        match taxonomy["families"][family]["scope"].as_str(){
            Some("image")=>continue,
            Some("subject")=>{},
            _=>return Err("E_SCOPE: signed K07 term has no admitted taxonomy family scope".into()),
        }
        if term["lifecycle"]=="retired"{continue;}
        let group=by_family.entry(family.to_owned()).or_default();
        group.insert(id.to_owned());
        if group.len()>128{return Err("E_RESOURCE: bounded K01 identity terms per family".into());}
    }
    let proof=operative::digest("k01-derived-recognition-postings/v1",&json!({
        "character":reference,"identity":identity["canonicalForm"]}))?;
    Ok(Value::Object(by_family.into_iter().map(|(family,values)|
        (family,json!({"status":"known","values":values,"evidence":[proof]}))).collect()))
}

impl NativeSession{
    /// A canonical association is a reference to a real, independently signed
    /// K01 revision, not a path, label or unverifiable candidate claim.
    pub(super) fn verify_canonical_character_change(&self,prior:Option<&Value>,record:&Value,budget:&mut Budget<'_>)->Result<()>{
        if record["type"]!="taxonomy:candidate"||record["payload"]["canonicalNamespace"]!="CH"{return Ok(());}
        let payload=&record["payload"];
        let attributes_changed=prior.map(|old|&old["payload"]["attributes"])!=Some(&payload["attributes"]);
        if !attributes_changed&&!crate::canonical_catalog::changed_character_reference(prior,record){return Ok(());}
        let target=&payload["character"];
        let profile=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual K07 export")?.object;
        let root=self.source.record("objects",&profile.to_string(),budget)?.ok_or("E_INCOMPLETE: actual K07 profile")?;
        crate::canonical_catalog::require_local_association_authority(&root["payload"]["data"]["taxonomy"])?;
        if target.is_null(){
            if payload["associationStatus"]=="associated"{return Err("E_EVIDENCE: missing native Character cannot be associated".into());}
            if !payload["attributes"].as_object().is_some_and(|fields|fields.is_empty()){
                return Err("E_EVIDENCE: an identity-only Character has no derived recognition postings".into());
            }
            return Ok(());
        }
        let namespace=operative::field(target,"namespace")?;
        let revision=operative::field(target,"revision")?;
        let object=operative::field(target,"object")?;
        if namespace==self.source.namespace(){return Err("E_AUTHORITY: native Character must have an independent owner".into());}
        let source=self.source_at(namespace,revision)?;
        if source.manifest().manifest.profile!=Some(Profile::Knowledge(1))||
            source.manifest().manifest.exports.get("asterion.profile").map(|export|export.object.to_string()).as_deref()!=Some(object)||
            target["manifestChunk"]!=source.manifest().chunk_digest()?.to_string(){
            return Err("E_IDENTITY: association does not identify an actual signed K01 profile revision".into());
        }
        crate::native_storage::authorize(source.manifest(),&self.trust,budget)?;
        let character=PackageSnapshot::new(source).record("objects",object,budget)?.ok_or("E_INCOMPLETE: actual native Character profile")?;
        let character=&character["payload"]["data"]["character"];
        if character["identity"]["canonicalForm"]!=payload["identity"]{
            return Err("E_IDENTITY: independent native Character and canonical CH identity disagree".into());
        }
        let derived=derive_character_attributes(character,&root["payload"]["data"]["taxonomy"],target,budget)?;
        if payload["attributes"]!=derived{return Err("E_EVIDENCE: canonical Character postings must match the signed K01 identity exactly".into());}
        Ok(())
    }
    pub(super) fn register_constructed(&mut self,q:&Value,budget:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if q["registrationGrant"]!=true||q["construct"]!=true||q["edit"]!=true{
            return Err("E_PERMISSION: host construction registration grant".into());
        }
        let namespace=operative::field(q,"namespace")?.to_owned();let revision=operative::field(q,"revision")?.to_owned();
        let owner=NamespaceId::from_str(&namespace)?;Digest::from_str(&revision)?;
        if namespace==self.source.namespace(){return Err("E_AUTHORITY: a constructed registration must retain independent file ownership".into());}
        let path=PathBuf::from(operative::field(q,"path")?);
        let request_memory=crate::native_program::value_bytes(q,budget.limits.memory_bytes,0)?.checked_mul(3)
            .and_then(|bytes|bytes.checked_add(65536)).ok_or("E_LIMIT: registration request retention")?;
        let trust_memory=trust_bytes(&self.trust)?;
        let transient=request_memory.checked_add(trust_memory).filter(|bytes|*bytes<budget.limits.memory_bytes)
            .ok_or("E_RESOURCE_EXHAUSTED: registration authority workspace")?;
        let saved=budget.limits.memory_bytes;
        budget.limits.memory_bytes=saved-transient;
        let opened=(||->Result<NativeSession>{
            let mut options=q.clone();options["compute"]=json!(self.compute);options["revision"]=json!(revision);
            options["observedTime"]=json!(self.now);options["budget"]=serde_json::to_value(&budget.limits)?;
            Self::open_metered(&path,&options,budget)
        })();
        budget.limits.memory_bytes=saved;
        let target=opened?;
        let reader=target.source.reader.clone();
        if reader.manifest().manifest.namespace!=owner||q["manifestChunk"]!=reader.manifest().chunk_digest()?.to_string(){
            return Err("E_STALE: constructed file identity or manifest changed".into());
        }
        let object=reader.manifest().manifest.exports.get("asterion.profile")
            .ok_or("E_INCOMPLETE: target profile export")?.object.to_string();
        // The target's own signed Reader and the registered dependency share
        // one Arc. A second unmetered opening/locator inventory is unnecessary.
        let target_memory=target.resident_bytes()?;
        let occupied=target_memory.checked_add(transient).filter(|bytes|*bytes<saved)
            .ok_or("E_RESOURCE_EXHAUSTED: registered target and closure workspace")?;
        budget.limits.memory_bytes=saved-occupied;
        let observed=target.observe_neutral(&json!({"history":false,"includeOptional":false,"semanticTables":false}),budget,&cancel);
        budget.limits.memory_bytes=saved;
        let observed=observed?;
        if observed["complete"]!=true||observed["closure"]["complete"]!=true{
            return Err("E_INCOMPLETE: constructed target's actual owned closure".into());
        }
        let key=target.signing.as_ref().ok_or("E_AUTHORITY: actual constructed owner key unavailable")?;
        let mut trust=self.trust.as_ref().clone();
        for(namespace,keys)in &target.trust.keys{trust.keys.entry(*namespace).or_default().extend(keys.iter().copied());}
        trust.revoked.extend(target.trust.revoked.iter().copied());
        for(namespace,epoch)in &target.trust.minimum_epoch{let minimum=trust.minimum_epoch.entry(*namespace).or_default();*minimum=(*minimum).max(*epoch);}
        if trust.revoked.contains(&key.verifying_key().to_bytes())||!trust.keys.get(&owner).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes())){
            return Err("E_AUTHORITY: constructed file owner grant".into());
        }
        // Merged authority may raise the epoch or revoke a key accepted by the
        // target's local options. Recheck before adding any source to the host.
        budget.charge(6_400_000u64.checked_mul(reader.manifest().signatures.len()as u64+1).ok_or("E_LIMIT: registration signatures")?,0)?;
        trust.authorize(reader.manifest())?;
        let epoch=trust.minimum_epoch.get(&owner).copied().unwrap_or(0);
        let lease_id=format!("constructed-{}-{}-{}-{}",namespace,revision,epoch,self.now);
        let lease=operative::leases::Lease{id:lease_id.clone(),namespace:namespace.clone(),revision:revision.clone(),caller:self.source.namespace().into(),
            purpose:"inspect the independently constructed file".into(),operations:BTreeSet::from(["query".into()]),
            selectors:vec![operative::leases::Selector{object:"*".into(),path:String::new()}],effects:BTreeSet::new(),
            not_before:self.now,expires:q["registrationExpires"].as_u64().unwrap_or(u64::MAX),cost:q["registrationCost"].as_u64().unwrap_or(u64::MAX),
            retention:BTreeSet::from(["local".into()]),delegate:false,epoch,parent:None,issuer:namespace.clone()};
        lease.check(&namespace,&revision,"query",self.now)?;
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        let proof=json!({"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(fingerprint.as_bytes()).to_bytes())});
        let policy=json!({"title":q["title"],"object":object,"purpose":lease.purpose,"activeLease":lease_id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}});
        let policy_memory=crate::native_program::value_bytes(&policy,saved,0)?.checked_mul(8).and_then(|bytes|bytes.checked_add(65536))
            .ok_or("E_LIMIT: registration policy memory")?;
        let retained=target_memory.checked_add(trust_bytes(&trust)?).and_then(|bytes|bytes.checked_add(policy_memory))
            .and_then(|bytes|bytes.checked_add(path.capacity()as u64+4096)).ok_or("E_LIMIT: registered native view extent")?;
        let available=saved.min(self.available_memory()?);
        if retained.checked_add(request_memory).is_none_or(|bytes|bytes>available){
            return Err("E_RESOURCE_EXHAUSTED: constructed registration retained state".into());
        }
        let mut book=self.leases.lock().map_err(|_|"E_INTERNAL: registration lease book")?;
        let mut clips=self.clips.lock().map_err(|_|"E_INTERNAL: registration clip table")?;
        let generation=book.generation();
        let attached=json!({"attached":true,"namespace":namespace,"revision":revision,"lease":lease.id,"lease_epoch":lease.epoch,"generation":generation,
            "recipient":{"namespace":self.source.namespace(),"revision":self.source.revision()},"receiverUnchanged":true});
        let mut result=json!({"namespace":namespace,"revision":revision,"object":object,"native_type":"asterion.profile","selector":"",
            "lease":lease.id,"lease_epoch":lease.epoch,"generation":generation,"manifestChunk":reader.manifest().chunk_digest()?.to_string(),
            "receiverUnchanged":true,"registration":attached,"hostView":true,"closureObservation":observed["closure"]});
        budget.output(&result)?;budget.check()?;
        // All fallible I/O and allocations are admitted before the capability
        // becomes visible. Existing revocation/usage history is never reset.
        book.admit(lease.clone(),&proof,|body,proof|verify_statement(&trust,&namespace,"lease-authority",body,proof))?;
        book.authorize(&lease.id,self.source.namespace(),"query",self.now)?;
        clips.insert((self.source.namespace().into(),self.source.revision().into(),namespace.clone(),revision.clone()),policy);
        drop(clips);drop(book);
        self.trust=Arc::new(trust);self.dependencies.insert(namespace.clone(),reader.clone());
        self.pinned_sources.insert((namespace.clone(),revision.clone()),reader);
        self.dependency_paths.insert(namespace.clone(),path);self.registered_views.insert(namespace,Box::new(target));
        result["budget"]=budget.receipt();Ok(result)
    }
}

#[cfg(test)]
mod character_recognition_posting_fixtures{
    use super::*;
    #[test]fn only_known_subject_ids_in_signed_character_identity_produce_postings(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(operative::Limits::default(),&cancel);
        let taxonomy=json!({"families":{"HC":{"scope":"subject"},"EX":{"scope":"image"}},
            "terms":{"HC001":{"family":"HC"},"HC002":{"family":"HC","lifecycle":"retired"},"EX001":{"family":"EX"}}});
        let reference=json!({"namespace":"owner","revision":"exact","object":"real","manifestChunk":"manifest"});
        let character=json!({"identity":{"canonicalForm":"CH000001","taxonomyIds":["HC001","HC001","HC002","EX001","SE0001","CH000001"]}});
        let postings=derive_character_attributes(&character,&taxonomy,&reference,&mut b).unwrap();
        assert_eq!(postings["HC"]["status"],"known");assert_eq!(postings["HC"]["values"],json!(["HC001"]));
        assert!(postings.get("EX").is_none());
        assert_eq!(derive_character_attributes(&json!({"identity":{"canonicalForm":"CH000001"}}),&taxonomy,&reference,&mut b).unwrap(),json!({}));
        let unknown=json!({"identity":{"taxonomyIds":["HC999"]}});
        assert!(derive_character_attributes(&unknown,&taxonomy,&reference,&mut b).is_err());
    }
}
