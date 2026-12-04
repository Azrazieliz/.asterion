//! Optional operational knowledge contracts over the existing neutral object store.
//!
//! These contracts do not redefine a knowledge package or introduce a second
//! composition system. They bind independently pinned, typed facets to existing
//! executable operations and retain the complete source authority in receipts.
//! A successful computation is deliberately not an artistic qualification.
use crate::{
    canonical,
    execution_budget::ExecutionBudget,
    executor::Environment,
    persistence::{hash, ident, Delta},
    session::{string, Session},
    Result,
};
use serde_json::{json, Map, Value};
use std::{collections::BTreeSet, path::Path, sync::atomic::{AtomicBool, Ordering}};

fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) { Err("E_CANCELLED".into()) } else { Ok(()) }
}
fn bounded_map<'a>(v: &'a Value, max: usize, what: &str) -> Result<&'a Map<String, Value>> {
    v.as_object().filter(|m| m.len() <= max)
        .ok_or_else(|| format!("E_KNOWLEDGE: {what} must be a bounded object").into())
}
fn label<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = string(v, key)?;
    if s.trim().is_empty() || s.len() > 1024 { return Err("E_LIMIT: empty or oversized knowledge label".into()); }
    Ok(s)
}
fn owner(address: &str) -> Result<&str> {
    let (p, id) = address.split_once('/').ok_or("E_SCOPE: knowledge address")?;
    if !ident(p) || !ident(id) { return Err("E_SCOPE: knowledge address".into()); }
    Ok(p)
}
fn pointer<'a>(v: &'a Value) -> Result<&'a str> {
    let path = v.get("path").map_or(Some("/value"), Value::as_str)
        .ok_or("E_KNOWLEDGE: facet path")?;
    if path.len() > 4096 || !(path == "/value" || path.starts_with("/value/")) {
        return Err("E_SCOPE: facet path must select authoritative value content".into());
    }
    // Reject malformed RFC 6901 escapes instead of silently selecting a different key.
    for token in path.split('/').skip(1) {
        let mut chars = token.chars();
        while let Some(c) = chars.next() {
            if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
                return Err("E_KNOWLEDGE: invalid JSON pointer escape".into());
            }
        }
    }
    Ok(path)
}
fn pin(env: &Environment<'_>, caller: &str, address: &str) -> Result<(Value, Value)> {
    let object = env.resolve(caller, address)?;
    let p = owner(address)?;
    let (_, revision, manifest) = env.snapshot(p)?;
    let id = address.split_once('/').ok_or("E_SCOPE")?.1;
    Ok((json!({"address":address,"package":p,"revision":revision,
        "objectHash":manifest["objects"][id],"type":object["type"],
        "authority":object.get("authority").cloned().unwrap_or(Value::Null)}), object))
}
fn exported(env: &Environment<'_>, address: &str) -> Result<()> {
    let (p, id) = address.split_once('/').ok_or("E_SCOPE")?;
    if !env.snapshot(p)?.2["entrypoints"].as_array().is_some_and(|a| a.iter().any(|v| v == id)) {
        return Err("E_SCOPE: knowledge execution requires a declared export".into());
    }
    Ok(())
}

/// A checked description, preserving all authored domain knowledge, references,
/// opaque extensions and source hashes. No mandatory artistic ontology is imposed.
pub(crate) fn describe(env: &Environment<'_>, caller: &str, address: &str,
    verify: bool, cancel: &AtomicBool) -> Result<Value> {
    check(cancel)?;
    let (contract_pin, object) = pin(env, caller, address)?;
    if object["type"] != "knowledge:contract" || object["value"]["version"] != 1 {
        return Err("E_CAPABILITY: operational knowledge contract version".into());
    }
    let value = &object["value"];
    label(&value["subject"], "domain")?;
    label(&value["subject"], "title")?;
    let package = owner(address)?;
    let mut facets = Map::new();
    for (name, facet) in bounded_map(&value["facets"], 512, "facets")? {
        check(cancel)?;
        if !ident(name) { return Err("E_KNOWLEDGE: facet identity".into()); }
        let interface = label(facet, "interface")?;
        let target = string(facet, "target")?;
        let (source, target_object) = pin(env, package, target)?;
        if target_object["type"] != facet["type"] || !facet["type"].is_string() {
            return Err(format!("E_TYPE: knowledge facet {name}").into());
        }
        let path = pointer(facet)?;
        target_object.pointer(path).ok_or("E_DEFINITION: knowledge facet path")?;
        if facet.get("required").is_some_and(|v| !v.is_boolean()) {
            return Err("E_TYPE: required facet flag".into());
        }
        let storage = if target_object["type"] == "core:binary" {
            let span = crate::component_binary::BinarySpan::open(env, package, target)?;
            if span.interface != interface {
                return Err("E_TYPE: binary facet semantic interface".into());
            }
            if verify { span.verify(cancel)? } else { span.describe() }
        } else { json!({"objectDigestVerified":true,"resourceVerification":"not-requested-by-this-facet"}) };
        facets.insert(name.clone(), json!({"interface":interface,"source":source,"path":path,
            "required":facet.get("required").unwrap_or(&Value::Bool(true)),
            "declaration":facet,"storage":storage}));
    }
    let mut operations = Map::new();
    if let Some(items) = value.get("operations") {
        for (name, declaration) in bounded_map(items, 256, "operations")? {
            check(cancel)?;
            if !ident(name) { return Err("E_KNOWLEDGE: operation identity".into()); }
            label(declaration, "interface")?;
            let entry = string(declaration, "target")?;
            let (source, operation) = pin(env, package, entry)?;
            if !matches!(operation["type"].as_str(), Some("core:operator" | "component:wasm" | "model:graph" | "core:pipeline")) {
                return Err("E_TYPE: knowledge operation target".into());
            }
            operations.insert(name.clone(), json!({"source":source,"declaration":declaration,
                "execution":"not-invoked","domainCompetence":"not-established-by-declaration"}));
        }
    }
    Ok(json!({"contract":contract_pin,"subject":value["subject"],"facets":facets,
        "operations":operations,"authoredKnowledge":value,
        "qualification":{"storage":"verified-selected-object-content","operational":"declared-interfaces-checked",
            "reconstruction":"not-assessed","generalization":"not-assessed","modification":"not-assessed",
            "composition":"not-yet-executed","quality":"not-assessed","ownerAcceptance":"not-established"}}))
}

struct Composition {
    description: Value,
    operation: String,
    kind: String,
    inputs: Map<String, Value>,
    checks: Vec<Value>,
}
fn compose(s: &Session, q: &Value, cancel: &AtomicBool) -> Result<Composition> {
    check(cancel)?;
    let env = s.env()?;
    let address = string(q, "address")?;
    let (plan_pin, object) = pin(&env, env.root_id(), address)?;
    // A composition is a root-authored selection. An imported package cannot
    // silently borrow the root's independent authorities.
    if owner(address)? != env.root_id() { return Err("E_SCOPE: composition belongs to the selected root".into()); }
    if object["type"] != "knowledge:composition" || object["value"]["version"] != 1 {
        return Err("E_CAPABILITY: knowledge composition version".into());
    }
    let value = &object["value"];
    let mut members = Map::new();
    let mut required = BTreeSet::new();
    for (name, member) in bounded_map(&value["members"], 128, "members")? {
        if !ident(name) { return Err("E_KNOWLEDGE: member identity".into()); }
        let contract = describe(&env, env.root_id(), string(member, "contract")?, q["verifyResources"] == true, cancel)?;
        for (facet, info) in contract["facets"].as_object().ok_or("E_KNOWLEDGE")? {
            if info["required"] == true { required.insert((name.clone(), facet.clone())); }
        }
        members.insert(name.clone(), contract);
    }
    let mut inputs = q.get("inputs").map(|v| bounded_map(v, 256, "runtime inputs").cloned()).transpose()?.unwrap_or_default();
    let mut bindings = Map::new();
    let mut used = BTreeSet::new();
    for (parameter, binding) in bounded_map(&value["bindings"], 512, "bindings")? {
        check(cancel)?;
        if !ident(parameter) || inputs.contains_key(parameter) {
            return Err("E_AUTHORITY: a runtime input cannot replace a knowledge binding".into());
        }
        let member = string(binding, "member")?;
        let facet = string(binding, "facet")?;
        let contract = members.get(member).ok_or("E_DEFINITION: knowledge member")?;
        let info = contract["facets"].get(facet).ok_or("E_DEFINITION: knowledge facet")?;
        if binding["interface"] != info["interface"] || binding["type"] != info["source"]["type"] {
            return Err(format!("E_TYPE: incompatible semantic binding {parameter}").into());
        }
        let source_address = string(&info["source"], "address")?;
        let contract_owner = string(&contract["contract"], "package")?;
        let source_object = env.resolve(contract_owner, source_address)?;
        let source_path = string(info, "path")?;
        let delivery = string(binding, "delivery")?;
        let payload = match delivery {
            "value" => source_object.pointer(source_path).ok_or("E_DEFINITION: bound facet")?.clone(),
            "object" => source_object,
            "reference" => json!({"interface":info["interface"],"source":info["source"],"path":source_path,
                "contract":contract["contract"],"facet":facet}),
            _ => return Err("E_CAPABILITY: knowledge delivery must be value, object or reference".into()),
        };
        inputs.insert(parameter.clone(), payload);
        used.insert((member.to_owned(), facet.to_owned()));
        bindings.insert(parameter.clone(), json!({"member":member,"facet":facet,"interface":info["interface"],
            "source":info["source"],"path":source_path,"delivery":delivery,"contract":contract["contract"]}));
    }
    let losses = value.get("losses").map(|v| v.as_array().filter(|a| a.len() <= 512)
        .cloned().ok_or("E_LIMIT: declared composition losses")).transpose()?.unwrap_or_default();
    let mut declared_losses = BTreeSet::new();
    for loss in &losses {
        let pair = (string(loss, "member")?.to_owned(), string(loss, "facet")?.to_owned());
        label(loss, "reason")?;
        if !required.contains(&pair) || used.contains(&pair) || !declared_losses.insert(pair) {
            return Err("E_KNOWLEDGE: loss must identify a distinct omitted required facet".into());
        }
    }
    let missing: Vec<_> = required.difference(&used).filter(|p| !declared_losses.contains(*p)).collect();
    if !missing.is_empty() {
        return Err(format!("E_KNOWLEDGE_GAP: required facets are unbound: {missing:?}").into());
    }
    let execution = &value["execution"];
    let kind = string(execution, "kind")?.to_owned();
    let operation = string(execution, "target")?.to_owned();
    let (operation_pin, executable) = pin(&env, env.root_id(), &operation)?;
    match kind.as_str() {
        "core" if executable["type"] == "core:operator" => { exported(&env, &operation)?; },
        "hybrid" if executable["type"] == "core:pipeline" && owner(&operation)? == env.root_id() => {},
        _ => return Err("E_CAPABILITY: knowledge execution contract".into()),
    }
    let checks = value.get("checks").map(|v| v.as_array().filter(|a| a.len() <= 64)
        .cloned().ok_or("E_LIMIT: knowledge evaluation checks")).transpose()?.unwrap_or_default();
    for evaluator in &checks {
        label(evaluator, "claim")?;
        let entry = string(evaluator, "entry")?;
        let (_, definition) = pin(&env, env.root_id(), entry)?;
        if definition["type"] != "core:operator" || !evaluator.get("equals").is_some() {
            return Err("E_TYPE: knowledge evaluator contract".into());
        }
        exported(&env, entry)?;
        if evaluator.get("independent").is_some_and(|v| !v.is_boolean()) {
            return Err("E_TYPE: independent evaluator flag".into());
        }
        if evaluator.get("independent").unwrap_or(&Value::Bool(true)) == true && owner(entry)? == owner(&operation)? {
            return Err("E_EVIDENCE: an independent evaluator must have a separately pinned package identity".into());
        }
        if !ident(string(evaluator, "resultParameter")?) {
            return Err("E_TYPE: evaluation result parameter".into());
        }
    }
    canonical(&Value::Object(inputs.clone()))?;
    Ok(Composition { description:json!({"composition":plan_pin,"revision":s.revision,"members":members,
        "bindings":bindings,"execution":operation_pin,"losses":losses,
        "sourceAuthorityPreserved":true,"semanticBindingsChecked":true,
        "fidelity":"requires-domain-evaluation","ownerAcceptance":"not-established"}),
        operation, kind, inputs, checks })
}

pub(crate) fn request(s: &mut Session, q: &Value, cancel: &AtomicBool) -> Result<Value> {
    match string(q, "method")? {
        "knowledgeDescribe" => {
            let env = s.env()?;
            describe(&env, env.root_id(), string(q, "address")?, q["verifyResources"] == true, cancel)
        },
        "knowledgeCompose" => Ok(compose(s, q, cancel)?.description),
        "knowledgeApply" => apply(s, q, cancel),
        "knowledgeReplay" => replay(s, q, cancel),
        _ => Err("E_CAPABILITY: knowledge request".into()),
    }
}

fn apply(s: &mut Session, q: &Value, cancel: &AtomicBool) -> Result<Value> {
    check(cancel)?;
    if string(q, "expected")? != s.revision { return Err("E_CONFLICT: stale knowledge operation".into()); }
    let persist = q.get("id").map(|v| v.as_str().ok_or("E_TYPE: result identity")).transpose()?;
    if let Some(id) = persist {
        s.require_root_write()?;
        if !ident(id) || s.manifest["objects"].get(id).is_some() { return Err("E_COLLISION: knowledge result".into()); }
    }
    let plan = compose(s, q, cancel)?;
    let budget = ExecutionBudget::from_request(q.get("executionBudget"))?;
    let seed = u32::try_from(q.get("seed").map_or(Some(0), Value::as_u64).ok_or("E_TYPE: seed")?)?;
    let receipt = if plan.kind == "hybrid" {
        if q.get("executionBudget").is_some() {
            return Err("E_CAPABILITY: hybrid pipeline has its separately declared execution budget".into());
        }
        crate::model_graph::request(s, &json!({"method":"hybridRun","address":plan.operation,"inputs":plan.inputs}), cancel)?
    } else {
        let env = s.env()?;
        env.run_export_budget(env.root_id(), &plan.operation, &Value::Object(plan.inputs), seed, s.wasm, cancel, &budget)?
    };
    let result = if plan.kind == "hybrid" {
        receipt["result"].get("core").cloned().ok_or("E_CAPABILITY: knowledge result requires an explicit canonical output conversion")?
    } else { receipt["result"].clone() };
    canonical(&result)?;
    let mut evaluations = Vec::new();
    let mut total_steps = receipt["steps"].as_u64().unwrap_or(0);
    let mut receipt_bytes = canonical(&receipt)?.len();
    {
        let env = s.env()?;
        for spec in &plan.checks {
            check(cancel)?;
            let entry = string(spec, "entry")?;
            let mut args = spec.get("inputs").map(|v| bounded_map(v, 256, "evaluation inputs").cloned()).transpose()?.unwrap_or_default();
            let result_parameter = string(spec, "resultParameter")?;
            if !ident(result_parameter) || args.insert(result_parameter.into(), result.clone()).is_some() {
                return Err("E_EVIDENCE: evaluator cannot override the actual result".into());
            }
            let r = env.run_export_budget(env.root_id(), entry, &Value::Object(args), seed, false, cancel, &budget)?;
            total_steps = total_steps.checked_add(r["steps"].as_u64().ok_or("E_EVIDENCE: evaluation step receipt")?)
                .filter(|n| *n <= u64::from(budget.max_steps)).ok_or("E_LIMIT: aggregate knowledge execution steps")?;
            receipt_bytes = receipt_bytes.checked_add(canonical(&r)?.len())
                .filter(|n| *n <= budget.max_value_bytes).ok_or("E_LIMIT: aggregate knowledge receipt bytes")?;
            if r["result"] != spec["equals"] {
                return Err(format!("E_EVIDENCE: failed knowledge check: {}", string(spec,"claim")?).into());
            }
            let (source, _) = pin(&env, env.root_id(), entry)?;
            evaluations.push(json!({"claim":spec["claim"],"classification":"computational-verification",
                "evaluator":source,"independentPackage":owner(entry)? != owner(&plan.operation)?,"receipt":r,
                "ownerAcceptance":"not-established"}));
        }
    }
    let mut invocation = json!({"method":"knowledgeApply","expected":s.revision,"address":q["address"]});
    for key in ["inputs","seed","executionBudget","verifyResources"] {
        if let Some(value) = q.get(key) { invocation[key] = value.clone(); }
    }
    let mut output = json!({"composition":plan.description,"execution":receipt,"result":result,"invocation":invocation,
        "evaluations":evaluations,"committed":false,"ownerAcceptance":"not-established",
        "aggregateCoreSteps":total_steps});
    if canonical(&output)?.len() > budget.max_value_bytes {
        return Err("E_LIMIT: complete knowledge receipt bytes".into());
    }
    if let Some(id) = persist {
        check(cancel)?;
        let input_revision = s.revision.clone();
        let objects = [json!({"id":id,"type":"knowledge:result","authority":"fixed","refs":[],
            "value":{"version":1,"inputRevision":input_revision,"receiptHash":hash(canonical(&output)?.as_bytes()),"receipt":output}})];
        let rev = s.package.commit(&s.branch, &input_revision, "knowledge-application", Delta {objects:&objects,..Default::default()})?;
        s.root = rev.clone(); s.switch(&rev)?;
        output["committed"] = json!(true); output["revision"] = json!(rev);
        output["resultAddress"] = json!(format!("{}/{}", string(&s.manifest,"id")?, id));
    }
    Ok(output)
}

fn replay(s: &Session, q: &Value, cancel: &AtomicBool) -> Result<Value> {
    check(cancel)?;
    let object = s.package.object(&s.revision, string(q,"id")?)?;
    if object["type"] != "knowledge:result" || object["value"]["version"] != 1 || object["authority"] != "fixed" {
        return Err("E_TYPE: stored knowledge execution result".into());
    }
    let evidence = &object["value"];
    let expected_hash = hash(canonical(&evidence["receipt"])?.as_bytes());
    if evidence["receiptHash"] != expected_hash {
        return Err("E_INTEGRITY: knowledge receipt digest".into());
    }
    let invocation = &evidence["receipt"]["invocation"];
    if invocation["expected"] != evidence["inputRevision"] || invocation.get("id").is_some() {
        return Err("E_EVIDENCE: knowledge replay invocation".into());
    }
    // Reopen the same store at the exact input revision; never switch or mutate
    // the reader's selected state and never grant remembered capabilities.
    let path = s.package.0.path().ok_or("E_IO: knowledge source path")?;
    let dependencies = s.dependencies.iter().map(|p| p.0.path()
        .map(std::path::PathBuf::from).ok_or("E_IO: knowledge dependency path"))
        .collect::<std::result::Result<Vec<_>,_>>()?;
    let mut historical = Session::open(Path::new(path), &dependencies, false, s.wasm)?;
    historical.switch(string(evidence,"inputRevision")?)?;
    let observed = apply(&mut historical, invocation, cancel)?;
    if observed != evidence["receipt"] {
        return Err("E_EVIDENCE: knowledge replay differs from the complete recorded receipt".into());
    }
    Ok(json!({"verified":true,"receiptHash":expected_hash,"inputRevision":evidence["inputRevision"],
        "selectedRevision":s.revision,"classification":"deterministic-replay","ownerAcceptance":"not-established"}))
}
