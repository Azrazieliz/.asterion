//! Bounded E09 coordinator for actual canonical series investigation.
//! Each child remains the ordinary independent native research journal.
//! Transport, review, K07 admission and K01 construction keep their grants.
use super::*;

const PROTOCOL:&str="asterion.native-research-population/1";

fn child_request(state:&Value,op:&str,sequence:Option<u64>)->Value{
    let active=&state["active"];
    let mut q=json!({"method":"nativeResearch","operation":op,"run":active["run"],
        "namespace":state["owner"],"consumerRevision":state["baseline"]});
    if op=="start"{
        q["mode"]=json!("update-characters");q["series"]=active["series"].clone();
        q["reference"]=active["series"].clone();q["locale"]=state["locale"].clone();
    }
    if let Some(sequence)=sequence{q["expectedSequence"]=json!(sequence);}
    q
}

impl NativeSession{
    pub(super) fn research_population(&mut self,c:&Value,q:&Value,id:&str,op:&str,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        if c["populationResearchGrant"]!=true||!id.starts_with("research-population-")||
            id=="research-population-"||!matches!(op,"populationStart"|"populationInspect"|"populationReviewList"|
                "populationAdvance"|"populationPause"|"populationResume"|"populationCancel"){
            return Err("E_PERMISSION: independently scoped native series population grant required".into());
        }
        let max=positive(c,"maximumPopulationSeries",65_536)?;
        let read_only=matches!(op,"populationInspect"|"populationReviewList");
        let work=Work::open(c,id,!read_only)?;
        let pin=scope(self,c)?;
        let mut state=if let Some(saved)=work.load(self.source.namespace(),&self.trust,b)?{
            if saved["protocol"]!=PROTOCOL||saved["scope"]!=pin||saved["baseline"]!=self.source.revision()||saved["id"]!=id{
                return Err("E_REBASE_REQUIRED: exact E09 population scope changed".into());
            }
            saved
        }else{
            if op!="populationStart"{return Err("E_UNAVAILABLE: actual signed population checkpoint".into());}
            let locale=label(q,"locale",64)?;
            let maximum=positive(q,"maximumSeries",max)?;
            json!({"protocol":PROTOCOL,"id":id,"owner":self.source.namespace(),"baseline":self.source.revision(),"scope":pin,
                "sequence":0,"locale":locale,"maximumSeries":maximum,"phase":"active","after":null,"noMorePages":false,
                "catalogCount":null,"enumerated":0,"retiredSkipped":0,"pendingSeries":[],"active":null,"reviewReady":[]})
        };
        let sequence=state["sequence"].as_u64().ok_or("E_INTEGRITY: population sequence")?;
        if !read_only&&op!="populationStart"&&q["expectedSequence"].as_u64()!=Some(sequence){
            return Err("E_CONFLICT: inspect the latest native population checkpoint".into());
        }
        let live=crate::native_program::value_bytes(&state,b.limits.memory_bytes,0)?;
        let overhead=live.checked_mul(2).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: retained population checkpoint")?;
        let _held=self.reserve_external(overhead)?;
        let remaining=b.limits.memory_bytes.checked_sub(overhead).ok_or("E_RESOURCE_EXHAUSTED: population checkpoint and child workspace")?;
        let mut next_host=Value::Null;
        let mut changed=false;
        match op{
            "populationStart"=>{
                if q["locale"]!=state["locale"]||q["maximumSeries"]!=state["maximumSeries"]{
                    return Err("E_CONFLICT: this population run retains a different objective".into());
                }
                changed=sequence==0;
            },
            "populationPause"=>if state["phase"]=="active"{state["phase"]=json!("paused");changed=true;},
            "populationResume"=>if state["phase"]=="paused"{state["phase"]=json!("active");changed=true;},
            "populationCancel"=>if matches!(state["phase"].as_str(),Some("active"|"paused")){
                state["phase"]=json!("cancelled");changed=true;
            },
            "populationAdvance"=>{
                if state["phase"]!="active"{return Err("E_STATE: inactive population cannot advance".into());}
                if state["active"].is_null(){
                    let enumerated=state["enumerated"].as_u64().ok_or("E_INTEGRITY: population enumeration count")?;
                    let maximum=state["maximumSeries"].as_u64().ok_or("E_INTEGRITY: population scope bound")?;
                    if array(&state,"pendingSeries",32)?.is_empty()&&state["noMorePages"]==false&&enumerated<maximum{
                        let page=b.with_memory_cap(remaining,|b|{
                            let (taxonomy,_memory)=self.collection_taxonomy(c,c["taxonomy"]["revision"].as_str(),false,b)?;
                            crate::canonical_series::population_page(&taxonomy.source.reader,state["after"].as_str(),
                                (maximum-enumerated).min(32),&taxonomy.lease(),taxonomy.now,b)
                        })?;
                        if page["namespace"]!=c["taxonomy"]["namespace"]||page["revision"]!=c["taxonomy"]["revision"]||
                            page["canonicalAuthority"]!="pinned-signed-K07"||page["order"]!="canonical-code-lexical"||
                            (!state["catalogCount"].is_null()&&page["count"]!=state["catalogCount"]){
                            return Err("E_INTEGRITY: population page differs from exact K07 series snapshot".into());
                        }
                        let entries=array(&page,"entries",32)?;
                        let count=enumerated.checked_add(entries.len() as u64).filter(|n|*n<=maximum)
                            .ok_or("E_LIMIT: population enumeration")?;
                        let mut pending=Vec::new();
                        let mut skipped=state["retiredSkipped"].as_u64().ok_or("E_INTEGRITY: retired series count")?;
                        for row in entries{
                            b.branch()?;let series=label(row,"canonicalId",128)?;
                            if row["lifecycle"]=="retired"{skipped=skipped.checked_add(1).ok_or("E_LIMIT: retired series")?;continue;}
                            if row["lifecycle"]!="active"{return Err("E_INTEGRITY: unknown signed series lifecycle".into());}
                            pending.push(json!({"series":series,"entryDigest":label(row,"entryDigest",64)?}));
                        }
                        let exhausted=page["complete"].as_bool().ok_or("E_INTEGRITY: actual series page completion")?;
                        if exhausted!=page["next"].is_null()||(!exhausted&&entries.last().is_none_or(|row|row["canonicalId"]!=page["next"]["after"])){
                            return Err("E_INTEGRITY: K07 series cursor and final row disagree".into());
                        }
                        state["enumerated"]=json!(count);state["retiredSkipped"]=json!(skipped);
                        state["catalogCount"]=page["count"].clone();state["noMorePages"]=json!(exhausted);
                        state["after"]=page["next"]["after"].clone();state["pendingSeries"]=json!(pending);
                        changed=true;
                    }
                    if !array(&state,"pendingSeries",32)?.is_empty(){
                        let next=state["pendingSeries"].as_array_mut().ok_or("E_INTEGRITY: pending population page")?.remove(0);
                        let child=operative::digest("native-research-population-child",&json!({"scope":pin,"population":id,"series":next}))?;
                        state["active"]=json!({"series":next["series"],"entryDigest":next["entryDigest"],"run":format!("population-child-{child}")});
                        // Persist this intent before starting any child.
                        changed=true;
                    }else if state["noMorePages"]==true||state["enumerated"]==state["maximumSeries"]{
                        state["phase"]=json!(if state["noMorePages"]==true{"catalog-frontier-exhausted"}else{"bounded-frontier"});
                        changed=true;
                    }
                }else{
                    let run=label(&state["active"],"run",128)?;
                    let root=std::path::Path::new(operative::field(c,"journal")?).join(&run).join("CURRENT");
                    let request=child_request(&state,if root.try_exists()?{"inspect"}else{"start"},None);
                    let actual=b.with_memory_cap(remaining,|b|self.research(&request,b,cancel.clone()))?;
                    if actual["protocol"]!="asterion.native-research/1"||actual["run"]!=run||
                        actual["producerRevision"]!=state["baseline"]||actual["objective"]["seriesScope"]!=state["active"]["series"]||
                        actual["objective"]["mode"]!="update-characters"||actual["objective"]["locale"]!=state["locale"]{
                        return Err("E_INTEGRITY: exact population child report".into());
                    }
                    let child_sequence=actual["sequence"].as_u64().ok_or("E_INTEGRITY: actual research child sequence")?;
                    let phase=operative::field(&actual,"phase")?;
                    let recovering=actual["sourceRecovery"].as_array().is_some_and(|rows|!rows.is_empty());
                    if phase=="investigating"||phase=="awaiting-host"||phase=="review"&&recovering{
                        next_host=child_request(&state,"advance",Some(child_sequence));
                    }else if matches!(phase,"review"|"submitted"|"approved"|"admitting"|"admitted"){
                        if phase=="review"&&(actual["proposalDigest"].as_str().is_none()||actual["recoveryRequiresReplan"]==true){
                            return Err("E_PENDING: child needs exact source recovery/replanning before review".into());
                        }
                        let ready=json!({"run":run,"series":state["active"]["series"],"entryDigest":state["active"]["entryDigest"],
                            "phase":phase,"proposalDigest":actual["proposalDigest"],"sequence":child_sequence,
                            "researchFrontierExhausted":actual["boundedFrontierExhausted"],"boundedStop":actual["boundedStop"]});
                        append(&mut state,"reviewReady",ready)?;
                        state["active"]=Value::Null;
                        changed=true;
                    }else{return Err("E_STATE: unsupported population child phase".into());}
                }
            },
            _=>{},
        }
        if changed{work.save(&mut state,self.signing.as_ref().ok_or("E_AUTHORITY: signed E09 population state")?,c,b)?;}
        let ready=array(&state,"reviewReady",65_536)?;
        let mut result=json!({"protocol":PROTOCOL,"run":id,"sequence":state["sequence"],"phase":state["phase"],
            "producer":state["owner"],"producerRevision":state["baseline"],"taxonomy":c["taxonomy"]["revision"],
            "active":state["active"],"enumeratedSeries":state["enumerated"],"catalogCount":state["catalogCount"],
            "retiredSkipped":state["retiredSkipped"],"readyCount":ready.len(),"nextHostStep":next_host,
            "populationComplete":false,"canonicalWrite":false,"knowledgeOperationallyAdmitted":false});
        if op=="populationReviewList"{
            let after=usize::try_from(q["after"].as_u64().unwrap_or(0))?;
            let limit=usize::try_from(q["limit"].as_u64().unwrap_or(16).clamp(1,64))?;
            if after>ready.len(){return Err("E_RANGE: exact retained population review page".into());}
            let end=after.saturating_add(limit).min(ready.len());
            result["reviews"]=json!(&ready[after..end]);
            result["next"]=if end<ready.len(){json!(end)}else{Value::Null};
        }
        b.output(&result)?;Ok(result)
    }
}
