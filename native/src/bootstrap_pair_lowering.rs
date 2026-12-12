//! Purpose-bound private E05 lowering. Read-only inspection is never a grant.
//! Both authenticated V2 journals stay open until the caller-owned temporary
//! pack is complete. Separate Genesis verification and issuance are not here.
use super::super::{
    bootstrap_authority, exact, operative, parse, AtomicBool, Budget, Digest, Grant, Result, Value,
};
use super::{budget, reopen, sha, Reopened};
use crate::neutral::identity::NamespaceId;
use std::{
    collections::BTreeSet,
    time::{SystemTime, UNIX_EPOCH},
};

const SCOPE: &str = "asterion.initial-native-genesis-pair-lowering/1";
const PINS: [&str; 7] = [
    "approvalBinding",
    "checkpointSha256",
    "job",
    "modelRevision",
    "profile",
    "requestSha256",
    "selectorDigest",
];
const INDEPENDENT_PINS: [&str; 5] = [
    "checkpointSha256",
    "job",
    "modelRevision",
    "requestSha256",
    "selectorDigest",
];

pub(super) struct Journal<'a> {
    pub request: &'a [u8],
    pub progress: &'a [u8],
    pub grant: Grant,
}

fn pin(value: &Value) -> Result<Digest> {
    let literal = value.as_str().ok_or("E_TYPE: Genesis pair digest")?;
    let parsed: Digest = literal.parse()?;
    if parsed == Digest::default() || parsed.to_string() != literal {
        return Err("E_INTEGRITY: noncanonical Genesis pair digest".into());
    }
    Ok(parsed)
}

fn instant() -> Result<u64> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn check_time(scope: &Value, now: u64) -> Result<()> {
    let start = scope["notBeforeUtcMs"].as_u64().unwrap_or(0);
    let end = scope["expiresAtUtcMs"].as_u64().unwrap_or(0);
    if start == 0 || start > now || now >= end || end > 9_007_199_254_740_991 {
        return Err("E_PERMISSION: Genesis pair authorization outside its live window".into());
    }
    Ok(())
}

fn validate_scope(scope: &Value, host: Digest, operator: Digest) -> Result<()> {
    exact(
        scope,
        &[
            "authorityEpoch",
            "expiresAtUtcMs",
            "heldOutSha256",
            "hostSpkiPin",
            "maximumSourceBytes",
            "namespace",
            "notBeforeUtcMs",
            "operatorSpkiPin",
            "resolver",
            "schema",
            "target",
        ],
    )?;
    let namespace = operative::field(scope, "namespace")?;
    let _: NamespaceId = namespace.parse()?;
    if scope["schema"] != SCOPE
        || host != pin(&scope["hostSpkiPin"])?
        || operator != pin(&scope["operatorSpkiPin"])?
        || operator == host
        || scope["authorityEpoch"]
            .as_u64()
            .is_none_or(|v| v > i64::MAX as u64)
        || scope["maximumSourceBytes"]
            .as_u64()
            .is_none_or(|v| !(1..=(8 << 30)).contains(&v))
    {
        return Err(
            "E_PERMISSION: distinct signed private lowering operator and bounded scope required"
                .into(),
        );
    }
    for (name, profile) in [("target", "E05"), ("resolver", "E07")] {
        let selection = &scope[name];
        exact(selection, &PINS)?;
        let job = operative::field(selection, "job")?;
        let _: NamespaceId = job.parse()?;
        if namespace == job || selection["profile"] != profile {
            return Err("E_PERMISSION: distinct E05, E07 and output owners required".into());
        }
        for field in PINS.iter().filter(|v| !matches!(**v, "job" | "profile")) {
            pin(&selection[*field])?;
        }
    }
    if INDEPENDENT_PINS
        .iter()
        .any(|k| scope["target"][*k] == scope["resolver"][*k])
    {
        return Err("E_PERMISSION: aliased Genesis journals".into());
    }
    Ok(())
}

fn held_out(scope: &Value, b: &mut Budget<'_>) -> Result<BTreeSet<Digest>> {
    let rows = scope["heldOutSha256"]
        .as_array()
        .filter(|v| v.len() <= 4096)
        .ok_or("E_LIMIT: bounded Genesis pair held-out set")?;
    let mut previous = None;
    let mut held = BTreeSet::new();
    for row in rows {
        b.charge(128, 0)?;
        let digest = pin(row)?;
        if previous.is_some_and(|p| p >= digest) {
            return Err("E_EVIDENCE: exact ordered disjoint held-out digests required".into());
        }
        previous = Some(digest);
        held.insert(digest);
    }
    Ok(held)
}

fn validate_reopened(
    selection: &Value,
    reopened: &Reopened,
    held: &BTreeSet<Digest>,
    b: &mut Budget<'_>,
) -> Result<()> {
    if PINS.iter().any(|k| selection[*k] != reopened.row[*k])
        || reopened.row["productionSourceBound"] != true
    {
        return Err(
            "E_STALE: authenticated private model or bound production source differs".into(),
        );
    }
    bootstrap_authority::check_model_held_out(
        &reopened.request,
        &reopened.proof,
        &reopened.checked,
        held,
        b,
    )
}

// A compiler is deliberately not enough to obtain this scope. Java verifies
// the detached signatures on private copies against separately enrolled keys.
pub(super) fn lower<T>(
    target: Journal<'_>,
    resolver: Journal<'_>,
    raw: &[u8],
    host: Digest,
    operator: Digest,
    memory: u64,
    sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    compile: impl FnOnce(
        &Reopened,
        &Reopened,
        &str,
        &str,
        u64,
        u64,
        &mut dyn FnMut(&[u8]) -> Result<()>,
        &mut Budget<'_>,
        &AtomicBool,
    ) -> Result<T>,
) -> Result<T> {
    let c = AtomicBool::new(false);
    let mut b = budget(memory, &c)?;
    let scope = parse(raw, &mut b)?;
    validate_scope(&scope, host, operator)?;
    check_time(&scope, instant()?)?;
    let roster = scope["heldOutSha256"].as_array().map_or(0, Vec::len);
    b.limits.memory_bytes = b
        .limits
        .memory_bytes
        .checked_sub(u64::try_from(roster)?.saturating_mul(128))
        .ok_or("E_RESOURCE_EXHAUSTED: Genesis pair held-out index")?;
    let held = held_out(&scope, &mut b)?;
    let target_home = target.grant.root.parent().and_then(|p| p.parent());
    let resolver_home = resolver.grant.root.parent().and_then(|p| p.parent());
    if target_home.is_none()
        || target_home != resolver_home
        || target.grant.root == resolver.grant.root
    {
        return Err("E_PERMISSION: paired dedicated directories must share one workspace".into());
    }
    for (kind, journal) in [("target", &target), ("resolver", &resolver)] {
        b.charge(
            u64::try_from(journal.request.len() + journal.progress.len())?.saturating_mul(2),
            0,
        )?;
        if scope[kind]["requestSha256"] != sha(journal.request)
            || scope[kind]["checkpointSha256"] != sha(journal.progress)
        {
            return Err("E_STALE: exact signed journal bytes changed".into());
        }
    }
    let target_open = reopen(
        target.request,
        target.progress,
        host,
        &target.grant,
        false,
        &mut b,
        &c,
    )?;
    validate_reopened(&scope["target"], &target_open, &held, &mut b)?;
    let resolver_open = reopen(
        resolver.request,
        resolver.progress,
        host,
        &resolver.grant,
        false,
        &mut b,
        &c,
    )?;
    validate_reopened(&scope["resolver"], &resolver_open, &held, &mut b)?;
    let namespace = operative::field(&scope, "namespace")?;
    let epoch = scope["authorityEpoch"]
        .as_u64()
        .ok_or("E_TYPE: Genesis pair epoch")?;
    let maximum = scope["maximumSourceBytes"]
        .as_u64()
        .ok_or("E_TYPE: Genesis pair pack grant")?;
    b.charge(u64::try_from(raw.len())?, 0)?;
    let scope_sha256 = sha(raw);
    check_time(&scope, instant()?)?;
    let result = compile(
        &target_open,
        &resolver_open,
        &scope_sha256,
        namespace,
        epoch,
        maximum,
        &mut |block| {
            check_time(&scope, instant()?)?;
            sink(block)
        },
        &mut b,
        &c,
    )?;
    check_time(&scope, instant()?)?;
    Ok(result)
}
