//! Owner-approved roster allocation. The signed work journal holds provisional
//! proposals and durable intents; K07 alone owns all permanent identities.
use super::*;

fn entry_id(row:&Value)->Result<String>{label(row,"canonicalId",128)}
fn canonical_names(row:&Value)->Result<BTreeSet<String>>{
    let mut names=BTreeSet::from([crate::canonical_series::normalize(&label(row,"canonicalName",2048)?)?]);
    for alias in array(row,"aliases",4096)?{
        let text=alias.as_str().or_else(||alias["text"].as_str()).ok_or("E_TYPE: actual canonical alias")?;
        names.insert(crate::canonical_series::normalize(text)?);
    }Ok(names)
}
fn endpoint_matches(endpoint:&Value,row:&Value,authority:&Value)->Result<bool>{
    if endpoint["kind"]=="pinned-correspondence"{
        return Ok(endpoint["namespace"]==authority["namespace"]&&(endpoint["id"]==row["object"]||endpoint["id"]==row["canonicalId"]));
    }
    let text=match endpoint["kind"].as_str(){
        Some("local-source-mention")=>endpoint["anchor"]["literal"].as_str(),
        Some("exact-literal"|"pinned-typed-value")=>endpoint["value"].as_str(),
        _=>None};
    if let Some(text)=text{Ok(canonical_names(row)?.contains(&crate::canonical_series::normalize(text)?))}else{Ok(false)}
}
fn series_member(row:&Value,series:&str)->bool{
    row["series_code"]==series||row["relationships"].as_array().is_some_and(|links|links.iter().any(|link|
        link["target"]["canonicalNamespace"]=="SE"&&link["target"]["canonicalId"]==series))
}
fn actual_entry(session:&NativeSession,code:&str,id:&str,b:&mut Budget<'_>)->Result<Value>{
    let result=crate::canonical_catalog::query(&session.source.reader,&json!({"revision":session.source.revision(),"canonicalNamespace":code,"mode":"get","canonicalId":id}),&session.lease(),session.now,b)?;
    let entries=array(&result,"entries",1)?;let row=entries.first().ok_or("E_UNAVAILABLE: actual approved canonical identity")?;
    if row["lifecycle"]=="retired"||entry_id(row)?!=id{return Err("E_STALE: approved canonical identity retired or changed".into());}Ok(row.clone())
}
fn evidence(rows:&Value)->Result<Vec<String>>{
    let mut pins=BTreeSet::new();
    for row in rows.as_array().ok_or("E_EVIDENCE: actual source assertions")?{
        if row["contested"]!=true{pins.insert(pin(row,"sourceSha256")?);}
    }
    if pins.is_empty()||pins.len()>256{return Err("E_EVIDENCE: bounded non-contested original source pins required".into());}
    Ok(pins.into_iter().collect())
}
fn approved_entry(row:&Value,choice:&Value)->Result<Value>{
    let mode=label(choice,"mode",32)?;
    if mode=="existing"{
        let id=label(choice,"canonicalId",128)?;
        let matches=row["canonicalMatches"]["entries"].as_array().ok_or("E_EVIDENCE: actual K07 lookup alternatives")?;
        let matched=matches.iter().find(|r|r["canonicalId"]==id&&r["lifecycle"]!="retired").ok_or("E_SCOPE: chosen CH not in actual reviewed canonical alternatives")?;
        Ok(json!({"mode":"existing","canonicalId":id,"entryDigest":matched["entryDigest"],"object":matched["object"]}))
    }else if mode=="new"{
        let matches=row["canonicalMatches"]["entries"].as_array().ok_or("E_EVIDENCE: actual K07 lookup alternatives")?;
        // A same-name distinct identity needs an explicit owner decision, not
        // an automatic duplicate. K07 remains responsible for allocation.
        if !matches.is_empty()&&choice["distinctFromMatches"]!=true{return Err("E_AMBIGUOUS: resolve existing CH alternatives or explicitly confirm distinct identity".into());}
        Ok(json!({"mode":"new","distinctFromMatches":!matches.is_empty()}))
    }else{Err("E_TYPE: Character identity choice".into())}
}
fn reviewed_portrait(row:&Value,choice:&Value,identity:&Value,now:u64)->Result<Value>{
    let portraits=array(row,"portraits",4096)?;
    let explicit=choice["portraitSha256"].as_str();
    if let Some(hash)=explicit{Digest::from_str(hash)?;}
    let compatible=|p:&Value|{
        let witness=&p["nativeIdentityWitness"];let source=&p["source"];
        p["identityVerified"]==true&&witness["identityVerified"]==true&&witness["canonicalWrite"]==false&&
        witness["originalSha256"]==source["sha256"]&&witness["source"]==source["resource"]&&
        source["notBefore"].as_u64().is_some_and(|n|n<=now)&&source["expires"].as_u64().is_some_and(|n|n>now)&&
        source["purposes"].as_array().is_some_and(|v|v.iter().any(|p|p=="research"))&&
        match identity["mode"].as_str(){
            Some("existing")=>witness["verificationKind"]=="independent-canonical-Character"&&witness["identity"]==identity["canonicalId"],
            Some("new")=>witness["verificationKind"]=="provisional-independent-reference"&&witness["provisionalCandidate"]==row["key"]&&
                witness["canonicalCharacterUsed"]==false&&witness["identity"].is_null(),
            _=>false
        }
    };
    let selected=if let Some(hash)=explicit{
        Some(portraits.iter().find(|p|p["source"]["sha256"]==hash).ok_or("E_SCOPE: selected portrait is not in the reviewed proposal")?)
    }else{
        portraits.iter().find(|p|compatible(p))
    };
    if let Some(p)=selected.filter(|p|compatible(p)){
        return Ok(json!({"state":"native-identity-verified","sha256":pin(&p["source"],"sha256")?,
            "witnessDigest":operative::digest("research-reviewed-portrait-witness",&p["nativeIdentityWitness"])?,
            "receipt":p["receipt"],"independentlyAdmitted":false}));
    }
    // Owner inclusion is distinct from visual verification. Acknowledging a
    // missing or unresolved portrait never upgrades the portrait's evidence.
    if choice["acknowledgeUnverifiedPortrait"]!=true{
        return Err("E_EVIDENCE: reviewed identity has no compatible verified portrait; explicitly acknowledge unresolved or unavailable visual evidence".into());
    }
    Ok(json!({"state":if selected.is_some()||!portraits.is_empty(){"unverified"}else{"unavailable"},
        "sha256":selected.map(|p|p["source"]["sha256"].clone()),"ownerAcknowledged":true,
        "witnessDigest":null,"independentlyAdmitted":false}))
}
impl NativeSession{
    pub(super) fn research_choose_placement(&self,c:&Value,s:&mut Value,choice:&Value,b:&mut Budget<'_>)->Result<()>{
        let mode=label(choice,"mode",32)?;
        let proposal=&s["proposal"]["placement"];
        let placement=match mode.as_str(){
            "existing"=>{
                let id=label(choice,"canonicalId",128)?;
                if s["objective"]["mode"]=="update-characters"&&s["objective"]["seriesScope"]!=id{return Err("E_SCOPE: update must preserve the exact selected series".into());}
                if s["objective"]["mode"]!="update-characters"&&!proposal["canonicalMatches"]["entries"].as_array().is_some_and(|a|a.iter().any(|r|r["canonicalId"]==id)){
                    return Err("E_SCOPE: exact reviewed SE alternative required".into());
                }
                let actual=self.research_catalog(c,"SE","get",&id,b)?;
                let row=array(&actual,"entries",1)?.first().ok_or("E_UNAVAILABLE: actual SE")?;
                if row["lifecycle"]=="retired"{return Err("E_PERMISSION: retired SE".into());}
                json!({"mode":mode,"canonicalId":id,"entryDigest":row["entryDigest"],"object":row["object"],"name":row["canonicalName"]})
            },
            "new-root"|"new-child"=>{
                if s["objective"]["mode"]!="add-series"{return Err("E_PERMISSION: update cannot allocate another SE".into());}
                let name=label(choice,"name",2048)?;
                if !proposal["names"].as_array().is_some_and(|a|a.iter().any(|v|v==&name)){return Err("E_SCOPE: owner must select an actual investigated series name".into());}
                let pins=evidence(&s["proposal"]["sourceAssertions"])?;
                let mut aliases=BTreeSet::new();
                // Only owner-selected, source-supported aliases are admitted.
                // Discovery alternatives are not automatically synonyms.
                for alias in choice["aliases"].as_array().into_iter().flatten(){
                    let alias=alias.as_str().ok_or("E_TYPE: selected series alias")?;
                    if !proposal["names"].as_array().is_some_and(|a|a.iter().any(|v|v==alias)){return Err("E_EVIDENCE: selected alias outside investigated names".into());}
                    if alias!=name{aliases.insert(alias.to_owned());}
                }
                let distinct=choice["distinctFromMatches"]==true;
                if proposal["canonicalMatches"]["entries"].as_array().is_some_and(|v|!v.is_empty())&&!distinct{return Err("E_AMBIGUOUS: existing SE alternatives require explicit distinct-identity confirmation".into());}
                let parent=if mode=="new-child"{
                    let id=label(choice,"parentId",128)?;
                    let actual=self.research_catalog(c,"SE","get",&id,b)?;
                    let row=array(&actual,"entries",1)?.first().ok_or("E_UNAVAILABLE: actual franchise root")?;
                    if row["franchise"]!=id||row["lifecycle"]=="retired"{return Err("E_RELATION: active franchise root required".into());}
                    // Require a reviewed explicit source relationship. A title
                    // match alone does not establish a franchise relationship.
                    let relation=choice["relation"].as_u64().and_then(|i|proposal["relations"].as_array()?.get(i as usize))
                        .ok_or("E_EVIDENCE: owner must choose an investigated relationship")?;
                    if relation["contested"]==true||!matches!(relation["role"].as_str(),Some("franchise"|"parent"|"sequel"|"prequel"|"adaptation"|"spinOff")){
                        return Err("E_EVIDENCE: explicit supported series relation required".into());
                    }
                    let mut supported=false;
                    for side in ["subject","object"]{
                        if endpoint_matches(&relation[side],row,&c["taxonomy"])?{supported=true;}
                        // A relationship may identify an existing child of
                        // this franchise; retain the exact child-to-root link.
                        for related in proposal["relatedCanonicalMatches"]["entries"].as_array().into_iter().flatten(){
                            if related["franchise"]==id&&related["lifecycle"]!="retired"&&endpoint_matches(&relation[side],related,&c["taxonomy"])?{
                                supported=true;
                            }
                        }
                    }
                    if !supported{return Err("E_EVIDENCE: selected franchise is not grounded by either endpoint of the investigated relation".into());}
                    json!({"canonicalId":id,"entryDigest":row["entryDigest"],"relation":relation})
                }else{Value::Null};
                json!({"mode":mode,"name":name,"aliases":aliases,"parent":parent,"evidence":pins,"distinctFromMatches":distinct})
            },_=>return Err("E_TYPE: series placement choice".into()),
        };
        s["placementDecision"]=placement;Ok(())
    }
    pub(super) fn research_frozen_decisions(&self,_c:&Value,s:&Value,b:&mut Budget<'_>)->Result<Vec<Value>>{
        let mut decisions=Vec::new();let mut chosen=BTreeSet::new();
        if s["staleSelections"].as_array().is_some_and(|a|!a.is_empty()){
            return Err("E_STALE: owner must revisit changed roster evidence before submission".into());
        }
        let current=array(&s["proposal"],"candidates",4096)?;
        for (key,decision) in s["decisions"].as_object().ok_or("E_INTEGRITY: owner decisions")?{
            if matches!(decision.as_str(),Some("include"|"exclude"))&&!current.iter().any(|r|r["key"]==*key){
                return Err("E_STALE: reviewed candidate absent from current proposal".into());
            }
        }
        for row in current{
            b.branch()?;
            let key=label(row,"key",64)?;
            let decision=s["decisions"].get(&key).and_then(Value::as_str).unwrap_or("undecided");
            if matches!(decision,"include"|"exclude")&&s["decisionBindings"][&key]!=operative::digest("native-research-reviewed-candidate",row)?{
                return Err("E_STALE: owner review does not bind current candidate evidence".into());
            }
            let mut identity=if decision=="include"{
                let default=json!({"mode":"new"});
                let choice=s["identityChoices"].get(&key).unwrap_or(&default);
                let actual=approved_entry(row,choice)?;
                if actual["mode"]=="existing"&&!chosen.insert(entry_id(&actual)?){return Err("E_IDENTITY: duplicate approved canonical CH".into());}
                evidence(&row["evidence"])?;
                actual
            }else{Value::Null};
            if decision=="include"{
                let default=json!({});
                let choice=s["identityChoices"].get(&key).unwrap_or(&default);
                identity["portraitReview"]=reviewed_portrait(row,choice,&identity,self.now)?;
            }
            decisions.push(json!({"key":key,"candidate":row,"decision":decision,"identityChoice":identity}));
        }
        Ok(decisions)
    }
    pub(super) fn research_admit(&self,c:&Value,_work:&Work,s:&mut Value,b:&mut Budget<'_>,_cancel:&Arc<AtomicBool>)->Result<()>{
        if c["ownerSubmissionGrant"]!=true||c["canonicalAdmissionGrant"]!=true||!matches!(s["phase"].as_str(),Some("approved"|"admitting"|"admitted")){
            return Err("E_PERMISSION: final owner submission and separate K07 admission grant required".into());
        }
        if s["phase"]=="admitted"{return Ok(());}
        let body=s["submission"]["body"].clone();
        let submission=verify_statement(&self.trust,self.source.namespace(),"native-research-owner-submission",&body,&s["submission"]["proof"])?;
        if body["ownerAuthorized"]!=true||body["scope"]!=s["scope"]||body["run"]!=s["id"]||body["revision"]!=s["baseline"]||body["taxonomy"]!=c["taxonomy"]{
            return Err("E_AUTHORITY: frozen roster submission scope".into());
        }
        if s["admission"].is_null(){s["admission"]=json!({"submission":submission,"series":null,"characters":{},"pending":null,"canonicalWrite":false,"constructionQueue":null});}
        s["phase"]=json!("admitting");
        let (mut taxonomy,_memory)=self.collection_taxonomy(c,None,true,b)?;
        let namespace=NamespaceId::from_str(taxonomy.source.namespace())?;
        if !taxonomy.edit||taxonomy.signing.is_none()||taxonomy.output_only{return Err("E_PERMISSION: actual K07 signing owner required".into());}
        let current=taxonomy.source.revision().to_owned();
        if !s["admission"]["pending"].is_null(){
            let pending=s["admission"]["pending"].clone();
            let action=&pending["action"];
            let object_id=label(action,"object",128)?;
            let code=label(action,"canonicalNamespace",8)?;
            let recovered=taxonomy.source.record("objects",&object_id,b)?;
            let mut wrote=false;
            let row=if let Some(row)=recovered{
                // Crash recovery verifies exact staged object and owner
                // provenance through the actual signed index, never a guess.
                let id=if code=="SE"{label(&row["payload"],"series_code",128)?}else{label(&row["payload"],"canonicalId",128)?};
                if row["payload"]["provenance"]["intent"]!=action["intent"]||row["payload"]["provenance"]["evidence"]!=action["evidence"]{
                    return Err("E_INTEGRITY: staged canonical identity differs from approved effect".into());
                }
                let actual=actual_entry(&taxonomy,&code,&id,b)?;
                if actual["object"]!=object_id{return Err("E_INTEGRITY: recovered canonical index object".into());}
                wrote=true;actual
            }else{
                if pending["expectedRevision"]!=current{return Err("E_REBASE_REQUIRED: K07 changed before approved allocation; no identity allocated".into());}
                let previous=b.limits.memory_bytes;
                let result=taxonomy.maintain_canonical_inner(&current,action,b);b.limits.memory_bytes=previous;
                let result=result?;
                if result["published"]!=true{
                    s["admission"]["blocked"]=result;
                    return Ok(());
                }
                if result["canonicalMaintenance"]["object"]!=object_id{return Err("E_INTEGRITY: K07 publication did not create staged object".into());}
                let id=label(&result["canonicalMaintenance"],"canonicalId",128)?;
                // The exact committed object is rechecked on the next step
                // if the canonical session requires reopening.
                if result["sessionState"]=="reopen-required"{return Ok(());}
                wrote=true;actual_entry(&taxonomy,&code,&id,b)?
            };
            if wrote{s["admission"]["canonicalWrite"]=json!(true);}
            if code=="SE"{s["admission"]["series"]=row;}
            else{let key=label(&pending,"candidate",64)?;object(&mut s["admission"],"characters")?.insert(key,row);}
            s["admission"]["pending"]=Value::Null;
            s["admission"]["blocked"]=Value::Null;
            return Ok(());
        }
        if s["admission"]["series"].is_null(){
            let placement=&body["placement"];
            if placement["mode"]=="existing"{
                let row=actual_entry(&taxonomy,"SE",&label(placement,"canonicalId",128)?,b)?;
                if row["entryDigest"]!=placement["entryDigest"]{return Err("E_STALE: reviewed SE changed before admission".into());}
                s["admission"]["series"]=row;return Ok(());
            }
            if placement["mode"]=="new-child"{
                let p=&placement["parent"];let parent=actual_entry(&taxonomy,"SE",&label(p,"canonicalId",128)?,b)?;
                if parent["entryDigest"]!=p["entryDigest"]||parent["franchise"]!=parent["canonicalId"]{return Err("E_STALE: reviewed franchise authority changed".into());}
            }
            let mut action=json!({"operation":"add","canonicalNamespace":"SE","object":SemanticId::mint(namespace)?.to_string(),
                "entry":{"canonicalName":placement["name"],"aliases":placement["aliases"]},
                "intent":format!("Owner-approved research submission {submission}: series placement"),
                "contextId":submission,"evidence":placement["evidence"],"allowAmbiguousAliases":placement["distinctFromMatches"]});
            if placement["mode"]=="new-child"{action["parentId"]=placement["parent"]["canonicalId"].clone();}
            s["admission"]["pending"]=json!({"expectedRevision":current,"action":action,"candidate":null});
            return Ok(());
        }
        let series=entry_id(&s["admission"]["series"])?;
        for decision in array(&body,"decisions",4096)?{
            b.branch()?;
            if decision["decision"]!="include"{continue;}
            let key=label(decision,"key",64)?;
            if s["admission"]["characters"].get(&key).is_some(){continue;}
            let choice=&decision["identityChoice"];let candidate=&decision["candidate"];
            if choice["mode"]=="existing"{
                let actual=actual_entry(&taxonomy,"CH",&entry_id(choice)?,b)?;
                if actual["entryDigest"]!=choice["entryDigest"]||!series_member(&actual,&series){
                    return Err("E_STALE: reviewed CH changed or belongs to a different canonical series; preserve its existing identity".into());
                }
                object(&mut s["admission"],"characters")?.insert(key,actual);return Ok(());
            }
            if choice["mode"]!="new"{return Err("E_AUTHORITY: frozen Character identity choice absent".into());}
            let definitions=crate::canonical_catalog::query(&taxonomy.source.reader,&json!({"revision":current,"mode":"namespaces","name":"CH"}),&taxonomy.lease(),taxonomy.now,b)?;
            let definition=array(&definitions,"entries",1)?.first().ok_or("E_INCOMPLETE: actual CH definition")?;
            let mut links=Vec::new();
            if let Some(roles)=definition["definition"]["relationships"].as_object(){
                for(role,rule)in roles{
                    if rule["targetKinds"].as_array().is_some_and(|v|v.iter().any(|k|k=="series"))&&rule["minimum"].as_u64().unwrap_or(0)>0&&rule["maximum"].as_u64().unwrap_or(0)>0{
                        links.push(json!({"role":role,"target":{"canonicalNamespace":"SE","canonicalId":series}}));
                    }
                }
            }
            let mut pins=evidence(&candidate["evidence"])?;
            // Only a native verified portrait may be treated as an identity
            // source, and construction permission is still separate.
            let visual=&choice["portraitReview"];
            if visual["state"]=="native-identity-verified"{
                let hash=pin(visual,"sha256")?;
                let portrait=array(candidate,"portraits",4096)?.iter().find(|p|p["source"]["sha256"]==hash&&p["receipt"]==visual["receipt"])
                    .ok_or("E_INTEGRITY: approved portrait missing")?;
                if portrait["nativeIdentityWitness"]["verificationKind"]!="provisional-independent-reference"||
                    portrait["nativeIdentityWitness"]["provisionalCandidate"]!=candidate["key"]||
                    operative::digest("research-reviewed-portrait-witness",&portrait["nativeIdentityWitness"])?!=visual["witnessDigest"]{
                    return Err("E_INTEGRITY: portrait does not bind the newly approved identity".into());
                }
                if !pins.contains(&hash){pins.push(hash);}
            }else if !matches!(visual["state"].as_str(),Some("unverified"|"unavailable"))||visual["ownerAcknowledged"]!=true{
                return Err("E_AUTHORITY: frozen visual-evidence review required".into());
            }
            if pins.len()>256{return Err("E_RESOURCE: approved original evidence extent".into());}
            let action=json!({"operation":"add","canonicalNamespace":"CH","object":SemanticId::mint(namespace)?.to_string(),
                "entry":{"canonicalName":candidate["name"],"aliases":candidate["aliases"],"locale":body["objective"]["locale"],"scope":series,
                    "series_code":series,"character":null,"associationStatus":"unassociated","attributes":{},"relationships":links,
                    "status":"owner-approved-identity","researchProvenance":{"submission":submission,"candidate":key,"identityConfidence":candidate["identityConfidence"],
                        "classification":candidate["classification"],"continuity":candidate["continuity"],"affiliations":candidate["affiliations"],"portraitReview":visual,
                        "transformations":candidate["transformations"],"unresolved":candidate["unresolved"]}},
                "intent":format!("Owner-approved research submission {submission}: {key}"),"contextId":submission,"evidence":pins,
                "allowAmbiguousAliases":choice["distinctFromMatches"]});
            s["admission"]["pending"]=json!({"expectedRevision":current,"action":action,"candidate":key});
            return Ok(());
        }
        let rows=s["admission"]["characters"].as_object().ok_or("E_INTEGRITY: approved CH allocations")?.values().cloned().collect::<Vec<_>>();
        let mut identities=BTreeSet::new();for row in &rows{if !identities.insert(entry_id(row)?){return Err("E_IDENTITY: duplicate approved construction identity".into());}}
        let mut original_sources=serde_json::Map::new();
        let wanted=rows.iter().flat_map(|row|row["evidence"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect::<BTreeSet<_>>();
        let mut missing=BTreeSet::new();
        for root in wanted{
            b.branch()?;
            if let Some(original)=array(s,"acquired",4096)?.iter().find(|row|row["source"]["sha256"]==root){
                let source=&original["source"];
                if source["purposes"].as_array().is_some_and(|a|a.iter().any(|p|p=="construct_owned_file"))&&
                    source["groups"].as_array().is_some_and(|a|!a.is_empty())&&source["notBefore"].as_u64().is_some_and(|n|n<=self.now)&&
                    source["expires"].as_u64().is_some_and(|n|n>self.now){
                    original_sources.insert(root.into(),json!({"kind":"original-media","modality":original["media"],"resource":source["resource"],
                        "sha256":source["sha256"],"bytes":source["bytes"],"mime":source["mime"],"purposes":source["purposes"],"groups":source["groups"],
                        "rightsReceipt":source["rightsReceipt"],"notBefore":source["notBefore"],"expires":source["expires"],"researchReceipt":original["receipt"]}));
                }else{missing.insert(root.to_owned());}
            }else{missing.insert(root.to_owned());}
        }
        let queue=json!({"protocol":"asterion.research-approved-construction/1","producer":s["owner"],"revision":s["baseline"],"run":s["id"],
            "submission":submission,"taxonomy":{"namespace":taxonomy.source.namespace(),"revision":taxonomy.source.revision()},
            "series":series,"identities":identities,"originalSources":original_sources,"missingConstructionGrants":missing,"ownerAuthorized":true,"independentlyAdmitted":false});
        s["admission"]["constructionQueue"]=sign(self.signing.as_ref().ok_or("E_AUTHORITY: research queue owner")?,"native-research-construction-queue",&queue,b)?;
        s["phase"]=json!("admitted");Ok(())
    }
}
