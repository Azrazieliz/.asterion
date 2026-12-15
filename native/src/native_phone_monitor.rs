//! One finite post-activation circuit, reserved when the case sheet is
//! signed. This is neither a new experiment nor a source of supervision.
//! Never export scores, answers, media, per-case losses or new certificates.
use super::*;

const DOMAIN:&str="phone-retired-production/1";
const INTENT:&str="phone-retired-production-intent/1";

fn checked(a:&Authority,path:&str,domain:&str,b:&mut Budget<'_>)->Result<Value>{
    let file=a.root.join(path);
    if !file.symlink_metadata()?.is_file(){return Err("E_PERMISSION: isolated monitor receipt".into())}
    let signed=operative::transactions::read_json_bounded(&file,65536,b)?;
    b.charge(6_400_000,0)?;
    a.verify(&signed,domain)
}

fn proof(body:&Value,cached:bool)->Result<Next>{
    let digest=operative::digest(DOMAIN,body)?;
    let status=operative::field(body,"status")?;
    if !matches!(status,"unchanged"|"changed"|"regression"|"interrupted"|"incomplete"){
        return Err("E_INTEGRITY: invalid historical observation status".into())
    }
    let at=&body["intent"];
    Ok(Next::Progress(json!({"schema":"asterion.retired-production/1","allocation":at["allocation"],
        "certificate":at["certificate"],"candidateSha256":at["candidateSha256"],"index":at["index"],
        "receipt":digest,"historical":true,"status":status,"cached":cached,"published":false})))
}

fn result(q:&Value,a:&Authority,allocation:&Allocation,contract:&Contract,row:&Value,slot:usize,
          b:&mut Budget<'_>,flag:Arc<AtomicBool>)->Result<&'static str>{
    let sensor=modalities::instrument(&contract.profile,true)?;
    let (baseline,errors)=trial(a,allocation,contract,row,slot,"candidate",b)?;
    if !baseline.completed{return Err("E_INCOMPLETE: missing retained candidate arm".into())}
    let digest=baseline.output_digests.get(sensor.role).ok_or("E_INCOMPLETE: historical delivered output")?;
    let previous=if sensor.profile=="E09"{
        // Only a verified arm may supply this file. There is NO fallback to
        // minting a fresh namespace if a historical file is missing.
        let name=format!("arm-{}-{slot}.json",allocation.id);
        let mut arm=checked(a,&name,"phone-observed-arm",b)?;
        if arm["allocation"]!=allocation.id||arm["index"]!=slot||arm["side"]!="candidate"||
            arm["observation"]["outputDigest"]!=digest.as_str(){
            return Err("E_STALE: historical issued Knowledge".into())
        }
        Some(arm["observation"]["downstream"]["issued"].take())
    }else{None};
    let observed=observe(q,a,&allocation.id,slot,row,"candidate",b,flag,previous.as_ref())?;
    if observed["revision"]!=contract.candidate||observed["canonicalWrite"]!=false||observed["qualityAccepted"]!=false||
        observed["resolvedInput"]!=baseline.output_digests.get("asterion.request.resolve").ok_or("E_INCOMPLETE: historical request")?.as_str(){
        return Err("E_INTEGRITY: different revision, interpretation or side effects".into())
    }
    modalities::check_export(row,&observed)?;
    let now=&observed["errors"];
    let current=modalities::loss(&sensor,now,row)?;
    let old=*baseline.losses.get(sensor.metric).ok_or("E_INCOMPLETE: historical measurement")?;
    let delivered=operative::field(&observed,"outputDigest")?;
    modalities::physical(delivered)?;
    // A control change destroys comparability; do not count that against
    // the producer. A harmless representation change alone is not a loss.
    if sensor.profile=="E09"&&errors["fixedComparators"]!=now["fixedComparators"]{
        return Ok("incomplete")
    }
    let protected=modalities::preserve(&sensor,&errors,now)?;
    Ok(verdict(protected,current,old,delivered==digest.as_str()))
}

fn verdict(protected:bool,current:f64,old:f64,identical:bool)->&'static str{
    if !protected||current>old{"regression"}else if identical&&current==old{"unchanged"}else{"changed"}
}

pub(super) fn replay(q:&Value,check:&Value,a:&Authority,allocation:&Allocation,rows:&[Value],
                     b:&mut Budget<'_>,flag:Arc<AtomicBool>)->Result<Next>{
    let id=&allocation.id;
    let certificate=allocation.competence_profile.as_deref().ok_or("E_PENDING: historical qualification required")?;
    let contract=allocation.competence.as_ref().ok_or("E_INCOMPLETE: missing activated contract")?;
    let index=usize::try_from(check["index"].as_u64().ok_or("E_TYPE: production history cursor")?)?;
    let row=rows.get(index).ok_or("E_SCOPE: end of approved production monitoring")?;
    if allocation.state!="reviewed"||allocation.exposure_digest.is_none()||allocation.review_digest.is_none()||
        q["productionMonitor"]!="retired-production/1"||contract.activation!="whole_revision"||
        q["profile"]!=contract.profile||check["allocation"]!=id.as_str()||check["certificate"]!=certificate||
        check["candidateSha256"]!=contract.candidate_sha256||q["target"]["candidateSha256"]!=contract.candidate_sha256||
        q["target"]["candidate"]!=contract.candidate||
        q["edition"]["candidate"]["dependencies"]!=serde_json::to_value(&contract.dependencies_after)?{
        return Err("E_PERMISSION: approved exact activated production comparison required".into())
    }
    let stride=width(q);
    let expected=if contract.dependency_changed(){4}else{2};
    if stride!=expected{return Err("E_STALE: changed comparison closure".into())}
    let slot=index.checked_mul(stride).and_then(|v|v.checked_add(stride-1)).ok_or("E_LIMIT: historical arm index")?;
    let name=|i|format!("production-replay-{id}-{i}.json");
    let previous=if index==0{Value::Null}else{
        let prior=checked(a,&name(index-1),DOMAIN,b)?;
        if prior["intent"]["allocation"]!=id.as_str()||prior["intent"]["certificate"]!=certificate||
            prior["intent"]["index"]!=index-1||prior["status"]=="regression"{
            return Err("E_SCOPE: changed or stopped historical sequence".into())
        }
        json!(operative::digest(DOMAIN,&prior)?)
    };
    if check["previous"]!=previous{return Err("E_INTEGRITY: historical sequence is not continuous".into())}
    let intent=json!({"allocation":id,"certificate":certificate,"candidateSha256":contract.candidate_sha256,
        "index":index,"slot":slot,"previous":previous,"historical":true});
    let filename=name(index);
    if a.root.join(&filename).try_exists()?{
        let body=checked(a,&filename,DOMAIN,b)?;
        if body["intent"]!=intent{return Err("E_STALE: different historical production check".into())}
        return proof(&body,true)
    }
    let started=format!("production-intent-{id}-{index}.json");
    let status=if a.root.join(&started).try_exists()?{
        if checked(a,&started,INTENT,b)?!=intent{return Err("E_STALE: historical intent changed".into())}
        "interrupted"
    }else{
        b.charge(6_400_000,0)?;
        a.new_file(&started,&a.envelope(INTENT,&intent)?,b)?;
        let outcome=result(q,a,allocation,contract,row,slot,b,flag);
        b.check()?;
        // A missing observation is not positive evidence of a regression
        // OR preservation. Terminalize that attempted slot without retry.
        outcome.unwrap_or("incomplete")
    };
    let body=json!({"intent":intent,"status":status,"resources":b.receipt()});
    b.charge(6_400_000,0)?;
    a.new_file(&filename,&a.envelope(DOMAIN,&body)?,b)?;
    proof(&body,false)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn changed_bytes_do_not_equal_measured_regression(){
        assert_eq!(verdict(true,0.3,0.3,false),"changed");
        assert_eq!(verdict(true,0.1,0.3,false),"changed");
        assert_eq!(verdict(false,0.2,0.3,false),"regression");
        assert_eq!(verdict(true,0.4,0.3,false),"regression");
        assert_eq!(verdict(true,0.3,0.3,true),"unchanged");
    }
}
