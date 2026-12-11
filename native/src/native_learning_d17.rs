//! D17's independently frozen worked cohort uses the ordinary signed lessons,
//! retained native measurement files, E09 induction and protected learning cycle.
//! This enrollment does not promote or supply missing empirical measurements.
use super::*;

const KKT:&str="native-weighted-projection-optimality";

fn scope(plan:&Value)->Option<&Value>{plan.get("workedD17")}
fn cohorts(scope:&Value)->Result<BTreeSet<String>>{
    let names=&scope["experienceFamilies"];
    if !names.as_object().is_some_and(|fields|fields.len()==3){
        return Err("E_EVIDENCE: exact D17 cloth, articulated prop and skin attachment cohorts".into());
    }
    let mut families=BTreeSet::new();
    for role in ["clothAnchor","articulatedProp","skinAttachment"]{
        let name=operative::field(names,role)?;
        if name.is_empty()||!families.insert(name.to_owned()){
            return Err("E_EVIDENCE: distinct D17 retained experience families required".into());
        }
    }
    Ok(families)
}
pub(super) fn validate_plan(plan:&Value,b:&mut Budget<'_>)->Result<()>{
    let Some(scope)=scope(plan)else{return Ok(());};
    if !scope.as_object().is_some_and(|fields|fields.len()==4)||
        scope["schema"]!="asterion.worked-d17/1"||plan["provider"]["derivative"]!="E09"||
        !operative::field(&plan["provider"],"operation")?.starts_with("construct/file/E09/")||
        plan["releasePolicy"]["exact_checks"].as_array().is_none_or(|keys|!keys.iter().any(|key|key==KKT)){
        return Err("E_EVALUATION: D17 requires actual E09 native-file induction and protected KKT evaluation".into());
    }
    if operative::field(scope,"mechanism")?.is_empty(){return Err("E_EVIDENCE: exact D17 observed mechanism identity".into());}
    let families=cohorts(scope)?;
    let records=scope["records"].as_array().filter(|v|(2..=64).contains(&v.len()))
        .ok_or("E_EVIDENCE: bounded exact D17 source roots and grants")?;
    let mut roots=BTreeSet::new();
    let mut names=BTreeSet::new();
    for record in records{
        b.branch()?;
        let root=operative::field(record,"root")?;
        if Digest::from_str(root)?.to_string()!=root||!roots.insert(root)||
            !names.insert(operative::field(record,"grant")?)||!record.as_object().is_some_and(|fields|fields.len()==2){
            return Err("E_EVIDENCE: exact independent D17 signed record roster".into());
        }
    }
    let sealed=plan["sealed"]["cases"].as_array().ok_or("E_EVIDENCE: D17 sealed cases")?;
    if !sealed.iter().any(|case|case.get("projectionOptimality").is_some_and(Value::is_object)&&
        case["family"].as_str().is_some_and(|family|!families.contains(family))) {
        return Err("E_EVIDENCE: D17 held-out KKT must exercise an unremembered contact family".into());
    }
    Ok(())
}
pub(super) fn validate_episodes(plan:&Value,families:&BTreeSet<String>)->Result<()>{
    if let Some(scope)=scope(plan){
        let required=cohorts(scope)?;
        if !required.is_subset(families){
            return Err("E_EVIDENCE: D17 requires actual remembered cloth, prop and skin attachment episodes".into());
        }
        let sealed=plan["sealed"]["cases"].as_array().ok_or("E_EVIDENCE: D17 sealed cases")?;
        if !sealed.iter().any(|case|case.get("projectionOptimality").is_some_and(Value::is_object)&&
            case["family"].as_str().is_some_and(|family|!families.contains(family))){
            return Err("E_EVIDENCE: D17 independent held-out contact must remain outside all remembered families".into());
        }
    }
    Ok(())
}
pub(super) fn retained_sources(session:&NativeSession,plan:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Option<Value>>{
    let Some(scope)=scope(plan)else{return Ok(None);};
    let partition:operative::evolution::Partition=serde_json::from_value(plan["partition"].clone())?;
    let mut withheld=BTreeSet::new();
    for id in &partition.sealed{
        withheld.extend(observation::source_groups(&partition,id,b)?);
    }
    let records=session.creator_learning_measurements(&scope["records"],&withheld,b,cancel)?;
    let records_array=records.as_array().ok_or("E_INTEGRITY: reopened D17 measurement records")?;
    let mut expected=BTreeSet::new();
    let mut measurement_roots=BTreeSet::new();
    let mut declarations=0;
    for record in records_array{
        b.branch()?;
        expected.insert(operative::field(record,"root")?.to_owned());
        if let Some(declaration)=crate::native_program::mechanism_induction::declaration(record)?{
            if declaration["schema"]!="asterion.mechanism-measurement-plan/1"||
                declaration["mechanism"]!=scope["mechanism"]||declaration["derivative"]!="E09"{
                return Err("E_EVIDENCE: D17 requires a signed extraction plan for the exact mechanism, not authored equations or raw asserted targets".into());
            }
            declarations+=1;
            measurement_roots.extend(crate::native_program::mechanism_induction::measurement_roots(declaration)?);
        }
    }
    if declarations==0||measurement_roots.is_empty()||!measurement_roots.is_subset(&expected){
        return Err("E_EVIDENCE: admitted D17 source records do not close the signed measurement extraction plan".into());
    }
    Ok(Some(records))
}
pub(super) fn verify_induction(plan:&Value,result:&Value,b:&mut Budget<'_>)->Result<()>{
    let Some(scope)=scope(plan)else{return Ok(());};
    let actual=result["nativeCandidate"]["construction"]["inducedMechanisms"].as_array()
        .ok_or("E_INCOMPLETE: actual E09 D17 portable native mechanism candidate")?;
    let mut matching=actual.iter().filter(|law|law["witness"]["mechanism"]==scope["mechanism"]);
    let candidate=matching.next().ok_or("E_INCOMPLETE: D17 measured law was not constructed")?;
    let witness=&candidate["witness"];
    let rows=witness["measurements"].as_array().ok_or("E_EVIDENCE: actual D17 affine measurements")?;
    let mut roles=BTreeSet::new();
    for row in rows{
        b.branch()?;
        if row["grammar"]=="weighted-affine-kkt"&&row["simpleHypothesisFalsifiedOnSelection"]==true{
            roles.insert(operative::field(row,"role")?);
        }
    }
    let roots:BTreeSet<String>=serde_json::from_value(witness["measurementSourceRoots"].clone())?;
    let declarations:BTreeSet<String>=serde_json::from_value(witness["sourceRoots"].clone())?;
    let read: BTreeSet<&str>=roots.iter().chain(declarations.iter()).map(String::as_str).collect();
    let frozen=scope["records"].as_array().ok_or("E_EVIDENCE: frozen D17 records")?.iter()
        .map(|r|operative::field(r,"root")).collect::<Result<BTreeSet<_>>>()?;
    let target_mechanism=operative::field(candidate,"mechanism")?;
    if matching.next().is_some()||read!=frozen||roles.len()<2||
        witness["abstractions"]["factorizationPerformedOncePerInvocation"]!=true||
        witness["measurementBindings"].as_array().is_none_or(Vec::is_empty)||
        result["nativeCandidate"]["records"]["mechanisms"].get(target_mechanism).is_none(){
        return Err("E_EVIDENCE: D17 candidate does not bind independent original extraction, measured discrimination, and the shared native weighted affine solve".into());
    }
    let enrolled=plan["development"]["cases"].as_array().ok_or("E_EVIDENCE: actual D17 development cases")?.iter()
        .chain(plan["sealed"]["cases"].as_array().ok_or("E_EVIDENCE: actual D17 protected cases")?);
    for case in enrolled.filter(|case|case.get("projectionOptimality").is_some()){
        b.branch()?;
        let operation=operative::field(case,"operation")?;
        if result["nativeCandidate"]["exports"][operation]["object"]!=target_mechanism{
            return Err("E_EVIDENCE: frozen D17 KKT case does not invoke the actual induced native law".into());
        }
    }
    Ok(())
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn unremembered_d17_evidence_cannot_be_filled_by_a_case_label(){
        let mut plan=json!({"workedD17":{"experienceFamilies":{"clothAnchor":"cloth","articulatedProp":"prop","skinAttachment":"skin"}},
            "sealed":{"cases":[{"family":"unseen","projectionOptimality":{}}]}});
        let all=BTreeSet::from(["cloth".to_owned(),"prop".to_owned(),"skin".to_owned()]);
        assert!(validate_episodes(&plan,&all).is_ok());
        let missing=BTreeSet::from(["cloth".to_owned(),"prop".to_owned()]);
        assert!(validate_episodes(&plan,&missing).is_err());
        plan["sealed"]["cases"][0]["family"]=json!("cloth");
        assert!(validate_episodes(&plan,&all).is_err());
    }
}
