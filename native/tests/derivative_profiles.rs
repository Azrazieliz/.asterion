//! Future Checkpoint-19 derivative reconciliation tests. These fixtures are
//! synthetic test source, not operational Knowledge files or acceptance evidence.
//! This suite has not been executed during the strict code-only phase.
use asterion_store::{derivatives, knowledge_native};
use serde_json::{json, Value};

fn snapshot(profile:&str,domain:&str,data:Value)->Value{
    let mut value=json!({"profile":profile,"namespace":"test-owner","revision":"test-revision",
        "objects":{},"assertions":{},"relations":[],"mechanisms":{},"content":{},"operations":{},"resources":{},"data":{}});
    value["data"][domain]=data;value
}
fn method()->Value{
    snapshot("K02","methodology",json!({"taxonomy":{"roots":["BC1"],"nodes":{
        "BC1":{"id":"BC1","name":"Bodies","leaves":["SC1"],"children":["SF1"]},
        "SF1":{"id":"SF1","name":"Joint system","leaves":["SC2","SC3"],"children":[]}},
        "entries":{"SC1":{"id":"SC1","kind":"leaf","name":"Direct body","fragment":{"roles":["body"]}},
            "SC2":{"id":"SC2","kind":"leaf","name":"Joint system","fragment":{"roles":["joint"]}},
            "SC3":{"id":"SC3","kind":"leaf","name":"Third body","fragment":{"roles":["support"]}}},
        "aliases":[{"terms":["shared view"],"targets":["BC1","SC2"],"kind":"view"}]},
        "controls":{"detail":{"id":"detail","units":"native-intensity","calibration":{"kind":"signed-parabolic"}}},
        "selectionPolicy":{"maximumTerms":8,"phaseOnePopulation":15}}))
}

#[test]
fn sixteen_profiles_keep_fixed_destinations_and_machine_exception(){
    for index in 1..=7{
        let id=format!("K{index:02}");let view=derivatives::profile(&id).unwrap();
        assert_eq!(view["family"],"Knowledge");
        assert_eq!(view["humanFacing"],index!=7);
        if index==7{assert!(view["sections"].as_array().unwrap().is_empty());}
    }
    for index in 1..=9{
        let view=derivatives::profile(&format!("E{index:02}")).unwrap();
        assert_eq!(view["sections"].as_array().unwrap().iter().map(|v|v["title"].as_str().unwrap()).collect::<Vec<_>>(),
            vec!["Laboratory","Intelligence","Evolution"]);
    }
    assert!(derivatives::profile("Music").is_err());
    assert!(derivatives::profile("Universe").is_err());
    assert!(derivatives::profile("Vocal").is_err());
}

#[test]
fn direct_leaves_and_recursive_branches_are_one_deduplicated_uniform_pool(){
    let source=method();let before=source.clone();
    let query=json!({"selections":["X","X{shared view}"],"count":15,"seed":91});
    let first=knowledge_native::methodology_select(&source,&query).unwrap();
    let second=knowledge_native::methodology_select(&source,&query).unwrap();
    assert_eq!(first,second);assert_eq!(source,before);
    for candidate in first["candidates"].as_array().unwrap(){
        assert_eq!(candidate["bindings"][0]["pool"],json!(["SC1","SC2","SC3"]));
        assert_eq!(candidate["bindings"][1]["pool"],json!(["SC1","SC2","SC3"]));
        for binding in candidate["bindings"].as_array().unwrap(){assert!(binding["leaf"].as_str().unwrap().starts_with("SC"));}
    }
    assert_eq!(first["candidates"][14]["group"],2);
}

#[test]
fn constrained_branch_precedence_does_not_change_bare_exact_leaf_precedence(){
    let result=knowledge_native::methodology_select(&method(),&json!({"count":15,"seed":7,
        "selections":["Joint system","X{Joint system}"]})).unwrap();
    assert_eq!(result["candidates"][0]["bindings"][0]["pool"],json!(["SC2"]));
    assert_eq!(result["candidates"][0]["bindings"][1]["pool"],json!(["SC2","SC3"]));
}

#[test]
fn fixed_open_literal_is_preserved_without_fake_canonical_admission(){
    let source=method();let result=knowledge_native::methodology_select(&source,&json!({"count":15,"seed":7,
        "selections":["Owner's new literal"]})).unwrap();
    let binding=&result["candidates"][0]["bindings"][0];
    assert!(binding["leaf"].is_null());assert_eq!(binding["literal"],"Owner's new literal");
    assert_eq!(binding["temporaryLiteral"],true);assert_eq!(result["constructionObligations"][0]["obligation"],"construct-scoped-operative-fragment");
    assert!(source["data"]["methodology"]["taxonomy"]["entries"].get("Owner's new literal").is_none());
}

#[test]
fn partial_qualifier_matching_cannot_silently_broaden_constrained_wildcard(){
    let result=knowledge_native::methodology_select(&method(),&json!({"count":15,"seed":8,
        "selections":["X{Joint system with a missing qualifier}"]})).unwrap();
    assert_eq!(result["state"],"clarification-required");assert_eq!(result["consumedQualifiers"],false);
}

#[test]
fn signed_parabolic_control_preserves_negative_direction_and_historical_uncertainty(){
    let control=json!({"units":"creative-intensity"});
    let low=knowledge_native::control_value(&control,-50.).unwrap();let high=knowledge_native::control_value(&control,50.).unwrap();
    assert_eq!(low["value"],-25.);assert_eq!(high["value"],25.);
    assert_eq!(low["historicalCalibrationRecovered"],false);
    assert!(knowledge_native::control_value(&control,101.).is_err());
    assert!(knowledge_native::control_value(&json!({"calibration":{"kind":"source-polynomial","coefficients":[1,2,3]}}),0.).is_err());
}

fn theme()->Value{
    let mut source=snapshot("K03","theme",json!({"shared":{"rules":{
        "root":{"id":"root","obligation":"mandatory","value":10,"variation":{"mode":"range","minimum":9,"maximum":12},"dependencies":[]},
        "dependent":{"id":"dependent","obligation":"mandatory","value":true,"dependencies":["root"],"variation":{"mode":"fixed"}}}},
        "versions":{"v1":{"id":"v1","delta":{"refinements":{"root":{"id":"root","value":11}}}},
                    "v2":{"id":"v2","delta":{}}}}));
    source["content"]=json!({"theme.identity":[],"theme.representations":[],"theme.systems":[],"theme.relations":[],"theme.versions":[]});source
}

#[test]
fn theme_shared_rule_impact_covers_every_version_and_preserves_coherent_head(){
    let source=theme();let before=source.clone();
    let mut changed=source["data"]["theme"]["shared"]["rules"]["root"].clone();changed["variation"]["maximum"]=json!(10);
    let result=knowledge_native::theme_impact(&source,&json!({"changes":{"root":changed}})).unwrap();
    assert_eq!(result["versions"].as_array().unwrap().len(),2);
    assert!(result["impactClosure"].as_array().unwrap().contains(&json!("dependent")));
    assert_eq!(result["state"],"blocked");assert_eq!(result["coherentHeadRetained"],true);assert_eq!(source,before);
}

#[test]
fn fixed_shared_obligation_cannot_hide_a_parameter_override(){
    let mut source=theme();source["data"]["theme"]["versions"]["v2"]["delta"]=json!({"refinements":{
        "dependent":{"id":"dependent","parameters":{"unlicensed":100}}}});
    let result=knowledge_native::theme_resolve(&source,&json!({"version":"v2"})).unwrap();
    assert_eq!(result["state"],"conflict");
    assert!(result["conflicts"].as_array().unwrap().iter().any(|row|row["code"]=="E_ILLEGAL_REFINEMENT"));
}

#[test]
fn character_selection_reaches_native_feature_and_independent_correspondences(){
    let mut source=snapshot("K01","character",json!({"features":{"eye":{"id":"eye","role":"eye","native":{"color":"known"}}},
        "correspondences":[{"feature":"eye","representation":"plate","locator":{"kind":"path","path":"eye-path"},"evidence":["source"]},
                           {"feature":"eye","representation":"mesh","locator":{"kind":"triangle-barycentric","triangle":0,"barycentric":[1,0,0]},"evidence":["source"]}]}));
    source["objects"]=json!({"plate":{"id":"plate","kind":"Object","type":"native:illustration","payload":{"title":"Independent plate","paths":[{"id":"eye-path","points":[[0,0],[1,1]]}]}},
        "mesh":{"id":"mesh","kind":"Object","type":"native:mesh","payload":{"vertices":[[0,0,0],[1,0,0],[0,1,0]],"faces":[[0,1,2]]}}});
    source["assertions"]=json!({"a":{"id":"a","kind":"Assertion","payload":{"subject":"eye","status":"supported","value":"known"}}});
    let result=derivatives::select(&source,&json!({"object":"plate","feature":"eye"})).unwrap();
    assert_eq!(result["content"]["id"],"plate");assert_eq!(result["featureRecord"]["id"],"eye");
    assert_eq!(result["correspondence"]["correspondences"].as_array().unwrap().len(),2);
    assert_eq!(result["correspondence"]["assertions"].as_array().unwrap().len(),1);
}

#[test]
fn graph_correspondence_uses_joint_relations_beyond_the_unary_assignment(){
    let source=snapshot("K01","character",json!({"graph":{"nodes":{
        "c1":{"id":"c1","role":"appendage"},"c2":{"id":"c2","role":"appendage"}},
        "relations":{"edge":{"id":"edge","type":"direction","ports":{"from":"c2","to":"c1"}}},"closedRelationTypes":["direction"]}}));
    let result=knowledge_native::character_graph_match(&source,&json!({"observed":{"nodes":{
        "o1":{"id":"o1","role":"appendage"},"o2":{"id":"o2","role":"appendage"}},
        "relations":{"observed-edge":{"id":"observed-edge","type":"direction","ports":{"from":"o1","to":"o2"}}}},
        "unmatchedCost":10.,"relationMismatchCost":5.,"maximumSearchWork":1000})).unwrap();
    assert_eq!(result["bestCost"],0.);assert_eq!(result["relations"][0]["state"],"corresponds");
    assert_eq!(result["identityEstablished"],false);
    assert_eq!(result["completeness"],"complete-under-declared-cost-unknown-policy-and-numeric-tolerance");
    assert_eq!(result["globalOptimumWithinTolerance"],true);
}

#[test]
fn mutation_of_receiver_state_is_not_needed_for_periodic_native_2d_motion(){
    let source=snapshot("K06","motion",json!({"drivers":{"wind":{"target":"hair","effect":"displacement","basis":"harmonic",
        "period":[2,1],"offset":[0,0],"harmonics":[{"order":1,"sin":[1,0],"cos":[0,0]}],"units":"m","frame":"art"}}}));
    let native=json!({"regions":[{"id":"hair","points":[{"position":[2,3],"weight":1.}]}]});
    let start=knowledge_native::motion_evaluate(&source,&json!({"time":0.,"native":native})).unwrap();
    let end=knowledge_native::motion_evaluate(&source,&json!({"time":2.,"native":native})).unwrap();
    assert_eq!(start["native"],end["native"]);assert_eq!(native["regions"][0]["points"][0]["position"],json!([2,3]));
    assert_eq!(start["hiddenCompletion"],"not-inferred-by-driver-evaluation");
}

#[test]
fn coupled_periodic_force_solves_actual_native_response_without_duplicate_endpoint(){
    let source=snapshot("K06","motion",json!({"systems":{"hair":{"rest":[0.],"mass":[[1.]],"damping":[[0.4]],"stiffness":[[20.]],
        "stateUnits":"m","forceUnits":"N","frame":"art","authority":"scene-owner","residualTolerance":1e-7}}}));
    let result=knowledge_native::motion_compose(&source,&json!({"motions":[{"source":{"namespace":"motion-a","revision":"pinned-a"},
        "drivers":{"force":{"target":"hair","effect":"force","basis":"harmonic","period":[2,1],"offset":[0.],
            "harmonics":[{"order":1,"sin":[1.],"cos":[0.]}],"units":"N","frame":"art"}}}],
        "maximumDuration":10.,"framesPerSecond":[15,2]})).unwrap();
    assert_eq!(result["frameCount"],15);assert_eq!(result["duplicateEndpointFrame"],false);
    assert_eq!(result["state"],"coupled-periodic-loop-constructed");
    assert_eq!(result["coupledBoundarySolves"][0]["state"],"periodic-boundary-solved");
    assert_eq!(result["trajectory"][0]["channels"][0]["effect"],"physical-state");
}

#[test]
fn arbitrary_graph_frontier_cannot_assert_unsearched_global_coverage(){
    let source=snapshot("K01","character",json!({"graph":{
        "nodes":{"a":{"type":"feature"},"b":{"type":"feature"}},
        "relations":{"edge":{"type":"link","ports":{"from":"a","to":"b"}}},
        "closedRelationTypes":["link"]}}));
    let mut request=json!({"method":"characterGraphMatch","observed":{
        "nodes":{"x":{"type":"feature"}},
        "relations":{"self":{"type":"link","ports":{"from":"x","to":"x"}}}},
        "unmatchedCost":10.0,"relationMismatchCost":1.0,"maximumSearchWork":0});
    let pending=knowledge_native::request(&source,&request).unwrap();
    let mut forged=pending["resume"].clone();
    assert!(forged.is_object());
    forged["frontier"]=json!([]);
    request["resume"]=forged;
    request["maximumSearchWork"]=json!(100);
    let result=knowledge_native::request(&source,&request).unwrap();
    assert_eq!(result["globalOptimumWithinTolerance"],false);
    assert_eq!(result["continuationCoverageAuthenticated"],false);
    assert_eq!(result["completeness"],"caller-frontier-coverage-unverified");
    assert_eq!(result["identityEstablished"],false);
}

#[test]
fn taxonomy_uses_current_order_and_keeps_unknown_character_candidates(){
    let source=snapshot("K07","taxonomy",json!({"families":{
        "SP":{"id":"SP","scope":"subject"},"SA":{"id":"SA","scope":"subject"},"HC":{"id":"HC","scope":"subject"},
        "SX":{"id":"SX","scope":"subject"},"ET":{"id":"ET","scope":"subject"},"EA":{"id":"EA","scope":"subject"},
        "NEW":{"id":"NEW","scope":"subject","order":1},"EN":{"id":"EN","scope":"image"}},"terms":{},
        "candidates":{"unavailable":{"identity":"unavailable","character":null,"attributes":{}},
            "known":{"identity":"known","character":{"namespace":"other","revision":"pinned"},"attributes":{"HC":{"status":"known","values":["dark"]}}}}}));
    let observed=json!({"HC":{"subject":"subject-1","status":"accepted","values":["light"],"source":"evidence","support":"pixels","evidenceGroup":"same-image"}});
    let rows=knowledge_native::taxonomy_traverse(&source,&json!({"subject":"subject-1","observations":observed})).unwrap();
    assert_eq!(rows["rows"].as_array().unwrap().iter().map(|v|v["family"].as_str().unwrap()).collect::<Vec<_>>(),vec!["SX","HC","ET","EA","NEW","SA","SP","EN"]);
    let result=knowledge_native::taxonomy_narrow(&source,&json!({"subject":"subject-1","observations":observed})).unwrap();
    assert_eq!(result["candidates"].as_array().unwrap().len(),2);assert!(result["identity"].is_null());
    assert!(result["eliminations"].as_array().unwrap().is_empty());
}
