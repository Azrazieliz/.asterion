//! One-authority canonical refresh, with bounded resumable pages and an atomic
//! final semantic/index switch. Receiving pages never rewrites live entries.
//! The opening Android host authenticates the provider; this layer checks the
//! complete pinned snapshot, identity continuity and every actual reference.
use super::*;
use canonical_series::SnapshotPublication;

fn chunk_ref(store:&impl ChunkRead,hash:Digest)->Result<Value>{
    let c=store.get(hash)?;Ok(json!({"chunk":hash.to_string(),"kind":c.kind.0,"bytes":c.bytes.len()}))
}
fn source(action:&Value)->Result<&Value>{
    let source=&action["source"];
    for field in ["id","revision","taxonomyRevision","canonicalAuthority","authorityEpoch","providerPackage","providerSigner"]{
        if operative::field(source,field)?.is_empty(){return Err("E_AUTHORITY: exact external canonical source binding".into());}
    }
    if source["contract"]!="asterion.nexus-corpus/1"||source["completeEnumeration"]!=true||source["entryCount"].as_u64().is_none(){
        return Err("E_INCOMPLETE: complete authenticated external taxonomy enumeration required".into());
    }Ok(source)
}
fn pending(root:&Value,action:&Value)->Result<Value>{
    let value=&root["payload"]["data"]["taxonomy"]["externalPending"];
    if value["schema"]!="asterion.canonical-snapshot-stage/1"||value["source"]!=*source(action)?{
        return Err("E_STALE: canonical snapshot stage belongs to another immutable source".into());
    }Ok(value.clone())
}
fn ensure_size(value:&Value,budget:&RefCell<&mut Budget<'_>>)->Result<()>{
    let bytes=crate::native_program::value_bytes(value,budget.borrow().limits.memory_bytes,0)?;
    if bytes.checked_mul(8).is_none_or(|bytes|bytes>budget.borrow().limits.memory_bytes){
        return Err("E_RESOURCE_EXHAUSTED: canonical staged metadata and encoding workspace".into());
    }budget.borrow_mut().charge(bytes.div_ceil(32)+1,0)
}
fn begin(store:&mut Store<'_,'_,'_>,root:&Value,action:&Value)->Result<Value>{
    let actual=source(action)?;let taxonomy=&root["payload"]["data"]["taxonomy"];
    if !taxonomy["externalPending"].is_null(){return Err("E_CONFLICT: finish or explicitly abort the retained canonical snapshot before replacing it".into());}
    if !taxonomy["externalAuthority"].is_null(){
        for field in ["canonicalAuthority","authorityEpoch","providerPackage","providerSigner"]{
            if taxonomy["externalAuthority"][field]!=actual[field]{return Err("E_AUTHORITY: canonical refresh cannot silently replace the established authority".into());}
        }
    }
    let header=&action["header"];
    let definitions=header["namespaces"].as_array().ok_or("E_SCHEMA: complete authority-defined namespaces")?;
    let mut next=header["taxonomy"].clone();
    if !next.is_object()||!next["families"].is_object()||!next["terms"].is_object()||!next["terms"].as_object().is_some_and(|terms|terms.is_empty()){
        return Err("E_SCHEMA: authority-supplied taxonomy semantics and streamed terms required".into());
    }
    for field in ["canonicalIndex","seriesIndex","externalPending","externalAuthority","candidateObjects"]{next.as_object_mut().ok_or("E_TYPE")?.remove(field);}
    let prior=Catalog::load(store,&taxonomy["canonicalIndex"])?;
    let mut catalog=Catalog{history:prior.history,counters:prior.counters,..Catalog::default()};
    let mut count=0u64;let mut codes=BTreeSet::new();let mut series=Value::Null;
    for entry in definitions{
        store.budget.borrow_mut().charge(1,0)?;
        let code=operative::field(entry,"code")?;
        let expected=entry["count"].as_u64().ok_or("E_SCHEMA: exact namespace population")?;
        count=count.checked_add(expected).ok_or("E_LIMIT: external namespace population")?;
        if !codes.insert(code.to_owned()){return Err("E_IDENTITY: duplicate authoritative namespace".into());}
        if code=="SE"{series=canonical_series::external::begin(store,&taxonomy["seriesIndex"],actual,entry)?;continue;}
        let definition:Definition=serde_json::from_value(entry["definition"].clone())?;definition.validate()?;
        if definition.code!=code{return Err("E_IDENTITY: namespace definition disagrees with source identifier".into());}
        if let Some(old)=prior.namespaces.get(code){
            let d=&old.definition;
            if (d.kind.as_str(),d.minimum_digits,d.allocation_digits,d.max_depth)!=(definition.kind.as_str(),definition.minimum_digits,definition.allocation_digits,definition.max_depth){
                return Err("E_IDENTITY: external refresh changes established canonical identifier semantics".into());
            }
        }
        let high=entry["highWater"].as_u64().ok_or("E_SCHEMA: authority allocation counter")?;
        if high<prior.high(store,code,"")?{return Err("E_IDENTITY: authoritative allocation history regressed".into());}
        let source=json!({"admission":"owner-authorized-canonical-source","sourceRevision":actual["taxonomyRevision"],"externalSnapshot":actual,
            "expectedCount":expected,"declaredHighWater":high,"nextOrdinal":0});
        catalog.namespaces.insert(code.into(),Namespace{definition:definition.clone(),count:0,state:"importing".into(),source});
        let hash=raw_put(store,&json!(high))?;catalog.counters=catalog.counters.insert(store,&key(code,""),hash)?;
        for(parent,value)in entry["branchHighWater"].as_object().ok_or("E_SCHEMA: authority-defined hierarchy counters")?{
            definition.parse(parent)?;let high=value.as_u64().ok_or("E_SCHEMA: branch allocation history")?;
            if high<prior.high(store,code,parent)?{return Err("E_IDENTITY: canonical branch allocation counter regressed".into());}
            let hash=raw_put(store,value)?;catalog.counters=catalog.counters.insert(store,&key(code,parent),hash)?;
        }
    }
    if count!=actual["entryCount"].as_u64().ok_or("E_SCHEMA")?||prior.namespaces.keys().any(|code|!codes.contains(code))||
        (!taxonomy["seriesIndex"].is_null()&&!codes.contains("SE")){
        return Err("E_INCOMPLETE: complete canonical snapshot omitted a namespace or population".into());
    }
    next["canonicalIndex"]=catalog.value(store)?;next["seriesIndex"]=series;
    let order=crate::knowledge_native::taxonomy_order(&next,false)?;let scenery=crate::knowledge_native::taxonomy_order(&next,true)?;
    if header["recognitionOrder"]!=json!(order){return Err("E_IDENTITY: authoritative recognition order contradicts owner-approved Core family precedence".into());}
    next["subjectOrder"]=json!(order);next["sceneryOrder"]=json!(scenery);
    let objects=MerkleMap{root:store.writer.head().and_then(|head|head.manifest.semantic_roots.get("objects")).copied()};
    let profile:SemanticId=operative::field(root,"id")?.parse()?;
    let stable=objects.remove(store,&profile.key())?;
    Ok(json!({"schema":"asterion.canonical-snapshot-stage/1","source":actual,"taxonomy":next,"phase":"receiving","nextOrdinal":0,
        "objects":map_ref(store,objects)?,"stableObjects":map_ref(store,stable)?,"replacements":Value::Null,"pages":Value::Null,"verificationAfter":Value::Null,"verified":0}))
}
fn page(store:&mut Store<'_,'_,'_>,root:&Value,action:&Value,namespace:NamespaceId)->Result<(Value,BTreeSet<Digest>)>{
    let mut state=pending(root,action)?;if state["phase"]!="receiving"{return Err("E_CONFLICT: canonical snapshot verification already began".into());}
    let bytes=operative::field(action,"pageJson")?.as_bytes();
    if bytes.len()as u64>MAX_SOURCE_PAGE||bytes.is_empty(){return Err("E_RESOURCE_EXHAUSTED: bounded canonical JSON page".into());}
    store.budget.borrow_mut().charge(bytes.len()as u64/32+1,bytes.len()as u64)?;
    let digest=format!("{:x}",Sha256::digest(bytes));
    if action["sha256"]!=digest{return Err("E_INTEGRITY: canonical source page bytes changed".into());}
    let ordinal=action["ordinal"].as_u64().ok_or("E_TYPE: canonical page ordinal")?;
    let next=state["nextOrdinal"].as_u64().ok_or("E_INTEGRITY: canonical page progress")?;
    let mut pages=read_map(store,&state["pages"])?;
    if ordinal<next{
        let prior=pages.get(store,&ordinal.to_be_bytes())?.ok_or("E_CONFLICT: replay is not a retained page boundary")?;
        if raw_json(store,prior)?["sha256"]!=digest{return Err("E_CONFLICT: replayed canonical page changed".into());}
        return Ok((state,BTreeSet::new()));
    }
    if ordinal!=next{return Err("E_CONFLICT: noncontiguous canonical page".into());}
    let rows:Vec<Value>=serde_json::from_slice(bytes)?;
    if rows.is_empty()||rows.len()>MAX_PAGE{return Err("E_RESOURCE_EXHAUSTED: canonical per-activation page extent".into());}
    let end=ordinal.checked_add(rows.len()as u64).filter(|end|Some(*end)<=state["source"]["entryCount"].as_u64()).ok_or("E_INTEGRITY: external snapshot exceeded complete enumeration")?;
    let prior_taxonomy=&root["payload"]["data"]["taxonomy"];
    let prior=Catalog::load(store,&prior_taxonomy["canonicalIndex"])?;
    let mut catalog=Catalog::load(store,&state["taxonomy"]["canonicalIndex"])?;
    let mut objects=read_map(store,&state["objects"])?;let mut replacements=read_map(store,&state["replacements"])?;
    let evidence=store.put(ChunkKind::NATIVE,bytes)?;
    for(source_ordinal,entry)in rows.into_iter().enumerate(){
        store.budget.borrow().check()?;
        let code=operative::field(&entry,"canonicalNamespace")?;let id=operative::field(&entry,"canonicalId")?;
        let mut payload=entry["payload"].clone();
        if !payload.is_object()||entry["aliases"]!=payload["aliases"]||entry["relationships"]!=payload["relationships"]||entry["revision"].as_str().is_none_or(str::is_empty){
            return Err("E_SCHEMA: exact authoritative canonical payload, aliases, relationships and revision".into());
        }
        payload["sourceRecord"]=entry.clone();payload["sourceProvenance"]=json!({"source":state["source"],"sha256":digest,"ordinal":ordinal+source_ordinal as u64});
        let(row,old)=if code=="SE"{
            if payload["series_code"]!=id{return Err("E_IDENTITY: canonical SE payload disagreement".into());}
            let(index,row,old)=canonical_series::external::append(store,&state["taxonomy"]["seriesIndex"],&prior_taxonomy["seriesIndex"],namespace,payload)?;
            state["taxonomy"]["seriesIndex"]=index;(row,old)
        }else{
            if payload["canonicalId"]!=id{return Err("E_IDENTITY: canonical payload identifier disagreement".into());}
            let def=catalog.namespace(code,false)?.definition.clone();let reference=Reference{canonical_namespace:code.into(),canonical_id:id.into()};
            let previous=if prior.namespaces.contains_key(code){prior.entry(store,&reference)?}else{prior_native(store,root,&def,id)?};
            if catalog.entry(store,&reference)?.is_some(){return Err("E_IDENTITY: duplicate canonical source identity across pages".into());}
            if let Some((_,old))=&previous{
                // Native Character association is an independently acquired
                // operational link, not authority-owned canonical attributes.
                for field in ["character","associationStatus"]{if payload.get(field).is_none(){if let Some(value)=old["payload"].get(field){payload[field]=value.clone();}}}
            }
            let mut row=record(namespace,&def,payload,previous.as_ref().and_then(|(_,row)|row["id"].as_str()))?;
            if let Some((hash,old))=&previous{
                preserve_semantic_identity(Some(old),&row)?;row["payload"]["maintenance"]=json!({"operation":"external-snapshot","previousEntry":chunk_ref(store,*hash)?});
                refresh_record(&mut row)?;catalog.archive(store,&reference,*hash)?;
            }
            let parts=def.parse(id)?;let mut position=def.code.len();
            for(index,spelling)in id[def.code.len()..].split('-').enumerate(){
                let parent=if index==0{""}else{&id[..position-1]};
                if parts[index]>catalog.high(store,code,parent)?{return Err("E_IDENTITY: external canonical ID exceeds admitted allocator history".into());}position+=spelling.len()+1;
            }
            catalog.put(store,&row,None)?;install_taxonomy_projection(&mut state["taxonomy"],&catalog,&row)?;
            (row,previous.map(|(hash,_)|hash))
        };
        let semantic:SemanticId=operative::field(&row,"id")?.parse()?;
        if let Some(hash)=objects.get(store,&semantic.key())?{
            let chunk=store.get(hash)?;let old=crate::native_session::decode_projection(&chunk.bytes,store.budget.borrow().limits.memory_bytes/4)?;
            preserve_semantic_identity(Some(&old),&row)?;
        }
        if let Some(head)=store.writer.head(){for(table,root)in &head.manifest.semantic_roots{
            if table!="objects"&&(MerkleMap{root:Some(*root)}).get(store,&semantic.key())?.is_some(){return Err("E_IDENTITY: external snapshot changes semantic foundation".into());}
        }}
        let hash=store.put(ChunkKind::OBJECT,&cbor::encode(&native_value(&row)?,Default::default())?)?;
        objects=objects.insert(store,&semantic.key(),hash)?;
        if let Some(old)=old{let reference=chunk_ref(store,hash)?;let value=raw_put(store,&reference)?;replacements=replacements.insert(store,old.to_string().as_bytes(),value)?;}
    }
    let source_ref=chunk_ref(store,evidence)?;
    let page=raw_put(store,&json!({"sha256":digest,"end":end,"source":source_ref}))?;
    pages=pages.insert(store,&ordinal.to_be_bytes(),page)?;
    state["pages"]=map_ref(store,pages)?;state["nextOrdinal"]=json!(end);state["objects"]=map_ref(store,objects)?;
    state["replacements"]=map_ref(store,replacements)?;state["taxonomy"]["canonicalIndex"]=catalog.value(store)?;
    Ok((state,BTreeSet::from([evidence])))
}
fn verify(store:&mut Store<'_,'_,'_>,root:&Value,action:&Value,namespace:NamespaceId)->Result<(Value,bool)>{
    let mut state=pending(root,action)?;
    if state["nextOrdinal"]!=state["source"]["entryCount"]{return Err("E_INCOMPLETE: authoritative canonical population is still being received".into());}
    let mut catalog=Catalog::load(store,&state["taxonomy"]["canonicalIndex"])?;
    for current in catalog.namespaces.values_mut(){
        if Some(current.count)!=current.source["expectedCount"].as_u64(){return Err("E_INCOMPLETE: exact authoritative namespace count not received".into());}
        current.state="active".into();
    }
    let series=&state["taxonomy"]["seriesIndex"];
    if !series.is_null()&&series["count"]!=series["source"]["count"]{return Err("E_INCOMPLETE: exact SE population not received".into());}
    let objects=read_map(store,&state["objects"])?;
    let limit=action["pageSize"].as_u64().filter(|n|*n>0&&*n<=MAX_PAGE as u64).ok_or("E_RESOURCE: bounded canonical verification slice")?;
    let cursor=if state["verificationAfter"].is_null(){None}else{Some(RangeCursor{root:objects.root,after:serde_json::from_value(state["verificationAfter"].clone())?,end_exclusive:None})};
    let maximum=usize::try_from(store.budget.borrow().limits.work.saturating_sub(store.budget.borrow().work))?;
    let cancel=store.budget.borrow().cancellation();let page=objects.range(store,&[],None,cursor.as_ref(),limit as usize,maximum,cancel)?;
    for(_,hash)in &page.entries{
        let chunk=store.get(*hash)?;let row=crate::native_session::decode_projection(&chunk.bytes,store.budget.borrow().limits.memory_bytes/4)?;
        if row["type"]=="taxonomy:series"{canonical_series::external::verify(store,series,&row,*hash)?;}
        else if matches!(row["type"].as_str(),Some("taxonomy:candidate"|"taxonomy:term"|"taxonomy:canonical-entity")){
            let reference=ref_of(&row)?;let definition=&catalog.namespace(&reference.canonical_namespace,true)?.definition;
            let(current,actual)=catalog.entry(store,&reference)?.ok_or("E_INCOMPLETE: external snapshot omitted an existing identity; retain it explicitly as active or retired")?;
            if current!=*hash||actual!=row{return Err("E_INTEGRITY: staged canonical object and index disagree".into());}
            validate_record(definition,&row,namespace)?;catalog.validate_links(store,&state["taxonomy"],&row,false,&store.budget)?;
        }
    }
    let complete=page.next.is_none();state["verificationAfter"]=page.next.map(|cursor|json!(cursor.after)).unwrap_or(Value::Null);
    state["verified"]=json!(state["verified"].as_u64().ok_or("E_INTEGRITY: verification progress")?.checked_add(page.entries.len()as u64).ok_or("E_LIMIT: verification count")?);
    state["phase"]=json!(if complete{"ready"}else{"verifying"});
    if complete{
        state["taxonomy"]["canonicalIndex"]=catalog.value(store)?;
        state["taxonomy"]["candidateObjects"]=json!({"table":"objects","nativeType":"taxonomy:candidate","canonicalNamespace":"CH","count":catalog.namespaces.get("CH").map_or(0,|n|n.count)});
    }Ok((state,complete))
}
pub(super) fn maintain(writer:&mut Writer,root:&Value,action:&Value,namespace:NamespaceId,budget:&mut Budget<'_>)->Result<Maintenance>{
    let mut store=Store{writer,budget:RefCell::new(budget)};
    let mut next=root.clone();let mut evidence=BTreeSet::new();let mut publication=None;
    let operation=operative::field(action,"operation")?;
    if matches!(operation,"externalPage"|"externalVerify"){
        let retained=pending(root,action)?;let profile:SemanticId=operative::field(root,"id")?.parse()?;
        let live=MerkleMap{root:store.writer.head().and_then(|head|head.manifest.semantic_roots.get("objects")).copied()};
        let stable=live.remove(&mut store,&profile.key())?;
        if stable.root!=read_map(&store,&retained["stableObjects"])?.root{
            return Err("E_CONFLICT: native canonical objects changed while the external snapshot was staged; abort and restart preserves the concurrent correction".into());
        }
    }
    let (state,complete)=match operation{
        "externalBegin"=>(begin(&mut store,root,action)?,false),
        "externalPage"=>{let(state,roots)=page(&mut store,root,action,namespace)?;evidence=roots;(state,false)},
        "externalVerify"=>verify(&mut store,root,action,namespace)?,
        "externalAbort"=>{pending(root,action)?;next["payload"]["data"]["taxonomy"].as_object_mut().ok_or("E_TYPE")?.remove("externalPending");
            return Ok(Maintenance::Changed{root:next,records:BTreeMap::new(),evidence,receipt:json!({"state":"snapshot-aborted","activeCanonicalUnchanged":true}),publication:None});},
        _=>return Err("E_UNSUPPORTED: canonical external synchronization operation".into()),
    };
    ensure_size(&state,&store.budget)?;
    if complete{
        let mut taxonomy=state["taxonomy"].clone();let actual=&state["source"];
        taxonomy["externalAuthority"]=json!({"contract":"asterion.nexus-corpus/1","mode":"external-authority","completeSnapshot":true,
            "canonicalAuthority":actual["canonicalAuthority"],"authorityEpoch":actual["authorityEpoch"],"providerPackage":actual["providerPackage"],"providerSigner":actual["providerSigner"],
            "revision":actual["taxonomyRevision"],"snapshot":actual["id"],"entryCount":actual["entryCount"],"source":actual});
        next["payload"]["data"]["taxonomy"]=taxonomy;
        publication=Some(SnapshotPublication{objects:read_map(&store,&state["objects"])?,replacements:read_map(&store,&state["replacements"])?});
    }else{next["payload"]["data"]["taxonomy"]["externalPending"]=state.clone();}
    let receipt=json!({"state":if complete{"external-snapshot-published"}else{"external-snapshot-staged"},"complete":complete,"source":state["source"],"nextOrdinal":state["nextOrdinal"],
        "verified":state["verified"],"phase":state["phase"],"localCanonicalAllocation":false,"independentEmpiricalAcceptance":false});
    Ok(Maintenance::Changed{root:next,records:BTreeMap::new(),evidence,receipt,publication})
}
pub(crate) fn refresh_snapshot_closures(store:&mut impl ChunkWrite,manifest:&mut crate::neutral::identity::RevisionManifest,replacements:MerkleMap)->Result<()>{
    use crate::neutral::{closure::Closure,identity::DependencyClass};
    for export in manifest.exports.values_mut(){
        let chunk=store.get(export.closure)?;let mut closure=Closure::from_bytes(&chunk.bytes)?;let mut changed=false;
        for edge in &mut closure.roots{
            if edge.class==DependencyClass::Operative{if let Some(hash)=replacements.get(store,edge.target.digest.to_string().as_bytes())?{
                let value=raw_json(store,hash)?;let replacement=ChunkRef::from_value(&native_value(&value)?)?;replacement.verify(&store.get(replacement.digest)?)?;
                edge.target=replacement;changed=true;
            }}
        }
        if changed{export.closure=store.put(ChunkKind::CLOSURE,&closure.bytes()?)?;}
    }Ok(())
}
