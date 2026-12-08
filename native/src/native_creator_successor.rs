//! Noncircular Creator succession. The actual newly authored E09 is reopened
//! in a fresh native session. Its predecessor and seed executables are not
//! registered sources; it must make a different held-out derivative and pass
//! that derivative's separately owned independent admission before promotion.
use super::*;

// The independent owner freezes either one trial or an ordered suite.
// The source boundary remains the existing E09 clean construction path;
// a suite does not introduce another producer or a new execution engine.
fn frozen_requests(plan:&Value)->Result<Vec<(String,Value)>>{
    let scope=&plan["successor"];
    let rows=if let Some(trials)=scope.get("trials"){
        trials.as_array().filter(|rows|!rows.is_empty()&&rows.len()<=64)
            .ok_or("E_RESOURCE: actual bounded independent successor trial suite")?.iter().map(|row|{
                let id=operative::field(row,"id")?;
                if id.is_empty()||id.len()>128||id.chars().any(|c|c.is_control())||id.contains('/'){
                    return Err("E_TYPE: successor trial identity".into());
                }
                Ok((id.to_owned(),row["derivative"].clone(),row["request"].clone()))
            }).collect::<Result<Vec<_>>>()?
    }else{vec![("single".into(),scope["derivative"].clone(),scope["request"].clone())]};
    let mut ids=BTreeSet::new();let mut covered=BTreeSet::new();let mut result=Vec::new();
    for(id,derivative,request)in rows{
        if !ids.insert(id.clone())||!request.is_object()||request["derivative"]!=derivative||request["derivative"]=="E09"||
            request["operation"].as_str().is_none_or(str::is_empty)||request.get("acquisitionJob").is_some()||
            request["evidence"].as_array().is_none_or(Vec::is_empty)||request["obligations"].as_array().is_none_or(|rows|!rows.iter().any(|v|v=="profile_valid")){
            return Err("E_EVALUATION: exact distinct held-out derivative objective, actual source evidence and independent obligations required".into());
        }
        let derivative=operative::field(&request,"derivative")?;Profile::parse(derivative)?;
        covered.insert(derivative.to_owned());result.push((id,request));
    }
    if let Some(required)=scope.get("requiredDerivatives"){
        let rows=required.as_array().filter(|rows|!rows.is_empty()&&rows.len()<=15).ok_or("E_EVALUATION: actual required successor derivative coverage")?;
        let mut unique=BTreeSet::new();
        for row in rows{
            let derivative=row.as_str().ok_or("E_TYPE: exact successor profile")?;
            if !unique.insert(derivative)||!covered.contains(derivative){return Err("E_INCOMPLETE: frozen successor suite omits a required derivative".into());}
        }
    }
    if scope.get("independentAcrossTrials").is_some_and(|v|!v.is_boolean()){
        return Err("E_TYPE: independently frozen cross-trial lineage policy".into());
    }
    Ok(result)
}
fn authorities<'a>(configuration:&'a Value,requests:&[(String,Value)])->Result<Vec<&'a Value>>{
    let scope=&configuration["successor"];
    let rows=if let Some(trials)=scope.get("trials"){
        let rows=trials.as_array().filter(|v|v.len()==requests.len()).ok_or("E_PERMISSION: exact successor trial grants")?;
        for ((id,request),row)in requests.iter().zip(rows){
            if row["id"]!=*id||row["request"]!=*request{return Err("E_PERMISSION: successor host grants differ from frozen independent trial requests".into());}
        }
        rows.iter().collect::<Vec<_>>()
    }else{
        if requests.len()!=1||requests[0].0!="single"||scope["request"]!=requests[0].1{return Err("E_PERMISSION: exact successor trial grant differs from frozen request".into());}
        vec![scope]
    };
    let mut namespaces=BTreeSet::new();let mut paths=BTreeSet::new();
    for ((_,request),authority) in requests.iter().zip(&rows){
        let host=&authority["hostOptions"];
        let child_target=target(&host["taskRuntime"]["creator"],request)?;
        let namespace=operative::field(child_target,"namespace")?;NamespaceId::from_str(namespace)?;
        let path=operative::field(child_target,"path")?;
        if authority["executionAuthorized"]!=true||authority["constructionGrant"]!=true||
            authority["maximumAdvances"].as_u64().is_none_or(|n|n==0)||
            !child_target["expectedRevision"].is_null()||!child_target["reuseCandidate"].is_null()||
            !namespaces.insert(namespace)||!paths.insert(path){
            return Err("E_PERMISSION: every successor trial needs its own new target and bounded construction grant".into());
        }
    }
    Ok(rows)
}
pub(super) fn validate_successor_scope(plan:&Value,configuration:&Value)->Result<()>{
    let requests=frozen_requests(plan)?;authorities(configuration,&requests)?;Ok(())
}
/// Validate independence across all frozen source grants before any trial
/// publishes. A failed later trial must not discover a known leakage only
/// after an earlier derivative was already published.
fn preflight_trial_lineage(requests:&[(String,Value)],grants:&[&Value],now:u64,b:&mut Budget<'_>)->Result<()>{
    let mut roots=BTreeSet::new();let mut groups=BTreeSet::new();
    for ((_,request),grant) in requests.iter().zip(grants){
        let mut local_roots=BTreeSet::new();let mut local_groups=BTreeSet::new();
        for id in request["evidence"].as_array().ok_or("E_EVIDENCE: frozen successor evidence")?{
            b.branch()?;
            let source=super::evidence::actual_source(&grant["hostOptions"]["taskRuntime"]["creator"],id.as_str().ok_or("E_EVIDENCE: exact successor source")?,now)?;
            let root=source["sha256"].as_str().or_else(||source["digest"].as_str()).or_else(||source["root"].as_str()).ok_or("E_EVIDENCE: exact held-out original root")?;
            Digest::from_str(root)?;local_roots.insert(root.to_owned());
            for group in source["groups"].as_array().ok_or("E_EVIDENCE: exact successor original group")?{
                local_groups.insert(group.as_str().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: exact successor group")?.to_owned());
            }
        }
        if local_roots.is_empty()||local_groups.is_empty()||!local_roots.is_disjoint(&roots)||!local_groups.is_disjoint(&groups){
            return Err("E_EVIDENCE: independent successor trial grants overlap original work lineage".into());
        }
        roots.extend(local_roots);groups.extend(local_groups);
    }
    Ok(())
}
fn candidate_binding(candidate:&Value)->Value{
    json!({"namespace":candidate["namespace"],"revision":candidate["revision"],"manifestChunk":candidate["manifestChunk"],"sha256":candidate["candidateSha256"]})
}
fn checked_trial(result:&Value,candidate:&Value,id:&str,request:&Value)->Result<()>{
    let produced=&result["produced"];let review=&result["independentReview"];
    let witnesses=review["witnesses"].as_object().ok_or("E_EVALUATION: actual successor output witnesses")?;
    if result["trialId"]!=id||result["requestDigest"]!=operative::digest("native-successor-request",request)?||
        result["creator"]!=candidate_binding(candidate)||result["complete"]!=true||
        result["predecessorAbsent"]!=true||result["seedExecutableAbsent"]!=true||result["actualNewDerivativeConstruction"]!=true||
        produced["profile"]!=request["derivative"]||produced["namespace"]==candidate["namespace"]||
        review["independent"]!=true||review["actualExecution"]!=true||review["verifierNamespace"]==candidate["namespace"]||review["verifierNamespace"]==produced["namespace"]||review["candidateRevision"]!=produced["revision"]||
        review["candidateSha256"]!=produced["sha256"]||
        witnesses.values().any(|w|w["verdict"]!="true")||
        request["obligations"].as_array().is_none_or(|rows|rows.iter().any(|key|key.as_str().is_none_or(|k|!witnesses.contains_key(k))))||
        result["heldOutOriginalSources"].as_array().is_none_or(Vec::is_empty){
        return Err("E_INCOMPLETE: actual successor trial does not bind independent publication of the frozen derivative".into());
    }
    NamespaceId::from_str(operative::field(produced,"namespace")?)?;
    NamespaceId::from_str(operative::field(review,"verifierNamespace")?)?;
    Digest::from_str(operative::field(review,"verifierRevision")?)?;
    for key in ["revision","sha256","manifestChunk"]{Digest::from_str(operative::field(produced,key)?)?;}
    Ok(())
}
pub(super) fn validate_successor_admission(state:&Value)->Result<()>{
    let requests=frozen_requests(&state["plan"])?;let result=&state["successor"];let candidate=&state["candidate"];
    if result["complete"]!=true||result["creator"]!=candidate_binding(candidate)||result["planDigest"]!=state["planDigest"]||
        result["actualNewDerivativeConstruction"]!=true||result["predecessorAbsent"]!=true||result["seedExecutableAbsent"]!=true{
        return Err("E_INCOMPLETE: actual independent successor suite is not bound to this candidate and frozen plan".into());
    }
    let trials=result["trials"].as_object().filter(|m|m.len()==requests.len()).ok_or("E_INCOMPLETE: complete actual successor trial suite")?;
    let mut targets=BTreeSet::new();
    for(id,request)in requests{
        let trial=trials.get(&id).ok_or("E_INCOMPLETE: actual independently reviewed successor trial")?;
        checked_trial(trial,candidate,&id,&request)?;
        if !targets.insert(operative::field(&trial["produced"],"namespace")?){return Err("E_INTEGRITY: successor trials reuse a target identity".into());}
    }
    Ok(())
}
fn executable_sources_absent(child:&NativeSession,producer:&str,forbidden:&BTreeSet<String>)->Result<()> {
    if child.source.namespace()==producer||forbidden.contains(child.source.namespace()){
        return Err("E_EVALUATION: successor is not an independently owned new Creator".into());
    }
    for((namespace,_),reader)in &child.pinned_sources{
        if namespace==producer||forbidden.contains(namespace)||matches!(reader.manifest().manifest.profile,Some(Profile::Executable(_))){
            return Err("E_EVALUATION: predecessor or external seed executable is present in the clean successor computation context".into());
        }
    }
    for pin in &child.source.reader.manifest().manifest.dependencies{
        if (pin.namespace.to_string()==producer||forbidden.contains(&pin.namespace.to_string()))&&pin.class==neutral::identity::DependencyClass::Operative{
            return Err("E_EVALUATION: successor declares its predecessor or a seed executable as operative competence".into());
        }
    }Ok(())
}

// A named export and a deserializable descriptor are not enough. Bind
// the signed export's actual native contract chunk to its owned mechanism
// and to the caller ports used by the existing Creator path.
fn successor_contract(child:&NativeSession,operation:&str,inputs:&[&str],outputs:&[&str],effects:&[&str],b:&mut Budget<'_>)->Result<Value>{
    let reader=&child.source.reader;
    let export=reader.manifest().manifest.exports.get(operation).ok_or("E_INCOMPLETE: actual successor owned export")?;
    if reader.authority()!=AuthorityState::Authorized||export.object.namespace.to_string()!=child.source.namespace(){
        return Err("E_AUTHORITY: successor operation must be owned by its signed independent E09".into());
    }
    let mechanism=child.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: actual successor mechanism")?;
    let reference=reader.reference(export.contract)?;
    b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;
    let actual=reader.get_bounded(reference.digest,b.limits.memory_bytes/8,b.cancellation())?;
    if actual.kind!=ChunkKind::NATIVE{return Err("E_INTEGRITY: actual successor contract chunk kind".into());}
    // Contract sets are canonically serialized by the package writer; the
    // producer's native JSON may list the same checks in a different order.
    let signed:operative::contracts::Contract=serde_json::from_value(decode_projection(&actual.bytes,b.limits.memory_bytes/4)?)?;
    let contract:operative::contracts::Contract=serde_json::from_value(mechanism["payload"]["contract"].clone())?;
    let fingerprint=contract.fingerprint()?;
    if signed.fingerprint()?!=fingerprint{
        return Err("E_INTEGRITY: successor signed export contract differs from actual owned mechanism".into());
    }
    if contract.effects!=effects.iter().map(|value|(*value).to_owned()).collect::<BTreeSet<_>>()||
        inputs.iter().any(|key|!contract.inputs.contains_key(*key))||
        outputs.iter().any(|key|!contract.outputs.contains_key(*key))||
        (contract.owner_revision!="self"&&contract.owner_revision!=child.source.revision()){
        return Err("E_INCOMPATIBLE: actual successor contract cannot serve its required independently owned call path".into());
    }
    Ok(json!({"operation":operation,"object":export.object.to_string(),"closure":export.closure.to_string(),
        "contractChunk":export.contract.to_string(),"contractFingerprint":fingerprint}))
}
impl NativeSession{
    fn successor_catalog(&self,child:&NativeSession,b:&mut Budget<'_>)->Result<Value>{
        if child.source.reader.manifest().manifest.profile!=Some(Profile::Executable(9)){return Err("E_EVALUATION: actual successor is not E09".into());}
        let root=child.source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: actual successor profile export")?.object.to_string();
        let record=child.source.record("objects",&root,b)?.ok_or("E_INCOMPLETE: actual successor profile")?;let data=&record["payload"]["data"];
        let mut entries=serde_json::Map::new();
        for derivative in (1..=7).map(|index|format!("K{index:02}")).chain((1..=9).map(|index|format!("E{index:02}"))){
            let mut rows=Vec::new();
            for catalog in ["portableProviderOperations","architectureProviderOperations"]{
                let operations=data[catalog][&derivative].as_array().filter(|rows|!rows.is_empty()).ok_or("E_INCOMPLETE: actual successor lacks one of the sixteen construction/acquisition providers")?;
                for operation in operations{
                    b.charge(1,0)?;let operation=operation.as_str().ok_or("E_TYPE: actual successor operation name")?;
                    let mut contract=if catalog=="portableProviderOperations"{
                        successor_contract(child,operation,&["evidence","objective","seed","revision","deterministic","mediaAssets","acquiredAssets","acquiredGraphs","fittedKnowledge","reconstruction","retainedVocalKnowledge","inductionCheckpoints"],
                            &["nativeCandidate","derivative","sourceRevision","state","canonicalWrite","acquisitionPerformed"],&[],b)?
                    }else{successor_contract(child,operation,&["evidence","objective","seed","revision","deterministic"],
                        &["architectureProposal","derivative","sourceRevision","state","canonicalWrite","acquisitionPerformed","requiredVerification"],&[],b)?};
                    contract["catalog"]=json!(catalog);rows.push(contract);
                }
            }entries.insert(derivative,Value::Array(rows));
        }
        let mut observers=serde_json::Map::new();
        for modality in ["image","audio","video","geometry","text"]{
            let mut rows=Vec::new();
            let operations=data["observationOperations"][modality].as_array().filter(|rows|!rows.is_empty()).ok_or("E_INCOMPLETE: actual successor raw-source perception catalog")?;
            for operation in operations{
                b.charge(1,0)?;let name=operation.as_str().ok_or("E_TYPE: actual raw-source observer name")?;
                rows.push(successor_contract(child,name,&["resource","objective","evidence","seed","revision","deterministic","track","schedule","embeddedImage"],
                    &["observations","source","state","sourceRevision","sourceBytesPreserved","completeSourceCoverage","canonicalWrite","receiverAdaptation"],&[],b)?);
            }
            observers.insert(modality.to_owned(),Value::Array(rows));
        }
        let mut fitters=serde_json::Map::new();
        for derivative in ["K01","K04","K05","K06","E06","E07","E08"]{
            let mut rows=Vec::new();
            let operations=data["nativeReconstructionOperations"][derivative].as_array().filter(|rows|!rows.is_empty()).ok_or("E_INCOMPLETE: actual successor lacks its derivative-specific native reconstruction fitter")?;
            for operation in operations{
                let operation=operation.as_str().ok_or("E_TYPE: actual native reconstruction operation")?;
                rows.push(successor_contract(child,operation,&["evidence","objective","seed","revision"],
                    &["derivative","sourceRevision","state","evidence","canonicalWrite","acquisitionPerformed"],&[],b)?);
            }
            fitters.insert(derivative.to_owned(),Value::Array(rows));
        }
        entries.insert("observationContracts".into(),Value::Object(observers));
        entries.insert("reconstructionContracts".into(),Value::Object(fitters));
        let discovery=operative::field(data,"mechanismDiscoveryOperation")?;
        entries.insert("discoveryContract".into(),successor_contract(child,discovery,&["request"],&["discovery"],&[],b)?);
        let acquisition=data["nativeAcquisitionOperations"].as_object().ok_or("E_INCOMPLETE: actual successor acquisition catalog")?;
        let mut enrolled=serde_json::Map::new();
        let declared=data["architectureProviderOperations"].as_object().ok_or("E_TYPE: successor architecture provider catalog")?;
        let required=declared.keys().cloned().collect::<BTreeSet<_>>();
        let mut covered=BTreeSet::new();
        for (operation,entry) in acquisition.iter().filter(|(_,entry)|entry["source"]=="owned-architecture-corpus"){
            b.branch()?;
            let mut receipt=successor_contract(child,operation,&["recipe","samples","revision","checkpoint"],
                &["checkpoint"],&["candidate:parameters"],b)?;
            let export=child.source.reader.manifest().manifest.exports.get(operation).ok_or("E_INCOMPLETE: successor acquisition export")?;
            let mechanism=child.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: successor acquisition mechanism")?;
            let program_id=operative::field(&mechanism["payload"],"program")?;
            if entry["mechanism"]!=export.object.to_string()||entry["program"]!=program_id||
                entry["canonicalWrite"]!=false||entry["independentReleaseRequired"]!=true||
                mechanism["payload"]["acquisitionGrantRequired"]!=true||mechanism["payload"]["origin"]!="asterion-developed"{
                return Err("E_AUTHORITY: successor topology acquisition must bind the actual independently owned and separately granted mechanism".into());
            }
            let program_record=child.source.record("objects",program_id,b)?.ok_or("E_INCOMPLETE: successor actual acquisition program")?;
            let program=&program_record["payload"];
            let providers=program["architectureProviders"].as_object().filter(|rows|!rows.is_empty()).ok_or("E_INCOMPLETE: successor actual architecture acquisition providers")?;
            let keys=providers.keys().cloned().collect::<BTreeSet<_>>();
            let names=|value:&Value|->Result<BTreeSet<String>>{
                let rows=value.as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual nonempty acquisition name list")?;
                let names=rows.iter().map(|row|row.as_str().map(str::to_owned).ok_or("E_TYPE: actual acquisition name")).collect::<std::result::Result<BTreeSet<_>,_>>()?;
                if names.len()!=rows.len(){return Err("E_CONFLICT: repeated actual acquisition name".into());}Ok(names)
            };
            if program["schema"]!="asterion.native-acquisition/1"||program["source"]!="owned-architecture-corpus"||
                program["origin"]!="asterion-developed"||program["canonicalWrite"]!=false||program["releaseAuthority"]!="independent-product-admission"||
                names(&program["derivatives"])?!=keys||names(&entry["derivatives"])?!=keys||!keys.is_subset(&required)||
                program["architectureLimits"].as_object().is_none_or(|m|m.is_empty()||m.values().any(|v|v.as_u64().unwrap_or(0)==0))||
                program["policy"]["maximumStepsPerCall"].as_u64().unwrap_or(0)==0||program["policy"]["maximumInputBytes"].as_u64().unwrap_or(0)==0{
                return Err("E_INCOMPLETE: actual bounded successor acquisition program, release authority and derivative enrollment must agree".into());
            }
            for (derivative,operations) in providers{
                if names(operations)?!=names(&declared[derivative])?{
                    return Err("E_INCOMPATIBLE: actual successor acquisition program does not bind its signed architecture construction providers".into());
                }
            }
            covered.extend(keys);
            receipt["program"]=json!(program_id);
            receipt["programDigest"]=json!(operative::digest("successor-owned-architecture-acquisition/1",program)?);
            enrolled.insert(operation.clone(),receipt);
        }
        if covered!=required{return Err("E_INCOMPLETE: successor actual topology acquisition lacks declared derivative coverage".into());}
        entries.insert("acquisitionContracts".into(),Value::Object(enrolled));
        Ok(Value::Object(entries))
    }

    pub(super) fn creator_successor(&self,configuration:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()>{
        let requests=frozen_requests(&state["plan"])?;let grants=authorities(configuration,&requests)?;
        if state["plan"]["successor"]["independentAcrossTrials"]==true{
            let now=self.now.max(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs());
            preflight_trial_lineage(&requests,&grants,now,b)?;
        }
        let candidate=state["candidate"].clone();let binding=candidate_binding(&candidate);
        if state["successorSuite"].is_null(){
            // A prior single-trial continuation cannot silently certify a
            // different candidate or a newly frozen trial scope.
            if !state["successorProgress"].is_null(){return Err("E_REBASE_REQUIRED: reopen successor verification under its exact suite checkpoint".into());}
            state["successorSuite"]=json!({"creator":binding,"planDigest":state["planDigest"],"next":0,"trials":{}});
        }
        let suite=&state["successorSuite"];
        let cursor=usize::try_from(suite["next"].as_u64().ok_or("E_INTEGRITY: successor trial cursor")?)?;
        if suite["creator"]!=binding||suite["planDigest"]!=state["planDigest"]||cursor>=requests.len()||
            suite["trials"].as_object().is_none_or(|m|m.len()!=cursor){
            return Err("E_REBASE_REQUIRED: successor suite scope differs from actual candidate or frozen plan".into());
        }
        for (id,request) in &requests[..cursor]{checked_trial(&suite["trials"][id],&candidate,id,request)?;}
        let (id,request)=&requests[cursor];let authority=grants[cursor];
        self.creator_successor_trial(configuration,state,id,request,authority,b,cancel)?;
        state["successorSummary"]["trialId"]=json!(id);state["successorSummary"]["completedTrials"]=json!(cursor);
        state["successorSummary"]["totalTrials"]=json!(requests.len());
        if state["successor"]["complete"]!=true{return Ok(());}
        let result=state["successor"].clone();checked_trial(&result,&candidate,id,request)?;
        if state["plan"]["successor"]["independentAcrossTrials"]==true{
            let groups: BTreeSet<String>=serde_json::from_value(result["heldOutWorkGroups"].clone())?;
            let roots=result["heldOutOriginalSources"].as_array().ok_or("E_EVIDENCE: exact successor original roots")?
                .iter().filter_map(|row|row["root"].as_str()).collect::<BTreeSet<_>>();
            for prior in state["successorSuite"]["trials"].as_object().unwrap().values(){
                b.branch()?;let old:BTreeSet<String>=serde_json::from_value(prior["heldOutWorkGroups"].clone())?;
                if !groups.is_disjoint(&old)||prior["heldOutOriginalSources"].as_array().is_some_and(|rows|rows.iter().any(|row|row["root"].as_str().is_some_and(|root|roots.contains(root)))){
                    return Err("E_EVIDENCE: frozen independent successor trials reuse original work lineage".into());
                }
            }
        }
        state["successorSuite"]["trials"][id]=result.clone();state["successorSuite"]["next"]=json!(cursor+1);
        state["successorProgress"]=Value::Null;state["successorAdvances"]=json!(0);
        state["successorSummary"]["completedTrials"]=json!(cursor+1);
        if cursor+1<requests.len(){state["successor"]=Value::Null;state["successorSummary"]["complete"]=json!(false);state["phase"]=json!("succession");return Ok(());}
        // Retain the single-trial fields for existing independent reviewers,
        // plus the actual complete ordered suite and exact candidate pin.
        state["successor"]=result;state["successor"]["trials"]=state["successorSuite"]["trials"].clone();
        state["successor"]["planDigest"]=state["planDigest"].clone();
        state["successor"]["trialCount"]=json!(requests.len());
        validate_successor_admission(state)?;
        state["phase"]=json!("review");Ok(())
    }

    fn creator_successor_trial(&self,configuration:&Value,state:&mut Value,trial_id:&str,request:&Value,authority:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()>{
        if authority["executionAuthorized"]!=true||authority["constructionGrant"]!=true{
            return Err("E_PERMISSION: actual predecessor-free successor trial is not host-authorized".into());
        }
        let candidate=state["candidate"].clone();let host=&authority["hostOptions"];
        if host.as_object().is_none_or(|fields|fields.keys().any(|key|!matches!(key.as_str(),"taskRuntime"|"dependencies")))||host["taskRuntime"]["creator"]["executionAuthorized"]!=true{
            return Err("E_PERMISSION: clean successor receives only its separately granted native sources and Creator runtime".into());
        }
        // A successor trial may use protected originals, but must never
        // reproduce the predecessor construction's actual evidence groups.
        let parent_sources=state["sourceEvidence"].as_array().ok_or("E_EVIDENCE: parent construction source inventory")?;
        let mut parent_groups=BTreeSet::new();let mut parent_roots=BTreeSet::new();
        for row in parent_sources{
            b.branch()?;
            if let Some(root)=row["root"].as_str(){parent_roots.insert(root.to_owned());}
            for group in row["groups"].as_array().ok_or("E_EVIDENCE: parent original work grouping")?{
                parent_groups.insert(group.as_str().ok_or("E_EVIDENCE: exact parent group")?.to_owned());
            }
        }
        let protected=configuration["protectedGroups"].as_array().ok_or("E_EVIDENCE: parent protected groups")?;
        let now=self.now.max(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs());
        let names=request["evidence"].as_array().ok_or("E_EVIDENCE: frozen successor evidence frontier")?;
        let mut trial_groups=BTreeSet::new();let mut trial_sources=Vec::new();
        for id in names{
            b.branch()?;
            let source=super::evidence::actual_source(&host["taskRuntime"]["creator"],id.as_str().ok_or("E_EVIDENCE: exact successor source")?,now)?;
            let root=source["sha256"].as_str().or_else(||source["digest"].as_str()).or_else(||source["root"].as_str()).ok_or("E_EVIDENCE: exact held-out original root")?;
            Digest::from_str(root)?;
            if parent_roots.contains(root){return Err("E_EVALUATION: successor trial reuses predecessor construction evidence".into());}
            for group in source["groups"].as_array().ok_or("E_EVIDENCE: trial source groups")?{
                let name=group.as_str().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: exact trial group")?;
                if parent_groups.contains(name)||!protected.contains(group){return Err("E_EVALUATION: successor source is not a separately protected held-out original work".into());}
                trial_groups.insert(name.to_owned());
            }
            trial_sources.push(json!({"source":source["resource"],"root":root,"groups":source["groups"]}));
        }
        if trial_sources.is_empty(){return Err("E_EVIDENCE: held-out reconstruction needs actual separate original evidence".into());}
        let mut options=host.clone();options["edit"]=json!(true);options["signingKeyFile"]=target(configuration,&state["request"])?["signingKeyFile"].clone();
        let(mut child,_memory)=self.creator_child(Path::new(operative::field(&candidate,"candidateFile")?),operative::field(&candidate,"revision")?,configuration,b,Some(&options))?;
        if child.source.namespace()!=candidate["namespace"]||child.source.reader.manifest().chunk_digest()?.to_string()!=candidate["manifestChunk"]{
            return Err("E_STALE: actual successor trial opened a different private E09 file".into());
        }
        let forbidden: BTreeSet<String>=serde_json::from_value(authority["forbiddenSeedNamespaces"].clone())?;
        if !forbidden.contains(self.source.namespace()){return Err("E_PERMISSION: successor absence policy must explicitly include its actual predecessor".into());}
        for namespace in &forbidden{NamespaceId::from_str(namespace)?;}
        executable_sources_absent(&child,self.source.namespace(),&forbidden)?;
        let reviewer=operative::field(&host["taskRuntime"]["creator"]["evaluator"],"namespace")?;
        if forbidden.contains(reviewer)||reviewer==child.source.namespace(){return Err("E_EVALUATION: held-out trial reviewer cannot access the predecessor as its evaluator".into());}
        let catalog=self.successor_catalog(&child,b)?;
        let child_target=target(&host["taskRuntime"]["creator"],request)?;
        if child_target["namespace"]==candidate["namespace"]||child_target["namespace"]==self.source.namespace()||!child_target["expectedRevision"].is_null(){
            return Err("E_EVALUATION: successor must originally author a distinct new held-out derivative identity".into());
        }
        // Host-created leases are independently bound to this new caller.
        // No old session registry, parameter cache or predecessor callback is
        // copied into the clean computation context.
        if let Some(attachments)=authority["sourceAttachments"].as_array(){for attachment in attachments{
            if attachment["namespace"]==self.source.namespace()||attachment["namespace"]==candidate["namespace"]{
                return Err("E_EVALUATION: clean successor cannot attach predecessor execution".into());
            }
            child.attach_clip(attachment,cancel.clone())?;
        }}
        executable_sources_absent(&child,self.source.namespace(),&forbidden)?;
        let job=format!("successor-{}",&operative::digest("native-successor-work",&json!({"parentJob":state["id"],"candidate":candidate["revision"],"trial":trial_id,"request":request}))?[..40]);
        let steps=state["successorAdvances"].as_u64().unwrap_or(0).checked_add(1).ok_or("E_LIMIT: actual successor continuation count")?;
        if steps>authority["maximumAdvances"].as_u64().filter(|value|*value>0).ok_or("E_RESOURCE: actual bounded successor trial")?{
            return Err("E_RESOURCE_EXHAUSTED: actual successor continuation exceeded its frozen host grant".into());
        }
        let operation=if state["successorProgress"].is_null(){"start"}else{"advance"};
        let result=child.creator(&json!({"operation":operation,"job":job,"request":request}),b,cancel.clone())?;
        state["successorAdvances"]=json!(steps);state["successorProgress"]=result.clone();
        state["successorSummary"]=json!({"candidateNamespace":candidate["namespace"],"candidateRevision":candidate["revision"],"derivative":request["derivative"],
            "phase":result["phase"],"predecessorRegistered":false,"seedExecutablesRegistered":false,"complete":false});
        if result["phase"]=="rejected"||result["phase"]=="cancelled"{
            state["successor"]=json!({"complete":false,"reason":"actual independent held-out production was not admitted","verification":result["verification"]});state["phase"]=json!("review");return Ok(());
        }
        if result["phase"]!="complete"{return Ok(());}
        if result["published"]!=true||result["targetFile"]["namespace"]!=child_target["namespace"]||result["derivative"]!=request["derivative"]{
            return Err("E_EVALUATION: successor did not actually publish the independently admitted held-out file".into());
        }
        let path=Path::new(operative::field(child_target,"path")?);let revision=operative::field(&result,"revision")?;
        let actual=memory::open_reader(path,Some(revision),false,&self.trust,0,b)?;
        if actual.manifest().manifest.namespace.to_string()!=child_target["namespace"]||actual.manifest().manifest.profile!=Some(Profile::parse(operative::field(&request,"derivative")?)?)||
            actual.manifest().chunk_digest()?.to_string()!=result["targetFile"]["manifestChunk"]{
            return Err("E_INTEGRITY: successor's reported derivative differs from its actual independently opened native file".into());
        }
        let(hash,size)=store::digest_file(path,host["taskRuntime"]["creator"]["maximumCandidateBytes"].as_u64().ok_or("E_RESOURCE: actual successor output extent")?,b)?;
        if result["verification"]["candidateRevision"]!=revision||result["verification"]["candidateSha256"]!=hash||result["verification"]["independent"]!=true{
            return Err("E_EVALUATION: actual newly authored derivative lacks its own exact independent admission".into());
        }
        let observed_sources=child.pinned_sources.keys().map(|(namespace,revision)|json!({"namespace":namespace,"revision":revision})).collect::<Vec<_>>();
        state["successor"]=json!({"complete":true,"trialId":trial_id,"requestDigest":operative::digest("native-successor-request",request)?,"creator":candidate_binding(&candidate),
            "produced":{"namespace":child_target["namespace"],"revision":revision,"profile":request["derivative"],"manifestChunk":actual.manifest().chunk_digest()?.to_string(),"sha256":hash,"bytes":size},
            "independentReview":result["verification"],"actualOwnedProviderCatalog":catalog,"actualRegisteredSources":observed_sources,
            "heldOutOriginalSources":trial_sources,"heldOutWorkGroups":trial_groups,"parentConstructionGroups":parent_groups,
            "predecessorAbsent":true,"seedExecutableAbsent":true,"actualNewDerivativeConstruction":true});
        state["successorSummary"]["complete"]=json!(true);state["phase"]=json!("review");Ok(())
    }
}

#[cfg(test)]mod future_successor_scope{
    use super::*;
    #[test]fn successor_trial_cannot_repeat_the_creator_derivative_or_reuse_an_old_acquisition_job(){
        let mut plan=json!({"successor":{"derivative":"E09","request":{"derivative":"E09","operation":"construct/file/E09","evidence":["original"],"obligations":["profile_valid"]}}});
        assert!(frozen_requests(&plan).is_err());
        plan["successor"]["derivative"]=json!("K04");plan["successor"]["request"]["derivative"]=json!("K04");
        plan["successor"]["request"]["acquisitionJob"]=json!("predecessor-job");assert!(frozen_requests(&plan).is_err());
        plan["successor"]["request"].as_object_mut().unwrap().remove("acquisitionJob");assert!(frozen_requests(&plan).is_ok());
    }
    #[test]fn frozen_suite_needs_every_required_derivative_and_distinct_trial_id(){
        let row=|id:&str,derivative:&str|json!({"id":id,"derivative":derivative,
            "request":{"derivative":derivative,"operation":"construct/file","evidence":["original"],"obligations":["profile_valid"]}});
        let mut plan=json!({"successor":{"requiredDerivatives":["K01","E07"],"trials":[row("character","K01"),row("writing","E07")]}});
        assert_eq!(frozen_requests(&plan).unwrap().len(),2);
        plan["successor"]["trials"][1]=row("character","E07");assert!(frozen_requests(&plan).is_err());
        plan["successor"]["trials"][1]=row("writing","E03");assert!(frozen_requests(&plan).is_err());
    }
}
