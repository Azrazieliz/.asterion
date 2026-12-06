use asterion_store::{owned_inference::{self,Budget,ParameterSource,Tensor},Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

struct Parameters(BTreeMap<String,Tensor>);
impl ParameterSource for Parameters {
    fn load(&self,name:&str,_descriptor:&Value,_budget:&mut Budget,_cancel:&AtomicBool)->Result<Tensor>{
        self.0.get(name).cloned().ok_or_else(||"E_UNAVAILABLE: essential parameter".into())
    }
}
fn tensor(shape:&[usize],values:&[f32])->Tensor{Tensor::new(shape.to_vec(),values.to_vec()).unwrap()}

#[test]
fn owned_graph_needs_actual_weights_and_preserves_input_state(){
    let program=json!({"version":1,"origin":"asterion-developed","inputs":{"x":{"shape":[1,2]}},
        "parameters":{"weight":{"shape":[1,2]}},"nodes":[{"id":"y","op":"linear","inputs":["x","weight"],"shape":[1,1],"attrs":{}}],"outputs":{"answer":"y"}});
    let inputs=BTreeMap::from([("x".into(),tensor(&[1,2],&[3.,5.]))]);
    let missing=Parameters(BTreeMap::new());let cancel=AtomicBool::new(false);
    assert!(owned_inference::execute(&program,&inputs,&missing,&mut Budget::new(1024,100),&cancel).is_err());
    let weights=Parameters(BTreeMap::from([("weight".into(),tensor(&[1,2],&[2.,-1.]))]));
    let output=owned_inference::execute(&program,&inputs,&weights,&mut Budget::new(1024,100),&cancel).unwrap();
    assert_eq!(output["answer"].values,vec![1.]);assert_eq!(inputs["x"].values,vec![3.,5.]);
}

#[test]
fn masked_attention_does_not_consume_occluded_values(){
    let program=json!({"version":1,"origin":"asterion-developed","inputs":{"q":{"shape":[1,1,2]},"k":{"shape":[1,2,2]},"v":{"shape":[1,2,2]},"mask":{"shape":[1,1,1,2]}},"parameters":{},
        "nodes":[{"id":"y","op":"attention","inputs":["q","k","v","mask"],"shape":[1,1,2],"attrs":{"heads":1,"causal":false}}],"outputs":{"answer":"y"}});
    let inputs=BTreeMap::from([("q".into(),tensor(&[1,1,2],&[1.,0.])),("k".into(),tensor(&[1,2,2],&[1.,0.,99.,0.])),
        ("v".into(),tensor(&[1,2,2],&[2.,3.,1000.,2000.])),("mask".into(),tensor(&[1,1,1,2],&[1.,0.]))]);
    let output=owned_inference::execute(&program,&inputs,&Parameters(BTreeMap::new()),&mut Budget::new(4096,1000),&AtomicBool::new(false)).unwrap();
    assert_eq!(output["answer"].values,vec![2.,3.]);
}

#[test]
fn reference_flow_executes_field_and_reports_actual_exhaustion(){
    let cancel=AtomicBool::new(false);let initial=tensor(&[1],&[-0.2]);
    let actual=owned_inference::integrate(initial.clone(),4,&mut Budget::new(4096,100),&cancel,|x,_,_|Tensor::new(x.shape.clone(),vec![1.])).unwrap();
    assert!((actual.values[0]-0.8).abs()<1e-6);
    assert!(owned_inference::integrate(initial,4,&mut Budget::new(4096,1),&cancel,|x,_,_|Tensor::new(x.shape.clone(),vec![1.])).is_err());
}

#[test]
fn nonfinite_or_empty_native_tensors_are_rejected(){
    assert!(Tensor::new(vec![1],vec![f32::NAN]).is_err());
    assert!(Tensor::new(vec![0],vec![]).is_err());
}
