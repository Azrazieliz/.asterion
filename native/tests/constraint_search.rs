use asterion_store::{host,Package};
use serde_json::{json,Value};
fn ask(h:u64,q:Value)->Value{host::request(h,&q).unwrap_or_else(|e|panic!("{q}: {e}"))}
#[test]
fn multi_domain_constraints_optimize_and_preserve_explicit_gaps(){
    let dir=tempfile::tempdir().unwrap();let path=dir.path().join("Design.asterion");
    let h=host::open(path.to_str().unwrap(),&json!({"create":{"id":"Design"},"edit":true})).unwrap();
    let base=ask(h,json!({"method":"inspect"}));
    let state=ask(h,json!({"method":"compileAdd","expected":base["revision"],"source":"asterion 2; package Design intelligence; export fn valid(x:int,y:int,budget:int) -> bool = x + y < budget; export fn score(x:int,y:int,budget:int) -> int = x * y; export fn invalid(x:int,y:int,budget:int) -> bool = at(vector(x),y) < budget;"}));
    let problem=json!({"version":1,"domains":{"x":{"min":1,"max":4},"y":[1,2,3,4]},
        "constraints":[{"entry":"Design/valid"}],"objectives":[{"entry":"Design/score","direction":"max"}]});
    let q=json!({"method":"constraintSolve","problem":problem,"inputs":{"budget":6}});
    let r=ask(h,q.clone());assert_eq!(r["status"],"optimal-in-domain");assert_eq!(r["tested"],16);
    assert_eq!(r["solutions"][0]["scores"],json!([6]));
    assert_eq!(ask(h,q)["evidence"],r["evidence"]);
    let impossible=ask(h,json!({"method":"constraintSolve","problem":problem,"inputs":{"budget":2}}));
    assert_eq!(impossible["status"],"infeasible-in-domain");
    let mut unknown=problem.clone();unknown["constraints"]=json!([{"entry":"Design/invalid"}]);
    let r=ask(h,json!({"method":"constraintSolve","problem":unknown,"inputs":{"budget":6}}));
    assert_eq!(r["status"],"unresolved");assert_eq!(r["unresolved"],16);
    let authored=ask(h,json!({"method":"author","expected":state["revision"],"objects":[
        {"id":"search","type":"core:search","refs":[],"value":problem},
        {"id":"tool","type":"core:tool","refs":[],"value":{"version":1,"title":"Optimize structure","capability":"compute.search","entry":"Design/search"}}
    ]}));
    let tool=ask(h,json!({"method":"invokeTool","id":"tool","inputs":{"budget":6}}));
    assert_eq!(tool["computation"]["result"]["status"],"optimal-in-domain");
    assert_eq!(Package::open(&path).unwrap().head("main").unwrap(),authored["revision"].as_str().unwrap());
    assert!(host::request(h,&json!({"method":"constraintSolve","problem":problem,"inputs":{"budget":6,"x":1}})).is_err());
    host::close(h);
}
