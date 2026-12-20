//! One constrained export for Studio and independent observation. It consumes
//! an actual leased original, not a flattened thumbnail, answer key, identity
//! claim, or caller-supplied boxes. Canonical decisions are never made here.
use super::*;

const OP:&str="produce/identification";

// This is signed task data, not a K01 appearance model or an executable.
// Keep the original in its own package; never interpret a locator supplied
// by the file as a host path, URI, account, permission, or export to invoke.
pub(super) const TASK_SOURCE:&str="@e08/signed-task-original";

fn task_fields(data:&Value)->Result<(&str,&Value)>{
    let f=&data["knowledgeRun"];
    if f["schema"]!="asterion.knowledge-run/1"||f["tool"]!="E08"{
        return Err("E_TYPE: K01 does not contain a signed E08 task".into())
    }
    let text=f["instruction"].as_str().or_else(||f["text"].as_str())
        .filter(|s|!s.trim().is_empty()).ok_or("E_INCOMPLETE: signed E08 instruction required")?;
    if let (Some(a),Some(z))=(f["instruction"].as_str(),f["text"].as_str()){
        if a!=z{return Err("E_CONFLICT: signed E08 instructions differ".into())}
    }
    let originals=f["originals"].as_array().filter(|v|v.len()==1)
        .ok_or("E_SCOPE: one embedded original is required for this Identification route")?;
    let origin=&originals[0];
    let hash=operative::field(origin,"sha256")?;
    Digest::from_str(hash)?;
    if f.get("sourceSha256").is_some_and(|s|s!=hash)||origin["bytes"].as_u64().unwrap_or(0)==0{
        return Err("E_INTEGRITY: signed E08 original binding differs".into())
    }
    let chunks=origin["chunks"].as_array().filter(|v|!v.is_empty()).ok_or("E_INCOMPLETE: embedded original chunks")?;
    let mut total=0u64;
    for chunk in chunks{
        if chunk.as_object().map(|m|m.len())!=Some(3)||chunk["kind"]!=6{return Err("E_TYPE: whole native chunks required".into())}
        Digest::from_str(operative::field(chunk,"chunk")?)?;
        total=total.checked_add(chunk["bytes"].as_u64().filter(|n|*n>0).ok_or("E_RANGE: empty chunk")?)
            .ok_or("E_LIMIT: E08 chunk extent")?;
    }
    if origin["bytes"].as_u64()!=Some(total){return Err("E_INTEGRITY: incomplete embedded original".into())}
    Ok((text,origin))
}

impl NativeSession{
    pub(super) fn identification_task(&self,resource:bool,b:&mut Budget<'_>)->Result<Value>{
        let m=&self.source.reader.manifest().manifest;
        if self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            self.source.reader.preserved_sha256().is_none()||m.profile!=Some(Profile::Knowledge(1)){
            return Err("E_PERMISSION: independently admitted exact Character Knowledge required".into())
        }
        let profile=m.exports.get("asterion.profile").ok_or("E_INCOMPLETE: missing signed profile")?;
        let row=self.source.record("objects",&profile.object.to_string(),b)?.ok_or("E_INCOMPLETE: missing profile record")?;
        if row["type"]!="asterion:profile"{return Err("E_TYPE: signed K01 profile required".into())}
        let extent=crate::native_program::value_bytes(&row,b.limits.memory_bytes,0)?;
        if extent.checked_mul(3).is_none_or(|n|n>b.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: signed task descriptor".into())}
        b.charge(extent.div_ceil(8)+1,0)?;
        let (brief,source)=task_fields(&row["payload"]["data"])?;
        if resource {return Ok(json!({"size":source["bytes"],"chunks":source["chunks"]}))}
        Ok(json!({"schema":"asterion.signed-e08-input/1","namespace":self.source.namespace(),
            "revision":self.source.revision(),"instruction":brief,"sha256":source["sha256"],
            "bytes":source["bytes"],"resource":TASK_SOURCE}))
    }
}

impl NativeSession{
    fn identification_contract(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let m=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!m.dependencies.is_empty()||
            m.profile!=Some(Profile::Executable(8))||!m.exports.contains_key(OP){
            return Err("E_PERMISSION: signed self-contained Identification edition required".into())
        }
        let profile=m.exports.get("asterion.profile").ok_or("E_INCOMPLETE: Identification export")?;
        let profile=self.source.record("objects",&profile.object.to_string(),b)?.ok_or("E_INCOMPLETE: Identification profile")?;
        let cards=profile["payload"]["content"]["executable.production"].as_array().ok_or("E_TYPE: Identification interfaces")?;
        let mut result=None;
        for id in cards{
            let id=id.as_str().ok_or("E_TYPE: Identification card")?;
            let card=self.source.record("objects",id,b)?.ok_or("E_INCOMPLETE: signed Identification card")?;
            let p=&card["payload"];
            if p["actions"]["produce"]["operation"]!=OP{continue}
            let slot=&p["inputSlots"][0];
            if result.is_some()||p["inputSlots"].as_array().map(Vec::len)!=Some(1)||slot["id"]!="source"||
                slot["required"]!=true||slot["multiple"]!=false||p["identityAuthority"]!=false||
                p["calibration"]!="pending"||p["nativeStateRetained"]!=true||
                slot["maxBytes"].as_u64().unwrap_or(0)==0||p["queryCount"].as_u64().unwrap_or(0)==0||
                p["contextCapacity"].as_u64().unwrap_or(0)==0{
                return Err("E_SCOPE: required single uncalibrated visual observer".into())
            }
            result=Some(json!({"schema":"asterion.identification-route/1","namespace":self.source.namespace(),
                "revision":self.source.revision(),"maximumBytes":slot["maxBytes"],"mimeTypes":slot["acceptedMimeTypes"],
                "maximumBrief":p["contextCapacity"],"queries":p["queryCount"],"operation":OP,"canonicalWrite":false}));
        }
        Ok(result.ok_or("E_INCOMPLETE: signed Identification card unavailable")?)
    }

    pub(crate) fn identification_evidence(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if q["mode"]=="signed-task" {
            if q["expected"]!=self.source.revision(){return Err("E_STALE: selected K01 revision changed".into())}
            return self.identification_task(false,b)
        }
        let contract=self.identification_contract(q,b)?;
        if q["mode"]=="inspect"{return Ok(contract)}
        let original=&q["original"];
        let brief=operative::field(q,"brief")?;
        if q["mode"]!="observe"||brief.trim().is_empty()||brief.len() as u64>contract["maximumBrief"].as_u64().unwrap_or(0)||
            original["state"]!="observed_input"||original["object"]!=original["resource"]||
            original["size"].as_u64().is_none_or(|n|n==0||n>contract["maximumBytes"].as_u64().unwrap_or(0))||
            !matches!(original["mime"].as_str(),Some("image/png"|"image/jpeg"|"image/webp"))||
            !contract["mimeTypes"].as_array().is_some_and(|types|types.contains(&original["mime"])){
            return Err("E_SCOPE: current leased original and fitting observation brief required".into())
        }
        let models=q["knowledge"].as_array().ok_or("E_TYPE: exact comparison roster")?;
        let request=crate::native_program::value_bytes(q,b.limits.memory_bytes,0)?;
        let _hold=self.reserve_external(request.checked_mul(3).and_then(|n|n.checked_add(16384)).ok_or("E_LIMIT: evidence envelope")?)?;
        b.charge(request.div_ceil(16)+1,0)?;
        let mut result=self.derivative_invoke(&json!({"operation":OP,"seed":vec![0u8;32],"inputs":{
            "instruction":brief,"condition":"","prior":"","nativeInputs":{"source":[original]},"visualKnowledge":models}}),b,cancel)?;
        let construction=operative::field(&result,"construction")?;
        let record=self.generated.get(construction).ok_or("E_INCOMPLETE: actual Identification construction")?;
        let observed=&record["payload"];
        if result["namespace"]!=self.source.namespace()||result["revision"]!=self.source.revision()||
            result["published"]!=false||result["state"]!="unaccepted-candidate"||record["type"]!="owned:E08-construction"||
            observed["source_revision"]!=self.source.revision()||observed["schema"]!="asterion.initial-recognition-observation/1"||
            observed["canonical_write"]!=false||observed["empiricalAcceptance"]!="pending"||
            observed["identification"]["status"]!="deferred-review"||!observed["identification"]["identity"].is_null()||
            !observed["identification"]["probability"].is_null()||observed["pixels"]["sourceSha256"]!=original["sha256"]||
            ["namespace","revision","object","sha256","mime","size"].iter().any(|k|observed["source"][*k]!=original[*k])||
            !observed["measurements"]["relational"].is_object()||!observed["observations"]["mask_logits"].is_object()||
            observed["observations"]["mask_logits"]["shape"][1]!=contract["queries"]{
            return Err("E_INTEGRITY: original or producer observation changed".into())
        }
        let appearance=&observed["appearanceComparison"];
        let mut support=Vec::new();
        if models.is_empty(){
            if !appearance.is_null(){return Err("E_INTEGRITY: unexpected roster comparison".into())}
        }else{
            let comparisons=appearance["comparisons"].as_array().ok_or("E_INCOMPLETE: missing Character comparison")?;
            if comparisons.len()!=models.len()||appearance["canonicalWrite"]!=false||appearance["requiresIndependentIdentification"]!=true{
                return Err("E_AUTHORITY: comparisons are evidence, not identification".into())
            }
            for (comparison,model) in comparisons.iter().zip(models){
                if comparison["candidate"]!=model["model"]["identity"]||comparison["status"]!="uncalibrated"||
                    !comparison["identity"].is_null()||["revision","namespace","sha256","taxonomy"].iter().any(|k|comparison[*k]!=model[*k]){
                    return Err("E_INTEGRITY: comparison roster or authority changed".into())
                }
                if comparison["coverage"]=="within-observed-variation"{support.push(comparison["candidate"].clone());}
            }
        }
        result["evidenceRoute"]=contract;
        result["sourceSha256"]=original["sha256"].clone();
        result["appearanceSupport"]=Value::Array(support);
        result["canonicalWrite"]=json!(false);
        result["qualityAccepted"]=json!(false);
        Ok(result)
    }
}

#[cfg(test)]
mod signed_task_tests{
    use super::*;
    #[test] fn signed_task_requires_a_directive_and_exact_embedded_extent(){
        let sha="ab".repeat(32);
        let mut f=json!({"knowledgeRun":{"schema":"asterion.knowledge-run/1","tool":"E08","instruction":"Observe the selected scene.",
            "originals":[{"sha256":sha,"bytes":3,"chunks":[{"chunk":sha,"kind":6,"bytes":3}]}]}});
        assert_eq!(task_fields(&f).unwrap().0,"Observe the selected scene.");
        for (path,replacement) in [("/knowledgeRun/tool",json!("E01")),("/knowledgeRun/instruction",json!("")),
                ("/knowledgeRun/originals/0/bytes",json!(4)),("/knowledgeRun/originals/0/chunks/0/kind",json!(1))]{
            let mut q=f.clone();*q.pointer_mut(path).unwrap()=replacement;
            assert!(task_fields(&q).is_err());
        }
        f["knowledgeRun"]["sourceSha256"]=json!("cd".repeat(32));
        assert!(task_fields(&f).is_err());
        assert!(task_fields(&json!({"visualStudy":{"model":{"kind":"CharacterRegions"}}})).is_err());
    }
}
