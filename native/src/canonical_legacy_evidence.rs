//! Evidence adapter for the owner-supplied Fusion JSON archive. The archive's
//! original documents and the authority-reviewed projection are different
//! inputs. Neither a Nexus installation nor any external writer is required.
use super::*;

pub(super) fn sha(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn manifest(value: &Value) -> Result<()> {
    let members = value.as_object().filter(|m| !m.is_empty()).ok_or("E_SCHEMA: exact Fusion JSON member manifest")?;
    let mut precedence=BTreeSet::new();let mut population_count=0u64;let mut original=false;
    for (name, entry) in members {
        if name.is_empty() || name.len() > 1024 || name.contains('\\') || name.contains('\0')
            || name.split('/').any(|part| matches!(part, "" | "." | ".."))
            || !entry["sha256"].as_str().is_some_and(sha)
            || !entry["bytes"].as_u64().is_some_and(|bytes| bytes > 0) {
            return Err("E_SCHEMA: exact relative Fusion JSON member, extent and SHA-256".into());
        }
        let role=operative::field(entry,"role")?;
        if role=="supporting-evidence"{
            if entry.get("populations").is_some(){return Err("E_SCHEMA: supporting evidence is not a canonical population".into());}
            continue;
        }
        if !matches!(role,"original"|"owner-correction"|"legacy-retained"){
            return Err("E_SCHEMA: explicit legacy evidence role required".into());
        }
        original|=role=="original";
        let sequence=entry["precedence"].as_u64().ok_or("E_SCHEMA: owner-authorized source precedence")?;
        if !precedence.insert(sequence){return Err("E_CONFLICT: ambiguous canonical source precedence".into());}
        let groups=entry["populations"].as_array().filter(|v|!v.is_empty()&&v.len()<=1024)
            .ok_or("E_SCHEMA: explicit original JSON population locations")?;
        let mut pointers=BTreeSet::new();
        for group in groups{
            let pointer=operative::field(group,"pointer")?;
            if pointer.len()>2048||(!pointer.is_empty()&&!pointer.starts_with('/'))||!pointers.insert(pointer)||
                !matches!(group["kind"].as_str(),Some("array"|"object"))||
                !matches!(group["idField"].as_str(),Some("id"|"tag_id"|"series_code"|"character_id"|"canonicalId")){
                return Err("E_SCHEMA: exact source record layout and identity field required".into());
            }
            let count=group["count"].as_u64().ok_or("E_SCHEMA: exact original population count")?;
            if group["kind"]=="object"&&count!=1{return Err("E_SCHEMA: single original object count".into());}
            population_count=population_count.checked_add(count).ok_or("E_LIMIT: raw population count")?;
        }
    }
    if !original||population_count==0{return Err("E_INCOMPLETE: original owner population required".into());}
    Ok(())
}

/// A fixed-size index key binds the actual member and RFC 6901 record locator.
/// The stored record includes both original strings, which are checked on use.
fn origin_key(member:&str,pointer:&str)->Vec<u8>{
    let mut hash=Sha256::new();hash.update((member.len()as u64).to_be_bytes());hash.update(member.as_bytes());
    hash.update((pointer.len()as u64).to_be_bytes());hash.update(pointer.as_bytes());hash.finalize().to_vec()
}
fn visit_population(document:&Value,member:&Value,mut accept:impl FnMut(&str,&Value,&str)->Result<()>)->Result<u64>{
    if member["role"]=="supporting-evidence"{return Ok(0);}
    let mut total=0u64;
    for group in member["populations"].as_array().ok_or("E_SCHEMA: original record populations")?{
        let pointer=operative::field(group,"pointer")?;let field=operative::field(group,"idField")?;
        let selected=document.pointer(pointer).ok_or("E_INTEGRITY: pinned source population pointer not found")?;
        let mut visit=|locator:&str,row:&Value|->Result<()>{
            if !row.is_object()||operative::field(row,field)?.is_empty(){return Err("E_IDENTITY: original JSON record has no exact canonical identity".into());}
            accept(locator,row,field)?;total=total.checked_add(1).ok_or("E_LIMIT: exact source population")?;Ok(())
        };
        match group["kind"].as_str(){
            Some("array")=>{
                let rows=selected.as_array().ok_or("E_SCHEMA: expected original JSON record array")?;
                if Some(rows.len()as u64)!=group["count"].as_u64(){return Err("E_INTEGRITY: original JSON record count differs from pin".into());}
                for(i,row)in rows.iter().enumerate(){visit(&format!("{pointer}/{i}"),row)?;}
            },
            Some("object")=>{if group["count"]!=1{return Err("E_SCHEMA: single source object count".into());}visit(pointer,selected)?;},
            _=>return Err("E_SCHEMA: source population layout".into()),
        }
    }Ok(total)
}
pub(super) fn all_members_retained(state:&Value)->Result<()>{
    if state["legacySourceCount"]!=json!(state["legacyMembers"].as_object().ok_or("E_INTEGRITY: legacy source manifest")?.len()){
        return Err("E_INCOMPLETE: retain every original and subsequent correction member before projection".into());
    }Ok(())
}
pub(super) fn complete(store:&Store<'_, '_, '_>,state:&Value)->Result<()>{
    all_members_retained(state)?;
    if state["legacyRawRowCount"]!=state["legacyConsumedRowCount"]||
        state["legacyRawRowCount"].as_u64().is_none_or(|n|n==0)||
        read_map(store,&state["legacyPendingRows"])?.root.is_some(){
        return Err("E_INCOMPLETE: normalized population did not consume every independently enumerated original and correction record".into());
    }Ok(())
}

pub(super) fn retain(store: &mut Store<'_, '_, '_>, state: &mut Value, action: &Value) -> Result<Option<Digest>> {
    let name = operative::field(action, "member")?;
    let entry = state["legacyMembers"].get(name).ok_or("E_AUTHORITY: Fusion JSON member not in the owner-pinned manifest")?;
    let length=entry["bytes"].as_u64().ok_or("E_SCHEMA: exact original Fusion JSON extent")?;
    if length==0||length>MAX_SOURCE_PAGE||length>store.budget.borrow().limits.memory_bytes/16{
        return Err("E_RESOURCE_EXHAUSTED: bounded raw Fusion JSON member".into());
    }
    let bytes:std::borrow::Cow<'_,[u8]>=match (action.get("memberJson"),action.get("memberFd")){
        (Some(text),None)=>{
            let raw=text.as_str().ok_or("E_SCHEMA: original Fusion JSON bytes")?.as_bytes();
            store.budget.borrow_mut().charge(length/8+1,raw.len() as u64)?;
            std::borrow::Cow::Borrowed(raw)
        },
        (None,Some(fd))=>{
            #[cfg(target_os="android")]
            {
                use std::io::Read;
                let fd=i32::try_from(fd.as_u64().ok_or("E_TYPE: actual host-granted original JSON descriptor")?)?;
                if fd<3{return Err("E_AUTHORITY: migration requires an owned live host descriptor".into());}
                let mut input=std::fs::File::open(format!("/proc/self/fd/{fd}"))?;
                let mut raw=Vec::new();raw.try_reserve_exact(usize::try_from(length)?)?;
                raw.resize(usize::try_from(length)?,0);
                for block in raw.chunks_mut(64<<10){
                    let size=block.len() as u64;
                    store.budget.borrow_mut().charge(size/8+1,size)?;
                    input.read_exact(block)?;
                }
                let mut tail=[0u8;1];store.budget.borrow_mut().charge(1,1)?;
                if input.read(&mut tail)?!=0{return Err("E_INTEGRITY: original JSON descriptor exceeded exact member extent".into());}
                std::borrow::Cow::Owned(raw)
            }
            #[cfg(not(target_os="android"))]
            {let _=fd;return Err("E_PERMISSION: a live archive descriptor is only admitted by the Android host".into());}
        },
        _=>return Err("E_TYPE: exactly one original JSON source is required".into()),
    };
    let bytes=bytes.as_ref();
    if bytes.len() as u64!=length || entry["sha256"] != format!("{:x}", Sha256::digest(bytes)) {
        return Err("E_INTEGRITY: original Fusion JSON member differs from the owner pin".into());
    }
    // Reject ambiguous duplicate JSON keys, not only malformed syntax. Retain
    // the exact original bytes rather than a reserialized parsed value.
    let document=parse(bytes)?;
    let mut admitted = read_map(store, &state["legacySources"])?;
    if admitted.get(store, name.as_bytes())?.is_some() { return Ok(None); }
    if state["nextOrdinal"]!=0{return Err("E_CONFLICT: raw population is frozen when projection begins".into());}
    let mut pending=read_map(store,&state["legacyPendingRows"])?;
    let count=visit_population(&document,entry,|pointer,row,id_field|{
        store.budget.borrow_mut().charge(1,0)?;
        let key=origin_key(name,pointer);
        if pending.get(store,&key)?.is_some(){return Err("E_CONFLICT: overlapping original JSON record declarations".into());}
        let identity=operative::field(row,id_field)?;
        let record=json!({"member":name,"pointer":pointer,"canonicalId":identity,"precedence":entry["precedence"]});
        let hash=raw_put(store,&record)?;pending=pending.insert(store,&key,hash)?;Ok(())
    })?;
    let raw = store.put(ChunkKind::NATIVE, bytes)?;
    state["legacyPendingRows"]=map_ref(store,pending)?;
    state["legacyRawRowCount"]=json!(state["legacyRawRowCount"].as_u64().ok_or("E_INTEGRITY: original row progress")?
        .checked_add(count).ok_or("E_LIMIT: original raw population")?);
    admitted = admitted.insert(store, name.as_bytes(), raw)?;
    state["legacySources"] = map_ref(store, admitted)?;
    state["legacySourceCount"] = json!(state["legacySourceCount"].as_u64().ok_or("E_INTEGRITY: legacy evidence progress")?
        .checked_add(1).ok_or("E_LIMIT: legacy evidence count")?);
    Ok(Some(raw))
}

// serde_json::Value normally accepts repeated keys with last-write semantics;
// an archive evidence locator cannot attest which such value was intended.
pub(super) fn parse(bytes: &[u8]) -> Result<Value> {
    use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    use std::fmt;
    struct Strict(Value);
    impl<'de> Deserialize<'de> for Strict {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = Strict;
                fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result { out.write_str("unambiguous JSON") }
                fn visit_bool<E: serde::de::Error>(self, value: bool) -> std::result::Result<Strict, E> { Ok(Strict(json!(value))) }
                fn visit_i64<E: serde::de::Error>(self, value: i64) -> std::result::Result<Strict, E> { Ok(Strict(json!(value))) }
                fn visit_u64<E: serde::de::Error>(self, value: u64) -> std::result::Result<Strict, E> { Ok(Strict(json!(value))) }
                fn visit_f64<E: serde::de::Error>(self, value: f64) -> std::result::Result<Strict, E> { Ok(Strict(json!(value))) }
                fn visit_str<E: serde::de::Error>(self, value: &str) -> std::result::Result<Strict, E> { Ok(Strict(json!(value))) }
                fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Strict, E> { Ok(Strict(Value::Null)) }
                fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Strict, A::Error> {
                    let mut out = Vec::new(); while let Some(Strict(value)) = a.next_element()? { out.push(value); }
                    Ok(Strict(Value::Array(out)))
                }
                fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> std::result::Result<Strict, A::Error> {
                    let mut out = serde_json::Map::new();
                    while let Some((key, Strict(value))) = a.next_entry()? {
                        if out.insert(key, value).is_some() {
                            return Err(serde::de::Error::custom("duplicate legacy JSON key"));
                        }
                    }
                    Ok(Strict(Value::Object(out)))
                }
            }
            d.deserialize_any(V)
        }
    }
    let Strict(value) = serde_json::from_slice(bytes)?;
    Ok(value)
}

pub(super) fn origins(store: &mut Store<'_, '_, '_>, state: &mut Value, entry: &Value,
    cached: &mut Option<(String, Value)>) -> Result<()> {
    let links = entry["legacyOrigins"].as_array().filter(|rows| !rows.is_empty() && rows.len() <= 32)
        .ok_or("E_INCOMPLETE: canonical projection needs original JSON or correction evidence")?;
    let admitted = read_map(store, &state["legacySources"])?;
    let mut pending=read_map(store,&state["legacyPendingRows"])?;
    let expected=operative::field(entry,"canonicalId")?;
    let namespace=operative::field(entry,"canonicalNamespace")?;
    if !expected.starts_with(namespace){return Err("E_IDENTITY: projected namespace and canonical identifier disagree".into());}
    let mut prior=None;let mut latest_name=None;let mut latest_aliases=None;
    for link in links {
        let name = operative::field(link, "member")?;
        let pointer = operative::field(link, "pointer")?;
        if pointer.len() > 4096 || link.get("record").is_none() {
            return Err("E_SCHEMA: exact Fusion JSON record pointer and projection evidence".into());
        }
        if cached.as_ref().is_none_or(|(member, _)| member != name) {
            *cached = None;
            let hash = admitted.get(store, name.as_bytes())?.ok_or("E_INCOMPLETE: retain the original or correction JSON before using its rows")?;
            let document = store.get(hash)?;
            store.budget.borrow_mut().charge(document.bytes.len() as u64 / 8 + 1, 0)?;
            *cached = Some((name.into(), parse(&document.bytes)?));
        }
        if cached.as_ref().and_then(|(_, data)| data.pointer(pointer)) != link.get("record") {
            return Err("E_INTEGRITY: admitted Fusion JSON differs from the cited raw record".into());
        }
        let key=origin_key(name,pointer);
        let hash=pending.get(store,&key)?.ok_or("E_CONFLICT: source record was not independently enumerated or was already consumed")?;
        let source=raw_json(store,hash)?;
        if source["member"]!=name||source["pointer"]!=pointer||source["canonicalId"]!=expected{
            return Err("E_IDENTITY: original source record cannot be renumbered, misattributed or assigned to another identity".into());
        }
        let order=(source["precedence"].as_u64().ok_or("E_INTEGRITY: source precedence")?,pointer.to_owned());
        if prior.as_ref().is_some_and(|p|p>=&order){return Err("E_CONFLICT: original and correction records must follow the pinned owner precedence".into());}
        prior=Some(order);
        let raw=&link["record"];
        if let Some(name)=raw["canonical_name"].as_str().or_else(||raw["canonicalName"].as_str()).or_else(||raw["canonical_title"].as_str()){
            latest_name=Some(name);
        }
        if let Some(aliases)=raw["aliases"].as_array().or_else(||raw["aliases_json"].as_array()){
            latest_aliases=Some(aliases);
        }
        pending=pending.remove(store,&key)?;
    }
    let payload=&entry["payload"];
    if let Some(name)=latest_name{
        let projected=if namespace=="SE"{&payload["canonical_name"]}else{&payload["canonicalName"]};
        if projected!=name{return Err("E_IDENTITY: projection contradicts latest authoritative canonical name".into());}
    }
    if let Some(aliases)=latest_aliases{
        let projected=payload["aliases"].as_array().ok_or("E_SCHEMA: exact canonical aliases")?;
        for alias in aliases{
            if !projected.contains(alias)&&!alias.as_str().is_some_and(|name|projected.iter().any(|a|a["text"]==name)){
                return Err("E_INCOMPLETE: projection omitted an alias in the latest authoritative source".into());
            }
        }
    }
    state["legacyPendingRows"]=map_ref(store,pending)?;
    state["legacyConsumedRowCount"]=json!(state["legacyConsumedRowCount"].as_u64().ok_or("E_INTEGRITY: consumed source count")?
        .checked_add(links.len()as u64).ok_or("E_LIMIT: consumed raw population")?);
    Ok(())
}

pub(super) fn next_chain(prior: &Value, ordinal: u64, hash: &str) -> Result<String> {
    operative::digest("fusion-json-canonical-projection-chain/v1", &json!({"prior":prior,"first":ordinal,"pageSha256":hash}))
}

#[cfg(test)]
mod future_legacy_evidence_fixtures {
    use super::*;
    #[test] fn declared_fusion_array_sections_are_independently_enumerated(){
        let member=json!({"role":"original","precedence":0,"populations":[
            {"pointer":"/eye_states","kind":"array","idField":"tag_id","count":1},
            {"pointer":"/mouth_states","kind":"array","idField":"tag_id","count":1}]});
        let doc=json!({"eye_states":[{"tag_id":"EY001"}],"mouth_states":[{"tag_id":"MO001"}]});
        let mut rows=Vec::new();
        assert_eq!(visit_population(&doc,&member,|p,row,f|{rows.push((p.to_owned(),row[f].clone()));Ok(())}).unwrap(),2);
        assert_eq!(rows,vec![("/eye_states/0".to_owned(),json!("EY001")),("/mouth_states/0".to_owned(),json!("MO001"))]);
        assert!(visit_population(&json!({"eye_states":[],"mouth_states":[{"tag_id":"MO001"}]}),&member,|_,_,_|Ok(())).is_err());
    }
    #[test] fn exact_original_records_and_page_order() {
        assert!(parse(br#"{"id":"CH000001","id":"CH000002"}"#).is_err());
        let original = parse(br#"{"cast":[{"id":"CH000001","aliases":["original"],"counter":2}]}"#).unwrap();
        assert_eq!(original.pointer("/cast/0/id"), Some(&json!("CH000001")));
        let initial = Value::Null;
        let one = next_chain(&initial, 0, &"1".repeat(64)).unwrap();
        assert_ne!(next_chain(&json!(one), 1, &"2".repeat(64)).unwrap(),
            next_chain(&json!(next_chain(&initial, 0, &"2".repeat(64)).unwrap()), 1, &"1".repeat(64)).unwrap());
        assert!(manifest(&json!({"../legacy.json":{"sha256":"1".repeat(64),"bytes":10}})).is_err());
    }
}
