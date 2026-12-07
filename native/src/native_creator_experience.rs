//! Exact Creator work enters portable owned memory through a preassigned,
//! signed source/partition boundary. Independent test details never enter a
//! candidate-readable learning episode. The active producer stays pinned.
use super::*;
use operative::evolution::{Evidence,Experience};
use neutral::{closure::Closure,identity::DependencyClass};
use ed25519_dalek::Signer;

const ASSIGNMENT:&str="asterion.creator-experience-assignment/1";

fn digest(domain:&str,value:&Value,b:&mut Budget<'_>)->Result<String>{
    let bytes=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;
    if bytes.checked_mul(4).is_none_or(|n|n>b.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: exact Creator observation digest workspace".into());}
    b.charge(bytes.checked_mul(4).and_then(|n|n.checked_add(64)).ok_or("E_LIMIT: Creator observation digest work")?,0)?;
    operative::digest(domain,value)
}
fn memory_profile(value:&Value)->Result<Value>{
    let mut value=value.clone();let data=value["payload"]["data"].as_object_mut().ok_or("E_TYPE: actual owner profile data")?;
    data.remove("experienceJournal");data.remove("experiencePolicy");Ok(value)
}
fn profile_reference(source:&PackageSnapshot,b:&mut Budget<'_>)->Result<(Value,ChunkRef)>{
    let id=source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: frozen Creator profile")?.object;
    let row=source.record("objects",&id.to_string(),b)?.ok_or("E_INCOMPLETE: actual frozen Creator profile")?;
    let maximum=b.limits.memory_bytes;let cancel=b.cancellation();let store=source.reader.checked(|reference|{
        b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;Ok(maximum/4)},cancel);
    let map=MerkleMap{root:source.reader.manifest().manifest.semantic_roots.get("objects").copied()};
    let hash=map.get(&store,&id.key())?.ok_or("E_INTEGRITY: actual frozen profile map")?;drop(store);
    Ok((row,source.reader.reference(hash)?))
}
fn closure(source:&PackageSnapshot,pin:Digest,b:&mut Budget<'_>)->Result<Closure>{
    let reference=source.reader.reference(pin)?;b.charge(reference.raw_bytes.div_ceil(16)+1,reference.raw_bytes)?;
    if reference.kind!=ChunkKind::CLOSURE{return Err("E_INTEGRITY: actual frozen export closure kind".into());}
    let chunk=source.reader.get_bounded(pin,b.limits.memory_bytes/4,b.cancellation())?;
    Closure::from_bytes_bounded(&chunk.bytes,b.limits.memory_bytes/4)
}

/// Compare actual immutable records and closure edges. A status flag or a
/// remembered admission receipt cannot establish operational equivalence.
pub(in crate::native_session) fn memory_only_between(before:&PackageSnapshot,after:&PackageSnapshot,b:&mut Budget<'_>)->Result<()> {
    if before.revision()==after.revision(){return Ok(());}
    let(left,lref)=profile_reference(before,b)?;let(right,rref)=profile_reference(after,b)?;
    if left["id"]!=right["id"]||memory_profile(&left)?!=memory_profile(&right)?{return Err("E_REBASE_REQUIRED: Creator operative profile changed after its frozen work began".into());}
    let mut a=before.reader.manifest().manifest.clone();let mut z=after.reader.manifest().manifest.clone();
    a.parents.clear();z.parents.clear();a.validation_receipts.clear();z.validation_receipts.clear();
    a.semantic_roots.remove("objects");z.semantic_roots.remove("objects");
    if a.exports.keys().collect::<Vec<_>>()!=z.exports.keys().collect::<Vec<_>>(){return Err("E_REBASE_REQUIRED: Creator export catalog changed".into());}
    for(name,old)in &a.exports{
        let current=z.exports.get_mut(name).ok_or("E_INTEGRITY: actual memory export comparison")?;
        if old.object!=current.object||old.contract!=current.contract||old.policy!=current.policy{return Err("E_REBASE_REQUIRED: Creator export authority or contract changed".into());}
        if old.closure!=current.closure{
            let original=closure(before,old.closure,b)?;let mut replacement=closure(after,current.closure,b)?;
            for edge in &mut replacement.roots{if edge.class==DependencyClass::Operative&&edge.target==rref{edge.target=lref;}}
            if original!=replacement{return Err("E_REBASE_REQUIRED: Creator callable closure changed beyond its actual memory profile".into());}
            current.closure=old.closure;
        }
    }
    if a!=z{return Err("E_REBASE_REQUIRED: Creator typed architecture, parameters, imports or authority changed".into());}
    // Both scans are bounded pages; old episodes are immutable, and only new
    // experience records may appear. No whole collection is materialized.
    for(old,new,forward)in [(before,after,true),(after,before,false)]{
        let mut cursor=None;loop{
            let page=old.scan("objects",cursor.as_deref(),64,b)?;if page.is_empty(){break;}
            let retained=page.iter().try_fold(0u64,|sum,(_,row)|->Result<u64>{sum.checked_add(crate::native_program::value_bytes(row,b.limits.memory_bytes,0)?+512)
                .filter(|n|*n<=b.limits.memory_bytes/4).ok_or_else(||"E_RESOURCE_EXHAUSTED: frozen memory-equivalence page".into())})?;
            let maximum=b.limits.memory_bytes;b.limits.memory_bytes=maximum.checked_sub(retained).ok_or("E_RESOURCE_EXHAUSTED: frozen record comparison")?;
            let compared=(||->Result<()>{for(id,row)in &page{b.charge(1,0)?;if row["id"]==left["id"]{continue;}
                match new.record("objects",id,b)?{
                    Some(other)if other==*row=>{},
                    None if !forward&&row["type"]=="evolution:experience"=>{},
                    _=>return Err("E_REBASE_REQUIRED: a frozen operative object or remembered episode changed".into()),
                }}Ok(())})();b.limits.memory_bytes=maximum;compared?;
            cursor=page.last().map(|(id,_)|id.clone());if page.len()<64{break;}
        }
    }Ok(())
}
fn source_scope(source:&Value)->Value{
    let mut handle=source["resource"].clone();if let Some(fields)=handle.as_object_mut(){fields.retain(|name,_|!matches!(name.as_str(),"lease"|"lease_epoch"|"generation"));}
    json!({"kind":source["kind"],"resource":handle,"sha256":source["sha256"],"digest":source["digest"],"bytes":source["bytes"],"mime":source["mime"],
        "rightsReceipt":source["rightsReceipt"],"provenance":source["provenance"],"groups":source["groups"],"canonicalAssetId":source["canonicalAssetId"]})
}
fn public_candidate(state:&Value)->Value{
    let value=&state["candidate"];json!({"namespace":value["namespace"],"revision":value["revision"],"object":value["object"],
        "manifestChunk":value["manifestChunk"],"sha256":value["candidateSha256"],"bytes":value["candidateBytes"],"profile":value["profile"]})
}
fn learnable_phase(phase:&str)->bool{matches!(phase,"construction"|"fitting"|"assembly"|"materialization"|"retained")}
fn error_class(error:Option<&str>)->Option<String>{error.map(|message|message.split(':').next().unwrap_or("unclassified-runtime-failure").chars().take(128).collect())}

fn snapshot(state:&Value,phase:&str,details:bool,b:&mut Budget<'_>)->Result<Value>{
    let mut value=json!({"phase":state["phase"],"candidate":public_candidate(state),"sourceEvidenceDigest":digest("creator-experience-sources",&state["sourceEvidence"],b)?,
        "fittingDigest":digest("creator-experience-fit",&state["fitting"],b)?,"nativeCandidateDigest":digest("creator-experience-native-output",&state["native"],b)?});
    if learnable_phase(phase)&&details{
        if matches!(phase,"construction"|"retained"){value["sources"]=state["sourceEvidence"].clone();}
        if phase=="fitting"{value["fitting"]=state["fitting"].clone();value["fittingReceipt"]=state["fittingReceipt"].clone();}
        if matches!(phase,"assembly"|"construction"){value["productionReceipt"]=state["productionReceipt"].clone();}
        value["fittingOperation"]=state["fittingOperation"].clone();value["productionOperation"]=state["productionOperation"].clone();
        // Raw generated chunks and library originals remain referenced by
        // immutable identities; operational memory does not duplicate them.
        value["constructedRecords"]=if let Some(tables)=state["native"]["records"].as_object().filter(|_|matches!(phase,"construction"|"assembly")){
            let mut rows=serde_json::Map::new();for(table,records)in tables{
                let mut entries=serde_json::Map::new();for(id,record)in records.as_object().ok_or("E_TYPE: actual constructed record catalog")?{
                    entries.insert(id.clone(),json!({"type":record["type"],"digest":digest("creator-experience-record",record,b)?}));
                }rows.insert(table.clone(),Value::Object(entries));}Value::Object(rows)
        }else{Value::Null};
    }else if !learnable_phase(phase){
        // Even held-out pass/fail detail is not candidate learning feedback.
        // This distinct audit records that the actual host step happened and
        // its counters; no review result, test input or witness is copied.
        value["independentObservationCount"]=json!(state["observations"].as_array().map(Vec::len).unwrap_or(0));
        value["inspectionCount"]=json!(state["inspection"].as_array().map(Vec::len).unwrap_or(0));
        value["reviewResultRetainedByIndependentAuthority"]=json!(state["review"].is_object());
        value["publication"]=json!({"namespace":state["publication"]["namespace"],"revision":state["publication"]["revision"],"published":state["publication"]["published"]});
    }
    Ok(value)
}

impl NativeSession{
    pub(super) fn creator_experience_pin(&mut self,state:Option<&Value>,b:&mut Budget<'_>)->Result<Option<PackageSnapshot>>{
        let Some(state)=state else{return Ok(None)};let baseline=operative::field(state,"baseline")?;
        if baseline==self.source.revision(){return Ok(None);}
        let assignment=&state["experienceAssignment"];
        if assignment["schema"]!=ASSIGNMENT||assignment["preserveFrozenJobs"]!=true{return Err("E_REBASE_REQUIRED: current Creator differs from the original frozen job".into());}
        let reader=Arc::new(memory::open_reader(&self.path,Some(baseline),false,&self.trust,self.resident_bytes()?,b)?);
        let frozen=PackageSnapshot::new(reader);memory_only_between(&frozen,&self.source,b)?;
        let resident=self.resident_bytes()?.checked_add(frozen.reader.resident_bytes()?).ok_or("E_LIMIT: exact frozen Creator source retention")?;
        let old=self.source.revision().to_owned();let owner=self.source.namespace().to_owned();let mut clips=self.clips.lock().map_err(|_|"E_INTERNAL: frozen Creator source scope")?;
        let extent=clips.iter().filter(|((receiver,pin,_,_),_)|receiver==&owner&&pin==&old).try_fold(0u64,|sum,(_,value)|->Result<u64>{
            sum.checked_add(crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?+1024).ok_or_else(||"E_LIMIT: exact frozen Creator source grant retention".into())})?;
        if extent.checked_add(resident).is_none_or(|n|n>self.host_limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: exact original and renewed Creator source scopes".into());}
        let additions=clips.iter().filter(|((receiver,pin,_,_),_)|receiver==&owner&&pin==&old)
            .map(|((receiver,_,source,pin),policy)|((receiver.clone(),baseline.to_owned(),source.clone(),pin.clone()),policy.clone())).collect::<Vec<_>>();
        for(key,value)in additions{if clips.get(&key).is_some_and(|prior|prior!=&value){return Err("E_CONFLICT: original Creator source scope differs from the renewed exact grant".into());}clips.insert(key,value);}drop(clips);
        self.pinned_sources.insert((owner,old),self.source.reader.clone());
        Ok(Some(std::mem::replace(&mut self.source,frozen)))
    }

    pub(super) fn creator_experience_assign(&self,configuration:&Value,state:&mut Value,b:&mut Budget<'_>)->Result<()> {
        let Some(assignment)=configuration.get("experience").filter(|value|!value.is_null())else{return Ok(())};
        if self.task_runtime.as_ref().is_none_or(|host|host["experienceGrant"]!=true)||assignment["schema"]!="asterion.creator-experience-policy/1"||
            assignment["preserveFrozenJobs"]!=true||!assignment["publishMemory"].is_boolean()||assignment["requestRights"]["remember"]!=true||
            !assignment["requestRights"]["learn"].is_boolean()||assignment["maximumEpisodes"].as_u64().is_none_or(|n|n==0){
            return Err("E_PERMISSION: explicit Creator memory, frozen-work and preassigned source rights required".into());
        }
        let partition=operative::field(assignment,"partition")?;let family=operative::field(assignment,"family")?;
        let evidence:BTreeMap<String,Evidence>=serde_json::from_value(assignment["evidence"].clone())?;
        let names=state["request"]["evidence"].as_array().ok_or("E_TYPE: exact Creator requested sources")?;
        let mut bindings=serde_json::Map::new();let mut requested=BTreeSet::new();
        for name in names{requested.insert(name.as_str().ok_or("E_TYPE: exact Creator evidence identity")?.to_owned());}
        if let Some(job)=state["request"]["acquisitionJob"].as_str(){
            let extra=assignment["acquisitionEvidence"].get(job).and_then(Value::as_array).ok_or("E_PERMISSION: acquired Creator input needs upstream preassigned original source rights")?;
            for name in extra{requested.insert(name.as_str().ok_or("E_TYPE: actual acquired evidence identity")?.to_owned());}
        }
        if requested!=evidence.keys().cloned().collect(){return Err("E_EVIDENCE: Creator experience must assign every actual original before observation".into());}
        let protected=configuration["protectedGroups"].as_array().ok_or("E_EVIDENCE: actual protected Creator groups")?;
        for(id,row)in &evidence{
            let source=evidence::actual_source(configuration,id,self.now)?;let expected=if source["kind"]=="original-media"{&source["sha256"]}else{&source["digest"]};
            let groups=source["groups"].as_array().ok_or("E_EVIDENCE: actual original work groups")?.iter()
                .map(|value|value.as_str().map(str::to_owned).ok_or_else(||"E_TYPE: actual original group".into())).collect::<Result<BTreeSet<String>>>()?;
            if expected.as_str()!=Some(row.source_digest.as_str())||row.subject_groups!=groups||row.provenance_group!=operative::field(&source["provenance"],"sourceWork")?||
                row.rights["rightsReceipt"]!=source["rightsReceipt"]||row.rights["remember"]!=true||!row.rights["learn"].is_boolean()||
                !matches!(row.kind,operative::evolution::EvidenceKind::Observation|operative::evolution::EvidenceKind::Authority)||
                protected.iter().any(|value|value.as_str().is_some_and(|group|groups.contains(group)||group==row.provenance_group)){
                return Err("E_PERMISSION: Creator learning assignment differs from actual source work, rights or protected partition".into());
            }
            bindings.insert(id.clone(),source_scope(source));
        }
        let policy=self.check_external_experience_assignment(&evidence,family,partition,b)?;
        state["experienceAssignment"]=json!({"schema":ASSIGNMENT,"owner":state["owner"],"baseline":state["baseline"],"requestDigest":state["requestDigest"],
            "partition":partition,"family":family,"evidence":evidence,"sourceBindings":bindings,"policyDigest":digest("experience-policy",&policy,b)?,
            "hostPolicyDigest":digest("creator-experience-policy",assignment,b)?,"requestRights":assignment["requestRights"],"publishMemory":assignment["publishMemory"],
            "preserveFrozenJobs":true,"maximumEpisodes":assignment["maximumEpisodes"]});
        let statement=json!({"schema":"asterion.creator-experience-origin/1","owner":state["owner"],"job":state["id"],"baseline":state["baseline"],
            "requestDigest":state["requestDigest"],"assignment":state["experienceAssignment"],"purpose":"bind-original-partition-before-first-Creator-stage"});
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: actual Creator source-assignment signature")?;b.charge(6_400_000,0)?;
        let message=digest("creator-experience-origin",&statement,b)?;
        state["experienceOrigin"]=json!({"statement":statement,"proof":{"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(message.as_bytes()).to_bytes())}});
        state["experienceEvents"]=json!([]);state["experienceCursor"]=json!(0);state["experienceStatus"]=json!({"state":"assigned-before-execution","learningPartition":partition,"remembered":0});Ok(())
    }

    pub(super) fn creator_experience_anchor(&self,work:&Work,configuration:&Value,state:&mut Value,b:&mut Budget<'_>)->Result<()> {
        if state["experienceAssignment"].is_null()||state["experienceAnchor"].is_string(){return Ok(());}
        let pointer=operative::transactions::read_json_bounded(&work.root.join("CURRENT"),4096,b)?;let pin=operative::field(&pointer,"state")?;Digest::from_str(pin)?;
        let envelope=operative::transactions::read_json_bounded(&work.root.join(format!("state-{pin}.json")),configuration["maximumStateBytes"].as_u64().ok_or("E_RESOURCE: Creator anchor extent")?,b)?;
        b.charge(6_400_000,0)?;verify_statement(&self.trust,self.source.namespace(),"learning-cycle-state",&envelope["body"],&envelope["proof"])?;
        let original=&envelope["body"];
        if digest("learning-cycle-envelope",&envelope,b)?!=pin||original["sequence"]!=1||!matches!(original["phase"].as_str(),Some("construction"|"retained"))||
            original["sourceEvidence"].is_object()||original["sourceEvidence"].is_array()||original["native"].is_object()||
            original["experienceAssignment"]!=state["experienceAssignment"]||original["requestDigest"]!=state["requestDigest"]||original["baseline"]!=state["baseline"]{
            return Err("E_INTEGRITY: Creator evidence assignment was not durably signed before its first actual stage".into());
        }
        state["experienceAnchor"]=json!(pin);Ok(())
    }

    pub(super) fn creator_experience_before(&self,state:&Value,b:&mut Budget<'_>)->Result<Value>{
        if state["experienceAssignment"].is_null(){return Ok(Value::Null);}
        let phase=operative::field(state,"phase")?;let observed=snapshot(state,phase,false,b)?;let used=b.receipt();
        Ok(json!({"phase":phase,"sequence":state["sequence"],"resources":used,"observed":observed}))
    }

    pub(super) fn creator_experience_observe(&self,configuration:&Value,state:&mut Value,before:Value,error:Option<String>,b:&mut Budget<'_>)->Result<()> {
        if before.is_null(){return Ok(());}
        let assignment=&state["experienceAssignment"];let phase=operative::field(&before,"phase")?;let class=error_class(error.as_deref());
        let evidence:BTreeMap<String,Evidence>=serde_json::from_value(assignment["evidence"].clone())?;
        for(id,row)in &evidence{
            let source=evidence::actual_source(configuration,id,self.now)?;
            if source_scope(source)!=assignment["sourceBindings"][id]||assignment["evidence"][id]["source_digest"].as_str()!=Some(row.source_digest.as_str()){
                return Err("E_STALE: preassigned Creator original identity or rights changed".into());
            }
        }
        let mut learning=learnable_phase(phase)&&assignment["requestRights"]["learn"]==true&&evidence.values().all(|row|row.rights["learn"]==true);
        if learnable_phase(phase){
            let allowed=evidence.values().map(|row|row.source_digest.as_str()).collect::<BTreeSet<_>>();
            for row in state["sourceEvidence"].as_array().into_iter().flatten(){
                let original=row["root"].as_str().ok_or("E_EVIDENCE: actual observed Creator source root")?;
                if !allowed.contains(original){return Err("E_EVIDENCE: an observed Creator source has no pre-execution memory assignment".into());}
            }
        }else{learning=false;}
        let resource=b.receipt();let observation=snapshot(state,phase,true,b)?;let counters=json!({
            "work":resource["work"].as_u64().ok_or("E_TYPE: actual Creator work counter")?.checked_sub(before["resources"]["work"].as_u64().ok_or("E_TYPE: prior Creator work counter")?).ok_or("E_INVARIANT: monotone Creator work")?,
            "readBytes":resource["readBytes"].as_u64().ok_or("E_TYPE: actual Creator read counter")?.checked_sub(before["resources"]["readBytes"].as_u64().ok_or("E_TYPE: prior Creator read counter")?).ok_or("E_INVARIANT: monotone Creator reads")?,
            "outputBytes":resource["outputBytes"].as_u64().ok_or("E_TYPE: actual Creator output counter")?.checked_sub(before["resources"]["outputBytes"].as_u64().ok_or("E_TYPE: prior Creator output counter")?).ok_or("E_INVARIANT: monotone Creator output")?,
            "timing":"not independently measured by this work journal"});
        let mut mechanisms=BTreeMap::new();for selected in [state["request"]["operation"].as_str(),state["fittingOperation"].as_str()].into_iter().flatten(){
            let export=self.source.reader.manifest().manifest.exports.get(selected).ok_or("E_INTEGRITY: actual Creator observed operation")?;
            let record=self.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: actual observed Creator mechanism body")?;
            mechanisms.insert(export.object.to_string(),operative::field(&record["payload"]["body"],"chunk")?.to_owned());
        }
        let state_before=digest("creator-experience-before",&before["observed"],b)?;let state_after=digest("creator-experience-after",&observation,b)?;
        let event_key=json!({"owner":state["owner"],"job":state["id"],"anchor":state["experienceAnchor"],"sequence":before["sequence"],"phase":phase,"before":state_before,"after":state_after,"error":class});
        let id=digest("owned-creator-operational-episode/1",&event_key,b)?;
        let actual=Experience{id:id.clone(),aim:json!({"request":state["request"],"family":assignment["family"],"phase":phase}),
            inputs:evidence.iter().map(|(id,row)|(id.clone(),row.source_digest.clone())).collect(),
            rights:json!({"policyDigest":assignment["policyDigest"],"sourceRights":evidence.iter().map(|(id,row)|(id,&row.rights)).collect::<BTreeMap<_,_>>(),"request":assignment["requestRights"]}),
            mechanisms,seeds:BTreeMap::from([("construction".into(),serde_json::to_string(&state["request"]["seed"])?) ]),
            before:state_before,after:state_after,result:json!({"state":observation,"status":if error.is_some(){"failed"}else{"observed"},
                "scope":if learning{"unaccepted-operational-construction-feedback"}else{"protected-operational-audit"},"independentAcceptance":false}),
            error_class:class,resource_counters:counters,evidence:evidence.keys().cloned().collect(),effects:BTreeSet::from(["creator:private-work".into()])};
        let event=json!({"schema":"asterion.creator-experience-event/1","key":event_key,"experience":actual,"learningAllowed":learning,
            "before":{"native_state":before["observed"]},"after":{"native_state":observation},"sourceAssignment":assignment,
            "producerRevision":state["baseline"],"job":state["id"],"anchor":state["experienceAnchor"],"phase":phase,
            "sealedTruth":false,"independentAcceptance":false,"sourceBytesDuplicated":false});
        let bytes=crate::native_program::value_bytes(&event,b.limits.memory_bytes,0)?;
        if bytes>configuration["maximumStateBytes"].as_u64().unwrap_or(0)/4||bytes>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: complete Creator operational observation retention".into());}
        let maximum=assignment["maximumEpisodes"].as_u64().ok_or("E_RESOURCE: actual Creator experience frontier")?;
        let rows=state["experienceEvents"].as_array_mut().ok_or("E_INTEGRITY: actual Creator experience event queue")?;
        if rows.len()as u64>=maximum{return Err("E_RESOURCE_EXHAUSTED: Creator operational episode grant".into());}rows.push(event);let total=rows.len();
        state["experienceStatus"]=json!({"state":"durable-operational-observation-pending-memory","remembered":state["experienceCursor"],"pending":total});Ok(())
    }

    fn creator_memory_child(&self,b:&mut Budget<'_>)->Result<(NativeSession,memory::Reservation)> {
        let available=self.available_memory()?.min(b.limits.memory_bytes)/2;let reservation=self.reserve_external(available)?;
        if available<8<<20{return Err("E_RESOURCE_EXHAUSTED: actual owner memory append session".into());}
        let mut options=trust_options(&self.trust);options["compute"]=json!(false);options["edit"]=json!(true);options["observedTime"]=json!(self.now);
        options["caller"]=json!("asterion-owned-creator-memory");options["budget"]=serde_json::to_value(&b.limits)?;options["budget"]["memory_bytes"]=json!(available);
        // Select the actual current published vector, not a physical staged
        // head. Joint publication remains a proposal and needs its common CAS.
        let publication=if let Some(prior)=&self.publication{
            let current=operative::transactions::Journal::open_readonly(&prior.journal)?.current_bounded(b)?;
            if prior.coherence.is_some()&&current!=prior.vector{return Err("E_REBASE_REQUIRED: renewed common publication decision required for Creator memory".into());}
            options["revision"]=json!(current.heads.get(self.source.namespace()).ok_or("E_INCOMPLETE: current Creator publication head")?);
            Some(PublicationSnapshot{journal:prior.journal.clone(),participant:prior.participant.clone(),vector:current,coherence:prior.coherence.clone()})
        }else{None};
        let saved=b.limits.memory_bytes;b.limits.memory_bytes=available;let opened=NativeSession::open_metered(&self.path,&options,b);b.limits.memory_bytes=saved;
        let mut child=opened?;
        if child.source.namespace()!=self.source.namespace(){return Err("E_AUTHORITY: Creator memory storage owner changed".into());}
        child.signing=self.signing.clone();child.publication=publication;Ok((child,reservation))
    }

    pub(super) fn creator_experience_enroll(&self,work:&Work,configuration:&Value,state:&mut Value,b:&mut Budget<'_>,_cancel:&Arc<AtomicBool>)->Result<()> {
        if state["experienceAssignment"].is_null(){return Ok(());}
        if state["experienceAssignment"]["publishMemory"]!=true{return Ok(());}
        let count=state["experienceEvents"].as_array().ok_or("E_INTEGRITY: actual Creator event queue")?.len();
        let cursor=usize::try_from(state["experienceCursor"].as_u64().ok_or("E_INTEGRITY: exact Creator memory cursor")?)?;
        if cursor>count{return Err("E_INTEGRITY: Creator memory cursor exceeds its durable observations".into());}if cursor==count{return Ok(());}
        let pin=operative::field(state,"experienceAnchor")?;Digest::from_str(pin)?;
        let envelope=operative::transactions::read_json_bounded(&work.root.join(format!("state-{pin}.json")),configuration["maximumStateBytes"].as_u64().ok_or("E_RESOURCE: Creator assignment anchor")?,b)?;
        b.charge(6_400_000,0)?;verify_statement(&self.trust,self.source.namespace(),"learning-cycle-state",&envelope["body"],&envelope["proof"])?;
        if digest("learning-cycle-envelope",&envelope,b)?!=pin||envelope["body"]["experienceAssignment"]!=state["experienceAssignment"]||envelope["body"]["sequence"]!=1{
            return Err("E_INTEGRITY: actual signed Creator pre-execution assignment anchor changed".into());
        }
        let event=state["experienceEvents"][cursor].clone();let retained=crate::native_program::value_bytes(&event,b.limits.memory_bytes,0)?.checked_mul(2).ok_or("E_LIMIT: actual Creator memory event")?;
        let _event=self.reserve_external(retained)?;
        let result=(||->Result<Value>{let(mut owner,_child)=self.creator_memory_child(b)?;
            let maximum=b.limits.memory_bytes;b.limits.memory_bytes=maximum.min(owner.available_memory()?);
            let appended=owner.append_creator_experience(&state["experienceAssignment"],&event,&envelope,b);b.limits.memory_bytes=maximum;appended
        })();
        match result{
            Ok(receipt)=>{
                let remembered=receipt["published"]==true||receipt["status"]=="already-remembered";
                if remembered{state["experienceCursor"]=json!(cursor+1);}
                state["experienceStatus"]=json!({"state":if remembered{"remembered-operational-feedback"}else{"memory-publication-pending"},"remembered":state["experienceCursor"],
                    "pending":count.saturating_sub(if remembered{cursor+1}else{cursor}),"publication":receipt,"activeProducerRevision":state["baseline"],"activeProducerUnchanged":true,"independentAcceptance":false});
            },
            Err(error)=>{state["experienceStatus"]=json!({"state":"durable-operational-memory-pending","remembered":cursor,"pending":count-cursor,"reason":error.to_string(),
                "activeProducerRevision":state["baseline"],"independentAcceptance":false});}
        }Ok(())
    }
}

#[cfg(test)]mod future_creator_experience{
    use super::*;
    #[test]fn protected_review_and_test_phases_never_enter_candidate_learning(){
        for phase in ["inspection","verification","succession","review","publication","registration"]{assert!(!learnable_phase(phase));}
        for phase in ["construction","fitting","assembly","materialization"]{assert!(learnable_phase(phase));}
    }
    #[test]fn review_projection_does_not_copy_sealed_cases_witnesses_or_truth(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits::default(),&cancel);
        let state=json!({"phase":"publication","candidate":{"namespace":"owner","revision":"candidate"},"review":{"witnesses":{"secret":{"truth":"must not enter learned memory"}}},
            "observations":[{"protected":"actual sealed input"}],"inspection":[{"value":"actual sealed target"}],"plan":{"tasks":[{"input":"sealed"}]}});
        let observed=snapshot(&state,"review",true,&mut b).unwrap();let encoded=serde_json::to_string(&observed).unwrap();
        assert!(!encoded.contains("must not enter"));assert!(!encoded.contains("actual sealed"));assert!(!encoded.contains("witnesses"));assert!(!encoded.contains("tasks"));
        assert_eq!(observed["independentObservationCount"],1);
    }
    #[test]fn operational_equivalence_removes_only_actual_memory_fields(){
        let original=json!({"payload":{"data":{"experienceJournal":{"count":1},"experiencePolicy":{"scope":"old"},"ownedMechanism":"actual-body"}}});
        let mut memory=original.clone();memory["payload"]["data"]["experienceJournal"]=json!({"count":2});assert_eq!(memory_profile(&original).unwrap(),memory_profile(&memory).unwrap());
        memory["payload"]["data"]["ownedMechanism"]=json!("changed-body");assert_ne!(memory_profile(&original).unwrap(),memory_profile(&memory).unwrap());
    }
}
