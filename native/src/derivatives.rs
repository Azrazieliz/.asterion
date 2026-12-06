//! Fixed Checkpoint 19 derivative views over revision-pinned native content.
//!
//! This module is a projection of actual file authority, not a document generator.
//! It does not invent a missing illustration, voice, mechanism or result. Profile
//! admission reports content/binding failures separately from empirical competence.
use crate::Result;
use serde_json::{json, Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Slot {
    id: &'static str,
    title: &'static str,
    media: &'static str,
    required: bool,
    multiple: bool,
}
#[derive(Clone, Copy)]
struct Section {
    id: &'static str,
    title: &'static str,
    slots: &'static [Slot],
}
const fn slot(id: &'static str, title: &'static str, media: &'static str,
              required: bool, multiple: bool) -> Slot {
    Slot { id, title, media, required, multiple }
}
const CHARACTER: &[Section] = &[
    Section { id: "atlas", title: "Character", slots: &[
        slot("character.model", "Character", "mesh", true, false),
        slot("character.identity", "Identity", "identity", true, false),
        slot("character.canonical", "Canonical illustration", "illustration", true, false),
        slot("character.clinical", "Anatomical study", "illustration", true, false),
        slot("character.details", "Detail studies", "illustration", true, true),
        slot("character.clothing", "Canonical clothing", "independent-asset", false, true),
        slot("character.weapons", "Canonical weapons", "independent-asset", false, true),
        slot("character.equipment", "Other equipment", "independent-asset", false, true),
    ] },
];
const METHODOLOGY: &[Section] = &[
    Section { id: "purpose", title: "Purpose & rules", slots: &[
        slot("methodology.purpose", "Purpose", "knowledge", true, false),
        slot("methodology.rules", "Construction and evaluation", "mechanism", true, true),
        slot("methodology.controls", "Creative controls", "controls", true, true),
    ] },
    Section { id: "taxonomy", title: "Taxonomy", slots: &[
        slot("methodology.taxonomy", "Complete taxonomy", "taxonomy", true, false),
    ] },
    Section { id: "laboratory", title: "Laboratory", slots: &[
        slot("methodology.laboratory", "Construction", "production", true, false),
        slot("methodology.experiments", "Experiments", "study", false, true),
    ] },
];
const THEME: &[Section] = &[
    Section { id: "overview", title: "Overview", slots: &[
        slot("theme.identity", "Theme", "knowledge", true, false),
        slot("theme.representations", "Complete works", "illustration", true, true),
    ] },
    Section { id: "systems", title: "Systems", slots: &[
        slot("theme.systems", "Constitutive systems", "theme-system", true, true),
    ] },
    Section { id: "relations", title: "Relations", slots: &[
        slot("theme.relations", "Relationships", "relations", true, true),
    ] },
    Section { id: "versions", title: "Versions", slots: &[
        slot("theme.versions", "Versions", "theme-version", true, true),
        slot("theme.variation", "Variation and constraints", "study", false, true),
    ] },
];
const STYLE: &[Section] = &[
    Section { id: "overview", title: "Overview", slots: &[
        slot("style.identity", "Art Style", "knowledge", true, false),
        slot("style.illustrations", "Complete illustrations", "illustration", true, true),
    ] },
    Section { id: "grammar", title: "Grammar", slots: &[
        slot("style.grammar", "Visual grammar", "style-grammar", true, true),
    ] },
    Section { id: "studies", title: "Studies", slots: &[
        slot("style.studies", "Neutral studies", "study", true, true),
    ] },
    Section { id: "variation", title: "Variation", slots: &[
        slot("style.variation", "Boundaries and counterexamples", "study", true, true),
    ] },
];
const ARTIST: &[Section] = &[
    Section { id: "overview", title: "Overview", slots: &[
        slot("artist.identity", "Artist", "knowledge", true, false),
        slot("artist.examples", "Complete musical examples", "audio", true, true),
    ] },
    Section { id: "grammar", title: "Grammar", slots: &[
        slot("artist.grammar", "Musical expression", "music-grammar", true, true),
        slot("artist.demonstrations", "Audible mechanisms", "audio", true, true),
    ] },
    Section { id: "studies", title: "Studies", slots: &[
        slot("artist.studies", "Equivalent-material studies", "audio-study", true, true),
    ] },
    Section { id: "variation", title: "Variation", slots: &[
        slot("artist.variation", "Variation and creative eras", "audio-study", true, true),
    ] },
];
const MOTION: &[Section] = &[
    Section { id: "overview", title: "Overview", slots: &[
        slot("motion.identity", "Motion", "knowledge", true, false),
        slot("motion.loops", "Representative loops", "animation", true, true),
    ] },
    Section { id: "dynamics", title: "Dynamics", slots: &[
        slot("motion.dynamics", "Movement and phases", "motion", true, true),
    ] },
    Section { id: "interactions", title: "Interactions", slots: &[
        slot("motion.interactions", "Regions, contact and material", "relations", true, true),
    ] },
    Section { id: "variation", title: "Variation", slots: &[
        slot("motion.variation", "Adaptation and boundaries", "animation-study", true, true),
    ] },
];
const EXECUTABLE: &[Section] = &[
    Section { id: "laboratory", title: "Laboratory", slots: &[
        slot("executable.production", "Work", "production", true, false),
        slot("executable.results", "Results", "result", false, true),
    ] },
    Section { id: "intelligence", title: "Intelligence", slots: &[
        slot("executable.mechanisms", "Intelligence", "mechanism-study", true, true),
    ] },
    Section { id: "evolution", title: "Evolution", slots: &[
        slot("executable.evolution", "Evolution", "evolution", true, false),
    ] },
];

fn schema(id: &str) -> Result<(&'static str, &'static [Section])> {
    Ok(match id {
        "K01" => ("Character", CHARACTER),
        "K02" => ("Methodology", METHODOLOGY),
        "K03" => ("Theme", THEME),
        "K04" => ("Art Style", STYLE),
        "K05" => ("Artist", ARTIST),
        "K06" => ("Motion", MOTION),
        "K07" => ("Identification Taxonomy", &[]),
        "E01" => ("Anime Image Generation", EXECUTABLE),
        "E02" => ("Realistic Image Generation", EXECUTABLE),
        "E03" => ("3D Generation", EXECUTABLE),
        "E04" => ("Animation", EXECUTABLE),
        "E05" => ("Sound", EXECUTABLE),
        "E06" => ("Voice", EXECUTABLE),
        "E07" => ("Writing", EXECUTABLE),
        "E08" => ("Identification", EXECUTABLE),
        "E09" => ("File Creator", EXECUTABLE),
        _ => return Err("E_UNSUPPORTED_PROFILE: derivative is not in Checkpoint 19".into()),
    })
}
pub fn profile(id: &str) -> Result<Value> {
    let (title, sections) = schema(id)?;
    Ok(json!({"id":id,"title":title,"family":if id.starts_with('K') {"Knowledge"} else {"Executables"},
        "humanFacing":id!="K07","layoutVersion":"checkpoint19/1",
        "sections":sections.iter().map(|section|json!({"id":section.id,"title":section.title,
            "slots":section.slots.iter().map(|s|json!({"role":s.id,"title":s.title,"media":s.media,
                "minimum":if s.required {1} else {0},"maximum":if s.multiple {Value::Null} else {json!(1)},
                "selection":"native-semantic-handle","expand":"actual-native-object"})).collect::<Vec<_>>()})).collect::<Vec<_>>() }))
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().filter(|s| !s.is_empty() && s.len() <= 4096)
        .ok_or_else(|| format!("E_TYPE: missing {key}").into())
}
pub(crate) fn body(v: &Value) -> &Value {
    v.get("value").or_else(|| v.get("native")).or_else(|| v.get("payload")).unwrap_or(v)
}
fn profile_id(snapshot: &Value) -> Result<&str> {
    snapshot["profile"].as_str().or_else(|| snapshot["profile"]["id"].as_str())
        .or_else(|| snapshot["derivative"].as_str())
        .ok_or_else(|| "E_UNSUPPORTED_PROFILE: missing pinned derivative".into())
}
fn objects(snapshot: &Value) -> Result<&Map<String, Value>> {
    snapshot["objects"].as_object().ok_or_else(|| "E_TYPE: native objects must be keyed by stable identity".into())
}
fn refs(value: &Value) -> Result<Vec<String>> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::String(s) => Ok(vec![s.clone()]),
        Value::Array(a) if a.len() <= 100_000 => a.iter().map(|v| {
            v.as_str().or_else(|| v["id"].as_str()).map(str::to_owned)
                .ok_or_else(|| "E_TYPE: content role must reference native object IDs".into())
        }).collect(),
        _ => Err("E_TYPE: content role references".into()),
    }
}
fn role_refs(snapshot: &Value, role: &str) -> Result<Vec<String>> {
    let selected = refs(&snapshot["content"][role])?;
    if !selected.is_empty() { return Ok(selected); }
    let mut ids = Vec::new();
    for (id, object) in objects(snapshot)? {
        if object["role"] == role || body(object)["role"] == role ||
            object["roles"].as_array().is_some_and(|a| a.iter().any(|r| r == role)) {
            ids.push(id.clone());
        }
    }
    Ok(ids)
}
fn relationships(snapshot: &Value, id: &str) -> Vec<Value> {
    let items=if let Some(items)=snapshot["relations"].as_array(){items.iter().collect::<Vec<_>>()}
        else{snapshot["relations"].as_object().map(|m|m.values().collect::<Vec<_>>()).unwrap_or_default()};
    items.into_iter().filter(|record| {let edge=body(record);
        edge["subject"] == id || edge["target"] == id || edge["from"] == id || edge["to"] == id ||
            edge["ports"].as_object().is_some_and(|m| m.values().any(|v| v == id || v["object"] == id))
    }).map(|record|{let mut edge=body(record).clone();edge["id"]=record["id"].clone();edge["authority"]=record["authority"].clone();edge}).collect()
}
fn resolve_embedded(snapshot: &Value, v: &Value) -> Result<Value> {
    if let Some(id) = v.as_str() {
        let value = objects(snapshot)?.get(id).ok_or("E_UNAVAILABLE: referenced native object")?;
        Ok(json!({"id":id,"native":body(value),"type":value["type"],"authority":value["authority"]}))
    } else { Ok(v.clone()) }
}
fn native_actions(snapshot: &Value, object: &Value) -> Result<Value> {
    let mut out = Map::new();
    if let Some(actions) = body(object)["actions"].as_object() {
        for (name, action) in actions {
            let id = action.as_str().or_else(|| action["operation"].as_str()).ok_or("E_TYPE: native action")?;
            let operation = snapshot["operations"].get(id).or_else(|| snapshot["mechanisms"].get(id)).or_else(|| snapshot["objects"].get(id));
            let operation = operation.and_then(|value|value.as_str().and_then(|key|snapshot["mechanisms"].get(key)).or(Some(value)));
            out.insert(name.clone(), match operation {
                Some(operation) => json!({"operation":id,"declaration":operation,"binding":action,"state":"bound"}),
                None => json!({"operation":id,"state":"unavailable","code":"E_UNAVAILABLE_OPERATION"}),
            });
        }
    }
    Ok(Value::Object(out))
}
fn card(snapshot: &Value, id: &str, role: &str, medium: &str) -> Result<Value> {
    let object = objects(snapshot)?.get(id).ok_or_else(|| format!("E_UNAVAILABLE: native content {id}"))?;
    let value = body(object);
    let mut out = json!({"id":id,"role":role,"medium":medium,
        "title":value.get("title").or_else(||value.get("name")).cloned().unwrap_or(json!(id)),
        "handle":{"namespace":snapshot["namespace"],"revision":snapshot["revision"],"object":id,
            "type":object["type"],"version":snapshot["selectedVersion"]},"native":value,"authority":object["authority"],
        "provenance":object.get("provenance").or_else(||value.get("provenance")),
        "relations":relationships(snapshot,id),"actions":native_actions(snapshot,object)?});
    if let Some(grant)=snapshot["readLease"].as_object(){for key in ["lease","lease_epoch","generation","hostView","outputView"]{
        if let Some(value)=grant.get(key){out["handle"][key]=value.clone();}
    }}
    for key in ["palette", "legend"] {
        if let Some(value) = value.get(key) { out[key] = resolve_embedded(snapshot, value)?; }
    }
    if medium == "identity" {
        let voices = role_refs(snapshot, "character.voice.samples")?;
        out["voiceSamples"] = json!(voices.iter().map(|id| card(snapshot,id,"character.voice.samples","audio"))
            .collect::<Result<Vec<_>>>()?);
        out["voiceMechanisms"] = json!(role_refs(snapshot, "character.voice.mechanisms")?);
    }
    if medium == "independent-asset" {
        let two = value["representations"].get("2d").ok_or("E_INCOMPLETE: independent asset 2D representation")?;
        let three = value["representations"].get("3d").ok_or("E_INCOMPLETE: independent asset 3D representation")?;
        out["illustration"] = card(snapshot, two.as_str().ok_or("E_TYPE: 2D asset ID")?, role, "illustration")?;
        out["mesh"] = card(snapshot, three.as_str().ok_or("E_TYPE: 3D asset ID")?, role, "mesh")?;
    }
    Ok(out)
}
fn guard(snapshot: &Value, request: &Value) -> Result<()> {
    if let Some(expected) = request.get("expected") {
        if expected != &snapshot["revision"] { return Err("E_REVISION_CONFLICT: selected content changed".into()); }
    }
    Ok(())
}

/// A selected internal Theme version is a complete resolved native projection.
/// Root authority and revision remain the Theme's; no independent file is made.
fn selected_snapshot<'a>(snapshot: &'a Value, request: &Value) -> Result<Cow<'a, Value>> {
    if profile_id(snapshot)? != "K03" || request.get("version").is_none() { return Ok(Cow::Borrowed(snapshot)); }
    let version = text(request, "version")?;
    let resolved = crate::knowledge_native::theme_resolve(snapshot, &json!({"version":version}))?;
    if resolved["state"] != "resolved" { return Err("E_CONFLICT: selected Theme version is unresolved".into()); }
    let mut selected = snapshot.clone();
    if let Some(content) = resolved.get("content") { selected["content"] = content.clone(); }
    if let Some(local) = resolved["objects"].as_object() {
        let target = selected["objects"].as_object_mut().ok_or("E_TYPE: Theme objects")?;
        for (id, object) in local { target.insert(id.clone(), object.clone()); }
    }
    selected["selectedVersion"] = json!(version);
    selected["resolvedTheme"] = resolved;
    Ok(Cow::Owned(selected))
}

pub fn describe(snapshot: &Value, request: &Value) -> Result<Value> {
    guard(snapshot, request)?;
    let selected = selected_snapshot(snapshot, request)?;
    let id = profile_id(&selected)?;
    let (name, definition) = schema(id)?;
    if id == "K07" {
        return Ok(json!({"profile":"K07","humanFacing":false,"revision":selected["revision"],
            "nativeOperations":selected["operations"],
            "state":"machine-only"}));
    }
    let mut sections = Vec::new();
    let mut missing = Vec::new();
    for section in definition {
        let mut cards = Vec::new();
        for slot in section.slots {
            let ids = role_refs(&selected, slot.id)?;
            if slot.required && ids.is_empty() { missing.push(json!({"role":slot.id,"reason":"missing-native-content"})); }
            if !slot.multiple && ids.len() > 1 { return Err(format!("E_PROFILE: duplicate singleton {}",slot.id).into()); }
            for id in ids {
                match card(&selected, &id, slot.id, slot.media) {
                    Ok(c) => cards.push(c),
                    Err(e) => missing.push(json!({"role":slot.id,"object":id,"reason":e.to_string()})),
                }
            }
        }
        sections.push(json!({"id":section.id,"title":section.title,"cards":cards}));
    }
    Ok(json!({"profile":id,"profileTitle":name,"title":selected.get("title").cloned().unwrap_or(json!(name)),
        "namespace":selected["namespace"],"revision":selected["revision"],"humanFacing":true,
        "selectedVersion":selected["selectedVersion"],"sections":sections,"missing":missing,
        "state":if missing.is_empty(){"content-bound"}else{"incomplete"},
        "qualification":selected.get("qualification").cloned().unwrap_or(json!({"competence":"unverified"})),
        "conversation":{"questions":"conversationResolve","modifications":"conversationResolve",
            "context":{"revision":selected["revision"],"version":selected["selectedVersion"]}},
        "clips":selected["clips"],"contextualOffers":selected["contextualOffers"],"resolvedTheme":selected["resolvedTheme"]}))
}

pub fn select(snapshot: &Value, request: &Value) -> Result<Value> {
    guard(snapshot, request)?;
    if request.get("nativePath").is_some_and(|v|!v.is_null())&&request.get("feature").is_some_and(|v|!v.is_null()){
        return Err("E_AMBIGUOUS: choose an exact native path or a semantic feature, not both".into());
    }
    let selected = selected_snapshot(snapshot, request)?;
    let id = text(request, "object")?;
    let object = objects(&selected)?.get(id).ok_or("E_UNAVAILABLE: selected object")?;
    let mut matches = Vec::new();
    for section in schema(profile_id(&selected)?)?.1 {
        for slot in section.slots {
            if role_refs(&selected, slot.id)?.iter().any(|x|x == id) { matches.push((slot.id,slot.media)); }
        }
    }
    let (role, medium) = matches.first().copied().unwrap_or(("selected.native", "native"));
    let content = card(&selected,id,role,medium)?;
    let related: BTreeSet<String> = relationships(&selected,id).iter().flat_map(|edge| {
        let mut ids = Vec::new();
        for key in ["subject","target","from","to"] {
            if let Some(s) = edge[key].as_str() { if s!=id {ids.push(s.to_owned());} }
        }
        if let Some(ports) = edge["ports"].as_object() {
            for v in ports.values() { if let Some(s) = v.as_str().or_else(||v["object"].as_str()) {
                if s!=id { ids.push(s.to_owned()); }
            }}
        }
        ids
    }).collect();
    let related = related.into_iter().filter_map(|id| objects(&selected).ok()?.get(&id)
        .map(|o|json!({"id":id,"type":o["type"],"native":body(o),"authority":o["authority"]}))).collect::<Vec<_>>();
    let mut feature_record=Value::Null;let mut correspondence=Value::Null;
    let mut feature_matches=Vec::new();
    if let Some(path)=request["nativePath"].as_str(){
        if !path.starts_with('/')||path.len()>4096{return Err("E_SCOPE: selected native path".into());}
        let value=body(object).pointer(path).ok_or("E_REFERENT: selected native field")?;
        feature_record=json!({"native":value,"object":id,"nativePath":path,"authority":object["authority"],"scope":"selected-native-object"});
    }
    if let Some(feature)=request["feature"].as_str(){
        feature_record=objects(&selected)?.get(feature).map(|o|json!({"id":feature,"native":body(o),"type":o["type"],"authority":o["authority"]}))
            .or_else(||selected["data"]["character"]["features"].get(feature).cloned())
            .or_else(||selected["knowledge"]["character"]["features"].get(feature).cloned()).unwrap_or(Value::Null);
        if feature_record.is_null(){
            // These are actual scoped native role identities, not global
            // semantic IDs invented from display text. A homonym stays
            // ambiguous until its exact native path is selected.
            for path in ["/entries","/leaves","/nodes","/rules","/controls","/form/states","/eras","/drivers","/features",
                "/events","/score/events","/alignment/events","/alignment/words","/alignment/phones","/regions","/layers","/paths"]{
                if let Some(values)=body(object).pointer(path){
                    if let Some(value)=values.get(feature){feature_matches.push(json!({"native":value,"object":id,
                        "nativePath":format!("{}/{}",path,feature.replace('~',"~0").replace('/',"~1")),"authority":object["authority"],"scope":"selected-native-object"}));}
                    if let Some(values)=values.as_array(){for(index,value)in values.iter().enumerate(){if value["id"]==feature{
                        feature_matches.push(json!({"native":value,"object":id,"nativePath":format!("{path}/{index}"),
                            "authority":object["authority"],"scope":"selected-native-object"}));
                    }}}
                }
            }
            if feature_matches.len()==1{feature_record=feature_matches[0].clone();}
        }
        if profile_id(&selected)?=="K01"&&(selected["data"]["character"]["features"].get(feature).is_some()||selected["knowledge"]["character"]["features"].get(feature).is_some()){
            correspondence=crate::knowledge_native::character_correspondence(&selected,&json!({"feature":feature}))?;
        }
    }
    let feature_relations=request["feature"].as_str().map(|f|relationships(&selected,f)).unwrap_or_default();
    let mut selection=content["handle"].clone();
    if let Some(feature)=request.get("feature").filter(|value|!value.is_null()){selection["feature"]=feature.clone();}
    if let Some(path)=request.get("nativePath"){selection["nativePath"]=path.clone();}
    Ok(json!({"selection":selection,"content":content,"related":related,"featureRecord":feature_record,
        "correspondence":correspondence,"featureRelations":feature_relations,
        "feature":request["feature"],"featureMatches":feature_matches,"version":selected["selectedVersion"],
        "context":{"native":body(object),"relations":relationships(&selected,id),
            "requirements":body(object)["requirements"],"dependencies":body(object)["dependencies"],
            "variation":body(object)["variation"],"interaction":body(object)["interaction"],
            "verification":body(object)["verification"],"evidence":body(object)["evidence"]}}))
}

fn has_native_content(snapshot: &Value, value: &Value, medium: &str) -> bool {
    let resource = value["resource"].as_str().or_else(||value["media"]["resource"].as_str());
    let materialized = resource.is_some_and(|r| snapshot["resources"][r]["size"].as_u64().is_some_and(|n|n>0)
        && snapshot["resources"][r]["sha256"].as_str().is_some());
    match medium {
        "illustration" => materialized || value["layers"].as_array().is_some_and(|a|!a.is_empty()) ||
            value["paths"].as_array().is_some_and(|a|!a.is_empty()),
        "mesh" => materialized || (value["vertices"].as_array().is_some_and(|a|a.len()>=3) &&
            value["faces"].as_array().is_some_and(|a|!a.is_empty())),
        "audio"|"animation" => materialized || value["media"].as_array().is_some_and(|a|a.iter().any(|v|
            v["resource"].as_str().is_some_and(|r|snapshot["resources"][r]["size"].as_u64().is_some_and(|n|n>0)))),
        "mechanism"|"mechanism-study" => value.get("body").is_some() || value.get("graph").is_some() ||
            value.get("mechanism").is_some() || value["operations"].as_array().is_some_and(|a|!a.is_empty()),
        _ => value.as_object().is_some_and(|m|!m.is_empty()),
    }
}
pub fn validate(snapshot: &Value, request: &Value) -> Result<Value> {
    guard(snapshot, request)?;
    let selected = selected_snapshot(snapshot, request)?;
    let id = profile_id(&selected)?;
    let mut failures = Vec::new();
    let mut inspected = BTreeSet::new();
    for section in schema(id)?.1 {
        for slot in section.slots {
            let ids = role_refs(&selected, slot.id)?;
            if (slot.required && ids.is_empty()) || (!slot.multiple && ids.len()>1) {
                failures.push(json!({"role":slot.id,"code":"E_CARDINALITY","count":ids.len()}));
            }
            for object_id in ids {
                inspected.insert(object_id.clone());
                let Some(object) = objects(&selected)?.get(&object_id) else {
                    failures.push(json!({"object":object_id,"code":"E_MISSING_OBJECT"})); continue;
                };
                let value = body(object);
                if !has_native_content(&selected,value,slot.media) {
                    failures.push(json!({"object":object_id,"code":"E_MISSING_NATIVE_CONTENT"}));
                }
                if slot.media == "illustration" {
                    for field in ["palette","legend"] {
                        if value.get(field).is_none() || value[field].is_null() {
                            failures.push(json!({"object":object_id,"code":"E_ILLUSTRATION_ATTACHMENT","missing":field}));
                        }
                    }
                    if value["construction"]["method"] == "crop" || value["independent"] == false {
                        failures.push(json!({"object":object_id,"code":"E_INDEPENDENT_ILLUSTRATION_REQUIRED"}));
                    }
                }
                if slot.media == "independent-asset" {
                    for (dimension,medium) in [("2d","illustration"),("3d","mesh")] {
                        let linked = value["representations"][dimension].as_str().and_then(|k|objects(&selected).ok()?.get(k));
                        if linked.is_none_or(|o|!has_native_content(&selected,body(o),medium)) {
                            failures.push(json!({"object":object_id,"code":"E_INDEPENDENT_ASSET","missing":dimension}));
                        }
                    }
                    if value["isolation"]["includesCharacterBody"] == true {
                        failures.push(json!({"object":object_id,"code":"E_ASSET_BODY_NOT_ISOLATED"}));
                    }
                }
                if slot.media == "theme-system" {
                    for field in ["requirements","dependencies","variation","interaction","verification"] {
                        if value.get(field).is_none() { failures.push(json!({"object":object_id,"code":"E_THEME_SYSTEM_DIMENSION","missing":field})); }
                    }
                }
                let actions = native_actions(&selected,object)?;
                if let Some(actions) = actions.as_object() { for (name,binding) in actions {
                    if binding["state"] != "bound" { failures.push(json!({"object":object_id,"action":name,"code":"E_UNBOUND_ACTION"})); }
                }}
            }
        }
    }
    if id == "K01" {
        for role in ["character.voice.samples","character.voice.mechanisms"] {
            if role_refs(&selected,role)?.is_empty() && selected["applicability"][role]["status"]!="inapplicable" {
                failures.push(json!({"role":role,"code":"E_VOICE_CONTENT_UNAVAILABLE"}));
            }
        }
    }
    if id == "K07" {
        for field in ["families","terms"] {
            if selected["knowledge"]["taxonomy"].get(field).is_none() && selected["data"]["taxonomy"].get(field).is_none() && selected["taxonomy"].get(field).is_none() {
                failures.push(json!({"role":field,"code":"E_TAXONOMY_CONTENT"}));
            }
        }
        let taxonomy=selected["data"].get("taxonomy").or_else(||selected["knowledge"].get("taxonomy")).or_else(||selected.get("taxonomy")).unwrap_or(&Value::Null);
        if !taxonomy["candidates"].is_object()&&!(taxonomy["candidateObjects"]["table"]=="objects"&&
            taxonomy["candidateObjects"]["nativeType"]=="taxonomy:candidate"&&taxonomy["candidateObjects"]["count"].as_u64().is_some()&&
            selected["operations"].get("taxonomy.page").is_some()){
            failures.push(json!({"role":"candidates","code":"E_TAXONOMY_CANONICAL_PAGE_PATH"}));
        }
    }
    let mut independent = BTreeMap::<String,usize>::new();
    for object_id in &inspected {
        if let Some(object) = objects(&selected)?.get(object_id) {
            if let Some(resource) = body(object)["resource"].as_str() { *independent.entry(resource.into()).or_default()+=1; }
        }
    }
    Ok(json!({"profile":id,"revision":selected["revision"],"scope":"content-and-native-action-bindings",
        "state":if failures.is_empty(){"structurally-admissible"}else{"incomplete"},"failures":failures,
        "inspectedObjects":inspected,"sharedResourceReferences":independent,
        "remainingAdmission":["actual-behavior-witnesses","native-operation-and-output-quality","populated-device-ux-and-owner-acceptance"],
        "implementationComplete":false,"runtimeVerified":false}))
}
pub fn request(snapshot: &Value, request: &Value) -> Result<Value> {
    match text(request,"method")? {
        "derivativeDescribe" => describe(snapshot,request),
        "derivativeSelect" => select(snapshot,request),
        "derivativeValidate" => validate(snapshot,request),
        "derivativeProfiles" => Ok(json!(["K01","K02","K03","K04","K05","K06","K07","E01","E02","E03","E04","E05","E06","E07","E08","E09"]
            .iter().map(|id|profile(id)).collect::<Result<Vec<_>>>()?)),
        _ => Err("E_OPERATION: derivative operation".into()),
    }
}
