use asterion_store::{
    canonical, compiler, component, executor::Environment, host, persistence::hash, scene,
    session::Session, Package,
};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../samples")
        .join(path)
}
fn sample(name: &str) -> PathBuf {
    fixture(&format!("packages/{name}"))
}
fn session(name: &str) -> Session {
    Session::open(&sample(name), &[], false, false).unwrap()
}
fn ask(s: &mut Session, q: Value) -> Value {
    s.request(&q, &AtomicBool::new(false)).unwrap()
}
#[test]
fn all_profiles_open_without_activation() {
    for e in std::fs::read_dir(fixture("packages")).unwrap() {
        let path = e.unwrap().path();
        let s = Session::open(&path, &[], false, false).unwrap();
        assert!(!s.active && !s.wasm && !s.writable);
        assert!(!s.manifest["id"].is_null());
        let _ = scene::render(&s, 640, 420, &AtomicBool::new(false)).unwrap();
    }
    let mut s = session("Acoustics.astk");
    ask(&mut s, json!({"method":"embedded","id":"Echo"}));
    assert_eq!(s.manifest["profile"], "asset");
    assert_eq!(
        ask(
            &mut s,
            json!({"method":"run","entry":"Echo/sampleTime","inputs":{"seconds":2}})
        )["result"],
        16000
    );
}
#[test]
fn compilation_matches_external_snapshot_goldens() {
    let d = tempfile::tempdir().unwrap();
    for (stem, rev) in [
        (
            "estimator",
            "84f44f07c5856d62322784756f91dd10cba51104e293ded2d0a98d37ab8853dc",
        ),
        (
            "cells",
            "ac396ffd9271dbc918f6982ce519e48f98658134584b1ca28eb0209d662bbd5b",
        ),
        (
            "waves",
            "439f5baa15759d9477e23cbd7a42917848f70a114739d20381b9428e85840fe9",
        ),
        (
            "archive",
            "a03fade0c36a07ef0d03fd71091ef4dfcde6320946e53b643719eec44cc4b62b",
        ),
    ] {
        let src = std::fs::read_to_string(fixture(&format!("source/{stem}.ast"))).unwrap();
        assert_eq!(
            compiler::compile(&src, &d.path().join(stem), &[]).unwrap(),
            rev
        );
        assert!(compiler::compile(&src, &d.path().join(stem), &[]).is_err());
    }
}
#[test]
fn deduction_inference_and_explicit_gaps() {
    let mut p = session("Inclusion.asterion");
    for (id, want) in [
        ("transmit", "proven"),
        ("square", "proven"),
        ("unresolved", "undefined"),
    ] {
        assert_eq!(
            ask(&mut p, json!({"method":"proof","id":id}))["state"],
            want
        );
    }
    let mut m = session("Projection.astmodel");
    let result = ask(
        &mut m,
        json!({"method":"infer","id":"linear","adapter":"adapter","conditioning":{"interface":"feature-pair/v1","values":[2,1]}}),
    );
    assert_eq!(result["values"].as_array().unwrap().len(), 2);
}
#[test]
fn wasm_requires_grant_and_a_compatible_pin() {
    let main = Package::open(fixture("native/Cranial.asterion")).unwrap();
    let deps = [
        Package::open(sample("ConceptMechanics.astk")).unwrap(),
        Package::open(sample("Ione.astk")).unwrap(),
    ];
    let env = Environment::new(&main, &deps).unwrap();
    let cancel = AtomicBool::new(false);
    let mut faces = vec![];
    for i in 0..3 {
        let params = json!({"strategy":i,"expression":65,"divergence":35});
        assert!(env
            .run("Cranial/construct", &params, 0)
            .unwrap_err()
            .to_string()
            .contains("E_PERMISSION"));
        let result = env
            .run_with("Cranial/construct", &params, 0, true, &cancel)
            .unwrap();
        assert!(result["trace"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["backend"] == component::BACKEND));
        faces.push(result["result"]["faces"].as_array().unwrap().len());
    }
    faces.sort();
    faces.dedup();
    assert_eq!(faces.len(), 3);
    let old = Package::open(sample("Cranial.asterion")).unwrap();
    let env = Environment::new(&old, &deps).unwrap();
    assert!(env
        .run_with(
            "Cranial/construct",
            &json!({"strategy":0,"expression":65,"divergence":35}),
            0,
            true,
            &cancel
        )
        .unwrap_err()
        .to_string()
        .contains("backend pin"));
}
#[test]
fn view_hits_motion_video_and_audio() {
    let mut s = session("Waves.asterion");
    let cancel = AtomicBool::new(false);
    let first = scene::render(&s, 920, 560, &cancel).unwrap();
    let hit = first
        .hits
        .iter()
        .find(|h| h.action["method"] == "activate")
        .unwrap();
    ask(
        &mut s,
        first.hit(hit.rect[0] + 5., hit.rect[1] + 5.).unwrap(),
    );
    let mut fingerprints = vec![];
    for n in [0, 5] {
        ask(&mut s, json!({"method":"tick","tick":n}));
        let f = scene::render(&s, 920, 560, &cancel).unwrap();
        assert!(f.diagnostic.is_none());
        fingerprints.push(hash(f.pixels.data()));
    }
    assert_ne!(fingerprints[0], fingerprints[1]);
    let mut clip = Session::open(&fixture("native/Phase.astk"), &[], false, false).unwrap();
    let mut center = vec![];
    for n in [0, 9] {
        ask(&mut clip, json!({"method":"tick","tick":n}));
        let img = scene::render(&clip, 640, 420, &cancel).unwrap();
        assert_eq!(img.diagnostic, None);
        center.push(hash(&img.pixels.data()[640 * 150 * 4..640 * 280 * 4]));
    }
    assert_ne!(center[0], center[1]);
    ask(&mut clip, json!({"method":"embedded","id":"SignalMedia"}));
    let pcm = ask(
        &mut clip,
        json!({"method":"pcm","resource":"tone","start":100,"frames":400}),
    );
    assert_eq!(pcm["frames"], 400);
    assert!(pcm["samples"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n.as_i64().unwrap() > 500));
}
#[test]
fn branch_evolve_replay_rollback() {
    let d = tempfile::tempdir().unwrap();
    let copy = d.path().join("state.astmodel");
    std::fs::copy(sample("Calibration.astmodel"), &copy).unwrap();
    let dep = sample("Evaluator.asterion");
    let mut s = Session::open(&copy, &[dep], true, false).unwrap();
    let policy: Value =
        serde_json::from_slice(&std::fs::read(fixture("source/calibration-policy.json")).unwrap())
            .unwrap();
    let original = s.revision.clone();
    let root = s.manifest["parent"].as_str().unwrap().to_string();
    ask(&mut s, json!({"method":"branch","name":"trial"}));
    ask(
        &mut s,
        json!({"method":"rollback","expected":original,"target":root}),
    );
    assert_eq!(s.package.object(&root, "slope").unwrap()["value"], 1);
    let grant = hash(canonical(&policy).unwrap().as_bytes());
    let report = ask(
        &mut s,
        json!({"method":"evolve","expected":root,"policy":policy,"policyGrant":grant}),
    );
    assert_eq!(report["improved"], true);
    assert_eq!(report["selected"], 3);
    assert_eq!(report["revision"], original);
    assert_eq!(report["trials"].as_array().unwrap().len(), 6);
    let replay = ask(&mut s, json!({"method":"replay","id":report["experiment"]}));
    assert_eq!(replay["trials"], report["trials"]);
    ask(
        &mut s,
        json!({"method":"rollback","expected":report["revision"],"target":root}),
    );
    assert_eq!(s.package.head("trial").unwrap(), root);
    assert_eq!(s.package.head("main").unwrap(), original);
}
#[test]
fn shared_handle_closes_and_preserves_input_grants() {
    let id = host::open(sample("Acoustics.astk").to_str().unwrap(), &json!({})).unwrap();
    host::request(id, &json!({"method":"embedded","id":"Echo"})).unwrap();
    let bytes = host::range(id, "sound", 0, 4).unwrap();
    assert_eq!(&bytes, b"RIFF");
    assert_eq!(host::frame(id, 400, 240).unwrap().len(), 400 * 240 * 4);
    host::close(id);
    assert!(host::request(id, &json!({"method":"inspect"})).is_err());
}
