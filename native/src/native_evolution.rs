//! Host-bound independent evaluation authority and durable sealed allocations.
//! Candidate mechanisms have no import for this authority, its signing key,
//! protected evidence, publication policy or ledger directory.
use crate::{native_construct,native_session::{verify_statement,decode_hex},
    neutral::{identity::{Digest,NamespaceId,TrustedKeys},container::{Reader,ReadLimits}},
    operative::{self,Budget,Limits,evolution::{self,Partition,ReleasePolicy,EvaluationBatch,SealedLedger}},Result};
use ed25519_dalek::{Signer,SigningKey};
use fs2::FileExt;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use sha2::{Digest as HashDigest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs::{File,OpenOptions},io::Read,
    path::{Path,PathBuf},str::FromStr,sync::atomic::{AtomicBool,Ordering}};

#[derive(Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Allocation{
    id:String,release:String,trial:u64,weight:f64,policy:ReleasePolicy,policy_digest:String,
    partition_digest:String,namespace:String,candidate:String,baseline:String,scope:BTreeSet<String>,
    independent_groups:BTreeSet<String>,evidence_ids:BTreeSet<String>,state:String,
    batch_digest:Option<String>,review_digest:Option<String>,
}
#[derive(Clone,Default,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct State{epoch:u64,sealed:SealedLedger,allocations:BTreeMap<String,Allocation>,previous:Option<String>}
struct Authority{root:PathBuf,lock:File,namespace:String,trust:TrustedKeys,key:Option<SigningKey>}
impl Authority{
    fn open(q:&Value,write:bool)->Result<Self>{
        let namespace=operative::field(q,"evaluatorNamespace")?.to_owned();let parsed=NamespaceId::from_str(&namespace)?;
        let root=PathBuf::from(operative::field(q,"ledger")?);let trust=native_construct::trust(q)?;
        let key=if write{
            if q["evaluationGrant"]!=true||q["executionAuthorized"]!=true{return Err("E_PERMISSION: separately authorized evaluation phase and evaluator capability required".into());}
            let mut raw=Vec::new();File::open(operative::field(q,"signingKeyFile")?)?.take(33).read_to_end(&mut raw)?;
            if raw.len()!=32{return Err("E_AUTHORITY: evaluator key extent".into());}
            let key=SigningKey::from_bytes(raw.as_slice().try_into()?);raw.fill(0);
            if !trust.keys.get(&parsed).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes()))||trust.revoked.contains(&key.verifying_key().to_bytes()){
                return Err("E_AUTHORITY: trusted independent evaluator signing capability".into());
            }
            std::fs::create_dir_all(&root)?;Some(key)
        }else{None};
        let lock=OpenOptions::new().read(true).write(write).create(write).truncate(false).open(root.join("LOCK"))?;
        Ok(Self{root,lock,namespace,trust,key})
    }
    fn exclusive<T>(&self,action:impl FnOnce()->Result<T>)->Result<T>{
        FileExt::lock_exclusive(&self.lock)?;let result=action();let unlock=FileExt::unlock(&self.lock);
        match result{Ok(value)=>{unlock?;Ok(value)},Err(error)=>Err(error)}
    }
    fn envelope(&self,domain:&str,body:&Value)->Result<Value>{
        let key=self.key.as_ref().ok_or("E_PERMISSION: evaluator write capability")?;
        let digest=operative::digest(domain,body)?;let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        Ok(json!({"issuer":self.namespace,"domain":domain,"body":body,"digest":digest,"proof":{"publicKey":hex(&key.verifying_key().to_bytes()),
            "signature":hex(&key.sign(digest.as_bytes()).to_bytes())}}))
    }
    fn verify(&self,envelope:&Value,domain:&str)->Result<Value>{
        if envelope["issuer"]!=self.namespace||envelope["domain"]!=domain{return Err("E_AUTHORITY: evaluation record scope".into());}
        if envelope.get("digest").is_some_and(|digest|operative::digest(domain,&envelope["body"]).is_ok_and(|actual|*digest!=actual)){
            return Err("E_INTEGRITY: evaluator envelope digest".into());
        }
        verify_statement(&self.trust,&self.namespace,domain,&envelope["body"],&envelope["proof"])?;
        Ok(envelope["body"].clone())
    }
    fn read(path:&Path,maximum:u64)->Result<Value>{
        let mut bytes=Vec::new();File::open(path)?.take(maximum+1).read_to_end(&mut bytes)?;
        if bytes.len() as u64>maximum{return Err("E_RESOURCE_EXHAUSTED: evaluation record extent".into());}
        let value:Value=serde_json::from_slice(&bytes)?;
        if operative::canonical(&value)?!=bytes{return Err("E_INTEGRITY: evaluation canonical encoding".into());}Ok(value)
    }
    fn new_file(&self,name:&str,value:&Value)->Result<()> {
        let bytes=operative::canonical(value)?;let path=self.root.join(name);
        operative::durable::create_immutable(&path,&bytes)
    }
    fn load(&self)->Result<(State,Option<String>)>{
        let pointer=self.root.join("CURRENT");
        match std::fs::metadata(&pointer){
            Err(error)if error.kind()==std::io::ErrorKind::NotFound=>return Ok((State::default(),None)),
            Err(error)=>return Err(error.into()),_=>{}
        }
        let pointer=Self::read(&pointer,4096)?;let digest=operative::field(&pointer,"state")?;decode_hex::<32>(digest)?;
        let envelope=Self::read(&self.root.join(format!("state-{digest}.json")),64<<20)?;
        if operative::digest("evaluator-state-envelope",&envelope)?!=digest{return Err("E_INTEGRITY: evaluator state pointer".into());}
        Ok((serde_json::from_value(self.verify(&envelope,"evaluator-state")?)?,Some(digest.into())))
    }
    fn store(&self,state:&mut State,parent:Option<String>)->Result<String>{
        state.epoch=state.epoch.checked_add(1).ok_or("E_LIMIT: evaluator ledger epoch")?;state.previous=parent;
        let envelope=self.envelope("evaluator-state",&serde_json::to_value(&state)?)?;
        let digest=operative::digest("evaluator-state-envelope",&envelope)?;
        self.new_file(&format!("state-{digest}.json"),&envelope)?;
        let pending=self.root.join(format!("pointer-{digest}.pending"));
        self.new_file(&format!("pointer-{digest}.pending"),&json!({"state":digest}))?;
        operative::durable::replace(&pending,&self.root.join("CURRENT"))?;Ok(digest)
    }
    fn record(&self,domain:&str,body:&Value)->Result<(String,Value)>{
        let envelope=self.envelope(domain,body)?;let digest=operative::digest("evaluator-record",&envelope)?;
        self.new_file(&format!("record-{digest}.json"),&envelope)?;Ok((digest,envelope))
    }
    fn retained(&self,digest:&str,domain:&str)->Result<Value>{
        Ok(self.retained_envelope(digest,domain)?["body"].clone())
    }
    fn retained_envelope(&self,digest:&str,domain:&str)->Result<Value>{
        decode_hex::<32>(digest)?;let envelope=Self::read(&self.root.join(format!("record-{digest}.json")),64<<20)?;
        if operative::digest("evaluator-record",&envelope)?!=digest{return Err("E_INTEGRITY: evaluator record content".into());}
        self.verify(&envelope,domain)?;Ok(envelope)
    }
}

fn validate_release(policy:&ReleasePolicy)->Result<()>{
    if policy.id.is_empty()||policy.metrics.is_empty()||policy.exact_checks.is_empty()||policy.authorized_scope.is_empty()||
        !policy.alpha.is_finite()||policy.alpha<=0.||policy.alpha>=1.||!policy.minimum_coverage.is_finite()||!(0.0..=1.0).contains(&policy.minimum_coverage){
        return Err("E_EVALUATION: incomplete frozen release policy".into());
    }
    let mut ids=BTreeSet::new();let mut shares=0.;
    for metric in &policy.metrics{
        if !ids.insert(&metric.id)||metric.strata.is_empty()||metric.minimum_groups==0||!metric.alpha_share.is_finite()||metric.alpha_share<=0.||
            !metric.loss_min.is_finite()||!metric.loss_max.is_finite()||metric.loss_min>=metric.loss_max||!metric.allowed_degradation.is_finite()||metric.allowed_degradation<0.||
            metric.required_gain.is_some_and(|gain|!gain.is_finite()||gain<=0.){return Err("E_EVALUATION: invalid frozen metric".into());}
        shares+=metric.alpha_share;
    }
    if !shares.is_finite()||shares>1.{return Err("E_EVALUATION: family error shares exceed frozen allowance".into());}Ok(())
}
fn target(q:&Value,authority:&Authority,cancel:&AtomicBool)->Result<(String,String,String)>{
    let namespace=operative::field(&q["target"],"namespace")?;
    if namespace==authority.namespace{return Err("E_EVALUATION: candidate cannot be its own evaluator".into());}
    let candidate=operative::field(&q["target"],"candidate")?;let baseline=operative::field(&q["target"],"baseline")?;
    if candidate==baseline{return Err("E_EVALUATION: identical candidate and baseline".into());}
    let mut profile=None;
    for(key,revision)in [("candidateFile",candidate),("baselineFile",baseline)]{
        let reader=Reader::open_revision(operative::field(&q["target"],key)?,ReadLimits::default(),Digest::from_str(revision)?,|m|authority.trust.authorize(m))?;
        if reader.manifest().manifest.namespace.to_string()!=namespace{return Err("E_AUTHORITY: evaluation target changed independent owner".into());}
        if let Some(expected)=profile{if reader.manifest().manifest.profile!=expected{return Err("E_TYPE: target derivative changed during evolution".into());}}
        profile=Some(reader.manifest().manifest.profile);reader.verify_closure(true,cancel)?;
    }
    Ok((namespace.into(),candidate.into(),baseline.into()))
}
fn frozen_sources(q:&Value,authority:&Authority,policy:&ReleasePolicy,target_namespace:&str,cancel:&AtomicBool)->Result<()>{
    let evaluator=Reader::open_revision(operative::field(q,"evaluatorFile")?,ReadLimits::default(),Digest::from_str(&policy.evaluator_revision)?,|m|authority.trust.authorize(m))?;
    if evaluator.manifest().manifest.namespace.to_string()!=authority.namespace{return Err("E_AUTHORITY: frozen evaluator is not owned by the independent authority".into());}
    evaluator.verify_closure(true,cancel)?;
    let truth=Reader::open_revision(operative::field(q,"truthFile")?,ReadLimits::default(),Digest::from_str(&policy.truth_revision)?,|m|authority.trust.authorize(m))?;
    if truth.manifest().manifest.namespace.to_string()==target_namespace{return Err("E_EVALUATION: candidate-owned truth cannot certify its own evolution".into());}
    truth.verify_closure(true,cancel)?;Ok(())
}
fn evidence_groups(q:&Value,partition:&Partition,budget:&mut Budget<'_>)->Result<(BTreeSet<String>,BTreeSet<String>,BTreeSet<String>)>{
    let ids:BTreeSet<String>=serde_json::from_value(q["evidenceIds"].clone())?;
    if ids.is_empty()||!ids.is_subset(&partition.sealed){return Err("E_EVIDENCE: allocation must select actual sealed evidence".into());}
    let declared=q["independentGroups"].as_object().ok_or("E_EVIDENCE: frozen independent grouping")?;
    let sources=q["evidenceFiles"].as_object().ok_or("E_UNAVAILABLE: authorized sealed evidence bytes")?;
    let mut groups=BTreeSet::new();let mut lineage=BTreeMap::<String,String>::new();let mut retired_keys=BTreeSet::new();
    let maximum=q["maximumEvidenceBytes"].as_u64().unwrap_or(8u64<<30);let mut total=0u64;
    for id in &ids{
        budget.charge(1,0)?;
        let evidence=&partition.evidence[id];let group=declared.get(id).and_then(Value::as_str).filter(|group|!group.is_empty()).ok_or("E_EVIDENCE: missing independent group")?;
        groups.insert(group.to_owned());
        let mut frontier=evidence.derived_from.clone();frontier.insert(id.clone());let mut seen=BTreeSet::new();
        while let Some(ancestor)=frontier.pop_first(){
            budget.charge(1,0)?;
            if !seen.insert(ancestor.clone()){continue;}
            let e=partition.evidence.get(&ancestor).ok_or("E_EVIDENCE: absent sealed source ancestor")?;
            let keys=std::iter::once(format!("source:{}",e.source_digest)).chain(std::iter::once(format!("provenance:{}",e.provenance_group)))
                .chain(e.subject_groups.iter().map(|subject|format!("subject:{subject}")));
            for key in keys{
                if lineage.insert(key.clone(),group.into()).is_some_and(|previous|previous!=group){return Err("E_EVIDENCE: correlated subjects/sources split into allegedly independent groups".into());}
                retired_keys.insert(key);
            }
            frontier.extend(e.derived_from.iter().cloned());
        }
        decode_hex::<32>(&evidence.source_digest)?;
        let path=sources.get(id).and_then(Value::as_str).ok_or("E_UNAVAILABLE: sealed source path is not granted")?;
        let mut file=File::open(path)?;let mut digest=Sha256::new();let mut block=[0u8;65536];
        loop{
            budget.check()?;
            let count=file.read(&mut block)?;if count==0{break;}
            total=total.checked_add(count as u64).filter(|sum|*sum<=maximum).ok_or("E_RESOURCE_EXHAUSTED: authorized sealed source extent")?;
            budget.charge(count as u64,count as u64)?;
            digest.update(&block[..count]);
        }
        if format!("{:x}",digest.finalize())!=evidence.source_digest{return Err("E_INTEGRITY: sealed evidence changed bytes".into());}
    }
    Ok((ids,groups,retired_keys))
}

pub fn request(q:&Value,cancel:&AtomicBool)->Result<Value>{
    let operation=operative::field(q,"operation")?;
    let mut budget=Budget::new(q.get("budget").map(|value|serde_json::from_value::<Limits>(value.clone())).transpose()?.unwrap_or_default(),cancel);
    let request_bytes=crate::native_program::value_bytes(q,budget.limits.memory_bytes,0)?;
    if request_bytes>budget.limits.memory_bytes/2{return Err("E_RESOURCE_EXHAUSTED: independent evaluation request memory".into());}
    budget.limits.memory_bytes-=request_bytes;
    let authority=Authority::open(q,!matches!(operation,"inspect"|"review"))?;
    authority.exclusive(||{
        let(mut state,parent)=authority.load()?;
        match operation{
            "inspect"=>Ok(json!({"epoch":state.epoch,"authority":authority.namespace,
                "allocations":state.allocations.values().map(|a|json!({"id":a.id,"release":a.release,"trial":a.trial,"state":a.state,"candidate":a.candidate,"baseline":a.baseline,"review":a.review_digest})).collect::<Vec<_>>(),
                "sealedGroupsRetired":state.sealed.retired.len()})),
            "allocate"=>{
                let policy:ReleasePolicy=serde_json::from_value(q["policy"].clone())?;validate_release(&policy)?;
                let policy_value=serde_json::to_value(&policy)?;let policy_digest=operative::digest("release-policy",&policy_value)?;
                verify_statement(&authority.trust,&authority.namespace,"release-policy",&policy_value,&q["policyProof"])?;
                let partition:Partition=serde_json::from_value(q["partition"].clone())?;partition.validate_bounded(&mut budget)?;
                if partition.evaluator_revision!=policy.evaluator_revision||partition.policy_revision!=policy_digest{return Err("E_EVALUATION: frozen partition policy/evaluator changed".into());}
                let partition_value=serde_json::to_value(&partition)?;
                verify_statement(&authority.trust,&authority.namespace,"evidence-partition",&partition_value,&q["partitionProof"])?;
                let(namespace,candidate,baseline)=target(q,&authority,cancel)?;
                frozen_sources(q,&authority,&policy,&namespace,cancel)?;
                let scope:BTreeSet<String>=serde_json::from_value(q["scope"].clone())?;
                if scope.is_empty()||!scope.is_subset(&policy.authorized_scope){return Err("E_PERMISSION: evaluation scope outside frozen release".into());}
                let id=operative::field(q,"allocation")?.to_owned();
                if state.allocations.contains_key(&id){return Err("E_EVALUATION: allocation identity already used".into());}
                let(evidence_ids,independent_groups,keys)=evidence_groups(q,&partition,&mut budget)?;
                let(trial,weight)=state.sealed.allocate(&policy.id,&id,keys)?;
                let allocation=Allocation{id:id.clone(),release:policy.id.clone(),trial,weight,policy,policy_digest,partition_digest:operative::digest("evidence-partition",&partition_value)?,
                    namespace,candidate,baseline,scope,independent_groups,evidence_ids,state:"allocated".into(),batch_digest:None,review_digest:None};
                let receipt=authority.envelope("sealed-allocation",&serde_json::to_value(&allocation)?)?;
                state.allocations.insert(id,allocation);authority.store(&mut state,parent)?;
                // This boundary is granted only to the independent evaluator.
                // Candidate-facing Evolution views use aggregate `inspect`.
                Ok(receipt)
            }
            "evaluate"=>{
                let batch:EvaluationBatch=serde_json::from_value(q["batch"].clone())?;
                let mut allocation=state.allocations.get(&batch.allocation).cloned().ok_or("E_EVALUATION: unknown sealed allocation")?;
                if batch.candidate!=allocation.candidate||batch.baseline!=allocation.baseline||batch.signed_by!=authority.namespace{
                    return Err("E_EVALUATION: independent candidate/baseline/evaluator binding".into());
                }
                let mut body=serde_json::to_value(&batch)?;body.as_object_mut().ok_or("E_TYPE: evaluation batch")?.remove("signature");
                verify_statement(&authority.trust,&authority.namespace,"evaluation-batch",&body,&batch.signature)?;
                for observation in &batch.observations{
                    budget.charge(1,0)?;
                    if !allocation.independent_groups.contains(&observation.independent_group)||
                        !allocation.policy.metrics.iter().any(|metric|metric.id==observation.metric&&metric.strata.contains(&observation.stratum)){
                        return Err("E_EVALUATION: observations escape the assigned sealed groups or frozen metrics".into());
                    }
                }
                let batch_digest=operative::digest("evaluation-batch",&body)?;
                if allocation.batch_digest.as_ref().is_some_and(|digest|digest!=&batch_digest){return Err("E_EVALUATION: consumed allocation cannot accept another adaptive trial".into());}
                if let Some(review)=&allocation.review_digest{return Ok(json!({"review":authority.retained_envelope(review,"independent-review")?,"reviewDigest":review,"published":false}));}
                let next_parent=if allocation.state=="allocated"{
                    // Retire before admission. Crash/retry can finish exactly
                    // this signed batch, but never inspect a second candidate.
                    state.sealed.retire(&allocation.id)?;allocation.state="consumed".into();allocation.batch_digest=Some(batch_digest.clone());
                    authority.record("private-evaluation-batch",&serde_json::to_value(&batch)?)?;
                    state.allocations.insert(allocation.id.clone(),allocation.clone());Some(authority.store(&mut state,parent)?)
                }else{parent};
                if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: evaluation allocation retired; exact batch can resume".into());}
                let decision=evolution::admit_bounded(&allocation.policy,&batch,allocation.weight,&allocation.scope,&mut budget,|_|Ok(()))?;
                let review=json!({"namespace":allocation.namespace,"candidate":allocation.candidate,"baseline":allocation.baseline,
                    "scope":allocation.scope,"policyDigest":allocation.policy_digest,"partitionDigest":allocation.partition_digest,
                    "evaluatorRevision":allocation.policy.evaluator_revision,"truthRevision":allocation.policy.truth_revision,
                    "allocation":allocation.id,"trial":allocation.trial,"familyAlphaWeight":allocation.weight,"batchDigest":batch_digest,
                    "decision":decision,"published":false,"retiredToDevelopment":true});
                let(digest,envelope)=authority.record("independent-review",&review)?;
                allocation.review_digest=Some(digest.clone());allocation.state="reviewed".into();state.allocations.insert(allocation.id.clone(),allocation);
                authority.store(&mut state,next_parent)?;
                Ok(json!({"review":envelope,"reviewDigest":digest,"published":false}))
            }
            "review"=>{
                let id=operative::field(q,"allocation")?;let allocation=state.allocations.get(id).ok_or("E_EVALUATION: allocation missing")?;
                let digest=allocation.review_digest.as_ref().ok_or("E_PENDING: independent review not complete")?;
                Ok(json!({"review":authority.retained_envelope(digest,"independent-review")?,"reviewDigest":digest,"published":false}))
            }
            "promotionWitness"=>{
                let id=operative::field(q,"allocation")?;let allocation=state.allocations.get(id).ok_or("E_EVALUATION: allocation missing")?;
                let digest=allocation.review_digest.as_ref().ok_or("E_PENDING: independent review required")?;
                let review=authority.retained(digest,"independent-review")?;
                if review["decision"]["status"]!="eligible_for_authorized_atomic_promotion"{return Err("E_EVALUATION: retain previous operational revision".into());}
                let grant=&q["ownerGrant"];
                verify_statement(&authority.trust,&allocation.namespace,"evolution-publication-grant",&grant["body"],&grant["proof"])?;
                let body=&grant["body"];
                if body["namespace"]!=allocation.namespace||body["baseline"]!=allocation.baseline||body["candidate"]!=allocation.candidate||body["policyDigest"]!=allocation.policy_digest||
                    body["scope"]!=serde_json::to_value(&allocation.scope)?||body["automaticPublication"]!=true{
                    return Err("E_PERMISSION: independent owner promotion scope differs from evaluated change".into());
                }
                let statement=json!({"transaction":q["transaction"],"heads":q["heads"],"namespace":allocation.namespace,
                    "baseline":allocation.baseline,"candidate":allocation.candidate,"scope":allocation.scope,"review":digest,
                    "checks":{"independentEvaluation":true,"frozenPolicy":true,"freshSealedAllocation":true,"protectedCompetence":true,"ownerAuthorized":true}});
                if statement["heads"][&allocation.namespace]!=allocation.candidate{return Err("E_SCOPE: promotion witness target head".into());}
                let envelope=authority.envelope("transaction-witness",&statement)?;
                Ok(json!({"issuer":authority.namespace,"statement":statement,"proof":envelope["proof"],"published":false,
                    "requiredNextOperation":"authorized signed head-vector transaction"}))
            }
            "signPolicy"|"signPartition"|"signBatch"=>{
                let(domain,mut body)=match operation{"signPolicy"=>("release-policy",q["policy"].clone()),
                    "signPartition"=>("evidence-partition",q["partition"].clone()),_=>("evaluation-batch",q["batch"].clone())};
                if operation=="signBatch"{body.as_object_mut().ok_or("E_TYPE: evaluation batch")?.remove("signature");}
                authority.envelope(domain,&body)
            }
            _=>Err("E_UNSUPPORTED: independent evolution authority operation".into()),
        }
    })
}
