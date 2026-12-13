//! An independent host-only evaluator for an explicitly routed operation.
//! Only original cases enter this port. Neither a score, signing domain,
//! observation nor a proposed decision can be supplied by a caller.
use super::*;
use crate::native_competence::{Cell,Contract,Observation,Trial};
use crate::operative::evolution::{Evidence,EvidenceKind,MetricPolicy,PairedObservation};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

pub(super) enum Next { Progress(Value), Evaluate(Value) }
const ROLE:&str="semantic-entailment";
const METRIC:&str="half-squared-probability-error";
const CHECK:&str="preserve-correct-decisions";
const CONDITION:&str="independent-family";
const MAX_ROWS:usize=512;
fn one(s:&str)->BTreeSet<String>{BTreeSet::from([s.to_owned()])}
fn hash(data:&[u8])->String{format!("{:x}",Sha256::digest(data))}
fn normalized(text:&str)->String{text.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()}
fn progress(id:&str,phase:&str,done:usize,total:usize)->Next{
    Next::Progress(json!({"schema":"asterion.phone-review/1","allocation":id,"phase":phase,
        "finishedArms":done,"arms":total,"published":false}))
}
fn role_signature(q:&Value,side:&str,b:&mut Budget<'_>)->Result<String>{
    let session=open(q,side,b)?;
    session.phone_structure(b)
}
fn open(q:&Value,side:&str,b:&mut Budget<'_>)->Result<crate::native_session::NativeSession>{
    let target=&q["target"];
    let mut options=q["producerTrust"].clone();
    if options.as_object().is_none_or(|m|m.keys().any(|k|!matches!(k.as_str(),"trustedKeys"|"minimumEpochs"|"revokedKeys"))){
        return Err("E_PERMISSION: isolated observation opening".into())
    }
    options["revision"]=target[side].clone();
    options["preservedBaselineSha256"]=target[format!("{side}Sha256")].clone();
    options["compute"]=json!(true);
    options["budget"]=q["budget"].clone();
    crate::native_session::NativeSession::open_metered(Path::new(operative::field(target,&format!("{side}File"))?),&options,b)
}
fn freeze(q:&Value,id:&str,rows:&[Value],a:&Authority,state:&mut State,parent:Option<String>,b:&mut Budget<'_>)->Result<()>{
    let (namespace,candidate,baseline)=target(q,a,b)?;
    let owner=NamespaceId::from_str(&namespace)?;
    let producer=native_construct::trust(&q["producerTrust"])?;
    let key=a.key.as_ref().ok_or("E_PERMISSION: evaluator signing capability")?.verifying_key().to_bytes();
    if producer.keys.values().any(|keys|keys.contains(&key))||producer.keys.get(&owner)!=a.trust.keys.get(&owner){
        return Err("E_AUTHORITY: producer and independent evaluator must be distinct".into())
    }
    let before=role_signature(q,"baseline",b)?;
    let after=role_signature(q,"candidate",b)?;
    let evaluator=hash(&[include_bytes!("native_phone_review.rs").as_slice(),include_bytes!("native_production_probe.rs").as_slice(),
        include_bytes!("operative/evolution.rs").as_slice(),include_bytes!("native_competence.rs").as_slice()].concat());
    let truth=operative::digest("phone-independent-originals",&q["cases"])?;
    let policy=ReleasePolicy{id:format!("phone/{namespace}/{ROLE}/1"),evaluator_revision:evaluator.clone(),truth_revision:truth,
        alpha:0.05,authorized_scope:one(ROLE),exact_checks:one(CHECK),minimum_coverage:1.0,
        metrics:vec![MetricPolicy{id:METRIC.into(),strata:one(CONDITION),minimum_groups:12,loss_min:0.0,loss_max:1.0,
            allowed_degradation:0.0,required_gain:Some(0.01),alpha_share:1.0}]};
    validate_release(&policy)?;
    let policy_digest=operative::digest("release-policy",&serde_json::to_value(&policy)?)?;
    let mut partition=Partition{construction:BTreeSet::new(),development:BTreeSet::new(),sealed:BTreeSet::new(),
        evidence:BTreeMap::new(),evaluator_revision:evaluator,policy_revision:policy_digest.clone()};
    let excluded:BTreeSet<String>=serde_json::from_value(q["excluded"].clone())?;
    if excluded.is_empty(){return Err("E_EVIDENCE: complete construction history required".into())}
    let mut subjects=BTreeMap::new();let mut groups=BTreeMap::new();let mut keys=BTreeSet::new();
    let mut labels=BTreeSet::new();let mut distinct=BTreeSet::new();
    for row in rows{
        b.charge(2048,0)?;
        let family=normalized(operative::field(row,"family")?);
        if family.is_empty()||family.len()>256{return Err("E_EVIDENCE: independent source family required".into())}
        let group=hash(family.as_bytes());
        let label=row["target"].as_u64().filter(|v|*v<=2).ok_or("E_TYPE: independent relation label")?;
        labels.insert(label);
        let mut fields=Vec::new();
        for field in ["brief","argument","statement"]{
            let original=operative::field(&row["case"],field)?;
            let value=normalized(original);
            if value.is_empty()||original.len()>254||excluded.contains(&hash(value.as_bytes()))||excluded.contains(&hash(original.as_bytes())){
                return Err("E_EVIDENCE: repeated development text or invalid independent case".into())
            }
            // Rephrasing another field cannot turn a previously exposed
            // premise or statement into a fresh qualification family.
            if field!="argument"{
                let token=format!("text:{}",hash(value.as_bytes()));
                if subjects.insert(token.clone(),group.clone()).is_some_and(|prior|prior!=group){
                    return Err("E_EVIDENCE: related material must stay in the same family".into())
                }
                keys.insert(token);
            }
            fields.push(value);
        }
        let input=operative::digest("phone-observed-input",&json!(fields))?;
        let source=operative::digest("phone-independent-source",&json!([input,label]))?;
        if !distinct.insert(input.clone())||excluded.contains(&source)||excluded.contains(&group){
            return Err("E_EVIDENCE: duplicate or exposed independent case".into())
        }
        keys.insert(format!("source:{source}"));keys.insert(format!("provenance:{group}"));keys.insert(format!("subject:{input}"));
        groups.insert(source.clone(),group.clone());
        partition.sealed.insert(source.clone());
        partition.evidence.insert(source.clone(),Evidence{id:source.clone(),kind:EvidenceKind::IndependentWitness,
            source_digest:source,provenance_group:group,derived_from:BTreeSet::new(),subject_groups:one(&input),
            rights:json!({"evaluate":true,"learn":false}),instrument:json!("human-labelled-relation"),
            coordinate_or_time:Value::Null,uncertainty:json!("evaluator-declared"),scope:ROLE.into()});
    }
    if groups.values().collect::<BTreeSet<_>>().len()<12||labels.len()!=3{return Err("E_INCOMPLETE: all three relation labels required".into())}
    partition.validate_bounded(b)?;
    let partition_digest=operative::digest("evidence-partition",&serde_json::to_value(&partition)?)?;
    let limits:Limits=serde_json::from_value(q["budget"].clone())?;
    let scope=one(ROLE);
    let contract=Contract{schema:"asterion.competence-contract/1".into(),profile:"E07".into(),activation:"scoped_components".into(),
        baseline:baseline.clone(),candidate:candidate.clone(),baseline_sha256:operative::field(&q["target"],"baselineSha256")?.into(),
        candidate_sha256:operative::field(&q["target"],"candidateSha256")?.into(),baseline_architecture:before,candidate_architecture:after,
        components:BTreeMap::from([(ROLE.into(),crate::native_competence::Component{before:Some(baseline.clone()),after:Some(candidate.clone()),
            uses:BTreeSet::new(),independently_routable:true,parameters:BTreeSet::new()})]),
        capabilities:BTreeMap::from([(ROLE.into(),crate::native_competence::Capability{components:one(ROLE),conditions:one(CONDITION),
            metrics:one(METRIC),exact_checks:one(CHECK),requirement:"improve".into(),critical:true})]),
        dependencies_before:BTreeMap::new(),dependencies_after:BTreeMap::new(),
        resource_ceilings:BTreeMap::from([("work".into(),limits.work),("readBytes".into(),limits.read_bytes),
            ("outputBytes".into(),limits.output_bytes),("branches".into(),limits.branches)]),
        predecessor_profile:q["predecessor"].as_str().map(String::from)};
    contract.validate(&policy,&scope,b)?;
    let mut parents=BTreeSet::new();
    for old in state.allocations.values().filter(|v|v.namespace==namespace&&v.candidate==baseline){
        if let Some(digest)=&old.competence_profile{
            let prior=a.retained(digest,"competence-profile",b)?;
            contract.preserves_inventory(&serde_json::from_value(prior["contract"].clone())?)?;
            parents.insert(digest.clone());
        }
    }
    if contract.predecessor_profile.as_ref().is_some_and(|p|!parents.contains(p))||(!parents.is_empty()&&contract.predecessor_profile.is_none()){
        return Err("E_SCOPE: exact prior qualification inventory required".into())
    }
    let (trial,weight)=state.sealed.allocate(&policy.id,id,keys)?;
    let allocation=Allocation{id:id.into(),release:policy.id.clone(),trial,weight,policy,policy_digest,partition_digest,
        namespace,candidate,baseline,scope,independent_groups:groups.values().cloned().collect(),evidence_ids:partition.sealed.clone(),
        evidence_groups:groups,state:"allocated".into(),batch_digest:None,review_digest:None,initial_comparison:None,
        competence:Some(contract),competence_profile:None,exposure_digest:None,observation_digest:None,
        diagnostic_contract:None,diagnostic_observation_digest:None,diagnosis_digest:None};
    let frozen=a.envelope("phone-frozen-experiment",&json!({"allocation":allocation,"partition":partition,"cases":rows,
        "excluded":excluded,"budget":q["budget"]}))?;
    a.new_file(&format!("frozen-{id}.json"),&frozen,b)?;
    state.allocations.insert(id.into(),allocation);a.store(state,parent,b)?;Ok(())
}
fn evidence(row:&Value)->Result<(String,String)>{
    let fields=["brief","argument","statement"].iter().map(|name|Ok(normalized(operative::field(&row["case"],name)?))).collect::<Result<Vec<_>>>()?;
    let input=operative::digest("phone-observed-input",&json!(fields))?;
    Ok((operative::digest("phone-independent-source",&json!([input,row["target"]]))?,input))
}
fn arm(q:&Value,a:&Authority,id:&str,index:usize,row:&Value,side:&str,b:&mut Budget<'_>,flag:Arc<AtomicBool>)->Result<()>{
    let name=format!("arm-{id}-{index}.json");
    let started=format!("intent-{id}-{index}.json");
    let intent=json!({"allocation":id,"index":index,"side":side,"revision":q["target"][side]});
    let interrupted=a.root.join(&started).try_exists()?;
    if !interrupted{
        let mark=a.envelope("phone-arm-intent",&intent)?;
        a.new_file(&started,&mark,b)?;
    }
    // A missing result after the durable start is an interrupted attempt,
    // never a reason to run a second, adaptively selected sample.
    let mut result=intent;
    if !interrupted{
        let old=b.limits.clone();
        let mut sub=old.clone();
        sub.work=old.work.saturating_sub(12_000_000);
        sub.output_bytes=old.output_bytes.saturating_sub(65536);
        sub.memory_bytes=old.memory_bytes*3/4;
        b.limits=sub;
        let observed=(||->Result<Value>{
            let session=open(q,side,b)?;
            let probe=json!({"expected":q["target"][side],"namespace":q["target"]["namespace"],
                "case":row["case"],"target":row["target"],"seed":vec![0u8;32]});
            session.phone_observe(&probe,b,flag)
        })();
        b.limits=old;
        b.check()?;
        match observed{
            Ok(value)=>result["observation"]=value,
            Err(error)=>{
                let reason=error.to_string();
                result["failure"]=json!(reason.split(':').next().unwrap_or("failed").chars().take(64).collect::<String>());
            }
        }
        result["resources"]=b.receipt();
    }else{result["failure"]=json!("interrupted-after-intent");}
    b.charge(6_400_000,0)?;
    let envelope=a.envelope("phone-observed-arm",&result)?;
    a.new_file(&name,&envelope,b)
}
fn trial(a:&Authority,allocation:&Allocation,contract:&Contract,row:&Value,index:usize,side:&str,b:&mut Budget<'_>)->Result<(Trial,bool)>{
    let path=a.root.join(format!("arm-{}-{index}.json",allocation.id));
    let envelope=operative::transactions::read_json_bounded(&path,65536,b)?;
    b.charge(6_400_000,0)?;
    let record=a.verify(&envelope,"phone-observed-arm")?;
    let expected=if side=="baseline"{&contract.baseline}else{&contract.candidate};
    if record["allocation"]!=allocation.id||record["index"]!=index||record["side"]!=side||record["revision"]!=expected.as_str(){
        return Err("E_INTEGRITY: mismatched signed observation".into())
    }
    let (source,input)=evidence(row)?;
    let group=allocation.evidence_groups.get(&source).ok_or("E_EVIDENCE: original not allocated")?;
    let mut value=Trial{evidence:source,independent_group:group.clone(),stratum:CONDITION.into(),input_digest:input,
        seed:"00".repeat(32),budget:contract.resource_ceilings.clone(),output_digests:BTreeMap::new(),losses:BTreeMap::new(),
        exact_results:BTreeMap::new(),resources:if record["resources"].is_object(){serde_json::from_value(record["resources"].clone())?}else{BTreeMap::new()},
        completed:false};
    if record.get("failure").is_some(){return Ok((value,false))}
    let observation=&record["observation"];
    if observation["revision"]!=expected.as_str(){return Err("E_INTEGRITY: observed wrong producer".into())}
    let loss=observation["errors"]["squaredProbabilityError"].as_f64().filter(|v|(0.0..=2.0).contains(v)).ok_or("E_NUMERIC: independent squared probability error")?;
    let correct=observation["errors"]["competingLabelsAtOrAboveTruth"].as_u64().ok_or("E_TYPE: independent classification")?==0;
    value.losses.insert(METRIC.into(),loss*0.5);
    value.output_digests.insert(ROLE.into(),operative::field(observation,"outputDigest")?.into());
    value.completed=true;Ok((value,correct))
}
fn signed_batch(q:&Value,a:&Authority,allocation:&Allocation,rows:&[Value],b:&mut Budget<'_>)->Result<Next>{
    let contract=allocation.competence.as_ref().ok_or("E_INTEGRITY: missing contract")?;
    let mut old=Cell{producer:contract.baseline.clone(),producer_sha256:contract.baseline_sha256.clone(),dependencies:BTreeMap::new(),trials:BTreeMap::new()};
    let mut new=Cell{producer:contract.candidate.clone(),producer_sha256:contract.candidate_sha256.clone(),dependencies:BTreeMap::new(),trials:BTreeMap::new()};
    let mut pairs=Vec::new();let mut exact=true;
    for (i,row) in rows.iter().enumerate(){
        let (left,prior)=trial(a,allocation,contract,row,2*i,"baseline",b)?;
        let (mut right,next)=trial(a,allocation,contract,row,2*i+1,"candidate",b)?;
        let protected=left.completed&&right.completed&&(!prior||next);
        right.exact_results.insert(CHECK.into(),protected);exact&=protected;
        if left.completed&&right.completed{
            pairs.push(PairedObservation{metric:METRIC.into(),stratum:CONDITION.into(),independent_group:left.independent_group.clone(),
                baseline_loss:left.losses[METRIC],candidate_loss:right.losses[METRIC]});
        }
        old.trials.insert(i.to_string(),left);new.trials.insert(i.to_string(),right);
    }
    let observed=Observation{allocation:allocation.id.clone(),contract_digest:contract.digest()?,
        cells:BTreeMap::from([("previous/previous".into(),old),("candidate/candidate".into(),new)])};
    let value=serde_json::to_value(observed)?;
    let proof=a.envelope("competence-observation",&value)?;
    a.new_file(&format!("observed-{}.json",allocation.id),&proof,b)?;
    let batch=EvaluationBatch{allocation:allocation.id.clone(),baseline:contract.baseline.clone(),candidate:contract.candidate.clone(),
        evaluator_revision:allocation.policy.evaluator_revision.clone(),truth_revision:allocation.policy.truth_revision.clone(),
        attempted:rows.len()as u64,completed:pairs.len()as u64,observations:pairs,exact_results:BTreeMap::from([(CHECK.into(),exact)]),
        signed_by:a.namespace.clone(),signature:Value::Null};
    let mut body=serde_json::to_value(&batch)?;
    body.as_object_mut().ok_or("E_TYPE: batch")?.remove("signature");
    let signature=a.envelope("evaluation-batch",&body)?;
    body["signature"]=signature["proof"].clone();
    Ok(Next::Evaluate(json!({"target":q["target"],"batch":body,"deliverIndependentOutcome":true,
        "competenceObservation":value,"competenceObservationProof":proof["proof"]})))
}
pub(super) fn advance(q:&Value,a:&Authority,state:&mut State,parent:Option<String>,b:&mut Budget<'_>,flag:Arc<AtomicBool>)->Result<Next>{
    if q["profile"]!="E07"||q["independentCustody"]!=true||q["target"].get("initialRequestDigest").is_some(){
        return Err("E_PERMISSION: separately controlled sealed Writing references required".into())
    }
    let rows=q["cases"].as_array().filter(|rows|(3..=MAX_ROWS).contains(&rows.len())).ok_or("E_LIMIT: sealed observation extent")?;
    if (rows.len()as u64)*131072>b.limits.memory_bytes/2{return Err("E_RESOURCE_EXHAUSTED: observation replay workspace".into())}
    let total=rows.len()*2;
    let id=operative::digest("phone-qualification/1",&json!({"target":q["target"],"issuer":a.namespace,
        "producerTrust":q["producerTrust"],"budget":q["budget"],"cases":rows,"excluded":q["excluded"],"predecessor":q["predecessor"],"profile":q["profile"]}))?;
    if let Some(check)=q.get("historicalReplay"){
        if check["allocation"]!=id||!state.allocations.contains_key(&id){
            return Err("E_STALE: no such retired allocation".into())
        }
    }
    let Some(allocation)=state.allocations.get_mut(&id)else{
        freeze(q,&id,rows,a,state,parent,b)?;
        return Ok(progress(&id,"reserved",0,total))
    };
    if allocation.policy.truth_revision!=operative::digest("phone-independent-originals",&q["cases"])?||
        allocation.policy.evaluator_revision!=hash(&[include_bytes!("native_phone_review.rs").as_slice(),include_bytes!("native_production_probe.rs").as_slice(),
            include_bytes!("operative/evolution.rs").as_slice(),include_bytes!("native_competence.rs").as_slice()].concat()){
        return Err("E_STALE: sealed evidence or native evaluator revision changed".into())
    }
    if let Some(check)=q.get("historicalReplay"){
        // No release verdict or novel observation may come out of this path.
        let certificate=allocation.competence_profile.as_deref().ok_or("E_PENDING: qualified profile required")?;
        if allocation.state!="reviewed"||check["certificate"]!=certificate{
            return Err("E_PERMISSION: exact qualified historical profile required".into())
        }
        let index=usize::try_from(check["index"].as_u64().ok_or("E_TYPE: historical case index")?)?;
        let row=rows.get(index).ok_or("E_SCOPE: historical case")?;
        let contract=allocation.competence.as_ref().ok_or("E_INTEGRITY: retained contract")?;
        let (old,_)=trial(a,allocation,contract,row,index*2+1,"candidate",b)?;
        let expected=old.output_digests.get(ROLE).ok_or("E_INCOMPLETE: historical output")?;
        let session=open(q,"candidate",b)?;
        let observed=session.routed_entailment(&json!({"expected":contract.candidate,"case":row["case"]}),b,flag)?;
        let digest=operative::field(&observed,"outputDigest")?;
        let body=json!({"schema":"asterion.retired-replay/1","allocation":id,"certificate":certificate,
            "candidateSha256":contract.candidate_sha256,"index":index,"historical":true,
            "expected":expected,"actual":digest,"matched":digest==expected.as_str(),"resources":b.receipt()});
        let (receipt,_)=a.record("retired-entailment-replay",&body,b)?;
        return Ok(Next::Progress(json!({"schema":"asterion.retired-replay/1","allocation":id,
            "index":index,"receipt":receipt,"matched":digest==expected.as_str(),"published":false})))
    }
    if allocation.state=="reviewed"{return Ok(Next::Progress(delivery(a,allocation,b)?))}
    if allocation.state=="allocated"{
        let contract=allocation.competence.as_ref().ok_or("E_INTEGRITY: competence contract")?;
        let body=json!({"allocation":id,"contractDigest":contract.digest()?,"candidate":allocation.candidate,
            "baseline":allocation.baseline,"policyDigest":allocation.policy_digest,"partitionDigest":allocation.partition_digest});
        allocation.exposure_digest=Some(operative::digest("competence-exposure",&body)?);
        allocation.state="exposed".into();
        state.sealed.retire(&id)?;
        a.store(state,parent,b)?;
        return Ok(progress(&id,"retired-before-exposure",0,total))
    }
    if !matches!(allocation.state.as_str(),"exposed"|"consumed")||allocation.exposure_digest.is_none(){
        return Err("E_INTEGRITY: sealed observation state".into())
    }
    for i in 0..total{
        b.charge(100,0)?;
        if a.root.join(format!("arm-{id}-{i}.json")).try_exists()?{continue}
        if allocation.state!="exposed"{return Err("E_INTEGRITY: consumed observation disappeared".into())}
        arm(q,a,&id,i,&rows[i/2],if i%2==0{"baseline"}else{"candidate"},b,flag)?;
        return Ok(progress(&id,"observing",i+1,total))
    }
    signed_batch(q,a,allocation,rows,b)
}
