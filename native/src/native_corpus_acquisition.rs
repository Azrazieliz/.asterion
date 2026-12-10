//! Actual E09 topology -> original-source curriculum -> native optimization ->
//! independent full-file construction. This host effect only checkpoints an
//! unaccepted candidate; existing verification/publication remains mandatory.
use super::*;
use crate::owned_training::{AcquisitionContext,SampleBatch};
use super::learning_cycle::Work;

#[path="native_corpus_assets.rs"]mod assets;
#[path="native_nexus_corpus.rs"]mod nexus;

fn summary(state:&Value,b:&mut Budget<'_>)->Result<Value>{
    let mut result=json!({"protocol":"asterion.native-corpus-acquisition/1","job":state["id"],"sourceNamespace":state["owner"],
        "sourceRevision":state["baseline"],"phase":state["phase"],"sequence":state["sequence"],"derivative":state["request"]["derivative"],
        "targetNamespace":state["request"]["namespace"],"progress":state["progress"],"pending":state["pending"],"candidateReady":state["phase"]=="complete",
        "canonicalWrite":false,"accepted":false,"qualityVerified":false,"sealedTruthConsumed":false});
    b.output(&result)?;result["budget"]=b.receipt();Ok(result)
}
fn scoped(reference:&Value,configuration:&Value)->Result<Value>{
    let namespace=operative::field(reference,"namespace")?;NamespaceId::from_str(namespace)?;
    let revision=operative::field(reference,"revision")?;Digest::from_str(revision)?;
    let object=operative::field(reference,"object")?;
    if SemanticId::from_str(object)?.namespace.to_string()!=namespace{return Err("E_AUTHORITY: native corpus source identity scope".into());}
    let key=format!("{namespace}@{revision}/{object}");
    let value=configuration["resourceCapabilities"].get(&key).unwrap_or(reference);
    if value["namespace"]!=namespace||value["revision"]!=revision||value["object"]!=object||value.as_object().is_none_or(|fields|
        fields.keys().any(|key|!matches!(key.as_str(),"namespace"|"revision"|"object"|"lease"|"lease_epoch"|"generation"|"selector"))){
        return Err("E_PERMISSION: current corpus capability may refresh authority only, never its original content pin".into());
    }Ok(value.clone())
}
fn authority_scope(configuration:&Value)->Result<String>{
    // Reissued leases can restore the same immutable corpus after interruption.
    // Scope still binds every source pin, right, limit, destination and purpose;
    // live authorization is checked anew on every actual source access.
    let mut scope=configuration.clone();
    if let Some(fields)=scope.as_object_mut(){fields.remove("nexusRuntimeSources");}
    fn identity(value:&mut Value){if let Some(fields)=value.as_object_mut(){fields.retain(|name,_|matches!(name.as_str(),"namespace"|"revision"|"object"));}}
    if let Some(capabilities)=scope["resourceCapabilities"].as_object_mut(){for value in capabilities.values_mut(){identity(value);}}
    if let Some(corpora)=scope["corpora"].as_object_mut(){for value in corpora.values_mut(){identity(&mut value["resource"]);}}
    operative::digest("native-corpus-acquisition-authority",&scope)
}
fn require_corpus_construction_right(declaration:&Value,now:u64)->Result<()>{
    if declaration["rightsReceipt"].as_str().is_none_or(str::is_empty)||
        declaration["purposes"].as_array().is_none_or(|purposes|!purposes.iter().any(|value|value=="train_owned_candidate"))||
        declaration["notBefore"].as_u64().is_none_or(|time|time>now)||
        declaration["expires"].as_u64().is_none_or(|time|time<=now){
        return Err("E_PERMISSION: actual original corpus construction right is absent or expired".into());
    }
    Ok(())
}
fn current_corpus_time(session:&NativeSession)->Result<u64>{
    Ok(session.now.max(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()))
}
fn expected_window(recipe:&Value,checkpoint:&Value,counts:&BTreeMap<String,u64>)->Result<Vec<(String,u64)>>{
    let stages=recipe["stages"].as_array().ok_or("E_TYPE: actual curriculum stages")?;let mut schedule=Vec::new();let mut total=0u64;let mut cursors=BTreeMap::new();
    for stage in stages{
        let name=operative::field(stage,"name")?;let weight=stage["weight"].as_u64().filter(|n|*n>0).ok_or("E_MODEL: positive curriculum schedule weight")?;
        total=total.checked_add(weight).ok_or("E_LIMIT: curriculum schedule weight")?;schedule.push((total,name));
        let cursor=if checkpoint.is_null(){0}else{checkpoint["cursors"][name].as_u64().ok_or("E_INTEGRITY: exact continued corpus cursor")?};cursors.insert(name,cursor);
    }
    let start=if checkpoint.is_null(){0}else{checkpoint["step"].as_u64().ok_or("E_INTEGRITY: exact acquired step")?};
    let steps=recipe["steps"].as_u64().ok_or("E_MODEL: actual acquisition steps")?;let slice=recipe["stepsPerCheckpoint"].as_u64().ok_or("E_MODEL: actual bounded acquisition slice")?;
    let end=start.saturating_add(slice).min(steps);if start>=end||total==0{return Err("E_STALE: exhausted actual acquisition continuation".into());}
    let mut requested=BTreeSet::new();
    for step in start..end{let name=schedule.iter().find(|(limit,_)|step%total<*limit).ok_or("E_INVARIANT: curriculum stage schedule")?.1;
        let count=*counts.get(name).filter(|n|**n>0).ok_or("E_EVIDENCE: actual pinned corpus stage count")?;let cursor=cursors.get_mut(name).ok_or("E_INVARIANT: stage cursor")?;
        requested.insert((name.to_owned(),*cursor%count));*cursor=cursor.checked_add(1).ok_or("E_LIMIT: continued corpus ordinal")?;
    }Ok(requested.into_iter().collect())
}
// An explicit WorkItem selection may bind the whole immutable sample row,
// or every constituent original/label root. A root of one media member
// alone is not authority for another paired source. Nexus metadata identity
// is allocated once in the signed index, so its exact record digest can be
// determined from that pin before importing original bytes.
fn reference_roots(reference:&Value)->Result<Option<BTreeSet<String>>>{
    if reference.as_object().is_none_or(|m|m.keys().any(|k|!matches!(k.as_str(),"corpus"|"ordinal"|"evidenceRoots"))){
        return Err("E_TYPE: exact acquisition source selection".into());
    }
    if operative::field(reference,"corpus")?.is_empty()||reference["ordinal"].as_u64().is_none(){
        return Err("E_TYPE: exact initial corpus and ordinal".into());
    }
    let Some(raw)=reference.get("evidenceRoots")else{return Ok(None);};
    let rows=raw.as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: nonempty exact WorkItem evidence roots")?;
    let mut roots=BTreeSet::new();
    for row in rows{
        let root=row.as_str().ok_or("E_TYPE: immutable WorkItem evidence root")?;
        Digest::from_str(root)?;
        if !roots.insert(root.to_owned()){return Err("E_CONFLICT: repeated WorkItem evidence root".into());}
    }
    Ok(Some(roots))
}
fn indexed_source_roots(result:&Value,b:&mut Budget<'_>)->Result<BTreeSet<String>>{
    let sample=operative::field(result,"sampleDigest")?;Digest::from_str(sample)?;
    let sources=result["sample"]["sources"].as_object().filter(|m|!m.is_empty()).ok_or("E_EVIDENCE: actual indexed original sources")?;
    let mut roots=BTreeSet::from([sample.to_owned()]);
    for source in sources.values(){
        b.branch()?;
        let root=match source["kind"].as_str(){
            Some("original-media"|"nexus-original")=>operative::field(source,"sha256")?.to_owned(),
            Some("native-record")=>operative::field(source,"digest")?.to_owned(),
            Some("nexus-metadata")=>{
                let id=SemanticId::from_str(operative::field(&source["nativeIdentity"],"metadata")?)?;
                let record=super::input::metadata_record(id,&source["pin"])?;
                let extent=crate::native_program::value_bytes(&record,b.limits.memory_bytes,0)?;
                b.charge(extent.checked_mul(2).ok_or("E_LIMIT: paired Nexus metadata pin")?,0)?;
                operative::digest("native-acquisition-native-record",&record)?
            },_=>return Err("E_EVIDENCE: indexed source has no actual original/record identity".into())
        };
        Digest::from_str(&root)?;roots.insert(root);
    }Ok(roots)
}
fn selected_source_roots(reference:&Value,result:&Value,b:&mut Budget<'_>)->Result<BTreeSet<String>>{
    let actual=indexed_source_roots(result,b)?;
    if let Some(requested)=reference_roots(reference)?{
        let sample=operative::field(result,"sampleDigest")?;
        if !requested.is_subset(&actual)||(!requested.contains(sample)&&actual.iter().any(|root|root!=sample&&!requested.contains(root))){
            return Err("E_EVIDENCE: actual selected corpus row or paired source escapes the frozen WorkItem evidence roots".into());
        }
    }
    Ok(actual)
}

fn select(value:&Value,observed:&Value,b:&mut Budget<'_>,depth:u32)->Result<Value>{
    b.charge(1,0)?;if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: acquisition selection binding depth".into());}
    if let Some(fields)=value.as_object(){
        if fields.len()==1&&fields.contains_key("$observed"){
            let actual=observed.pointer(operative::field(value,"$observed")?).ok_or("E_EVIDENCE: actual source selection value absent")?;
            let size=crate::native_program::value_bytes(actual,b.limits.memory_bytes,0)?;if size>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: actual selected source value".into());}
            b.charge(size.div_ceil(16)+1,0)?;return Ok(actual.clone());
        }
        return Ok(Value::Object(fields.iter().map(|(key,value)|Ok((key.clone(),select(value,observed,b,depth+1)?))).collect::<Result<_>>()?));
    }
    if let Some(values)=value.as_array(){return Ok(Value::Array(values.iter().map(|value|select(value,observed,b,depth+1)).collect::<Result<_>>()?));}
    Ok(value.clone())
}

impl NativeSession{
    fn corpus_configuration(&self)->Result<Value>{
        let configuration=self.task_runtime.as_ref().and_then(|runtime|runtime.get("acquisition")).ok_or("E_PERMISSION: native acquisition is a separately granted host effect")?;
        if configuration["executionAuthorized"]!=true||configuration["acquisitionAuthorized"]!=true||configuration["constructionGrant"]!=true||
            !self.compute||!self.edit||self.signing.is_none()||self.output_only||self.source.reader.manifest().manifest.profile.map(|p|p.to_string()).as_deref()!=Some("E09"){
            return Err("E_PERMISSION: independently owned File Creator and future native acquisition/construction authority required".into());
        }
        Ok(configuration.clone())
    }
    fn corpus_profile(&self,b:&mut Budget<'_>)->Result<Value>{
        let id=self.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual E09 profile")?.object.to_string();
        self.source.record("objects",&id,b)?.ok_or_else(||"E_INCOMPLETE: independently owned E09 state".into())
    }
    fn corpus_info(&self,configuration:&Value,name:&str,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        let declaration=configuration["corpora"].get(name).ok_or("E_PERMISSION: actual requested corpus is outside the granted source bank")?;
        require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
        if declaration["kind"]=="nexus-snapshot"{return nexus::info(self,configuration,name,b);}
        let mut query=scoped(&declaration["resource"],configuration)?;query["id"]=query["object"].clone();query["operation"]=json!("acquisitionCorpus");query["mode"]=json!("info");
        let result=self.query_metered(&query,b,cancel.clone())?;
        if result["count"]!=declaration["count"]||result["indexDigest"]!=declaration["indexDigest"]||result["revision"]!=declaration["resource"]["revision"]{
            return Err("E_STALE: actual corpus index differs from its frozen acquisition grant".into());
        }
        Ok(json!({"namespace":result["namespace"],"revision":result["revision"],"object":result["object"],"count":result["count"],"indexDigest":result["indexDigest"]}))
    }
    fn corpus_sample(&self,configuration:&Value,profile:&Value,corpus:&str,ordinal:u64,reference:Option<&Value>,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        let declaration=configuration["corpora"].get(corpus).ok_or("E_PERMISSION: actual selected corpus grant")?;
        require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
        let result=if declaration["kind"]=="nexus-snapshot"{nexus::sample(self,configuration,corpus,ordinal,b)?}else{
            let mut query=scoped(&declaration["resource"],configuration)?;query["id"]=query["object"].clone();query["operation"]=json!("acquisitionCorpus");query["mode"]=json!("sample");query["ordinal"]=json!(ordinal);self.query_metered(&query,b,cancel.clone())?};
        // Compare indexed authority before any raw-source preparation.
        let indexed_roots=if let Some(reference)=reference{Some(selected_source_roots(reference,&result,b)?)}else{None};
        let actual_row=if declaration["kind"]=="nexus-snapshot"{nexus::resolved_sample(&result["sample"],configuration)?}else{result["sample"].clone()};let row=&actual_row;
        if declaration.get("indexDigest").is_some_and(|expected|result["indexDigest"]!=*expected)||result["ordinal"]!=ordinal||row["partition"]!="construction"||row["rightsReceipt"]!=declaration["rightsReceipt"]{
            return Err("E_PERMISSION: actual original corpus sample is not currently granted construction evidence".into());
        }
        let groups=row["groups"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_EVIDENCE: actual source/identity/work evidence groups required")?;
        let protected=configuration["protectedGroups"].as_array().ok_or("E_PERMISSION: explicit independent source-group exclusion required")?;
        if groups.iter().any(|group|group.as_str().is_none_or(str::is_empty)||protected.contains(group)){return Err("E_EVIDENCE: acquisition cannot consume a protected or unidentified source group".into());}
        let sources=row["sources"].as_object().filter(|rows|!rows.is_empty()).ok_or("E_EVIDENCE: real original media or native source observations required")?;
        let prepared=profile["payload"]["data"]["nativePreparationOperations"].as_object().ok_or("E_INCOMPLETE: actual owned raw-source preparation mechanisms")?;
        let maximum=configuration["graphAcquisition"]["maximumSampleBytes"].as_u64().filter(|n|*n>0).ok_or("E_RESOURCE: actual prepared sample byte grant")?;
        let mut originals=serde_json::Map::new();let mut media=serde_json::Map::new();let mut evidence=BTreeSet::from([operative::field(&result,"sampleDigest")?.to_owned()]);
        let mut retained=crate::native_program::value_bytes(&result,b.limits.memory_bytes,0)?;let mut handles=BTreeMap::new();
        for(name,source)in sources{
            b.branch()?;require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
            let handle=scoped(&source["resource"],configuration)?;let mut query=handle.clone();query["id"]=handle["object"].clone();
            if source["kind"]=="native-record"{
                query["operation"]=json!("get");let actual=self.query_metered(&query,b,cancel.clone())?;
                let record=actual["records"].as_array().filter(|rows|rows.len()==1).ok_or("E_EVIDENCE: actual paired native label record")?[0].clone();
                if operative::digest("native-acquisition-native-record",&record)?!=operative::field(source,"digest")?{return Err("E_STALE: exact paired native source record changed".into());}
                evidence.insert(operative::field(source,"digest")?.to_owned());originals.insert(name.clone(),record);
            }else if source["kind"]=="original-media"{
                query["operation"]=json!("resourceInfo");let actual=self.query_metered(&query,b,cancel.clone())?;
                if actual["info"]["sha256"]!=source["sha256"]||actual["info"]["size"]!=source["bytes"]||actual["info"]["mime"]!=source["mime"]{
                    return Err("E_STALE: acquisition needs the actual original byte identity and media representation".into());
                }
                Digest::from_str(operative::field(source,"sha256")?)?;evidence.insert(operative::field(source,"sha256")?.to_owned());originals.insert(name.clone(),actual["info"].clone());
                let mut asset=json!({"origin":"observed-input","state":"materialized-evidence",
                    "resource":handle,"descriptor":{"bytes":actual["info"]["size"],"size":actual["info"]["size"],"sha256":actual["info"]["sha256"],"chunks":actual["info"]["chunks"],"mime":actual["info"]["mime"]},
                    "evidence":[source["sha256"]],"canonicalAssetId":source["canonicalAssetId"],"provenance":source["provenance"],"claimsCanonicalTruth":false});
                for key in ["groups","memoryRights"]{if let Some(value)=source.get(key){asset[key]=value.clone();}}
                media.insert(format!("source/{}@{}/{}",operative::field(&handle,"namespace")?,operative::field(&handle,"revision")?,operative::field(&handle,"object")?),asset);
            }else{return Err("E_EVIDENCE: descriptions or generated labels cannot replace actual acquisition sources".into());}
            retained=retained.checked_add(crate::native_program::value_bytes(originals.get(name).ok_or("E_INVARIANT: actual source")?,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: source preparation state")?;
            if retained>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: paired original-source metadata working set".into());}handles.insert(name.clone(),handle);
        }
        if indexed_roots.as_ref().is_some_and(|roots|roots!=&evidence){
            return Err("E_INTEGRITY: actual resolved original and paired metadata differ from their indexed source bindings".into());
        }
        let _sources=self.reserve_external(retained.checked_mul(2).ok_or("E_LIMIT: actual source preparation ownership")?)?;
        let mut fields=serde_json::Map::new();let mut receipts=Vec::new();let mut used=BTreeSet::new();let mut bytes=0u64;let mut field_retention=Vec::new();
        for preparation in row["preparations"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_EVIDENCE: actual paired source transformations required")?{
            b.branch()?;let operation=operative::field(preparation,"operation")?;let enrolled=prepared.get(operation).ok_or("E_PERMISSION: raw preparation is not an actual owned mechanism")?;
            let export=self.source.reader.manifest().manifest.exports.get(operation).ok_or("E_INCOMPLETE: actual raw preparation export")?;
            if enrolled["mechanism"]!=export.object.to_string(){return Err("E_INTEGRITY: source preparation enrollment differs from actual signed export".into());}
            let source=operative::field(preparation,"source")?;let handle=handles.get(source).ok_or("E_PERMISSION: preparation source outside actual paired evidence")?;used.insert(source.to_owned());
            if (enrolled["modality"]=="native-record")!=(sources[source]["kind"]=="native-record"){return Err("E_TYPE: native labels and original media need their actual source preparation path".into());}
            let selection=select(&preparation["selection"],&Value::Object(originals.clone()),b,0)?;
            let request=json!({"operation":operation,"revision":self.source.revision(),"inputs":{"resource":handle,"selection":selection,"revision":self.source.revision()}});
            require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
            let output=self.invoke_metered(&request,b,cancel.clone())?;
            require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
            // These exact observations become independently portable learned
            // parameters and owned evidence. Local-only temporary clipping
            // cannot be widened into an exported acquisition artifact.
            self.check_output_retention(&output["dependencies"],"export",cancel)?;
            if output["result"]["canonicalWrite"]!=false||output["result"]["empiricalTruthNotInvented"]!=true||output["result"]["sourceRevision"]!=self.source.revision()||output["result"]["source"]["resource"]!=*handle{
                return Err("E_INTEGRITY: actual raw preparation lost original authority, source or selection".into());
            }
            // Bind the consumed observation to the independent source query,
            // not merely the preparation provider's asserted authority flags.
            let observed=&output["result"]["source"];
            if output["receipt"].is_null(){return Err("E_INTEGRITY: actual raw preparation receipt absent".into());}
            if sources[source]["kind"]=="original-media"{
                let original=&originals[source];
                if observed["sha256"]!=original["sha256"]||observed["bytes"]!=original["size"]||
                    observed["mime"]!=original["mime"]||observed["selection"]!=selection||
                    observed["modality"]!=enrolled["modality"]||
                    observed.get("decodedSourceSha256").is_some_and(|digest|digest!=&original["sha256"]){
                    return Err("E_INTEGRITY: prepared observation differs from actual pinned original or selection".into());
                }
            }else if output["result"]["fields"]["native"]!=originals[source]{
                return Err("E_INTEGRITY: prepared native label differs from actual signed source record".into());
            }
            let held=crate::native_program::value_bytes(&output,b.limits.memory_bytes,0)?;let _output=self.reserve_external(held)?;
            for(name,pointer)in preparation["fields"].as_object().filter(|rows|!rows.is_empty()).ok_or("E_EVIDENCE: actual prepared field bindings")?{
                let pointer=pointer.as_str().filter(|value|value.starts_with('/')).ok_or("E_TYPE: exact observed preparation field pointer")?;
                let value=output["result"]["fields"].pointer(pointer).ok_or("E_EVIDENCE: requested actual training field is absent")?;
                let extent=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;bytes=bytes.checked_add(extent).ok_or("E_LIMIT: actual paired training fields")?;
                if bytes>maximum||bytes>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: actual complete prepared sample grant".into());}
                field_retention.push(self.reserve_external(extent.checked_add(1024).ok_or("E_LIMIT: retained preparation field")?)?);
                if fields.insert(name.clone(),value.clone()).is_some(){return Err("E_CONFLICT: actual paired field would be overwritten by another source".into());}
            }
            receipts.push(json!({"operation":operation,"source":source,"sourceObservation":output["result"]["source"],
                "execution":operative::digest("native-acquisition-preparation-execution",&output["receipt"])?,"fields":preparation["fields"]}));
        }
        require_corpus_construction_right(declaration,current_corpus_time(self)?)?;
        if used!=sources.keys().cloned().collect(){return Err("E_EVIDENCE: claimed acquisition source was never actually consumed".into());}
        let mut sample=json!({"ordinal":ordinal,"fields":fields,"evidence":evidence,"groups":groups,"preparation":receipts,
            "corpus":corpus,"sampleDigest":result["sampleDigest"],"sourceRevision":self.source.revision(),"rightsReceipt":row["rightsReceipt"],"partition":"construction","mediaAssets":media});
        for key in ["provenance","memoryRights"]{if let Some(value)=row.get(key){sample[key]=value.clone();}}
        if crate::native_program::value_bytes(&sample,b.limits.memory_bytes,0)?>maximum{return Err("E_RESOURCE_EXHAUSTED: complete sample and actual provenance retention".into());}Ok(sample)
    }
    fn corpus_enrollment(&self,profile:&Value,operation:&str,b:&mut Budget<'_>)->Result<(String,Value)>{
        let entry=&profile["payload"]["data"]["nativeAcquisitionOperations"][operation];
        let export=self.source.reader.manifest().manifest.exports.get(operation).ok_or("E_UNAVAILABLE: actual owned topology-acquisition export")?;
        let mechanism=self.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: actual acquisition mechanism")?;
        let id=operative::field(&mechanism["payload"],"program")?;
        if entry["source"]!="owned-architecture-corpus"||entry["program"]!=id||entry["mechanism"]!=export.object.to_string()||mechanism["payload"]["acquisitionGrantRequired"]!=true{
            return Err("E_PERMISSION: exact independently owned topology-acquisition enrollment required".into());
        }
        let program=self.source.record("objects",id,b)?.ok_or("E_INCOMPLETE: actual owned acquisition program")?["payload"].clone();
        if program["source"]!="owned-architecture-corpus"||program["schema"]!="asterion.native-acquisition/1"{return Err("E_TYPE: actual native architecture acquisition program".into());}
        Ok((export.object.to_string(),program))
    }
    fn corpus_parents(&self,profile:&Value,b:&mut Budget<'_>)->Result<Value>{
        let entries=profile["payload"]["data"]["nativeAcquisitionOperations"].as_object().ok_or("E_INCOMPLETE: actual acquisition enrollment")?;
        let mut parents=serde_json::Map::new();
        for entry in entries.values().filter(|entry|entry["source"]=="authenticated-operational-episodes"){
            let program=self.source.record("objects",operative::field(entry,"program")?,b)?.ok_or("E_INCOMPLETE: actual acquired parent catalog")?;
            for(key,value)in program["payload"]["parameters"].as_object().ok_or("E_TYPE: acquired parent descriptors")?{
                if parents.insert(key.clone(),value.clone()).is_some(){return Err("E_CONFLICT: ambiguous independently owned parent identity".into());}
            }
        }Ok(Value::Object(parents))
    }

    pub(super) fn corpus_acquisition(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let configuration=self.corpus_configuration()?;let operation=operative::field(q,"operation")?;
        if matches!(operation,"index-start"|"index-page"|"index-seal"|"index-status"){return self.nexus_index(&configuration,q,b);}
        if !matches!(operation,"start"|"advance"|"inspect"|"candidate"|"cancel"|"requirements"|"bind-original"){return Err("E_UNSUPPORTED: native corpus acquisition operation".into());}
        let job=operative::field(q,"job")?;let work=Work::open(&configuration,job,!matches!(operation,"inspect"|"candidate"))?;
        let scope=authority_scope(&configuration)?;
        let current=work.load(self.source.namespace(),&self.trust,b)?;
        if current.as_ref().is_some_and(|state|state["schema"]!="asterion.native-corpus-acquisition/1"||state["scope"]!=scope||state["baseline"]!=self.source.revision()){
            return Err("E_REBASE_REQUIRED: actual acquisition work, source revision or authority differs".into());
        }
        if operation=="inspect"{return summary(&current.ok_or("E_UNAVAILABLE: actual acquisition job")?,b);}
        if operation=="candidate"{
            let state=current.ok_or("E_UNAVAILABLE: actual acquisition job")?;
            if state["phase"]!="complete"{return Err("E_PENDING: actual acquisition and operative file construction are incomplete".into());}
            return self.corpus_candidate(&work,&state,b,&cancel);
        }
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: private acquisition checkpoint signature")?.clone();
        let mut state=if operation=="start"{
            let request=&q["request"];let derivative=operative::field(request,"derivative")?;crate::neutral::identity::Profile::parse(derivative)?;
            NamespaceId::from_str(operative::field(request,"namespace")?)?;
            if configuration["derivatives"].as_array().is_none_or(|rows|!rows.iter().any(|row|row==derivative))||
                request.as_object().is_none_or(|rows|rows.keys().any(|key|!matches!(key.as_str(),"derivative"|"namespace"|"identity"|"mode"|"architectureOperation"|"constructionOperation"|"reconstructionOperation"|"acquisitionOperation"|"architectureObjective"|"constructionObjective"|"seed"|"evidence"))){
                return Err("E_PERMISSION: complete native acquisition request leaves its host-granted derivative scope".into());
            }
            if request["constructionObjective"]["namespace"]!=request["namespace"]||request["constructionObjective"]["identity"]!=request["identity"]||
                request["identity"].as_str().is_none_or(str::is_empty)||!matches!(request["mode"].as_str(),Some("original"|"reconstruction")){
                return Err("E_AUTHORITY: actual new independently owned target namespace and source-bound entity identity".into());
            }
            for(field,allowed)in [("architectureObjective",&["goals","constraints","nativeBoundaries","evidenceBindings","availableParents","repair","original"][..]),
                ("constructionObjective",&["namespace","identity","identities","profile_contract","export_policy","goals","constraints","nativeInputs","existingFile","immutableEvidence","repair","original","collectionSource"][..])]{
                if request[field].as_object().is_none_or(|fields|fields.keys().any(|key|!allowed.contains(&key.as_str()))){
                    return Err("E_PERMISSION: a file-owned constructor receives its declared objective, never private host authority fields".into());
                }
            }
            let references=request["evidence"].as_array().filter(|rows|!rows.is_empty()&&rows.len()<=64)
                .ok_or("E_RESOURCE: bounded initial source selection")?;
            let mut selected=BTreeSet::new();
            for reference in references{
                b.branch()?;reference_roots(reference)?;
                let corpus=operative::field(reference,"corpus")?;
                let ordinal=reference["ordinal"].as_u64().ok_or("E_TYPE: initial corpus ordinal")?;
                let declared=configuration["corpora"].get(corpus).ok_or("E_PERMISSION: initial corpus not granted")?;
                if !selected.insert((corpus.to_owned(),ordinal))||declared["count"].as_u64().is_none_or(|count|ordinal>=count){
                    return Err("E_SCOPE: initial corpus selection repeats or escapes its immutable extent".into());
                }
            }
            let digest=operative::digest("native-corpus-acquisition-request",request)?;
            if let Some(current)=current{if current["requestDigest"]!=digest{return Err("E_CONFLICT: acquisition job identity already binds another actual objective".into());}return summary(&current,b);}
            json!({"schema":"asterion.native-corpus-acquisition/1","id":job,"owner":self.source.namespace(),"baseline":self.source.revision(),
                "scope":scope,"request":request,"requestDigest":digest,"phase":"proposal","sequence":0,
                "inputNamespace":NamespaceId::mint()?.to_string(),"acquisitionCheckpoint":null,"canonicalWrite":false})
        }else{current.ok_or("E_UNAVAILABLE: actual acquisition work")?};
        let held=crate::native_program::value_bytes(&state,b.limits.memory_bytes,0)?.checked_mul(3).ok_or("E_LIMIT: signed native acquisition state retention")?;
        let _state=self.reserve_external(held)?;b.limits.memory_bytes=b.limits.memory_bytes.checked_sub(held).filter(|n|*n>=8<<20).ok_or("E_RESOURCE_EXHAUSTED: acquisition state and actual working set")?;
        if operation=="requirements"{let mut result=self.nexus_requirements(&configuration,&mut state,b,&cancel)?;work.save(&mut state,&key,&configuration,b)?;result["sequence"]=state["sequence"].clone();return Ok(result);}
        if operation=="bind-original"{let mut result=self.nexus_bind_original(&work,&configuration,&mut state,q,b,&cancel)?;work.save(&mut state,&key,&configuration,b)?;result["sequence"]=state["sequence"].clone();b.output(&result)?;return Ok(result);}
        if operation=="cancel"{state["phase"]=json!("cancelled");self.nexus_release_window(&work,&mut state,"cancel",b)?;}
        else if operation=="advance"&&!matches!(state["phase"].as_str(),Some("complete"|"cancelled"|"rejected")){
            let was=operative::field(&state,"phase")?.to_owned();
            if configuration["corpora"].as_object().is_some_and(|values|values.values().any(|value|value["kind"]=="nexus-snapshot")){
                let active=self.nexus_runtime_configuration(&configuration,&state,b,&cancel)?;self.advance_corpus(&work,&active,&mut state,b,cancel)?;self.nexus_release_window(&work,&mut state,&was,b)?;
            }else{self.advance_corpus(&work,&configuration,&mut state,b,cancel)?;}
        }
        work.save(&mut state,&key,&configuration,b)?;summary(&state,b)
    }

    fn advance_corpus(&mut self,work:&Work,configuration:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<()>{
        let profile=self.corpus_profile(b)?;let request=&state["request"];let derivative=operative::field(request,"derivative")?;
        match operative::field(state,"phase")?{
            "proposal"=>{
                let operation=operative::field(request,"architectureOperation")?;
                if profile["payload"]["data"]["architectureProviderOperations"][derivative].as_array().is_none_or(|rows|!rows.iter().any(|row|row==operation)){
                    return Err("E_PERMISSION: source file does not own this derivative's actual architecture construction operation".into());
                }
                let mut evidence=Vec::new();let mut observed=serde_json::Map::new();let mut retained=0u64;let mut evidence_memory=Vec::new();let mut media=serde_json::Map::new();
                let mut initial_bindings=Vec::new();
                let references=request["evidence"].as_array().filter(|rows|!rows.is_empty()&&rows.len()<=64).ok_or("E_RESOURCE: bounded actual initial architecture evidence")?;
                for reference in references{
                    let corpus=operative::field(reference,"corpus")?;let ordinal=reference["ordinal"].as_u64().ok_or("E_TYPE: actual initial evidence ordinal")?;
                    if !observed.contains_key(corpus){observed.insert(corpus.to_owned(),self.corpus_info(configuration,corpus,b,&cancel)?);}
                    let sample=self.corpus_sample(configuration,&profile,corpus,ordinal,Some(reference),b,&cancel)?;
                    initial_bindings.push(json!({"corpus":corpus,"ordinal":ordinal,"sampleDigest":sample["sampleDigest"],
                        "requestedRoots":reference_roots(reference)?.map(|roots|roots.into_iter().collect::<Vec<_>>()),
                        "observedRoots":sample["evidence"]}));
                    for(name,value)in sample["mediaAssets"].as_object().ok_or("E_TYPE: actual original input resources")?{
                        if media.insert(name.clone(),value.clone()).is_some_and(|prior|prior!=*value){return Err("E_CONFLICT: original media byte identity has conflicting native authority or provenance".into());}
                    }
                    let mut provenance=sample.get("provenance").cloned().unwrap_or_else(||json!({}));
                    if !provenance.is_object(){return Err("E_TYPE: actual original acquisition provenance".into());}
                    provenance["nativeAcquisition"]=json!({"corpus":observed[corpus],"ordinal":ordinal,"sources":sample["evidence"],"groups":sample["groups"],"preparation":sample["preparation"]});
                    // Retain original source/work and optional memory grants
                    // exactly. A construction grant never invents them.
                    if provenance.get("sources").is_none(){provenance["sources"]=sample["evidence"].clone();}
                    let mut row=json!({"root":sample["sampleDigest"],"sha256":sample["sampleDigest"],"native":sample["fields"],"rightsReceipt":sample["rightsReceipt"],"groups":sample["groups"],
                        "provenance":provenance,
                        "uncertainty":["construction evidence; independent acceptance is separate"]});
                    if let Some(rights)=sample.get("memoryRights"){row["memoryRights"]=rights.clone();}
                    retained=retained.checked_add(crate::native_program::value_bytes(&row,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: actual source context")?;
                    if retained>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: complete source context for owned topology construction".into());}
                    evidence_memory.push(self.reserve_external(crate::native_program::value_bytes(&row,b.limits.memory_bytes,0)?)?);evidence.push(row);
                }
                let _evidence=self.reserve_external(retained.checked_mul(2).ok_or("E_LIMIT: source context and actual owned input")?)?;
                let inputs=json!({"evidence":evidence,"objective":request["architectureObjective"],"seed":request["seed"],"revision":self.source.revision(),"deterministic":true});
                let outcome=self.invoke_metered(&json!({"operation":operation,"revision":self.source.revision(),"inputs":inputs,"seed":request["seed"]}),b,cancel)?;
                self.check_output_retention(&outcome["dependencies"],"export",b.cancellation())?;
                if outcome["result"]["state"]!="unaccepted-owned-architecture"||outcome["result"]["sourceRevision"]!=self.source.revision()||outcome["result"]["derivative"]!=derivative||
                    outcome["result"]["canonicalWrite"]!=false||outcome["result"]["acquisitionPerformed"]!=false{
                    return Err("E_INTEGRITY: actual E09 architecture construction result changed its authority or acquisition state".into());
                }
                let architecture=&outcome["result"]["architectureProposal"]["architecture"];
                if architecture["source"]["namespace"]!=self.source.namespace()||architecture["source"]["revision"]!=self.source.revision()||architecture["source"]["operation"]!=operation||architecture["profile"]!=derivative{
                    return Err("E_INTEGRITY: owned variable topology lost its actual operative producer".into());
                }
                state["proposal"]=outcome;state["evidence"]=json!(evidence);state["initialEvidenceBindings"]=json!(initial_bindings);state["proposalCorpora"]=Value::Object(observed);state["mediaAssets"]=Value::Object(media);state["phase"]=json!("acquisition");
            }
            "acquisition"=>{
                let(operation,enrollment)=self.corpus_enrollment(&profile,operative::field(request,"acquisitionOperation")?,b)?;
                let architecture_operation=operative::field(request,"architectureOperation")?;
                if enrollment["architectureProviders"][derivative].as_array().is_none_or(|rows|!rows.iter().any(|name|name==architecture_operation)){
                    return Err("E_PERMISSION: actual acquired topology is not owned by this enrollment".into());
                }
                let parents=self.corpus_parents(&profile,b)?;
                let checked=crate::owned_graph::admit(&state["proposal"]["result"]["architectureProposal"],&enrollment,&configuration["graphAcquisition"],&parents,b)?;
                let mut counts=BTreeMap::new();let mut banks=serde_json::Map::new();let mut stage_corpora=BTreeMap::new();
                for stage in checked.recipe["stages"].as_array().ok_or("E_TYPE: actual admitted curriculum")?{
                    let corpus=operative::field(stage,"corpus")?;if !banks.contains_key(corpus){banks.insert(corpus.to_owned(),self.corpus_info(configuration,corpus,b,&cancel)?);}
                    let name=operative::field(stage,"name")?;counts.insert(name.to_owned(),banks[corpus]["count"].as_u64().ok_or("E_TYPE: actual corpus stage extent")?);stage_corpora.insert(name.to_owned(),corpus.to_owned());
                }
                let identity=json!({"schema":"asterion.immutable-acquisition-corpus/1","preparationOwner":{"namespace":self.source.namespace(),"revision":self.source.revision()},"corpora":banks});
                let checkpoint=&state["acquisitionCheckpoint"];let requested=expected_window(&checked.recipe,checkpoint,&counts)?;
                let mut rows=BTreeMap::new();let mut held=0u64;let mut sample_memory=Vec::new();
                for(name,ordinal)in requested{
                    let mut sample=self.corpus_sample(configuration,&profile,&stage_corpora[&name],ordinal,None,b,&cancel)?;sample["stage"]=json!(name);
                    let sample_bytes=crate::native_program::value_bytes(&sample,b.limits.memory_bytes,0)?;
                    if sample_bytes>state["proposal"]["result"]["architectureProposal"]["acquisition"]["maximum_sample_bytes"].as_u64().ok_or("E_MODEL: actual owned sample extent")?{
                        return Err("E_RESOURCE_EXHAUSTED: actual prepared source exceeds the owned curriculum's declared sample extent".into());
                    }
                    held=held.checked_add(sample_bytes).ok_or("E_LIMIT: exact admitted native corpus window")?;
                    if held>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: reduce the owned acquisition checkpoint slice to fit the actual source window".into());}
                    sample_memory.push(self.reserve_external(crate::native_program::value_bytes(&sample,b.limits.memory_bytes,0)?)?);rows.insert((name,ordinal),sample);
                }
                held=held.checked_add(crate::native_program::value_bytes(&checked.program,b.limits.memory_bytes,0)?).and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: complete owned acquisition context")?;
                for graph in checked.graphs.values(){held=held.checked_add(crate::native_program::value_bytes(graph,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: complete owned graph context")?;}
                let _context=self.reserve_external(held.checked_mul(2).ok_or("E_LIMIT: actual acquisition context residency")?)?;
                let storage=Arc::new(acquisition_storage::Storage::open(&work.root,work.storage,(!checkpoint.is_null()).then_some(checkpoint),b)?);
                let metadata=b.limits.memory_bytes/16;let _storage=self.reserve_external(metadata)?;storage.admit_metadata(metadata)?;
                let context=Arc::new(AcquisitionContext{enrollment:operative::digest("native-acquisition-enrollment",&enrollment)?,program:checked.program,graphs:checked.graphs,
                    recipe:checked.recipe.clone(),batch:SampleBatch{identity,counts,rows}});
                let inputs=json!({"recipe":checked.recipe,"samples":[],"checkpoint":checkpoint,"revision":self.source.revision()});
                let outcome=self.invoke_architecture_wire(&json!({"operation":request["acquisitionOperation"],"revision":self.source.revision(),"inputs":inputs,"seed":request["seed"]}),
                    &operation,storage.clone(),context,b,cancel)?;
                storage.verify_result(&outcome["result"],b)?;
                if outcome["result"]["sourceRevision"]!=self.source.revision()||outcome["result"]["canonicalWrite"]!=false||outcome["result"]["sealedTruthConsumed"]!=false||outcome["result"]["acquisitionPerformed"]!=true{
                    return Err("E_INTEGRITY: actual numerical acquisition changed source or release authority".into());
                }
                state["acquisitionCheckpoint"]=outcome["result"]["checkpoint"].clone();state["progress"]=json!({"step":outcome["result"]["checkpoint"]["step"],"sampleCursors":outcome["result"]["checkpoint"]["cursors"],"last":outcome["result"]["last"],"dispatch":outcome["result"]["dispatch"],"receipt":outcome["receipt"]});
                state["corpora"]=json!(banks);
                if outcome["result"]["complete"]==true{state["acquisition"]=outcome;state["phase"]=json!("fitting");}
            }
            "fitting"=>{
                let mut fit=json!({"request":{"derivative":request["derivative"],"identity":request["identity"],"mode":request["mode"],
                    "objective":request["constructionObjective"],"seed":request["seed"],"evidence":state["evidence"],"reconstructionOperation":request["reconstructionOperation"]},
                    "sourceEvidence":state["evidence"]});
                self.creator_fit(work,configuration,&mut fit,b,&cancel)?;
                state["fitting"]=fit["fitting"].clone();state["fittingReceipt"]=fit["fittingReceipt"].clone();
                state["pending"]=fit["pending"].clone();state["phase"]=fit["phase"].clone();
            }
            "assembly"=>{self.assemble_corpus_candidate(work,configuration,state,&profile,b,&cancel)?;state["phase"]=json!("complete");}
            _=>return Err("E_INTEGRITY: unknown native corpus-acquisition checkpoint phase".into()),
        }Ok(())
    }
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn explicit_work_item_root_cannot_select_another_original_or_omit_paired_label(){
        let sample="1".repeat(64);let image="2".repeat(64);let label="3".repeat(64);
        let result=json!({"sampleDigest":sample,"sample":{"sources":{
            "original":{"kind":"original-media","sha256":image},"label":{"kind":"native-record","digest":label}}}});
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(Limits{work:100000,read_bytes:100000,output_bytes:100000,memory_bytes:1<<20,depth:32,branches:100},&cancel);
        let selection=|roots:Value|json!({"corpus":"actual","ordinal":0,"evidenceRoots":roots});
        assert!(selected_source_roots(&selection(json!([image])),&result,&mut b).is_err());
        assert!(selected_source_roots(&selection(json!([image,"4".repeat(64)])),&result,&mut b).is_err());
        assert_eq!(selected_source_roots(&selection(json!([sample])),&result,&mut b).unwrap().len(),3);
        assert_eq!(selected_source_roots(&selection(json!([image,label])),&result,&mut b).unwrap().len(),3);
        assert!(reference_roots(&selection(json!([]))).is_err());
    }
    #[test]fn next_native_corpus_window_follows_the_exact_weighted_continuation(){
        let recipe=json!({"steps":9,"stepsPerCheckpoint":4,"stages":[{"name":"a","weight":2},{"name":"b","weight":1}]});
        let counts=BTreeMap::from([("a".into(),3),("b".into(),2)]);
        assert_eq!(expected_window(&recipe,&Value::Null,&counts).unwrap(),vec![("a".into(),0),("a".into(),1),("a".into(),2),("b".into(),0)]);
        let checkpoint=json!({"step":4,"cursors":{"a":3,"b":1}});
        assert_eq!(expected_window(&recipe,&checkpoint,&counts).unwrap(),vec![("a".into(),0),("a".into(),1),("a".into(),2),("b".into(),1)]);
    }
    #[test]fn source_capability_refresh_preserves_the_original_native_content_pin(){
        let owner=NamespaceId::mint().unwrap();let object=SemanticId::mint(owner).unwrap();let revision=Digest::domain(b"fixture",b"revision").to_string();
        let resource=json!({"namespace":owner.to_string(),"revision":revision,"object":object.to_string()});
        let key=format!("{}@{}/{}",owner,revision,object);let mut configuration=json!({"resourceCapabilities":{}});
        let mut wider=resource.clone();wider["path"]=json!("/ambient/source");configuration["resourceCapabilities"][&key]=wider;
        assert!(scoped(&resource,&configuration).is_err());
    }
}

#[cfg(test)]
mod corpus_right_tests {
    use super::*;
    #[test]
    fn construction_right_is_checked_at_each_observed_time() {
        let mut grant=json!({"rightsReceipt":"owner-right","purposes":["train_owned_candidate"],"notBefore":10,"expires":20});
        assert!(require_corpus_construction_right(&grant,9).is_err());
        assert!(require_corpus_construction_right(&grant,10).is_ok());
        assert!(require_corpus_construction_right(&grant,19).is_ok());
        assert!(require_corpus_construction_right(&grant,20).is_err());
        grant["purposes"]=json!(["library_read"]);
        assert!(require_corpus_construction_right(&grant,15).is_err());
    }
}
