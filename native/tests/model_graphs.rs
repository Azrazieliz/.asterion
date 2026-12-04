#![recursion_limit = "512"]
//! Independent typed model composition and actual resource formats.
use asterion_store::{host,Package,canonical,persistence::hash};
use serde_json::{json,Value};
use std::path::Path;
fn ask(h:u64,q:Value)->Value{host::request(h,&q).unwrap_or_else(|e|panic!("{q}: {e}"))}
fn rev(v:&Value)->&str{v["revision"].as_str().unwrap()}
fn create(path:&Path,id:&str,profile:&str)->u64{host::open(path.to_str().unwrap(),&json!({"create":{"id":id,"profile":profile},"edit":true})).unwrap()}
fn object(id:&str,ty:&str,v:Value)->Value{json!({"id":id,"type":ty,"refs":[],"value":v})}
fn tensor(id:&str,shape:Value,dtype:&str,offset:usize,bytes:&[u8],quant:Option<Value>)->Value{
    let mut v=json!({"version":1,"resource":"weights","shape":shape,"dtype":dtype,"offset":offset,"sha256":hash(bytes)});
    if let Some(q)=quant{v["quantization"]=q;}
    object(id,"model:tensor",v)
}
#[test]
fn typed_model_graph_and_hybrid_pipeline_execute_independent_knowledge(){
    let dir=tempfile::tempdir().unwrap();
    let f16=[0x00,0x40,0x00,0x42];let bf=[0x80,0x3f];let q8=[4u8];let q4=[0x2f,0x0d];
    let mut weights=Vec::new();weights.extend(f16);weights.extend(bf);weights.extend(q8);weights.extend(q4);
    let bytes=dir.path().join("weights.bin");std::fs::write(&bytes,&weights).unwrap();
    let model=dir.path().join("Estimator.astmodel");let m=create(&model,"Estimator","model");
    let start=ask(m,json!({"method":"inspect"}));
    let graph=object("network","model:graph",json!({"version":1,"backend":"tensor-graph/reference-cpu-v1",
        "inputs":{"features":{"interface":"structural-features/v1","shape":[2],"dtype":"f32le"}},
        "parameters":{"W":"Estimator/weight","B":"Estimator/bias","gain":"Estimator/gain"},
        "nodes":[{"id":"affine","op":"linear","inputs":["features","W","B"]},{"id":"positive","op":"relu","inputs":["affine"]},
            {"id":"scaled","op":"multiply","inputs":["positive","gain"]}],
        "outputs":{"score":{"interface":"structural-score/v1","shape":[1],"dtype":"f32le","source":"scaled"}}}));
    let graph_hash=hash(canonical(&graph).unwrap().as_bytes());
    let state=ask(m,json!({"method":"author","expected":rev(&start),"resources":[{"name":"weights","path":bytes}],"objects":[
        tensor("weight",json!([1,2]),"f16le",0,&f16,None),tensor("bias",json!([1]),"bf16le",4,&bf,None),
        tensor("gain",json!([1]),"i8",6,&q8,Some(json!({"scheme":"affine-per-tensor","numerator":1,"denominator":2,"zeroPoint":0}))),
        tensor("packed",json!([1,1,3]),"i4",7,&q4,Some(json!({"scheme":"affine-per-tensor","numerator":1,"denominator":1,"zeroPoint":0}))),
        graph,
        object("checkpoint","model:state",json!({"version":1,"graph":"Estimator/network","graphHash":graph_hash,
            "step":12,"seed":23,"dataset":hash(b"dataset membership"),"experiment":hash(b"experiment recipe"),
            "groups":[{"name":"features","trainable":false,"members":["W","B"]},{"name":"scale","trainable":true,"members":["gain"]}]})),
        object("badGraph","model:graph",json!({"version":1,"backend":"tensor-graph/reference-cpu-v1",
            "inputs":{"features":{"interface":"structural-features/v1","shape":[3],"dtype":"f32le"}},
            "parameters":{"W":"Estimator/weight"},"nodes":[{"id":"wrong","op":"linear","inputs":["features","W"]}],
            "outputs":{"score":{"interface":"structural-score/v1","shape":[1],"dtype":"f32le","source":"wrong"}}})),
        object("packedGraph","model:graph",json!({"version":1,"backend":"tensor-graph/reference-cpu-v1",
            "inputs":{"dummy":{"interface":"shape/v1","shape":[1,1,3],"dtype":"f32le"}},
            "parameters":{"packed":"Estimator/packed"},"nodes":[{"id":"sum","op":"add","inputs":["dummy","packed"]}],
            "outputs":{"out":{"interface":"shape/v1","shape":[1,1,3],"dtype":"f32le","source":"sum"}}}))
    ]}));
    let model_pin=rev(&state).to_owned();
    let descriptor=ask(m,json!({"method":"tensorDescribe","address":"Estimator/packed"}));
    assert_eq!(descriptor["shape"],json!([1,1,3]));assert_eq!(descriptor["byteLength"],2);
    assert_eq!(ask(m,json!({"method":"tensorRead","address":"Estimator/packed","start":0,"end":2}))["bytes"],"2f0d");
    assert_eq!(ask(m,json!({"method":"tensorVerify","address":"Estimator/packed"}))["wholeTensorDigestVerified"],true);
    assert!(host::request(m,&json!({"method":"tensorRead","address":"Estimator/packed","start":0,"end":3})).is_err());
    let desc=ask(m,json!({"method":"modelGraph","address":"Estimator/network"}));
    assert_eq!(desc["shapes"]["scaled"],json!([1]));
    let cond=json!({"features":{"interface":"structural-features/v1","shape":[2],"dtype":"f32le","values":[4,5]}});
    let run=ask(m,json!({"method":"modelRun","address":"Estimator/network","conditioning":cond}));
    assert_eq!(run["outputs"]["score"]["values"][0].as_f64(),Some(48.0));
    let packed=ask(m,json!({"method":"modelRun","address":"Estimator/packedGraph","conditioning":{"dummy":{"interface":"shape/v1","shape":[1,1,3],"dtype":"f32le","values":[0,0,0]}}}));
    let packed=packed["outputs"]["out"]["values"].as_array().unwrap().iter().map(|v|v.as_f64().unwrap()).collect::<Vec<_>>();
    assert_eq!(packed,vec![-1.,2.,-3.]);
    assert!(host::request(m,&json!({"method":"modelRun","address":"Estimator/network","device":"gpu","conditioning":cond})).is_err());
    let mut wrong=cond.clone();wrong["features"]["interface"]=json!("unrelated");
    assert!(host::request(m,&json!({"method":"modelRun","address":"Estimator/network","conditioning":wrong})).is_err());
    assert!(host::request(m,&json!({"method":"modelGraph","address":"Estimator/badGraph"})).is_err());
    let trained=ask(m,json!({"method":"modelState","address":"Estimator/checkpoint"}));
    assert_eq!(trained["validated"],true);assert_eq!(trained["state"]["groups"][1]["trainable"],true);
    host::close(m);
    let knowledge=dir.path().join("Structure.astk");
    let knowledge_pin=asterion_store::compiler::compile("asterion 2; package Structure knowledge; export fn materialization(x:int) -> int = x * 2;",&knowledge,&[]).unwrap();
    let document=dir.path().join("HybridStudy.asterion");
    let h=host::open(document.to_str().unwrap(),&json!({"create":{"id":"HybridStudy"},"edit":true,"dependencies":[knowledge,model]})).unwrap();
    let init=ask(h,json!({"method":"inspect"}));
    let linked=ask(h,json!({"method":"author","expected":rev(&init),"embedded":[
        {"path":knowledge,"revision":knowledge_pin,"link":true},{"path":model,"revision":model_pin,"link":true}
    ]}));
    let source=format!("asterion 2; package HybridStudy intelligence; use Structure at \"{knowledge_pin}\"; use Estimator at \"{model_pin}\"; export fn features(x:int) -> list = vector(call(Structure/materialization,x=x),5); export fn accept(score:list) -> bool = 40 < at(score,0);");
    let compiled=ask(h,json!({"method":"compileAdd","expected":rev(&linked),"source":source}));
    let final_state=ask(h,json!({"method":"author","expected":rev(&compiled),"objects":[
        object("pipeline","core:pipeline",json!({"version":1,"inputs":["x"],"stages":[
            {"id":"construction","kind":"core","entry":"HybridStudy/features","bindings":{"x":{"input":"x"}}},
            {"id":"estimation","kind":"model","graph":"Estimator/network","bindings":{"features":{"stage":"construction","interface":"structural-features/v1","shape":[2],"divisor":1}}},
            {"id":"evaluation","kind":"core","entry":"HybridStudy/accept","bindings":{"score":{"stage":"estimation","output":"score","interface":"structural-score/v1","shape":[1],"fixedPoint":1}}}
        ],"output":"evaluation"}))
    ]}));
    host::close(h);
    let h=host::open(document.to_str().unwrap(),&json!({})).unwrap();
    let result=ask(h,json!({"method":"hybridRun","address":"HybridStudy/pipeline","inputs":{"x":2}}));
    assert_eq!(result["result"]["core"],true);
    assert_eq!(result["stages"][1]["receipt"]["outputs"]["score"]["values"][0].as_f64(),Some(48.0));
    let result=ask(h,json!({"method":"hybridRun","address":"HybridStudy/pipeline","inputs":{"x":0}}));
    assert_eq!(result["result"]["core"],false);
    assert_eq!(ask(h,json!({"method":"inspect"}))["revision"],rev(&final_state));
    assert!(host::request(h,&json!({"method":"hybridRun","address":"HybridStudy/pipeline","inputs":{"x":"not a numeric feature"}})).is_err());
    host::close(h);
    assert_eq!(Package::open(&knowledge).unwrap().head("main").unwrap(),knowledge_pin);
    assert_eq!(Package::open(&model).unwrap().head("main").unwrap(),model_pin);
}
