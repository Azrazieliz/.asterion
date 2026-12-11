//! Future native Theme authority regressions. Source only in the code phase.
use asterion_store::derivatives::resolve_theme_bounded;
use asterion_store::knowledge_native::{theme_impact, theme_resolve};
use asterion_store::operative::{Budget, Limits};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;

fn snapshot()->Value{
    let content=json!({"theme.identity":["identity-one"],"theme.representations":["work-one"],
        "theme.systems":["shared-system"],"theme.relations":["shared-contact"],"theme.versions":["one"]});
    json!({"namespace":"authored-theme","revision":"retained-source-revision","content":content,
        "theme":{"shared":{"rules":{"interaction":{"obligation":"mandatory","scope":"contact","authority":"theme-owner",
            "roles":["host"],"value":"shared-contact","dependencies":[],"verification":"actual-contact",
            "parameters":{"minimum":1.0,"maximum":3.0},
            "variation":{"mode":"extend-role","roles":["visitor"],"parameters":{"minimum":{"mode":"range","minimum":1.0,"maximum":2.0}}}}}},
            "systems":{"shared-system":{"interaction":"actual-contact"}},
            "relations":{"shared-contact":{"type":"contact","ports":{"left":"host","right":"support"}}},
            "versions":{"one":{"identity":{"title":"Authored role scope"},"content":content,
                "delta":{"refinements":{"interaction":{"roles":["visitor"],"parameters":{"minimum":2.0}}}}}}}})
}

#[test]
fn partial_refinement_preserves_shared_native_values_and_roles(){
    let result=theme_resolve(&snapshot(),&json!({"version":"one"})).unwrap();
    assert_eq!(result["state"],"resolved");
    assert_eq!(result["rules"]["interaction"]["roles"],json!(["host","visitor"]));
    assert_eq!(result["rules"]["interaction"]["parameters"],json!({"minimum":2.0,"maximum":3.0}));
    assert_eq!(result["systems"]["shared-system"]["interaction"],"actual-contact");
    assert_eq!(result["relations"]["shared-contact"]["type"],"contact");
}

#[test]
fn conflicting_local_system_retains_the_shared_native_authority(){
    let mut source=snapshot();
    source["theme"]["versions"]["one"]["systems"]=json!({"shared-system":{"interaction":"replacement-without-authority"}});
    let result=theme_resolve(&source,&json!({"version":"one"})).unwrap();
    assert_eq!(result["state"],"conflict");
    assert_eq!(result["systems"]["shared-system"]["interaction"],"actual-contact");
    assert!(result["conflicts"].as_array().unwrap().iter().any(|entry|entry["code"]=="E_SHARED_COMPONENT_SHADOW"));
}

#[test]
fn missing_version_layout_cannot_reuse_the_default_versions_artwork(){
    let mut source=snapshot();
    source["theme"]["versions"]["one"]["content"].as_object_mut().unwrap().remove("theme.representations");
    let result=theme_resolve(&source,&json!({"version":"one"})).unwrap();
    assert_eq!(result["state"],"conflict");
    assert!(result["content"].get("theme.representations").is_none());
}

#[test]
fn preference_override_cannot_change_obligation_and_preserves_untouched_parameters(){
    let mut source=snapshot();
    let rule=&mut source["theme"]["shared"]["rules"]["interaction"];
    rule["obligation"]=json!("preferred");
    rule["variation"]["allowOverridePreference"]=json!(true);
    source["theme"]["versions"]["one"]["delta"]=json!({"overrides":{"interaction":{
        "roles":["visitor"],"parameters":{"minimum":1.5},"authority":"version-owner","rationale":"authorized preference"}}});
    let resolved=theme_resolve(&source,&json!({"version":"one"})).unwrap();
    let cancellation=AtomicBool::new(false);
    let mut budget=Budget::new(Limits::default(),&cancellation);
    let displayed=resolve_theme_bounded(&source,"one",&mut budget).unwrap();
    assert_eq!(resolved["rules"]["interaction"]["parameters"],json!({"minimum":1.5,"maximum":3.0}));
    assert_eq!(displayed["rules"],resolved["rules"]);
    source["theme"]["versions"]["one"]["delta"]["overrides"]["interaction"]["obligation"]=json!("optional");
    assert_eq!(theme_resolve(&source,&json!({"version":"one"})).unwrap()["state"],"conflict");
    let mut budget=Budget::new(Limits::default(),&cancellation);
    assert_eq!(resolve_theme_bounded(&source,"one",&mut budget).unwrap()["state"],"conflict");
}

#[test]
fn shared_change_marks_actual_affected_resolved_versions_without_publication(){
    let source=snapshot();
    let mut rule=source["theme"]["shared"]["rules"]["interaction"].clone();
    rule["parameters"]["maximum"]=json!(4.0);
    let result=theme_impact(&source,&json!({"changes":{"interaction":rule}})).unwrap();
    assert_eq!(result["affectedVersions"],json!(["one"]));
    assert_eq!(result["unaffectedVersions"],json!([]));
    assert_eq!(result["coherentHeadRetained"],true);
    assert_eq!(source["theme"]["shared"]["rules"]["interaction"]["parameters"]["maximum"],3.0);
}


#[test]
fn empty_or_malformed_version_slots_are_not_complete_theme_views(){
    let mut source=snapshot();
    let version=&mut source["theme"]["versions"]["one"];
    version["content"]["theme.representations"]=json!([]);
    version["content"]["theme.systems"]=json!(["shared-system","shared-system"]);
    version["content"]["theme.identity"]=json!({"placeholder":"identity-one"});
    let resolved=theme_resolve(&source,&json!({"version":"one"})).unwrap();
    assert_eq!(resolved["state"],"conflict");
    for role in ["theme.identity","theme.representations","theme.systems"]{
        assert!(resolved["conflicts"].as_array().unwrap().iter().any(|issue|
            issue["role"]==role&&issue["code"]=="E_INCOMPLETE_RESOLVED_VERSION"));
    }
    let mut materialized=snapshot();
    materialized["theme"]["versions"]["one"]["content"]["theme.relations"]=json!([]);
    materialized["theme"]["relations"]=json!({});
    assert_eq!(theme_resolve(&materialized,&json!({"version":"one"})).unwrap()["state"],"resolved");
}

#[test]
fn d27_parameter_only_ratio_changes_preserve_shared_value_and_version_scope(){
    let mut baseline=snapshot();
    let mut second=baseline["theme"]["versions"]["one"].clone();
    second["content"]["theme.versions"]=json!(["two"]);
    second["content"]["theme.representations"]=json!(["work-two"]);
    second["delta"]["refinements"]["light"]=json!({"parameters":{"ratio":3.5}});
    baseline["theme"]["versions"]["two"]=second;
    baseline["theme"]["versions"]["one"]["delta"]["refinements"]["light"]=json!({"parameters":{"ratio":2.5}});
    baseline["theme"]["shared"]["rules"]["light"]=json!({"obligation":"preferred","scope":"lighting","authority":"theme-owner",
        "roles":["host"],"value":2.0,"dependencies":["interaction"],"verification":"observe-light-ratio",
        "parameters":{"ratio":2.0},"variation":{"mode":"range","minimum":2.0,"maximum":4.0,
            "parameters":{"ratio":{"mode":"range","minimum":2.0,"maximum":4.0}}}});
    let focal=&mut baseline["theme"]["shared"]["rules"];
    focal["focal"]=json!({"obligation":"mandatory","scope":"composition","authority":"theme-owner",
        "roles":["host"],"value":true,"dependencies":[],"verification":"observe-focal-visibility"});

    let cancellation=AtomicBool::new(false);
    let resolve=|source:&Value,id:&str|{
        let mut budget=Budget::new(Limits::default(),&cancellation);
        let displayed=resolve_theme_bounded(source,id,&mut budget).unwrap();
        let direct=theme_resolve(source,&json!({"version":id})).unwrap();
        assert_eq!(displayed["state"],"resolved");
        assert_eq!(direct["state"],"resolved");
        assert_eq!(displayed["rules"],direct["rules"]);
        assert_eq!(displayed["rules"]["light"]["value"],2.0);
        assert!(direct["requiredVerification"].as_array().unwrap().iter().any(|rule|
            rule["id"]=="focal"&&rule["verification"]=="observe-focal-visibility"));
        displayed
    };
    let first=resolve(&baseline,"one");
    assert_eq!(first["rules"]["light"]["parameters"]["ratio"],2.5);
    assert_eq!(resolve(&baseline,"two")["rules"]["light"]["parameters"]["ratio"],3.5);
    let mut local=baseline.clone();
    local["theme"]["versions"]["two"]["delta"]["refinements"]["light"]["parameters"]["ratio"]=json!(3.0);
    assert_eq!(resolve(&local,"one"),first);
    assert_eq!(resolve(&local,"two")["rules"]["light"]["parameters"]["ratio"],3.0);

    let mut light=baseline["theme"]["shared"]["rules"]["light"].clone();
    light["variation"]["maximum"]=json!(3.0);
    light["variation"]["parameters"]["ratio"]["maximum"]=json!(3.0);
    let change=json!({"changes":{"light":light}});
    let blocked=theme_impact(&baseline,&change).unwrap();
    assert_eq!(blocked["state"],"blocked");
    assert_eq!(blocked["coherentHeadRetained"],true);
    assert_eq!(blocked["conflicts"][0]["version"],"two");
    assert_eq!(resolve(&baseline,"two")["rules"]["light"]["parameters"]["ratio"],3.5);
    let staged=theme_impact(&local,&change).unwrap();
    assert_eq!(staged["state"],"staged-for-native-reconciliation");
    assert_eq!(staged["affectedVersions"],json!(["one","two"]));
    assert_eq!(staged["publication"],"requires-shared-authority-and-all-affected-version-validation");
}

#[test]
fn parameter_only_refinement_inherits_an_admissible_alternative(){
    let mut source=snapshot();
    source["theme"]["shared"]["rules"]["interaction"]["variation"]=json!({"mode":"alternatives","values":["shared-contact"],
        "parameters":{"minimum":{"mode":"range","minimum":1.0,"maximum":2.0}}});
    source["theme"]["versions"]["one"]["delta"]["refinements"]["interaction"]=json!({"parameters":{"minimum":2.0}});
    let cancellation=AtomicBool::new(false);
    let mut budget=Budget::new(Limits::default(),&cancellation);
    let result=resolve_theme_bounded(&source,"one",&mut budget).unwrap();
    assert_eq!(result["state"],"resolved");
    assert_eq!(result["rules"]["interaction"]["value"],"shared-contact");
    assert_eq!(result["rules"]["interaction"]["parameters"],json!({"minimum":2.0,"maximum":3.0}));
}
