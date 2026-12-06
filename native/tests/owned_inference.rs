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

#[test]
fn native_flac_preserves_declared_quantized_samples_and_clock(){
    use asterion_store::owned_codec;
    let values=(0..257usize).flat_map(|channel|{
        // Distinct exact PCM values exercise signed endpoints, prediction,
        // an incomplete terminal block, and both channel directions.
        let value=((channel as i32*101)%65536)-32768;
        [value as f64/32768.,-(value as f64)/32768.]
    }).collect::<Vec<_>>();
    let program=json!({"schema":"asterion.codec/1","format":"flac","input":"media","layout":"TC",
        "sampleRate":44100,"bitDepth":16,"blockSize":128,"predictorOrder":8});
    let cancel=AtomicBool::new(false);
    let encoded=owned_codec::encode(&program,&json!({"media":{"shape":[257,2],"values":values}}),
        &mut Budget::new(1<<24,1<<28),&cancel).unwrap();
    assert_eq!(encoded["mime"],"audio/flac");
    assert!(encoded["bytes"]["nativeBytes"].is_array());
    let decoded=owned_codec::decode(&json!({"schema":"asterion.codec/1","format":"audio","input":"media",
        "maximumFrames":257,"maximumChannels":2,"maximumPacketFrames":128}),
        &json!({"bytes":encoded["bytes"],"track":null}),&mut Budget::new(1<<24,1<<28),&cancel).unwrap();
    assert_eq!(decoded["audio"]["shape"],json!([1,2,257]));
    assert_eq!(decoded["sampleRate"],44100);
    assert_eq!(decoded["native"]["checksumVerified"],true);
    for frame in 0..257{for channel in 0..2{
        let quantized=(values[frame*2+channel]*32768.).clamp(-32768.,32767.);
        assert_eq!(decoded["audio"]["values"][channel*257+frame].as_f64().unwrap(),quantized/32768.);
    }}
}

#[test]
fn compressed_audio_cannot_silently_truncate_to_a_smaller_admission(){
    use asterion_store::owned_codec;
    let cancel=AtomicBool::new(false);
    let program=json!({"schema":"asterion.codec/1","format":"wav","input":"media","layout":"NCT",
        "sampleRate":48000,"bitDepth":24});
    let encoded=owned_codec::encode(&program,&json!({"media":{"shape":[1,1,33],"values":vec![0.125;33]}}),
        &mut Budget::new(1<<20,1<<20),&cancel).unwrap();
    let result=owned_codec::decode(&json!({"schema":"asterion.codec/1","format":"audio","input":"media",
        "maximumFrames":32,"maximumChannels":1,"maximumPacketFrames":65536}),
        &json!({"bytes":encoded["bytes"],"track":null}),&mut Budget::new(1<<24,1<<24),&cancel);
    assert!(result.is_err());
    assert!(owned_codec::encode(&program,&json!({"media":{"shape":[1,1,1],"values":[0.]} }),
        &mut Budget::new(1<<20,1<<20),&AtomicBool::new(true)).is_err());
}

#[test]
fn fractional_waveguide_solves_actual_instantaneous_network_and_retains_state(){
    use asterion_store::owned_signal;
    let frames=json!([
        {"sample":0,"areas":[1.,1.4],"retention":[0.995,0.996],"reflection":[0.4,-0.5],
            "frequency":120.,"gain":0.01,"harmonics":[1.,0.4,0.1],"spectralExponent":1.,"noiseGain":0.,"noiseIndex":1},
        {"sample":63,"areas":[1.2,1.3],"retention":[0.995,0.996],"reflection":[0.4,-0.5],
            "frequency":140.,"gain":0.01,"harmonics":[1.,0.4,0.1],"spectralExponent":1.,"noiseGain":0.,"noiseIndex":1}
    ]);
    let output=owned_signal::execute(&json!({"schema":"asterion.signal/1","numericPolicy":"strict-reference-v1",
        "operation":"waveguide","solveTolerance":1e-12}),
        &json!({"sampleRate":48000,"samples":64,"delaysSamples":[0.6,1.25],"frames":frames,
            "noise":{"shape":[1,1,64],"values":vec![0.;64]},"state":null}),
        &mut Budget::new(1<<24,1<<24),&AtomicBool::new(false)).unwrap();
    let values=output["signal"]["values"].as_array().unwrap();
    assert_eq!(values.len(),64);
    assert!(values.iter().all(|sample|sample.as_f64().unwrap().is_finite()));
    assert!(values.iter().any(|sample|sample.as_f64().unwrap()!=0.));
    assert_eq!(output["measurement"]["instantaneousConstraintsSolved"],true);
    assert_eq!(output["state"]["buffers"].as_array().unwrap().len(),4);
}
