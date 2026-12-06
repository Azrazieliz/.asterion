//! Future source contracts. These tests are deliberately unexecuted during
//! the owner's strict code-only phase and confer no empirical acceptance.
use asterion_store::{owned_inference::Budget,owned_mechanics};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

fn policy()->Value{json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
    "maximumIterations":64,"residualTolerance":1e-11,"maximumExpressionNodes":4096,"maximumExpressionDepth":64,"warmStart":false,
    "forceSolve":{"maximumIterations":512,"residualTolerance":1e-10,"relaxation":0.5}})}
fn base()->Value{json!({"state":{"coordinates":[1.],"velocity":[0.],"multipliers":[]},"coordinateUnits":["m"],"time":0.,"dt":0.1,"damping":0.,
    "inverseMass":{"diagonal":[1.]},"forces":[0.],"stateScale":[1.,1.],"forceScale":[1.],"constraints":[],"trajectory":{"interpolation":"cubic-hermite"}})}
fn constant(v:f64)->Value{json!({"op":"constant","value":v})}
fn q()->Value{json!({"op":"coordinate","index":0})}
fn v()->Value{json!({"op":"velocity","index":0})}
fn product(a:Value,b:Value)->Value{json!({"op":"mul","args":[a,b]})}
fn run(program:&Value,input:&Value)->Value{owned_mechanics::execute(program,input,&mut Budget::new(1<<28,1<<30),&AtomicBool::new(false)).unwrap()}

#[test]
fn same_state_force_solves_the_implicit_spring_damper_equation(){
    let mut input=base();input["forceExpressions"]=json!([{"op":"add","args":[product(constant(-2.),q()),product(constant(-0.5),v()),{"op":"time"}]}]);
    let source=input.clone();let result=run(&policy(),&input);
    // Independent closed-form implicit Euler solution at the actual end time.
    let expected_velocity=(-0.2+0.01)/(1.+0.05+0.02);let expected_position=1.+0.1*expected_velocity;
    assert_eq!(result["converged"],true);assert_eq!(result["forceVerification"]["state"],"converged");
    assert!((result["state"]["velocity"][0].as_f64().unwrap()-expected_velocity).abs()<2e-10);
    assert!((result["state"]["coordinates"][0].as_f64().unwrap()-expected_position).abs()<2e-10);
    assert_eq!(result["forceVerification"]["time"],0.1);assert_eq!(input,source);
}

#[test]
fn coordinate_dependent_kinetic_metric_retains_its_inertial_force(){
    let mut input=base();input.as_object_mut().unwrap().remove("inverseMass");input["state"]["velocity"]=json!([0.2]);input["dt"]=json!(0.01);
    input["massMatrix"]=json!({"entries":[[{"op":"add","args":[constant(1.),product(q(),q())]}]]});
    let result=run(&policy(),&input);let position=result["state"]["coordinates"][0].as_f64().unwrap();let velocity=result["state"]["velocity"][0].as_f64().unwrap();
    // Euler–Lagrange for L=(1+q^2)v^2/2 gives M*a + q*v^2 = F.
    let independent=(1.+position*position)*(velocity-0.2)/0.01+position*velocity*velocity;
    assert_eq!(result["converged"],true);assert!(independent.abs()<2e-10);
    assert!((velocity-0.2).abs()>1e-6);assert_eq!(result["forceVerification"]["integrationTruncationErrorBounded"],false);
}

#[test]
fn expression_gradient_reads_actual_time_and_velocity_without_freezing_them(){
    let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"expression-gradient","maximumExpressionNodes":256,"maximumExpressionDepth":32});
    let input=json!({"coordinates":[2.],"velocity":[3.],"time":0.5,"expression":{"op":"mul","args":[q(),v(),{"op":"time"}]}});
    let result=run(&program,&input);assert_eq!(result,json!({"value":3.,"gradient":[1.5]}));
}

fn certify(program:&mut Value){program["continuous"]=json!({"maximumIntervals":4096,"maximumDepth":24,"minimumParameterWidth":1./4096.,"scaledTolerance":0.});}
fn hard_nonnegative()->Value{json!({"id":"actual-nonnegative-coordinate","kind":"nonnegative","compliance":0.,"residualScale":1.,"expression":q()})}

#[test]
fn cubic_between_sample_violation_is_not_hidden_by_valid_endpoints(){
    let mut program=policy();certify(&mut program);let mut input=base();input["dt"]=json!(1.);input["state"]["velocity"]=json!([-8.]);input["forces"]=json!([8.]);input["constraints"]=json!([hard_nonnegative()]);
    let result=run(&program,&input);assert_eq!(result["state"]["coordinates"],json!([1.]));assert_eq!(result["state"]["velocity"],json!([0.]));
    assert_eq!(result["forceVerification"]["state"],"converged");assert_eq!(result["continuousVerification"]["state"],"violating");assert_eq!(result["converged"],false);
    let proof=&result["continuousVerification"]["constraints"][0];assert_eq!(proof["expression"],q());assert_eq!(proof["coverageComplete"],true);
    let mut end=0.;for interval in proof["intervals"].as_array().unwrap(){let bounds=interval["parameter"].as_array().unwrap();assert_eq!(bounds[0].as_f64().unwrap(),end);end=bounds[1].as_f64().unwrap();}assert_eq!(end,1.);
}

#[test]
fn constant_safe_path_is_proved_without_claiming_unbound_surface_coverage(){
    let mut program=policy();certify(&mut program);let mut input=base();input["constraints"]=json!([hard_nonnegative()]);
    let result=run(&program,&input);assert_eq!(result["converged"],true);assert_eq!(result["continuousVerification"]["state"],"proved");
    assert_eq!(result["continuousVerification"]["geometryCoverage"],"requires-independent-complete-surface-and-contact-set-binding");
    assert!(owned_mechanics::execute(&program,&input,&mut Budget::new(1<<28,1<<30),&AtomicBool::new(true)).is_err());
    assert!(owned_mechanics::execute(&program,&input,&mut Budget::new(128,1<<30),&AtomicBool::new(false)).is_err());
}

#[test]
fn exhausted_continuous_partition_retains_unknown_instead_of_accepting(){
    let mut program=policy();certify(&mut program);program["continuous"]["maximumIntervals"]=json!(1);let mut input=base();input["dt"]=json!(1.);input["state"]["velocity"]=json!([-8.]);input["forces"]=json!([8.]);input["constraints"]=json!([hard_nonnegative()]);
    let result=run(&program,&input);assert_eq!(result["continuousVerification"]["state"],"unresolved");assert_eq!(result["converged"],false);
    assert_eq!(result["continuousVerification"]["constraints"][0]["coverageComplete"],true);
}
