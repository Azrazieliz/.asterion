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
fn resource_paths(route:&Value)->Result<Vec<(String,String,u64)>>{
    let Some(bindings)=route.get("resourceBindings")else{return Ok(Vec::new());};
    let bindings=bindings.as_array().filter(|v|v.len()<=32).ok_or("E_RESOURCE: specialist resource bindings")?;
    let mut result:Vec<(String,String,u64)>=Vec::new();
    for row in bindings{
        let path=operative::field(row,"pointer")?;
        let mime=operative::field(row,"mime")?;
        let maximum=row["maximumBytes"].as_u64().filter(|v|*v>0).ok_or("E_RESOURCE: specialist resource extent grant")?;
        if row.as_object().is_none_or(|m|m.len()!=3)||path.len()>4096||(!path.is_empty()&&!path.starts_with('/'))||
            mime.is_empty()||mime.len()>256||result.iter().any(|(p,_,_)|p==path||p.is_empty()||path.is_empty()||
                path.strip_prefix(p.as_str()).is_some_and(|s|s.starts_with('/'))||
                p.strip_prefix(path).is_some_and(|s|s.starts_with('/'))){
            return Err("E_SCOPE: specialist resource pointers must be exact and disjoint".into());
        }
        result.push((path.to_owned(),mime.to_owned(),maximum));
    }
    Ok(result)
}
fn contains_exact(value:&Value,wanted:&Value,b:&mut Budget<'_>,depth:u32)->Result<bool>{
    b.charge(1,0)?;
    if depth>b.limits.depth.min(64){return Err("E_RESOURCE_EXHAUSTED: specialist operative resource reachability".into());}
    if value==wanted{return Ok(true);}
    match value{
        Value::Array(rows)=>for row in rows{if contains_exact(row,wanted,b,depth+1)?{return Ok(true);}},
        Value::Object(rows)=>for row in rows.values(){if contains_exact(row,wanted,b,depth+1)?{return Ok(true);}},
        _=>{},
    }
    Ok(false)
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
    pub(super) fn creator_original_specialists(&self,work:&Work,configuration:&Value,state:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<bool>{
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
                !matches!(k.as_str(),"id"|"sourceRoles"|"provider"|"inputs"|"bindings"|"resultPointer"|"seed"|"resourceBindings"))){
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
            resource_paths(route)?;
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
                self.check_specialist_resources(step,b,cancel)?;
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
            // Read the actual pinned provider's exported contract; a catalog
            // string cannot substitute a real specialist or grant mutation.
            let snapshot=PackageSnapshot::new(self.source_at(operative::field(provider,"namespace")?,operative::field(provider,"revision")?)?);
            if snapshot.reader.authority()!=AuthorityState::Authorized{return Err("E_AUTHORITY: specialist provider must have actual authorized signed source".into());}
            let export=snapshot.reader.manifest().manifest.exports.get(operative::field(provider,"operation")?)
                .ok_or("E_UNAVAILABLE: pinned specialist operation is not exported")?;
            let mechanism=snapshot.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: pinned specialist mechanism")?;
            let contract:operative::contracts::Contract=serde_json::from_value(mechanism["payload"]["contract"].clone())?;
            let result_path=operative::field(route,"resultPointer")?;
            let result_port=result_path.strip_prefix('/').and_then(|s|s.split('/').next()).ok_or("E_SCOPE: specialist result port")?
                .replace("~1","/").replace("~0","~");
            if export.object.namespace.to_string()!=snapshot.namespace()||!contract.effects.is_empty()||
                !contract.outputs.contains_key(&result_port)||
                inputs.as_object().is_none_or(|m|m.keys().any(|name|!contract.inputs.contains_key(name))){
                return Err("E_PERMISSION: specialist requires an actual pure owned export and declared input/output ports".into());
            }
            let contract_digest=contract.fingerprint()?;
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
            let raw=pointer(&actual["result"],operative::field(route,"resultPointer")?)?;
            let mut value=raw.clone();
            let (resources,spans)=self.capture_specialist_resources(work,configuration,route,&mut value,b,cancel)?;
            safe_native(&value,b,0)?;
            if actual["receipt"].is_null(){return Err("E_INTEGRITY: original specialist actual execution receipt absent".into());}
            let extent=crate::native_program::value_bytes(&value,b.limits.memory_bytes,0)?;
            if extent>configuration["maximumEvidenceBytes"].as_u64().unwrap_or(0)||extent>b.limits.memory_bytes/8{
                return Err("E_RESOURCE_EXHAUSTED: actual specialist native result extent".into());
            }
            json!({"state":"constructed","routeDigest":route_digest,"provider":provider,"receipt":actual["receipt"],
                "dependencies":actual["dependencies"],"sourceRoot":source_root,
                "inputsDigest":operative::digest("native-original-specialist-input",&inputs)?,
                "resultPointer":route["resultPointer"],"contractDigest":contract_digest,"rawResultDigest":operative::digest("native-specialist-raw-result",raw)?,
                "value":value,"resources":resources,"spans":spans,
                "valueDigest":operative::digest("native-original-specialist-value",&value)?,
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

    fn specialist_resource_info(&self,handle:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        if handle.as_object().is_none_or(|m|m.keys().any(|k|!matches!(k.as_str(),"namespace"|"revision"|"object"|"lease"|"lease_epoch"|"generation"|"selector"|"native_type"))){
            return Err("E_TYPE: exact specialist resource handle required".into());
        }
        if handle.get("selector").is_some_and(|s|s.as_str()!=Some("")){return Err("E_SCOPE: portable resource transfer requires the entire actual resource".into());}
        let namespace=operative::field(handle,"namespace")?;
        NamespaceId::from_str(namespace)?;
        Digest::from_str(operative::field(handle,"revision")?)?;
        let object=SemanticId::from_str(operative::field(handle,"object")?)?;
        if object.namespace.to_string()!=namespace{return Err("E_SCOPE: resource object owner".into());}
        let mut query=handle.clone();query["id"]=handle["object"].clone();query["operation"]=json!("resourceInfo");query["retention"]=json!("export");
        let answer=self.query_metered(&query,b,cancel.clone())?;
        if answer["namespace"]!=handle["namespace"]||answer["revision"]!=handle["revision"]{return Err("E_STALE: specialist resource pin".into());}
        let info=&answer["info"];let bytes=info["size"].as_u64().filter(|v|*v>0).ok_or("E_RESOURCE: specialist resource bytes")?;
        Digest::from_str(operative::field(info,"sha256")?)?;
        let refs=info["chunks"].as_array().filter(|r|!r.is_empty()&&r.len()<=65536)
            .ok_or("E_PENDING: specialist output must expose persistent native byte chunks")?;
        let mut total=0u64;
        for r in refs{
            b.charge(1,0)?;
            Digest::from_str(operative::field(r,"chunk")?)?;
            if r["kind"]!=ChunkKind::NATIVE.0{return Err("E_TYPE: specialist resource chunk kind".into());}
            total=total.checked_add(r["bytes"].as_u64().filter(|v|*v>0).ok_or("E_RESOURCE: specialist chunk extent")?).ok_or("E_LIMIT: specialist bytes")?;
        }
        if total!=bytes{return Err("E_INTEGRITY: specialist resource descriptor does not cover its actual bytes".into());}
        Ok(json!({"mime":operative::field(info,"mime")?,"size":bytes,"bytes":bytes,"sha256":info["sha256"],"chunks":refs}))
    }

    fn capture_specialist_resources(&self,work:&Work,configuration:&Value,route:&Value,value:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<(Value,Value)>{
        let bindings=resource_paths(route)?;let mut resources=Vec::new();let mut transfers=Vec::new();let mut admitted=serde_json::Map::new();let mut total=0u64;
        let maximum=configuration["maximumEvidenceBytes"].as_u64().ok_or("E_RESOURCE: specialist byte grant")?;
        for(path,mime,cap)in bindings{
            b.branch()?;
            let handle=value.pointer(&path).ok_or("E_EVIDENCE: specialist declared resource is absent")?.clone();
            let descriptor=self.specialist_resource_info(&handle,b,cancel)?;
            let size=descriptor["bytes"].as_u64().ok_or("E_RESOURCE: specialist resource size")?;
            total=total.checked_add(size).filter(|v|*v<=maximum).ok_or("E_RESOURCE_EXHAUSTED: specialist portable resource extent")?;
            if descriptor["mime"]!=mime||size>cap{return Err("E_SCOPE: specialist resource MIME or extent outside grant".into());}
            let name=format!("original-specialist/{}/{}",local_id(route,"id")?,resources.len());
            let transfer=json!({"name":name,"resource":handle,"descriptor":descriptor,"origin":"original-specialist","state":"observed-resource",
                "lineage":{"provider":route["provider"],"resultPointer":route["resultPointer"],"resourcePointer":path}});
            admitted.insert(name,transfer.clone());transfers.push(transfer);
            *value.pointer_mut(&path).ok_or("E_INVARIANT: specialist resource pointer")?=descriptor.clone();
            resources.push(json!({"pointer":path,"handle":handle,"descriptor":descriptor}));
        }
        if resources.is_empty(){return Ok((json!([]),json!([])));}
        let mut staging=json!({"assetTransfers":transfers,"chunks":[]});
        self.copy_corpus_assets(work,&mut staging,&Value::Object(admitted),b,cancel)?;
        Ok((json!(resources),staging["chunks"].clone()))
    }

    fn check_specialist_resources(&self,step:&Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()>{
        for resource in step["resources"].as_array().into_iter().flatten(){
            b.branch()?;
            if step["value"].pointer(operative::field(resource,"pointer")?)!=Some(&resource["descriptor"])||
                self.specialist_resource_info(&resource["handle"],b,cancel)?!=resource["descriptor"]{
                return Err("E_STALE: specialist retained resource or export authority changed".into());
            }
        }
        Ok(())
    }

    /// Install only byte spans captured by the host from the actual specialist
    /// output, and only if the generated operative program references the
    /// same native resource. A provenance statement alone is insufficient.
    pub(super) fn creator_install_specialist_resources(&self,state:&Value,native:&mut Value,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<()>{
        let Some(steps)=state["originalSpecialistWork"]["steps"].as_object()else{return Ok(());};
        let mut spans=BTreeMap::<String,Value>::new();let mut refs=BTreeMap::<String,Value>::new();
        for(id,step)in steps{
            if step["state"]!="constructed"{continue;}
            self.check_specialist_resources(step,b,cancel)?;
            let key=format!("original-specialist/{id}");
            for resource in step["resources"].as_array().into_iter().flatten(){
                let descriptor=&resource["descriptor"];
                let mut consumed=false;
                for usage in native["construction"]["reconstruction"]["uses"].as_array().into_iter().flatten(){
                    if !usage["fits"].as_array().is_some_and(|a|a.iter().any(|v|v==&key)){continue;}
                    let mechanism=&native["records"]["mechanisms"][operative::field(usage,"mechanism")?];
                    let program=operative::field(&mechanism["payload"],"program")?;
                    let record=native["records"]["objects"].get(program).ok_or("E_INCOMPLETE: actual specialist-bound program")?;
                    if contains_exact(&record["payload"],descriptor,b,0)?{consumed=true;break;}
                    // Native geometry/audio programs can instead access a
                    // local semantic resource record by its stable object ID.
                    for(object,row)in native["records"]["objects"].as_object().into_iter().flatten(){
                        b.charge(1,0)?;
                        let payload=&row["payload"];
                        if payload["size"]==descriptor["size"]&&payload["sha256"]==descriptor["sha256"]&&payload["chunks"]==descriptor["chunks"]&&
                            contains_exact(&record["payload"],&json!(object),b,0)?{consumed=true;break;}
                    }
                    if consumed{break;}
                }
                if !consumed{return Err("E_INCOMPLETE: actual specialist resource is not consumed by an operative candidate program".into());}
                for r in descriptor["chunks"].as_array().ok_or("E_TYPE: specialist chunks")?{
                    let hash=operative::field(r,"chunk")?.to_owned();
                    let reference=ChunkRef{digest:Digest::from_str(&hash)?,kind:ChunkKind::NATIVE,raw_bytes:r["bytes"].as_u64().ok_or("E_TYPE: specialist span")?};
                    refs.insert(hash,projection(&reference.value())?);
                }
            }
            for span in step["spans"].as_array().into_iter().flatten(){
                let pin=operative::field(&span["acquisitionCandidateSpan"],"nativeDigest")?.to_owned();
                if let Some(old)=spans.insert(pin,span.clone()){if old!=*span{return Err("E_INTEGRITY: conflicting specialist span".into());}}
            }
        }
        if refs.is_empty(){return Ok(());}
        if refs.keys().ne(spans.keys()){return Err("E_INTEGRITY: specialist staged spans must cover the exact transferred closure".into());}
        let chunks=native["chunks"].as_array_mut().ok_or("E_TYPE: candidate native chunks")?;
        for(pin,span)in spans{
            if !chunks.iter().any(|v|v["acquisitionCandidateSpan"]["nativeDigest"]==pin){chunks.push(span);}
        }
        let roots=native["ownedRoots"].as_array_mut().ok_or("E_TYPE: candidate owned roots")?;
        for pin in refs.keys(){if !roots.contains(&json!(pin)){roots.push(json!(pin));}}
        // The resource closure is shared by this bounded constructed file,
        // not an ambient source lease. Attach actual typed chunk references
        // to its exports so an independently opened candidate can read them.
        for export in native["exports"].as_object_mut().ok_or("E_TYPE: candidate exports")?.values_mut(){
            if export.get("closureRoots").is_none(){export["closureRoots"]=json!([]);}
            let roots=export["closureRoots"].as_array_mut().ok_or("E_TYPE: candidate export closure roots")?;
            for reference in refs.values(){b.charge(1,0)?;if !roots.contains(reference){roots.push(reference.clone());}}
        }
        Ok(())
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
            self.check_specialist_resources(step,b,cancel)?;
            let key=format!("original-specialist/{id}");
            additions.insert(key,json!({"schema":"asterion.native-fitted-knowledge/1","derivative":"K01",
                "kind":"original-specialist-construction","value":step["value"],"independentlyAccepted":false,
                "sourceScope":{"sourceRoots":[progress["sourceRoot"]],"epistemic":"constructed-not-observed",
                    "provider":step["provider"],"receipt":step["receipt"],"routeDigest":step["routeDigest"],
                    "inputsDigest":step["inputsDigest"],"valueDigest":step["valueDigest"],"contractDigest":step["contractDigest"],
                    "resourceEvidence":step["resources"].as_array().into_iter().flatten().map(|r|json!({"pointer":r["pointer"],"namespace":r["handle"]["namespace"],"revision":r["handle"]["revision"],"object":r["handle"]["object"],"descriptor":r["descriptor"]})).collect::<Vec<_>>()}}));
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
