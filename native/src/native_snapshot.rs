//! Revision-pinned, allocation-admitted projections for the existing viewer.
//!
//! Role enumeration and object hydration are separate operations. A selected
//! object does not seed every object in the profile. Relation completeness is
//! asserted only after an exhaustive verified scan; this module does not claim
//! that a disposable adjacency index exists when the package has none.
use super::*;

const MAP: u64 = 1024;
const ENTRY: u64 = 384;
const CARD: u8 = 1;
const EXPAND: u8 = 2;

fn native(value: &Value) -> &Value {
    value.get("payload").or_else(|| value.get("value")).or_else(|| value.get("native")).unwrap_or(value)
}
fn amount(value: &Value, maximum: u64) -> Result<u64> {
    crate::native_program::value_bytes(value, maximum, 0)
}
fn at_memory<T>(budget: &mut Budget<'_>, memory: u64, call: impl FnOnce(&mut Budget<'_>) -> Result<T>) -> Result<T> {
    let previous = budget.limits.memory_bytes;
    budget.limits.memory_bytes = previous.min(memory);
    let result = call(budget);
    budget.limits.memory_bytes = previous;
    result
}

struct Projection<'a, 'b, 'c> {
    session: &'a NativeSession,
    source: &'a PackageSnapshot,
    lease: Option<&'a operative::leases::Lease>,
    budget: &'b mut Budget<'c>,
    maximum: u64,
    retained: u64,
    snapshot: Value,
    pending: BTreeMap<String, u8>,
    loaded: BTreeMap<String, u8>,
    incident: BTreeSet<String>,
    absent: BTreeSet<String>,
}
impl Projection<'_, '_, '_> {
    fn output_only(&self) -> bool {
        self.session.output_only && self.source.namespace() == self.session.source.namespace() && self.source.revision() == self.session.source.revision()
    }
    fn remaining(&self) -> Result<u64> {
        self.maximum.checked_sub(self.retained).filter(|bytes| *bytes >= 4096)
            .ok_or_else(|| "E_RESOURCE_EXHAUSTED: scoped snapshot retained state".into())
    }
    fn reserve(&mut self, bytes: u64) -> Result<()> {
        self.budget.charge(bytes.div_ceil(64).max(1), 0)?;
        self.retained = self.retained.checked_add(bytes).filter(|bytes| *bytes <= self.maximum)
            .ok_or("E_RESOURCE_EXHAUSTED: aggregate scoped snapshot memory")?;
        Ok(())
    }
    fn copy(&mut self, value: &Value) -> Result<Value> {
        self.reserve(amount(value, self.remaining()?)?)?;
        Ok(value.clone())
    }
    fn put(&mut self, field: &str, value: Value) -> Result<()> {
        self.reserve(ENTRY.checked_add(field.len() as u64).ok_or("E_LIMIT: snapshot field")?)?;
        self.snapshot.as_object_mut().ok_or("E_INTERNAL: snapshot root")?.insert(field.into(), value);
        Ok(())
    }
    fn queue(&mut self, id: &str, flags: u8) -> Result<()> {
        self.budget.charge(1, 0)?;
        let Ok(semantic) = SemanticId::from_str(id) else { return Ok(()); };
        if semantic.namespace.to_string() != self.source.namespace() { return Ok(()); }
        let previous = self.loaded.get(id).copied().unwrap_or(0);
        let missing = flags & !previous;
        if self.loaded.contains_key(id) && missing == 0 { return Ok(()); }
        if let Some(value) = self.pending.get_mut(id) { *value |= flags; return Ok(()); }
        self.reserve(ENTRY.checked_add(id.len() as u64).ok_or("E_LIMIT: snapshot reference index")?)?;
        self.pending.insert(id.into(), flags);
        Ok(())
    }
    fn refs(&mut self, value: &Value, flags: u8, depth: u32) -> Result<()> {
        self.budget.charge(1, 0)?;
        if depth > self.budget.limits.depth.min(128) { return Err("E_RESOURCE_EXHAUSTED: scoped native reference depth".into()); }
        match value {
            Value::String(id) => self.queue(id, flags)?,
            Value::Array(values) => for value in values { self.refs(value, flags, depth + 1)?; },
            Value::Object(values) => for (key, value) in values {
                // These retained statements describe another authority or an
                // evidence source. Following them is a separate user query,
                // never implicit permission to open another file or history.
                if matches!(key.as_str(), "authority" | "provenance" | "evidence" | "sourcePins" | "pins" | "dependencies" | "source" | "chunks") { continue; }
                self.refs(value, flags, depth + 1)?;
            },
            _ => {},
        }
        Ok(())
    }
    fn role(&mut self, role: &str) -> Result<()> {
        // Clone only the role's identifiers, with their allocation admitted.
        // The large records named by other roles remain outside this scope.
        let bytes = self.snapshot["content"].get(role).map(|value| amount(value, self.maximum)).transpose()?.unwrap_or(0);
        self.reserve(bytes)?;
        let references = self.snapshot["content"].get(role).cloned().unwrap_or(Value::Null);
        self.refs(&references, CARD | EXPAND, 0)
    }
    fn read_record(&mut self, table: &str, id: &str) -> Result<Option<Value>> {
        if let Some(lease) = self.lease { lease.select(id, "")?; }
        if table == "objects" && self.source.namespace() == self.session.source.namespace() && self.source.revision() == self.session.source.revision() {
            if let Some(value) = self.session.generated.get(id) {
                let bytes = amount(value, self.remaining()?)?;
                self.reserve(bytes)?;
                return Ok(self.session.generated.get(id).cloned());
            }
        }
        if self.output_only() {
            return Ok(None);
        }
        let available = self.remaining()?;
        let record = at_memory(self.budget, available / 2, |b| self.source.record(table, id, b))?;
        if let Some(value) = &record { self.reserve(amount(value, available)?)?; }
        Ok(record)
    }
    fn actions(&mut self, record: &Value, operations: &Value) -> Result<()> {
        for action in native(record)["actions"].as_object().into_iter().flat_map(|map| map.values()) {
            self.budget.charge(1, 0)?;
            let id = action.as_str().or_else(|| action["operation"].as_str()).ok_or("E_TYPE: scoped native action")?;
            if let Some(declaration) = operations.get(id) {
                if self.snapshot["operations"].get(id).is_none() {
                    let value = self.copy(declaration)?;
                    self.reserve(ENTRY + id.len() as u64)?;
                    self.snapshot["operations"].as_object_mut().ok_or("E_INTERNAL: snapshot operations")?.insert(id.into(), value);
                }
                self.refs(declaration, 0, 0)?;
            } else { self.queue(id, 0)?; }
        }
        Ok(())
    }
    fn hydrate(&mut self, operations: &Value) -> Result<()> {
        while let Some((id, flags)) = self.pending.pop_first() {
            self.budget.check()?;
            let before = self.loaded.get(&id).copied();
            if before.is_some_and(|previous| flags & !previous == 0) { continue; }
            self.reserve(ENTRY + id.len() as u64)?;
            self.loaded.insert(id.clone(), before.unwrap_or(0) | flags);
            if flags & CARD != 0 && !self.incident.contains(&id) {
                self.reserve(ENTRY + id.len() as u64)?; self.incident.insert(id.clone());
            }
            // Inline selected-version objects retain their exact authored
            // identity. They are already admitted into this projection.
            let existing_table = if self.snapshot["objects"].get(&id).is_some() { Some("objects") }
                else if self.snapshot["mechanisms"].get(&id).is_some() { Some("mechanisms") } else { None };
            let record = if let Some(table) = existing_table {
                let bytes = amount(&self.snapshot[table][&id], self.remaining()?)?; self.reserve(bytes)?;
                Some((table, self.snapshot[table][&id].clone()))
            } else {
                let mut found = None;
                for table in ["objects", "assertions", "relations", "mechanisms"] {
                    if let Some(record) = self.read_record(table, &id)? { found = Some((table, record)); break; }
                }
                found
            };
            let Some((table, record)) = record else {
                if !self.absent.contains(&id) { self.reserve(ENTRY + id.len() as u64)?; self.absent.insert(id); }
                continue;
            };
            self.actions(&record, operations)?;
            if flags & EXPAND != 0 && table == "objects" { self.refs(native(&record), CARD | EXPAND, 0)?; }
            let payload = native(&record);
            if table == "objects" && payload["chunks"].is_array() && payload["size"].is_u64() && self.snapshot["resources"].get(&id).is_none() {
                let resource = self.copy(payload)?; self.reserve(ENTRY + id.len() as u64)?;
                self.snapshot["resources"].as_object_mut().ok_or("E_INTERNAL: snapshot resources")?.insert(id.clone(), resource);
            }
            if self.snapshot[table].get(&id).is_none() {
                self.reserve(ENTRY + id.len() as u64)?;
                self.snapshot[table].as_object_mut().ok_or("E_INTERNAL: scoped semantic table")?.insert(id, record);
            }
        }
        Ok(())
    }
    fn incident_records(&mut self, operations: &Value, feature: Option<&str>) -> Result<()> {
        if let Some(feature) = feature {
            if !self.incident.contains(feature) { self.reserve(ENTRY + feature.len() as u64)?; self.incident.insert(feature.into()); }
        }
        if self.incident.is_empty() || self.output_only() { return Ok(()); }
        let mut after = None::<String>;
        loop {
            self.budget.check()?;
            let available = self.remaining()?;
            let page = at_memory(self.budget, available / 3, |b| self.source.scan("relations", after.as_deref(), 64, b))?;
            let count = page.len();
            let page_bytes = page.iter().try_fold((page.capacity() as u64) * 64, |sum, (id, value)| {
                sum.checked_add(id.capacity() as u64).and_then(|n| n.checked_add(amount(value, available).ok()?))
                    .ok_or("E_RESOURCE_EXHAUSTED: scoped relation page")
            })?;
            self.reserve(page_bytes)?;
            for (id, record) in page {
                self.budget.charge(1, 0)?; after = Some(id.clone());
                let body = native(&record);
                if !incident(body, &self.incident, self.budget, 0)? { continue; }
                if let Some(lease) = self.lease { lease.select(&id, "")?; }
                // Related objects are inspectable native records; they do not
                // recursively seed the entire connected component of a graph.
                for key in ["subject", "target", "from", "to", "ports"] { self.refs(&body[key], 0, 0)?; }
                self.reserve(ENTRY + id.len() as u64 + amount(&record, self.remaining()?)?)?;
                self.snapshot["relations"].as_object_mut().ok_or("E_INTERNAL: scoped relations")?.insert(id, record);
            }
            // The complete page has been moved or dropped. Retained matching
            // records were reserved independently above.
            self.retained = self.retained.checked_sub(page_bytes).ok_or("E_INTERNAL: relation page liveness")?;
            if count < 64 { break; }
        }
        self.hydrate(operations)
    }
    fn assertions_for(&mut self, feature: &str) -> Result<()> {
        if self.output_only() { return Ok(()); }
        let mut after = None::<String>;
        loop {
            let available = self.remaining()?;
            let page = at_memory(self.budget, available / 3, |b| self.source.scan("assertions", after.as_deref(), 64, b))?;
            let count = page.len();
            let page_bytes = page.iter().try_fold((page.capacity() as u64) * 64, |sum, (id, value)| {
                sum.checked_add(id.capacity() as u64).and_then(|n| n.checked_add(amount(value, available).ok()?)).ok_or("E_LIMIT: scoped assertion page")
            })?;
            self.reserve(page_bytes)?;
            for (id, record) in page {
                self.budget.charge(1, 0)?; after = Some(id.clone());
                if native(&record)["subject"] != feature { continue; }
                if let Some(lease) = self.lease { lease.select(&id, "")?; }
                self.reserve(ENTRY + id.len() as u64 + amount(&record, self.remaining()?)?)?;
                self.snapshot["assertions"].as_object_mut().ok_or("E_INTERNAL: scoped assertions")?.insert(id, record);
            }
            self.retained = self.retained.checked_sub(page_bytes).ok_or("E_INTERNAL: assertion page liveness")?;
            if count < 64 { break; }
        }
        Ok(())
    }
}

fn incident(value: &Value, ids: &BTreeSet<String>, budget: &mut Budget<'_>, depth: u32) -> Result<bool> {
    budget.charge(1, 0)?;
    if depth > budget.limits.depth.min(128) { return Err("E_RESOURCE_EXHAUSTED: native relation port depth".into()); }
    fn endpoint(value: &Value, ids: &BTreeSet<String>, b: &mut Budget<'_>, depth: u32) -> Result<bool> {
        b.charge(1, 0)?;
        if depth > b.limits.depth.min(128) { return Err("E_RESOURCE_EXHAUSTED: native relation endpoint depth".into()); }
        match value {
            Value::String(id) => Ok(ids.contains(id)),
            Value::Array(values) => { for value in values { if endpoint(value, ids, b, depth + 1)? { return Ok(true); } } Ok(false) },
            Value::Object(_) => endpoint(&value["object"], ids, b, depth + 1),
            _ => Ok(false),
        }
    }
    for key in ["subject", "target", "from", "to"] { if endpoint(&value[key], ids, budget, depth + 1)? { return Ok(true); } }
    for port in value["ports"].as_object().into_iter().flat_map(|ports| ports.values()) {
        if endpoint(port, ids, budget, depth + 1)? { return Ok(true); }
    }
    Ok(false)
}

impl NativeSession {
    /// Enumerate actual native cooperation offers against the caller's single
    /// read/work grant. A missing grant is an honest unavailable clip; resource
    /// exhaustion and cancellation are never disguised as an empty offer list.
    fn contextual_clips_bounded(&self, budget: &mut Budget<'_>, cancel: Arc<AtomicBool>) -> Result<Value> {
        let maximum = budget.limits.memory_bytes;
        let mut retained = 8192u64;
        let selected = {
            let clips = self.clips.lock().map_err(|_| "E_INTERNAL: clip table")?;
            let mut selected = Vec::new();
            for ((consumer, consumer_revision, namespace, revision), policy) in clips.iter() {
                budget.charge(1, 0)?;
                if consumer != self.source.namespace() || consumer_revision != self.source.revision() { continue; }
                let size = amount(policy, maximum)?.checked_add((namespace.len() + revision.len()) as u64)
                    .and_then(|n| n.checked_add(1024)).ok_or("E_LIMIT: contextual clip retention")?;
                retained = retained.checked_add(size).filter(|n| *n <= maximum / 2).ok_or("E_RESOURCE_EXHAUSTED: contextual clip selection")?;
                selected.try_reserve(1)?;
                selected.push((namespace.clone(), revision.clone(), policy.clone()));
            }
            selected
        };
        let router = self.router(cancel);
        let mut clips = Vec::new();
        for (namespace, revision, policy) in selected {
            budget.check()?;
            let allocate = amount(&policy, maximum)?.checked_mul(2).and_then(|n| n.checked_add(16384))
                .ok_or("E_LIMIT: contextual clip projection")?;
            retained = retained.checked_add(allocate).filter(|n| *n <= maximum).ok_or("E_RESOURCE_EXHAUSTED: contextual clip output")?;
            budget.charge(allocate.div_ceil(64), 0)?;
            let mut clip = json!({"namespace":namespace,"revision":revision,"title":policy["title"],"object":policy["object"],
                "purpose":policy["purpose"],"lease":policy["activeLease"],"offers":[]});
            let source = match self.source_at(&namespace, &revision) {
                Ok(source) => source,
                Err(_) => { clip["state"] = json!("source_unavailable"); clips.push(clip); continue; },
            };
            clip["profile"] = json!(source.manifest().manifest.profile.map(|profile| profile.to_string()));
            let lease = match router.foreign_lease(&namespace, &revision, "invoke", "", 0) {
                Ok(lease) => lease,
                Err(error) => {
                    if projection_fatal(error.as_ref()) { return Err(error); }
                    let reason = error.to_string();
                    retained = retained.checked_add(reason.len() as u64 + 1024).filter(|n| *n <= maximum).ok_or("E_RESOURCE_EXHAUSTED: contextual grant error")?;
                    clip["state"] = json!("no_active_invocation_grant"); clip["reason"] = Value::String(reason); clips.push(clip); continue;
                },
            };
            let generation = self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.generation();
            clip["lease_epoch"] = json!(lease.epoch); clip["generation"] = json!(generation);
            let before = budget.work;
            let reservation = self.leases.lock().map_err(|_| "E_INTERNAL: lease accounting")?.reserve_cost(
                &lease.id, &router.root, "invoke", router.observed_authority_time()?, budget.limits.work.saturating_sub(budget.work))?;
            let mut charge = LeaseCharge { book:self.leases.clone(), reservation:Some(reservation) };
            let pinned = PackageSnapshot::new(source.clone());
            let mut offers = Vec::new();
            for (operation, export) in &source.manifest().manifest.exports {
                budget.charge(1,0)?;
                if lease.select(&export.object.to_string(), "").is_err() { continue; }
                let remaining = maximum.checked_sub(retained).filter(|n| *n >= 65536).ok_or("E_RESOURCE_EXHAUSTED: contextual offer workspace")?;
                let record = at_memory(budget, remaining / 4, |b| pinned.record("mechanisms", &export.object.to_string(), b))?;
                let Some(record) = record else { continue; };
                let record_bytes = amount(&record, remaining)?;
                let scratch = record_bytes.checked_mul(8).and_then(|n| n.checked_add(amount(&policy, remaining).ok()?.checked_mul(4)?))
                    .and_then(|n| n.checked_add(65536)).filter(|n| *n < remaining).ok_or("E_RESOURCE_EXHAUSTED: contextual contract and binding scratch")?;
                budget.charge(scratch.div_ceil(64),0)?;
                let mut contract: operative::contracts::Contract = serde_json::from_value(record["payload"]["contract"].clone())?;
                if contract.owner_revision == "self" { contract.owner_revision = revision.clone(); }
                let applicable = contract.inputs.values().any(|role| matches!(role.semantic_id.as_str(), "asterion:native/construction" | "asterion:sound/score"));
                if !applicable { continue; }
                let binding = at_memory(budget, remaining - scratch, |b| router.bind_foreign(&namespace, &revision, operation, &lease, b));
                if let Err(error) = &binding { if projection_fatal(error.as_ref()) { return Err(format!("{error}").into()); } }
                let binding_bytes = match &binding { Ok(value) => amount(value, remaining)?, Err(error) => error.to_string().len() as u64 + 1024 };
                for (construction_role, semantic_role) in &contract.inputs {
                    budget.charge(1,0)?;
                    if !matches!(semantic_role.semantic_id.as_str(), "asterion:native/construction" | "asterion:sound/score") { continue; }
                    let size = record_bytes.checked_mul(3).and_then(|n| n.checked_add(binding_bytes))
                        .and_then(|n| n.checked_add((operation.len() + construction_role.len() + lease.id.len()) as u64 * 2))
                        .and_then(|n| n.checked_add(16384)).ok_or("E_LIMIT: contextual offer projection")?;
                    if retained.checked_add(scratch).and_then(|n| n.checked_add(size)).is_none_or(|n| n > maximum) {
                        return Err("E_RESOURCE_EXHAUSTED: contextual offer live output".into());
                    }
                    retained = retained.checked_add(size).ok_or("E_LIMIT: contextual retained offers")?;
                    budget.charge(size.div_ceil(64),0)?;
                    let mut offer = json!({"namespace":namespace,"revision":revision,"operation":operation,"mechanism":export.object.to_string(),
                        "constructionRole":construction_role,"semanticRole":semantic_role.semantic_id,"contract":contract,"contractFingerprint":contract.fingerprint()?,
                        "lease":lease.id,"lease_epoch":lease.epoch,"generation":generation,"profile":clip["profile"],"inputs":record["payload"]["inputDefaults"]});
                    match &binding {
                        Ok(binding) => { offer["bindingStatus"] = json!("bound"); offer["binding"] = binding.clone(); },
                        Err(error) => { offer["bindingStatus"] = json!("unavailable"); offer["reason"] = Value::String(error.to_string()); },
                    }
                    budget.output(&offer)?; offers.try_reserve(1)?; offers.push(offer);
                }
            }
            self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.authorize(&lease.id, &router.root, "invoke", router.observed_authority_time()?)?;
            if self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.generation() != generation {
                return Err("E_PERMISSION: contextual offer lease generation changed".into());
            }
            charge.finish(budget.work.checked_sub(before).ok_or("E_INTERNAL: contextual offer cost")?)?;
            clip["state"] = json!("pinned"); clip["offers"] = Value::Array(offers); clips.try_reserve(1)?; clips.push(clip);
        }
        budget.check()?;
        Ok(Value::Array(clips))
    }

    /// Local presentation entry point. Query work, bytes and cancellation are
    /// supplied by the existing caller; no fresh per-component grant is made.
    pub(crate) fn snapshot_view_bounded(&self, q: &Value, budget: &mut Budget<'_>) -> Result<Value> {
        if self.foreign_request(q) { return Err("E_SCOPE: local presentation requires an exact local source pin".into()); }
        // This local path performs no executable invocation. All source reads,
        // binding predicates and offer enumeration check the caller's live
        // Budget cancellation token, including while the router checks leases.
        self.snapshot_derivative_bounded(q, budget, Arc::new(AtomicBool::new(false)))
    }

    /// Human and machine derivative projections use this same admitted source
    /// path. A foreign result is returned only under its current exact lease.
    pub fn snapshot_derivative_bounded(&self, q: &Value, budget: &mut Budget<'_>, cancel: Arc<AtomicBool>) -> Result<Value> {
        budget.check()?;
        if !self.foreign_request(q) {
            let mut snapshot = self.scoped_source(&self.source, None, q, budget)?;
            if q["headerOnly"] != true && q["method"] == "derivativeDescribe" && q["object"].is_null() && (q["section"].is_null() || q["section"] == "laboratory") {
                let held = amount(&snapshot, budget.limits.memory_bytes)?;
                let remaining = budget.limits.memory_bytes.checked_sub(held).ok_or("E_RESOURCE_EXHAUSTED: scoped snapshot and contextual offers")?;
                let clips = at_memory(budget, remaining, |b| self.contextual_clips_bounded(b, cancel))?;
                let extra = amount(&clips, remaining)?.checked_mul(2).and_then(|n| n.checked_add(4096)).ok_or("E_LIMIT: scoped contextual projection")?;
                if extra > remaining { return Err("E_RESOURCE_EXHAUSTED: contextual offers retention".into()); }
                budget.charge(extra.div_ceil(64), 0)?;
                let offers = clips.as_array().ok_or("E_INTERNAL: contextual clips")?.iter()
                    .flat_map(|clip| clip["offers"].as_array().into_iter().flatten().cloned()).collect::<Vec<_>>();
                snapshot["clips"] = clips; snapshot["contextualOffers"] = Value::Array(offers);
            }
            snapshot["accessReceipt"] = budget.receipt();
            return Ok(snapshot);
        }
        let namespace = q["namespace"].as_str().unwrap_or(self.source.namespace());
        let revision = operative::field(q, "revision")?;
        let source = PackageSnapshot::new(self.source_at(namespace, revision)?);
        let router = self.router(cancel);
        let root = source.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: target profile")?.object.to_string();
        let lease = router.foreign_lease(namespace, revision, "query", &root, 0)?;
        let generation = self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.generation();
        if q.get("lease").is_some_and(|value| value != &lease.id) ||
            q.get("lease_epoch").is_some_and(|value| value.as_u64() != Some(lease.epoch)) ||
            q.get("generation").is_some_and(|value| value.as_u64() != Some(generation)) {
            return Err("E_PERMISSION: stale target native handle".into());
        }
        let before = budget.work;
        let reservation = self.leases.lock().map_err(|_| "E_INTERNAL: lease accounting")?.reserve_cost(
            &lease.id, &router.root, "query", router.observed_authority_time()?, budget.limits.work.saturating_sub(budget.work))?;
        let mut charge = LeaseCharge { book: self.leases.clone(), reservation: Some(reservation) };
        let mut snapshot = self.scoped_source(&source, Some(&lease), q, budget)?;
        self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.authorize(&lease.id, &router.root, "query", router.observed_authority_time()?)?;
        if self.leases.lock().map_err(|_| "E_INTERNAL: lease book")?.generation() != generation {
            return Err("E_PERMISSION: target native handle generation changed during projection".into());
        }
        charge.finish(budget.work.checked_sub(before).ok_or("E_INTERNAL: scoped lease cost")?)?;
        let extra = (lease.id.len() as u64).checked_add(4096).ok_or("E_LIMIT: scoped lease projection")?;
        if amount(&snapshot, budget.limits.memory_bytes)?.checked_add(extra).is_none_or(|n| n > budget.limits.memory_bytes) {
            return Err("E_RESOURCE_EXHAUSTED: scoped lease result memory".into());
        }
        snapshot["readLease"] = json!({"lease":lease.id,"lease_epoch":lease.epoch,"generation":generation});
        snapshot["accessReceipt"] = budget.receipt();
        Ok(snapshot)
    }

    fn scoped_source(&self, source: &PackageSnapshot, lease: Option<&operative::leases::Lease>, q: &Value, budget: &mut Budget<'_>) -> Result<Value> {
        budget.check()?;
        let maximum = budget.limits.memory_bytes.min(self.available_memory()?);
        let manifest = &source.reader.manifest().manifest;
        let profile = manifest.profile.ok_or("E_UNSUPPORTED: neutral file has no derivative profile")?.to_string();
        let output_only = self.output_only && source.namespace() == self.source.namespace() && source.revision() == self.source.revision();
        let root = if output_only {
            // A retained output view has an explicit local set of generated
            // objects. Its empty ordinary roles are true for that output view,
            // never a declaration about the producer file's canonical content.
            let content = self.generated.iter().filter(|(_, value)| native(value)["role"] == "executable.results")
                .map(|(id, _)| id.as_str());
            let mut size = 8192u64;
            for id in content.clone() { size = size.checked_add(id.len() as u64 + 64).ok_or("E_LIMIT: output role references")?; }
            if size > maximum / 4 { return Err("E_RESOURCE_EXHAUSTED: output role references".into()); }
            budget.charge(size.div_ceil(64), 0)?;
            json!({"payload":{"content":{"executable.results":content.collect::<Vec<_>>()},"data":{},"operations":{}}})
        } else {
            let root_id = manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: derivative profile content missing")?.object.to_string();
            if let Some(lease) = lease { lease.select(&root_id, "")?; }
            at_memory(budget, maximum / 2, |b| source.record("objects", &root_id, b))?.ok_or("E_INCOMPLETE: profile root missing")?
        };
        let root_bytes = amount(&root, maximum)?;
        let body = native(&root);
        if !body["content"].is_object() { return Err("E_TYPE: native profile content map".into()); }
        let mut p = Projection { session:self, source, lease, budget, maximum, retained:root_bytes, snapshot:Value::Object(serde_json::Map::new()),
            pending:BTreeMap::new(), loaded:BTreeMap::new(), incident:BTreeSet::new(), absent:BTreeSet::new() };
        p.reserve(MAP * 12 + ENTRY * 32)?;
        p.put("profile", Value::String(profile.clone()))?;
        p.put("namespace", Value::String(source.namespace().into()))?;
        p.put("revision", Value::String(source.revision().into()))?;
        let header_only = q["headerOnly"] == true;
        let content = if header_only { Value::Object(serde_json::Map::new()) } else { p.copy(&body["content"])? };
        p.put("content", content)?;
        for table in ["objects", "assertions", "relations", "mechanisms", "resources", "operations", "data"] { p.put(table, Value::Object(serde_json::Map::new()))?; }
        for field in ["title", "qualification", "applicability"] {
            if let Some(value) = body.get(field).or_else(|| body["data"].get(field)) { let value = p.copy(value)?; p.put(field, value)?; }
        }
        let view = if lease.is_some() { q.get("viewState").unwrap_or(&Value::Null) } else { &self.view_state };
        let view = p.copy(view)?; p.put("viewState", view)?;
        let version = q["version"].as_str().or_else(|| if lease.is_none() { self.view_state["version"].as_str() } else { None });
        let feature = q["feature"].as_str();
        if let Some(version) = version { p.reserve(version.len() as u64 + 64)?; p.put("selectedVersion", Value::String(version.into()))?; }
        let mut theme_scope = Value::Null;
        if profile == "K03" && !header_only {
            if let Some(version) = version {
                let theme = body["data"].get("theme").or_else(|| body.get("theme")).ok_or("E_UNAVAILABLE: Theme native authority")?;
                let mut selected = None;
                if let Some(versions) = theme["versions"].as_object() { selected = versions.get(version); }
                if let Some(versions) = theme["versions"].as_array() {
                    for candidate in versions { p.budget.charge(1,0)?; if candidate["id"] == version {
                        if selected.is_some() { return Err("E_IDENTITY: duplicate Theme version".into()); } selected = Some(candidate);
                    } }
                }
                let selected = selected.ok_or("E_UNAVAILABLE: internal Theme version")?;
                let shared = p.copy(&theme["shared"])?; let selected = p.copy(selected)?;
                p.reserve(8192 + version.len() as u64 * 3)?;
                let mut versions = serde_json::Map::new(); versions.insert(version.into(), selected);
                let mut authority = serde_json::Map::new(); authority.insert("shared".into(), shared); authority.insert("versions".into(), Value::Object(versions));
                p.snapshot["data"]["theme"] = Value::Object(authority);
                theme_scope = json!({"sharedComplete":true,"versions":[version]});
                // Resolve with the same grant, then move the complete authored
                // overlay into this projection. No complete source clone occurs.
                let remaining = p.remaining()?;
                let resolved = at_memory(p.budget, remaining, |b| crate::derivatives::resolve_theme_bounded(&p.snapshot, version, b))?;
                p.reserve(amount(&resolved, remaining)?)?;
                if resolved["state"] != "resolved" { return Err("E_CONFLICT: selected Theme version is unresolved".into()); }
                // The public resolved record retains its actual content and
                // object overlay. Admit the second, directly addressable view
                // projection rather than returning a truncated resolved Theme.
                let content = p.copy(&resolved["content"])?;
                let objects = p.copy(&resolved["objects"])?;
                p.snapshot["content"] = content;
                p.snapshot["objects"] = objects;
                p.put("selectedVersion", Value::String(version.into()))?;
                p.put("resolvedTheme", resolved)?;
            }
        }
        // Fixed role metadata is small, but its allocation is still admitted.
        p.reserve(131072)?;
        let definition = crate::derivatives::profile(&profile)?;
        let selection = q["object"].as_str();
        if !header_only { if let Some(id) = selection { p.queue(id, CARD | EXPAND)?; }
        else {
            let section = q["section"].as_str();
            if section.is_some_and(|id| !definition["sections"].as_array().is_some_and(|sections| sections.iter().any(|value| value["id"] == id))) {
                return Err("E_SCOPE: derivative section".into());
            }
            for section_value in definition["sections"].as_array().into_iter().flatten() {
                if section.is_some_and(|id| section_value["id"] != id) { continue; }
                for slot in section_value["slots"].as_array().into_iter().flatten() {
                    p.role(slot["role"].as_str().ok_or("E_INTERNAL: fixed native role")?)?;
                }
            }
        } }
        if !header_only { if let Some(feature) = feature { p.queue(feature, CARD | EXPAND)?; } }
        // Identity cards expose actual recordings and voice intelligence.
        if !header_only && profile == "K01" && (selection.is_none() || contains_ref(&p.snapshot["content"]["character.identity"], selection.unwrap_or(""))) {
            p.role("character.voice.samples")?; p.role("character.voice.mechanisms")?;
        }
        if profile == "K07" && !header_only {
            let operations = p.copy(&body["operations"])?; p.put("operations", operations)?;
        }
        p.hydrate(&body["operations"])?;
        if profile == "K01" && !header_only {
            let character = body["data"].get("character").or_else(|| body.get("character")).unwrap_or(&Value::Null);
            let mut features = serde_json::Map::new();
            if let Some(feature) = feature {
                if let Some(record) = character["features"].get(feature) { let record = p.copy(record)?; p.reserve(ENTRY + feature.len() as u64)?; features.insert(feature.into(), record); }
            }
            let mut edges = Vec::new();
            for edge in character["correspondences"].as_array().into_iter().flatten() {
                p.budget.charge(1,0)?;
                if feature.is_some_and(|id| edge["feature"] == id) || edge["representation"].as_str().is_some_and(|id| p.loaded.contains_key(id)) {
                    let value = p.copy(edge)?; p.reserve(ENTRY)?;
                    p.refs(&edge["representation"], CARD | EXPAND, 0)?; edges.push(value);
                }
            }
            p.reserve(8192)?;
            let mut character = serde_json::Map::new();
            character.insert("features".into(), Value::Object(features));
            character.insert("correspondences".into(), Value::Array(edges));
            p.snapshot["data"]["character"] = Value::Object(character);
            p.hydrate(&body["operations"])?;
            if let Some(feature) = feature { p.assertions_for(feature)?; }
        }
        p.incident_records(&body["operations"], if header_only { None } else { feature })?;
        let scope_bytes = ((p.incident.len() + p.absent.len()) as u64).checked_mul(512).and_then(|n|n.checked_add(16384))
            .ok_or("E_LIMIT: snapshot projection proof")?;
        p.reserve(scope_bytes)?;
        let mut projection = json!({"schema":"asterion.snapshot-projection/1",
            "content":{"complete":!header_only,"roles":[]},"objects":{"complete":false,"absent":p.absent},
            "relations":{"complete":false,"incidentTo":p.incident}});
        if !theme_scope.is_null() { projection["theme"] = theme_scope; }
        if profile == "K01" && !header_only { projection["character"] = json!({"correspondenceFor":feature.into_iter().collect::<Vec<_>>()}); }
        p.put("projection", projection)?;
        p.put("authorityStatus", json!(if source.reader.authority() == AuthorityState::Authorized { "authorized" } else { "verified_origin_only" }))?;
        if output_only { p.put("outputView", Value::Bool(true))?; p.put("canonicalPublication", Value::Bool(false))?; }
        if lease.is_none() {
            if let Some(publication) = &self.publication {
                p.reserve(8192 + (publication.vector.heads.len() as u64) * 512)?;
                p.put("publicationEpoch", json!(publication.vector.epoch))?; p.put("publicationHeads", serde_json::to_value(&publication.vector.heads)?)?;
                if let Some(value) = &publication.coherence { let value = p.copy(value)?; p.put("jointPublication", value)?; }
            }
        }
        p.reserve(8192)?;
        let receipt = p.budget.receipt(); p.put("accessReceipt", receipt)?;
        p.budget.check()?;
        Ok(p.snapshot)
    }
}

fn contains_ref(value: &Value, id: &str) -> bool {
    value == id || value["id"] == id || value.as_array().is_some_and(|values| values.iter().any(|value| value == id || value["id"] == id))
}

fn projection_fatal(error: &dyn std::error::Error) -> bool {
    let message = error.to_string();
    message.starts_with("E_RESOURCE") || message.starts_with("E_LIMIT") || message.starts_with("E_CANCELLED") || message.starts_with("E_INTERNAL")
}
