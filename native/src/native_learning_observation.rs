//! Actual paired native executions, independent scoring and frozen development
//! description/solve-cost criteria. Candidate claims never supply their score.
use super::*;
use sha2::{Digest as HashDigest,Sha256};

pub(super) fn source_groups(partition:&operative::evolution::Partition,id:&str,b:&mut Budget<'_>)->Result<BTreeSet<String>>{
    let mut groups=BTreeSet::new();let mut frontier=BTreeSet::from([id.to_owned()]);let mut seen=BTreeSet::new();
    while let Some(id)=frontier.pop_first(){
        b.charge(1,0)?;if !seen.insert(id.clone()){continue;}
        let evidence=partition.evidence.get(&id).ok_or("E_EVIDENCE: exact independent source ancestry absent")?;
        groups.insert(format!("source:{}",evidence.source_digest));groups.insert(format!("provenance:{}",evidence.provenance_group));
        for subject in &evidence.subject_groups{groups.insert(format!("subject:{subject}"));}
        frontier.extend(evidence.derived_from.iter().cloned());
        if seen.len()>100_000{return Err("E_RESOURCE_EXHAUSTED: exact evidence ancestry extent".into());}
    }Ok(groups)
}

/// A scorer cannot improve coverage by omitting a difficult metric, or by
/// repeating an easy metric. Every preallocated pair occurs exactly once.
pub(super) fn metrics(case:&Value,rows:&Value,losses:bool)->Result<()> {
    let declared=case["metrics"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual frozen metric pairs")?;
    let mut expected=BTreeSet::new();for row in declared{
        let pair=(operative::field(row,"metric")?.to_owned(),operative::field(row,"stratum")?.to_owned());
        if !expected.insert(pair){return Err("E_EVALUATION: repeated frozen case metric".into());}
    }
    let mut actual=BTreeSet::new();for row in rows.as_array().ok_or("E_TYPE: actual independent metric observations")?{
        let pair=(operative::field(row,"metric")?.to_owned(),operative::field(row,"stratum")?.to_owned());
        if !actual.insert(pair){return Err("E_EVALUATION: repeated independently scored case metric".into());}
        if losses{finite(&row["baseline_loss"])?;finite(&row["candidate_loss"])?;}
    }
    if actual!=expected{return Err("E_EVALUATION: observed metric coverage differs from the frozen case".into());}Ok(())
}

fn paired_source_inputs(declaration:&Value,case_id:&Value,public:Option<Value>,b:&mut Budget<'_>)->Result<Value>{
    // Authenticated side revisions are supplied by the host at the actual
    // entry point, never by the task fixture or as a visible comparison label.
    let mut shared=json!({"case":case_id});
    if let Some(value)=public{shared["evidence"]=value;}
    let fields=declaration.as_object().ok_or("E_TYPE: matched learning invocation inputs must be a named argument object")?;
    b.charge(1,0)?;
    Ok(Value::Object(fields.iter().map(|(key,value)|{
        // A declared revision port is replaced by the corresponding exact
        // pin for each arm; do not evaluate the fixture's placeholder.
        let bound=if key=="revision"{Value::Null}else{bind(value,&shared,b,1)?};
        Ok((key.clone(),bound))
    }).collect::<Result<_>>()?))
}
fn work(value:&Value)->Result<u64>{
    value["receipt"]["fuel"].as_u64().and_then(|fuel|fuel.checked_add(value["receipt"]["hostWork"].as_u64()?))
        .ok_or_else(||"E_EVIDENCE: actual execution work receipt".into())
}
fn description(reader:&Reader,operations:&Value,weights:&Value,b:&mut Budget<'_>)->Result<Value>{
    let names=operations.as_array().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_TYPE: frozen description-cost operation scope")?;
    let mut roots=BTreeSet::new();for name in names{
        let name=name.as_str().ok_or("E_TYPE: description operation")?;
        roots.insert(reader.manifest().manifest.exports.get(name).ok_or("E_INCOMPLETE: candidate lost a described exported mechanism")?.closure);
    }
    let memory=b.limits.memory_bytes/4;let maximum=b.limits.read_bytes.saturating_sub(b.read_bytes);let cancel=b.cancellation();
    let materialized=crate::native_storage::plan(reader,&roots,neutral::closure::Limits{chunks:usize::try_from(memory/512)?.min(1_000_000),
        bytes:maximum,depth:128,include_replay:false,include_optional:false,memory_bytes:memory},b)?;
    let mut bytes=0u64;let mut weighted=0.0;let mut by_kind=BTreeMap::<String,u64>::new();
    for reference in materialized.chunks.values(){
        bytes=bytes.checked_add(reference.raw_bytes).ok_or("E_LIMIT: actual description bytes")?;
        let kind=reference.kind.0.to_string();let weight=finite(&weights[&kind])?;
        if weight<0.0{return Err("E_EVALUATION: negative frozen native description weight".into());}
        weighted+=weight*reference.raw_bytes as f64;
        let slot=by_kind.entry(kind).or_default();*slot=slot.checked_add(reference.raw_bytes).ok_or("E_LIMIT: native description extent")?;
    }
    if !weighted.is_finite(){return Err("E_RESOURCE_EXHAUSTED: weighted native description range".into());}
    Ok(json!({"bytes":bytes,"weightedBytes":weighted,"kinds":by_kind,"roots":roots.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "measurement":"actual materialized operative closure bytes","uniqueChunks":materialized.chunks.len()}))
}

pub(super) fn batch(plan:&Value,state:&Value)->Result<Value>{
    let mut observations=Vec::new();let mut exact=BTreeMap::new();let mut attempted=0u64;let mut completed=0u64;
    for key in plan["releasePolicy"]["exact_checks"].as_array().ok_or("E_TYPE: frozen exact release predicates")?{
        exact.insert(key.as_str().ok_or("E_TYPE: exact release key")?.to_owned(),true);
    }
    let cases=plan["sealed"]["cases"].as_array().ok_or("E_TYPE: protected frozen cases")?;
    let results=state["sealedResults"].as_array().ok_or("E_TYPE: observed protected cases")?;
    if cases.len()!=results.len(){return Err("E_PENDING: every allocated protected case needs its actual observation".into());}
    for(case,result)in cases.iter().zip(results){
        if result["case"]!=case["id"]||result["independentGroup"]!=case["independentGroup"]||result["sealed"]!=true{
            return Err("E_EVIDENCE: protected result no longer matches its frozen case".into());
        }
        attempted+=1;if result["completed"]==true{completed+=1;}
        metrics(case,&result["observations"],true)?;
        for(key,passes)in &mut exact{*passes&=result["exactResults"][key]==true;}
        for row in result["observations"].as_array().ok_or("E_TYPE: actual independently scored observations")?{
            observations.push(json!({"metric":row["metric"],"stratum":row["stratum"],"independent_group":case["independentGroup"],
                "baseline_loss":row["baseline_loss"],"candidate_loss":row["candidate_loss"]}));
        }
    }
    Ok(json!({"candidate":state["candidate"]["revision"],"baseline":state["baseline"],"evaluator_revision":plan["releasePolicy"]["evaluator_revision"],
        "truth_revision":plan["releasePolicy"]["truth_revision"],"allocation":state["id"],"observations":observations,"exact_results":exact,
        "attempted":attempted,"completed":completed,"signed_by":state["plan"]["evaluatorNamespace"],"signature":null}))
}

impl NativeSession{
    fn learning_evidence(&self,configuration:&Value,plan:&Value,id:&str,public:bool,b:&mut Budget<'_>)->Result<Value>{
        let partition:operative::evolution::Partition=serde_json::from_value(plan["partition"].clone())?;
        let evidence=partition.evidence.get(id).ok_or("E_EVIDENCE: frozen actual evidence declaration absent")?;
        if evidence.rights["evaluate"]!=true{return Err("E_PERMISSION: actual source has no independent evaluation use grant".into());}
        if public{
            if evidence.rights["candidateInput"]!=true||partition.sealed.contains(id){return Err("E_PERMISSION: protected evidence cannot be a candidate input".into());}
            let groups=source_groups(&partition,id,b)?;
            for sealed in &partition.sealed{if !source_groups(&partition,sealed,b)?.is_disjoint(&groups){return Err("E_EVIDENCE: public task input shares protected truth lineage or subjects".into());}}
        }
        let path=configuration["evaluationAuthority"]["evidenceFiles"].get(id).and_then(Value::as_str).ok_or("E_PERMISSION: exact independent evidence source path not granted")?;
        let maximum=configuration["maximumEvidenceBytes"].as_u64().filter(|n|*n>0).ok_or("E_RESOURCE: actual independent evidence extent grant")?;
        let mut input=File::open(path)?;let size=input.metadata()?.len();
        let working=size.checked_mul(128).and_then(|n|n.checked_add(65536)).filter(|n|*n<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: actual evidence byte projection working set")?;
        if size>maximum{return Err("E_RESOURCE_EXHAUSTED: independent evidence extent".into());}
        let _memory=self.reserve_external(working)?;let mut data=Vec::new();data.try_reserve_exact(usize::try_from(size)?)?;let mut hash=Sha256::new();let mut block=[0u8;65536];
        while (data.len()as u64)<size{
            let count=usize::try_from((size-data.len()as u64).min(block.len()as u64))?;b.charge(count as u64,count as u64)?;
            input.read_exact(&mut block[..count])?;hash.update(&block[..count]);data.extend_from_slice(&block[..count]);
        }
        b.charge(1,1)?;let mut extra=[0u8;1];if input.read(&mut extra)?!=0||format!("{:x}",hash.finalize())!=evidence.source_digest{return Err("E_INTEGRITY: independent evidence bytes changed from the frozen source digest".into());}
        let result=json!({"id":id,"sourceDigest":evidence.source_digest,"bytes":{"nativeBytes":data},"extent":size,"instrument":evidence.instrument,
            "coordinateOrTime":evidence.coordinate_or_time,"scope":evidence.scope,"uncertainty":evidence.uncertainty,"observed":true,"protected":!public});
        b.output(&result)?;Ok(result)
    }
    fn learning_call(&self,child:&NativeSession,request:&Value,configuration:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let requested:Limits=serde_json::from_value(configuration["perCallBudget"].clone())?;
        let limits=self.cycle_limits(configuration,b)?;
        if serde_json::to_value(&limits)?!=serde_json::to_value(&requested)?{return Err("E_RESOURCE_EXHAUSTED: exact frozen paired-call budget cannot be admitted; resume the complete case with another grant".into());}
        b.charge(limits.work,limits.read_bytes)?;
        let mut local=Budget::new(limits.clone(),&cancel);let mut request=request.clone();request["budget"]=serde_json::to_value(&limits)?;
        let result=child.invoke_metered(&request,&mut local,cancel.clone())?;
        if result["namespace"]!=child.source.namespace()||result["revision"]!=child.source.revision(){return Err("E_INTEGRITY: paired execution source changed".into());}
        b.output(&result)?;Ok(result)
    }
    pub(super) fn learning_case(&self,configuration:&Value,plan:&Value,state:&Value,case:&Value,sealed:bool,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let baseline=operative::field(state,"baseline")?;let candidate=&state["candidate"];
        let candidate_revision=operative::field(candidate,"revision")?;
        if Digest::from_str(baseline)?==Digest::from_str(candidate_revision)?{
            return Err("E_EVIDENCE: matched before/after comparison requires a distinct candidate revision".into());
        }
        let mut fixed=self.cycle_limits(configuration,b)?;
        fixed.work=fixed.work.min(b.limits.work.saturating_sub(b.work)/8);fixed.read_bytes=fixed.read_bytes.min(b.limits.read_bytes.saturating_sub(b.read_bytes)/8);
        fixed.output_bytes=fixed.output_bytes.min(b.limits.output_bytes.saturating_sub(b.output_bytes)/8);fixed.memory_bytes=fixed.memory_bytes.min(self.available_memory()?/8).min(b.limits.memory_bytes/8);
        fixed.branches=fixed.branches.min(b.limits.branches.saturating_sub(b.branches)/8);
        if fixed.work==0||fixed.read_bytes==0||fixed.output_bytes==0||fixed.memory_bytes<1<<20{return Err("E_RESOURCE_EXHAUSTED: complete paired observation grant".into());}
        let mut fixed_configuration=configuration.clone();fixed_configuration["perCallBudget"]=serde_json::to_value(&fixed)?;let configuration=&fixed_configuration;
        let public=case["publicEvidenceId"].as_str().map(|id|self.learning_evidence(configuration,plan,id,true,b)).transpose()?;
        let _public=public.as_ref().map(|value|self.reserve_external(crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?)).transpose()?;
        let common=paired_source_inputs(&case["inputs"],&case["id"],public,b)?;
        let _common=self.reserve_external(crate::native_program::value_bytes(&common,b.limits.memory_bytes,0)?.checked_mul(2).ok_or("E_LIMIT: retained paired inputs")?)?;
        let(seed,operation)=(&case["seed"],operative::field(case,"operation")?);
        let execute=|path:&Path,revision:&str,b:&mut Budget<'_>|->Result<Value>{
            let(child,_memory)=self.cycle_child(path,revision,configuration,b)?;
            if child.source.namespace()!=operative::field(state,"owner")?{
                return Err("E_INTEGRITY: matched learning arm is not the frozen owner package".into());
            }
            let mut inputs=common.clone();if inputs.get("revision").is_some(){inputs["revision"]=json!(revision);}
            let clock=operative::tasks::StageClock::start()?;
            let result=self.learning_call(&child,&json!({"operation":operation,"revision":revision,"inputs":inputs,"seed":seed}),configuration,b,cancel.clone())?;
            let timing=clock.elapsed()?;
            Ok(json!({"invocation":result,"timing":timing,"observedWork":work(&result)?}))
        };
        let left=execute(&self.path,baseline,b)?;
        let left_bytes=crate::native_program::value_bytes(&left,b.limits.memory_bytes,0)?;let _left=self.reserve_external(left_bytes)?;
        let right=execute(Path::new(operative::field(candidate,"candidateFile")?),candidate_revision,b)?;
        let right_bytes=crate::native_program::value_bytes(&right,b.limits.memory_bytes,0)?;let _right=self.reserve_external(right_bytes)?;
        let evaluator=&configuration["evaluator"];
        let(scorer,_scorer_memory)=self.cycle_child(Path::new(operative::field(evaluator,"file")?),operative::field(evaluator,"revision")?,configuration,b)?;
        if scorer.source.namespace()==state["owner"]||scorer.source.namespace()!=operative::field(evaluator,"namespace")?{
            return Err("E_EVALUATION: actual score must be issued by the frozen independent owner".into());
        }
        let mut context=json!({"baseline":left,"candidate":right,"case":case,"revision":scorer.source.revision()});
        // The candidate has already finished and its session is closed before
        // protected scorer inputs are bound. Truth is never in its request.
        context["truthRevision"]=plan["releasePolicy"]["truth_revision"].clone();
        context["evidence"]=self.learning_evidence(configuration,plan,operative::field(case,"evidenceId")?,false,b)?;
        let inputs=bind(&case["scorerInputs"],&context,b,0)?;
        let result=self.learning_call(&scorer,&json!({"operation":case["scorerOperation"],"revision":scorer.source.revision(),"inputs":inputs,
            "seed":case["scorerSeed"]}),configuration,b,cancel)?;
        let judged=&result["result"];
        if judged["case"]!=case["id"]||judged["baselineRevision"]!=baseline||judged["candidateRevision"]!=candidate["revision"]||
            judged["independent"]!=true||!judged["exactResults"].is_object()||judged["observations"].as_array().is_none_or(Vec::is_empty){
            return Err("E_EVIDENCE: independent scorer omitted exact case/source/metric observations".into());
        }
        metrics(case,&judged["observations"],true)?;
        let value=json!({"case":case["id"],"independentGroup":case["independentGroup"],"family":case["family"],"sealed":sealed,
            "completed":judged["completed"]==true,"exactResults":judged["exactResults"],"observations":judged["observations"],
            "baselineWork":left["observedWork"],"candidateWork":right["observedWork"],"baselineTiming":left["timing"],"candidateTiming":right["timing"],
            "baselineResultDigest":operative::digest("learning-actual-invocation",&left)?,"candidateResultDigest":operative::digest("learning-actual-invocation",&right)?,
            "evidenceDigest":context["evidence"]["sourceDigest"],"equalInvocationBudget":fixed,
            "scorer":{"namespace":scorer.source.namespace(),"revision":scorer.source.revision(),"mechanism":result["mechanism"],"receipt":result["receipt"]}});
        b.output(&value)?;Ok(value)
    }
    pub(super) fn learning_development(&self,configuration:&Value,plan:&Value,state:&Value,b:&mut Budget<'_>)->Result<Value>{
        let results=state["developmentResults"].as_array().filter(|v|!v.is_empty()).ok_or("E_EVALUATION: actual development observations required")?;
        let cases=plan["development"]["cases"].as_array().ok_or("E_TYPE: frozen development cases")?;
        if cases.len()!=results.len(){return Err("E_PENDING: incomplete development comparison".into());}
        let partition:operative::evolution::Partition=serde_json::from_value(plan["partition"].clone())?;
        let remembered:BTreeSet<String>=serde_json::from_value(state["episodeGroups"].clone())?;
        let mut base_loss=0.0;let mut candidate_loss=0.0;let mut base_work=0.0;let mut candidate_work=0.0;let mut observations=0u64;let mut exact=true;let mut untouched=false;
        for(case,result)in cases.iter().zip(results){
            b.charge(1,0)?;
            if case["id"]!=result["case"]||result["sealed"]!=false{return Err("E_EVIDENCE: actual development case binding changed".into());}
            exact&=result["completed"]==true;
            metrics(case,&result["observations"],true)?;
            for name in plan["releasePolicy"]["exact_checks"].as_array().ok_or("E_TYPE: protected exact predicates")?{exact&=result["exactResults"][name.as_str().ok_or("E_TYPE: exact predicate")?]==true;}
            for row in result["observations"].as_array().ok_or("E_TYPE: measured development loss")?{
                base_loss+=finite(&row["baseline_loss"])?;candidate_loss+=finite(&row["candidate_loss"])?;observations+=1;
            }
            base_work+=result["baselineWork"].as_u64().ok_or("E_EVIDENCE: baseline measured work")? as f64;
            candidate_work+=result["candidateWork"].as_u64().ok_or("E_EVIDENCE: candidate measured work")? as f64;
            untouched|=case["untouchedRelatedTask"]==true&&!state["episodeFamilies"].as_array().is_some_and(|families|families.contains(&case["family"]))&&
                source_groups(&partition,operative::field(case,"evidenceId")?,b)?.is_disjoint(&remembered);
        }
        if observations==0{return Err("E_EVALUATION: no actual independent development loss".into());}
        base_loss/=observations as f64;candidate_loss/=observations as f64;base_work/=results.len()as f64;candidate_work/=results.len()as f64;
        let baseline=memory::open_reader(&self.path,Some(operative::field(state,"baseline")?),false,&self.trust,0,b)?;
        let before=description(&baseline,&plan["descriptionOperations"],&plan["descriptionKindWeights"],b)?;
        drop(baseline);
        let candidate=memory::open_reader(Path::new(operative::field(&state["candidate"],"candidateFile")?),Some(operative::field(&state["candidate"],"revision")?),false,&self.trust,0,b)?;
        let after=description(&candidate,&plan["descriptionOperations"],&plan["descriptionKindWeights"],b)?;
        let development=&plan["development"];let loss=finite(&development["lossWeight"])?;let work=finite(&development["workWeight"])?;let size=finite(&development["descriptionWeight"])?;
        if loss+work+size<=0.0{return Err("E_EVALUATION: frozen development criterion has no measured objective".into());}
        let old=size*finite(&before["weightedBytes"])?+work*base_work+loss*base_loss;
        let new=size*finite(&after["weightedBytes"])?+work*candidate_work+loss*candidate_loss;
        if !old.is_finite()||!new.is_finite(){return Err("E_EVALUATION: nonfinite measured development criterion".into());}
        let accepted=exact&&untouched&&old-new>=finite(&development["minimumGain"])?&&old>new&&base_loss-candidate_loss>=finite(&development["minimumLossGain"])?;
        Ok(json!({"accepted":accepted,"exactPredicates":exact,"untouchedRelatedTask":untouched,"baselineObjective":old,"candidateObjective":new,
            "gain":old-new,"baselineLoss":base_loss,"candidateLoss":candidate_loss,"baselineMeanWork":base_work,"candidateMeanWork":candidate_work,
            "baselineDescription":before,"candidateDescription":after,"frozenCriteria":development,
            "independentProtectedEvaluationStillRequired":true,"canonicalPublication":false}))
    }
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn producer_arguments_only_observe_shared_public_case_evidence(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(Limits{work:100000,read_bytes:100000,output_bytes:100000,memory_bytes:1<<20,depth:32,branches:100},&cancel);
        let case=json!("practice-held-out");let evidence=json!({"publicFact":"new source"});
        let arguments=json!({"condition":{"$observed":"/evidence/publicFact"},"trial":{"$observed":"/case"},"revision":{"$observed":"/baselineRevision"}});
        assert_eq!(paired_source_inputs(&arguments,&case,Some(evidence.clone()),&mut b).unwrap(),
            json!({"condition":"new source","trial":"practice-held-out","revision":null}));
        for pointer in ["/baselineRevision","/candidateRevision","/truthRevision","/truth"]{
            let arguments=json!({"nested":[{"$observed":pointer}]});
            assert!(paired_source_inputs(&arguments,&case,Some(evidence.clone()),&mut b).is_err());
        }
        assert!(paired_source_inputs(&json!([]),&case,None,&mut b).is_err());
    }
    #[test]fn omitted_or_repeated_metric_never_becomes_complete_coverage(){
        let case=json!({"metrics":[{"metric":"identity","stratum":"occluded"},{"metric":"structure","stratum":"all"}]});
        let complete=json!([{"metric":"identity","stratum":"occluded","baseline_loss":0.4,"candidate_loss":0.3},
            {"metric":"structure","stratum":"all","baseline_loss":0.2,"candidate_loss":0.1}]);
        assert!(metrics(&case,&complete,true).is_ok());
        assert!(metrics(&case,&json!([complete[0]]),true).is_err());
        assert!(metrics(&case,&json!([complete[0],complete[0],complete[1]]),true).is_err());
        let mut changed=complete;changed[1]["stratum"]=json!("easy-only");assert!(metrics(&case,&changed,true).is_err());
    }
    #[test]fn independent_grouping_traces_a_shared_ancestor_not_just_example_ids(){
        let evidence=|id:&str,source:&str,parents:BTreeSet<String>|operative::evolution::Evidence{id:id.into(),kind:operative::evolution::EvidenceKind::Observation,
            source_digest:source.into(),provenance_group:format!("provenance-{id}"),derived_from:parents,subject_groups:BTreeSet::from([format!("subject-{id}")]),
            rights:json!({"evaluate":true}),instrument:Value::Null,coordinate_or_time:Value::Null,uncertainty:Value::Null,scope:"quality".into()};
        let partition=operative::evolution::Partition{construction:BTreeSet::new(),development:BTreeSet::new(),sealed:BTreeSet::new(),
            evidence:BTreeMap::from([("root".into(),evidence("root","source-root",BTreeSet::new())),
                ("a".into(),evidence("a","source-a",BTreeSet::from(["root".into()]))),("b".into(),evidence("b","source-b",BTreeSet::from(["root".into()])))]),
            evaluator_revision:"frozen-evaluator".into(),policy_revision:"frozen-policy".into()};
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
        let a=source_groups(&partition,"a",&mut budget).unwrap();let b=source_groups(&partition,"b",&mut budget).unwrap();
        assert!(!a.is_disjoint(&b));assert!(a.contains("source:source-root"));assert!(b.contains("subject:subject-root"));
    }
}
