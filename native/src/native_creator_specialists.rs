//! Source-scoped original Character specialist orchestration. The owner
//! grants actual operations and semantic input bindings; the native E09
//! constructor consumes their executed output through its existing operative
//! fit bindings. Optional clipped specialists are not replacement E09 engines.
//! No specialist is allowed to create canonical identity or approve a file.
use super::*;

fn actual_original(state:&Value)->Result<Option<&Value>>{
    let mut rows=state["sourceEvidence"].as_array().into_iter().flatten()
        .filter(|row|row["epistemic"]=="retained-original-native-construction");
    let first=rows.next();
    if rows.next().is_some(){return Err("E_EVIDENCE: original specialist work requires one exact retained source".into());}
    Ok(first)
}
fn local_id(v:&Value,key:&str)->Result<String>{
    let id=operative::field(v,key)?;
    if id.is_empty()||id.len()>128||id.chars().any(|c|c.is_control())||id.contains('/'){
        return Err("E_TYPE: bounded specialist route identity".into());
    }
    Ok(id.into())
}
fn pointer<'a>(value:&'a Value,path:&str)->Result<&'a Value>{
    if path.len()>4096||!path.starts_with('/'){return Err("E_SCOPE: exact specialist native pointer".into());}
    value.pointer(path).filter(|v|!v.is_null()).ok_or_else(||"E_EVIDENCE: applicable specialist input or result is unavailable".into())
}
fn native_fragment(path:&str)->bool{
    path=="/candidate/native"||path.starts_with("/candidate/native/")||path.starts_with("/realization/result/objects/")
}
fn safe_native(value:&Value,b:&mut Budget<'_>,depth:u32)->Result<()>{
    b.charge(1,0)?;
    if depth>b.limits.depth.min(64){return Err("E_RESOURCE_EXHAUSTED: specialist native output structure".into());}
    match value{
        Value::Object(m)=>{
            if ["claimsCanonicalTruth","canonicalWrite","canonical_write","independentlyAccepted","receiverModified","receiverAdaptation"]
                .iter().any(|key|m.get(*key)==Some(&Value::Bool(true))){
                return Err("E_AUTHORITY: specialist construction cannot claim canonical truth, mutate receiver or approve itself".into());
            }
            if m.contains_key("lease")&&m.contains_key("namespace")&&m.contains_key("revision")&&m.contains_key("object"){
                return Err("E_PENDING: foreign resource requires an actual portable resource transfer, not an inline specialist handle".into());
            }
            for child in m.values(){safe_native(child,b,depth+1)?;}
        },
        Value::Array(rows)=>for row in rows{safe_native(row,b,depth+1)?;},
        _=>{}
    }
    Ok(())
}
fn applicable(route:&Value,inventory:&Value,b:&mut Budget<'_>)->Result<bool>{
    let roles=route["sourceRoles"].as_array().filter(|v|!v.is_empty()&&v.len()<=16)
        .ok_or("E_SCOPE: actual original specialist applicability roles")?;
    let rows=inventory["rows"].as_array().ok_or("E_EVIDENCE: actual retained native source inventory")?;
    for role in roles{
        let role=role.as_str().filter(|s|!s.is_empty()).ok_or("E_TYPE: original specialist source role")?;
        b.charge(rows.len()as u64,0)?;
        if !rows.iter().any(|r|r["role"]==role&&r["contextEligible"]==false){return Ok(false);}
    }
    Ok(true)
}
fn select_input(binding:&Value,original:&Value,steps:&Value)->Result<Value>{
    let path=operative::field(binding,"pointer")?;
    if binding.as_object().is_none_or(|m|m.len()!=2){return Err("E_SCOPE: exact source or prior specialist result binding".into());}
    if binding["source"]=="original"{
        if !native_fragment(path){return Err("E_SCOPE: specialist must receive actual native original fragments".into());}
        return Ok(pointer(&original["native"],path)?.clone());
    }
    let prior=operative::field(binding,"source")?;
    let step=steps.get(prior).filter(|v|v["state"]=="constructed").ok_or("E_PENDING: specialist dependency has no actual completed construction")?;
    Ok(pointer(&step["value"],path)?.clone())
}

impl NativeSession{
    /// One applicable provider activation per durable step. Reopening checks
    /// the identical owner catalog, source root, ordered frontier and actual
    /// retention grants. Explicit typed input/output maps belong to the
    /// opening owner; no heuristic conversions are invented by the host.
    pub(super) fn creator_original_specialists(&self,configuration:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<bool>{
        let Some(original)=actual_original(state)?else{return Ok(true);};
        let Some(catalog)=configuration.get("originalSpecialists")else{return Ok(true);};
        if configuration["originalSpecialistGrant"]!=true||state["request"]["derivative"]!="K01"||state["request"]["mode"]!="original"{
            return Err("E_PERMISSION: separately owner-granted original Character specialist work required".into());
        }
        let routes=catalog.as_array().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_RESOURCE: original specialist frontier")?;
        let source_root=operative::field(original,"root")?.to_owned();
        if operative::digest("native-retained-methodology-candidate",&original["native"])?!=source_root{
            return Err("E_INTEGRITY: original native source changed".into());
        }
        let scope=operative::digest("native-original-specialist-catalog",&json!({"source":source_root,"routes":catalog,
            "request":state["requestDigest"],"reviewPlan":state["planDigest"]}))?;
        let inventory=super::verify::original_inventory(&original["native"],b)?;
        let mut ids=BTreeSet::new();
        for route in routes{
            b.branch()?;
            let id=local_id(route,"id")?;
            if !ids.insert(id)||route.as_object().is_none_or(|m|m.keys().any(|k|
                !matches!(k.as_str(),"id"|"sourceRoles"|"provider"|"inputs"|"bindings"|"resultPointer"|"seed"))){
                return Err("E_SCOPE: unique exact original specialist route".into());
            }
            let provider=&route["provider"];
            if provider.as_object().is_none_or(|m|m.len()!=3)||route.get("seed").is_none()||
                !route["inputs"].is_object()||!route["bindings"].is_object(){
                return Err("E_SCOPE: pinned specialist operation, input bindings and seed required".into());
            }
            NamespaceId::from_str(operative::field(provider,"namespace")?)?;
            Digest::from_str(operative::field(provider,"revision")?)?;
            operative::field(provider,"operation")?;
            operative::field(route,"resultPointer")?;
        }
        if state["originalSpecialistWork"].is_null(){
            state["originalSpecialistWork"]=json!({"schema":"asterion.native-original-specialist-work/1",
                "sourceRoot":source_root,"scope":scope,"next":0,"steps":{},"complete":false});
            return Ok(false);
        }
        let progress=&state["originalSpecialistWork"];
        if progress["schema"]!="asterion.native-original-specialist-work/1"||progress["scope"]!=scope||progress["sourceRoot"]!=source_root{
            return Err("E_REBASE_REQUIRED: original specialist source or opening provider catalog changed".into());
        }
        let cursor=usize::try_from(progress["next"].as_u64().ok_or("E_INTEGRITY: specialist cursor")?)?;
        let steps=progress["steps"].as_object().ok_or("E_INTEGRITY: specialist result frontier")?;
        if cursor>routes.len()||steps.len()!=cursor||progress["complete"]!=(cursor==routes.len()){
            return Err("E_INTEGRITY: original specialist ordered continuation".into());
        }
        for route in &routes[..cursor]{
            let id=local_id(route,"id")?;
            let step=steps.get(&id).ok_or("E_INTEGRITY: specialist step absent")?;
            if step["routeDigest"]!=operative::digest("native-original-specialist-route",route)?{
                return Err("E_INTEGRITY: retained specialist operation or input scope changed".into());
            }
            if step["state"]=="constructed"{
                if step["receipt"].is_null()||step["valueDigest"]!=operative::digest("native-original-specialist-value",&step["value"])?{
                    return Err("E_INTEGRITY: retained actual specialist result changed".into());
                }
                self.check_output_retention(&step["dependencies"],"export",cancel)?;
            }else if step["state"]!="not-applicable"{return Err("E_INTEGRITY: specialist continuation state".into());}
        }
        if cursor==routes.len(){return Ok(true);}
        let route=&routes[cursor];let id=local_id(route,"id")?;
        let route_digest=operative::digest("native-original-specialist-route",route)?;
        let next=if !applicable(route,&inventory,b)?{
            json!({"state":"not-applicable","routeDigest":route_digest})
        }else{
            let mut inputs=route["inputs"].clone();
            for(role,binding)in route["bindings"].as_object().unwrap(){
                b.branch()?;
                if inputs.get(role).is_some(){return Err("E_SCOPE: specialist input cannot have both literal and native source binding".into());}
                inputs[role]=select_input(binding,original,&progress["steps"])?;
            }
            let provider=&route["provider"];
            let extent=crate::native_program::value_bytes(&inputs,b.limits.memory_bytes,0)?;
            if extent>configuration["maximumEvidenceBytes"].as_u64().unwrap_or(0){
                return Err("E_RESOURCE_EXHAUSTED: exact specialist input extent".into());
            }
            let _reservation=self.reserve_external(extent.checked_mul(2).ok_or("E_LIMIT: specialist inputs")?)?;
            let mut invocation=provider.clone();invocation["inputs"]=inputs.clone();invocation["seed"]=route["seed"].clone();
            let limits=call_limits(configuration,b,self.available_memory()?)?;
            let mut local=Budget::new(limits,cancel);
            let actual=self.invoke_metered(&invocation,&mut local,cancel.clone());
            if actual.is_err(){
                local.work=local.limits.work;local.read_bytes=local.limits.read_bytes;
                local.output_bytes=local.limits.output_bytes;local.branches=local.limits.branches;
            }
            settle(&local,b)?;
            let actual=actual?;
            self.check_output_retention(&actual["dependencies"],"export",cancel)?;
            let value=pointer(&actual["result"],operative::field(route,"resultPointer")?)?;
            safe_native(value,b,0)?;
            if actual["receipt"].is_null(){return Err("E_INTEGRITY: original specialist actual execution receipt absent".into());}
            let extent=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;
            if extent>configuration["maximumEvidenceBytes"].as_u64().unwrap_or(0)||extent>b.limits.memory_bytes/8{
                return Err("E_RESOURCE_EXHAUSTED: actual specialist native result extent".into());
            }
            json!({"state":"constructed","routeDigest":route_digest,"provider":provider,"receipt":actual["receipt"],
                "dependencies":actual["dependencies"],"sourceRoot":source_root,
                "inputsDigest":operative::digest("native-original-specialist-input",&inputs)?,
                "resultPointer":route["resultPointer"],"value":value,
                "valueDigest":operative::digest("native-original-specialist-value",value)?,
                "epistemic":"native-specialist-construction-from-retained-original","independentlyAccepted":false})
        };
        let accumulated=crate::native_program::value_bytes(&state["originalSpecialistWork"],b.limits.memory_bytes,0)?
            .checked_add(crate::native_program::value_bytes(&next,b.limits.memory_bytes,0)?)
            .ok_or("E_LIMIT: retained original specialist frontier")?;
        if accumulated>configuration["maximumEvidenceBytes"].as_u64().unwrap_or(0)||accumulated>b.limits.memory_bytes/8{
            return Err("E_RESOURCE_EXHAUSTED: aggregate original specialist result frontier".into());
        }
        let progress=&mut state["originalSpecialistWork"];
        progress["steps"].as_object_mut().ok_or("E_INTEGRITY: actual specialist results")?.insert(id,next);
        progress["next"]=json!(cursor+1);progress["complete"]=json!(cursor+1==routes.len());
        Ok(false)
    }

    /// The existing portable constructor's fit catalog is an explicit
    /// operative binding mechanism. Preserve specialty results as separate
    /// construction (not empirical recovery), and demand actual use through
    /// the existing reachable-mechanism consumption check.
    pub(super) fn creator_attach_specialists(&self,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()>{
        let progress=&state["originalSpecialistWork"];
        if progress.is_null(){return Ok(());}
        if progress["complete"]!=true{return Err("E_PENDING: original specialist work is not complete".into());}
        let mut additions=BTreeMap::new();
        for(id,step)in progress["steps"].as_object().ok_or("E_INTEGRITY: specialist result catalog")?{
            if step["state"]!="constructed"{continue;}
            b.branch()?;
            self.check_output_retention(&step["dependencies"],"export",cancel)?;
            let key=format!("original-specialist/{id}");
            additions.insert(key,json!({"schema":"asterion.native-fitted-knowledge/1","derivative":"K01",
                "kind":"original-specialist-construction","value":step["value"],"independentlyAccepted":false,
                "sourceScope":{"sourceRoots":[progress["sourceRoot"]],"epistemic":"constructed-not-observed",
                    "provider":step["provider"],"receipt":step["receipt"],"routeDigest":step["routeDigest"],
                    "inputsDigest":step["inputsDigest"],"valueDigest":step["valueDigest"]}}));
        }
        if additions.is_empty(){return Ok(());}
        let mut fit=state["fitting"].clone();
        if !fit.is_object()||fit.as_object().is_some_and(|m|m.is_empty()){
            fit=json!({"sourceRevision":self.source.revision(),"derivative":"K01","state":"native-original-specialist-construction",
                "evidence":state["sourceEvidence"].as_array().ok_or("E_EVIDENCE: actual original construction evidence")?
                    .iter().map(|r|r["root"].clone()).collect::<Vec<_>>(),
                "fittedKnowledge":{},"uncertainty":[],"canonicalWrite":false,"acquisitionPerformed":false});
        }
        let catalog=fit["fittedKnowledge"].as_object_mut().ok_or("E_TYPE: actual native fit catalog")?;
        for(key,value)in additions{
            if let Some(prior)=catalog.get(&key){
                if prior!=&value{return Err("E_INTEGRITY: specialist attempted to replace other actual fitted Knowledge".into());}
            }else{catalog.insert(key,value);}
        }
        state["fitting"]=fit;Ok(())
    }
}

#[cfg(test)]
mod future_original_specialist_scope{
    use super::*;
    #[test]fn specialist_input_cannot_select_non_native_source_or_unfinished_dependency(){
        let original=json!({"native":{"candidate":{"native":{"geometry":{"v":[1,2,3]}}},"metadata":{"forbidden":true}}});
        assert!(select_input(&json!({"source":"original","pointer":"/metadata"}),&original,&json!({})).is_err());
        assert_eq!(select_input(&json!({"source":"original","pointer":"/candidate/native/geometry"}),&original,&json!({})).unwrap(),json!({"v":[1,2,3]}));
        assert!(select_input(&json!({"source":"shape","pointer":"/vertices"}),&original,&json!({"shape":{"state":"not-applicable"}})).is_err());
    }
}
