//! No WASI, filesystem, network or host function imports. Fuel is granted in cancellable slices.
use crate::{canonical, persistence::hash, Package, Result};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use wasmi::{
    Config, EnforcedLimits, Engine, Linker, Module, ResumableCall, Store, StoreLimitsBuilder, Val,
};
pub const BACKEND: &str = "wasmi/0.46.0";
pub fn run(
    p: &Package,
    rev: &str,
    d: &Value,
    inputs: &Value,
    cancel: &AtomicBool,
) -> Result<(Value, Value)> {
    let allowed = d["backend"] == BACKEND
        || d["compatibleBackends"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == BACKEND));
    if !allowed {
        return Err("E_COMPONENT: incompatible backend pin".into());
    }
    if d["capabilities"] != json!(["compute.wasm"]) {
        return Err("E_PERMISSION: unsupported capability grant".into());
    }
    let packed = match d["abi"].as_str() {
        Some("wasm/packed-json-v1") => true,
        Some("wasm/i32-v1") => false,
        _ => return Err("E_COMPONENT: unsupported ABI".into()),
    };
    let size = d["memory"]
        .as_u64()
        .filter(|x| *x <= 64 << 20)
        .ok_or("E_LIMIT: memory")? as usize;
    let fuel = d["fuel"]
        .as_u64()
        .filter(|x| (1..=10_000_000).contains(x))
        .ok_or("E_LIMIT: fuel")?;
    let name = d["resource"].as_str().ok_or("E_DEP")?;
    let m = p.manifest(rev)?;
    let len = m["resources"][name]["size"]
        .as_u64()
        .filter(|l| *l <= 4 << 20)
        .ok_or("E_LIMIT: wasm size")?;
    let mut raw = vec![];
    p.range(rev, name, 0, len, &mut raw)?;
    if d["sha256"] != hash(&raw) {
        return Err("E_INTEGRITY: component hash".into());
    }
    let mut cfg = Config::default();
    cfg.consume_fuel(true)
        .enforced_limits(EnforcedLimits::strict());
    let engine = Engine::new(&cfg);
    let module = Module::new(&engine, &raw[..])?;
    if module.imports().next().is_some() {
        return Err("E_PERMISSION: imports denied".into());
    }
    let limits = StoreLimitsBuilder::new()
        .memory_size(size)
        .table_elements(4096)
        .memories(1)
        .tables(1)
        .instances(1)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|s| s);
    let mut granted = fuel.min(16384);
    store.set_fuel(granted)?;
    let inst = Linker::new(&engine)
        .instantiate(&mut store, &module)?
        .ensure_no_start(&mut store)?;
    let f = inst
        .get_func(&store, d["export"].as_str().ok_or("E_COMPONENT")?)
        .ok_or("E_COMPONENT: unknown export")?;
    let names = d["parameters"].as_array().ok_or("E_TYPE: argument order")?;
    let mut seen = std::collections::BTreeSet::new();
    let mut args = vec![];
    for k in names {
        let k = k.as_str().ok_or("E_TYPE")?;
        if !seen.insert(k) {
            return Err("E_TYPE: duplicate parameter".into());
        }
        args.push(Val::I32(i32::try_from(
            inputs[k].as_i64().ok_or("E_TYPE: i32")?,
        )?));
    }
    if args.len() != inputs.as_object().ok_or("E_TYPE")?.len() {
        return Err("E_TYPE: argument count".into());
    }
    let mut output = [if packed { Val::I64(0) } else { Val::I32(0) }];
    let mut status = f.call_resumable(&mut store, &args, &mut output)?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("E_CANCELLED".into());
        }
        match status {
            ResumableCall::Finished => break,
            ResumableCall::HostTrap(_) => return Err("E_COMPONENT: host trap".into()),
            ResumableCall::OutOfFuel(call) => {
                let left = store.get_fuel()?;
                let inc = 16384
                    .max(call.required_fuel().saturating_sub(left))
                    .min(fuel - granted);
                if inc == 0 {
                    return Err("E_LIMIT: component fuel".into());
                }
                granted += inc;
                store.set_fuel(left + inc)?;
                status = call.resume(&mut store, &mut output)?;
            }
        }
    }
    let value = match output[0] {
        Val::I32(x) if !packed => json!(x),
        Val::I64(bits) if packed => {
            let bits = bits as u64;
            let len = (bits & 0xffffffff) as usize;
            if len > 1 << 20 {
                return Err("E_LIMIT: component output".into());
            }
            let mut b = vec![0; len];
            inst.get_memory(&store, "memory")
                .ok_or("E_COMPONENT: memory export")?
                .read(&store, (bits >> 32) as usize, &mut b)?;
            let v: Value = serde_json::from_slice(&b)?;
            if canonical(&v)?.as_bytes() != b {
                return Err("E_ENCODING: noncanonical component result".into());
            }
            v
        }
        _ => return Err("E_TYPE: ABI result".into()),
    };
    Ok((
        value,
        json!({"backend":BACKEND,"component":d["sha256"],"abi":d["abi"],"fuel":granted-store.get_fuel()?,"memoryLimit":size,"capabilities":["compute.wasm"]}),
    ))
}
