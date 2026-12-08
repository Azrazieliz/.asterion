//! Generic mechanics over equations, identities, units and states owned by
//! the invoking file. This module supplies numerical operations, not a rig,
//! garment, body, motion repertoire or learned controller.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;
#[path="owned_mechanics_expression.rs"]mod expression;
#[path="owned_mechanics_metric.rs"]mod metric;
#[path="owned_mechanics_step.rs"]mod integration;
#[path="owned_mechanics_cycle.rs"]mod cycle;
#[path="owned_mechanics_interval.rs"]pub(crate) mod interval;
#[path="owned_mechanics_continuous.rs"]mod continuous;
#[path="owned_mechanics_collision.rs"]mod collision;
#[path="owned_mechanics_friction.rs"]mod friction;
#[path="owned_mechanics_reactions.rs"]mod reactions;
#[path="owned_mechanics_rotation.rs"]pub(crate) mod rotation;
#[path="owned_mechanics_observation.rs"]mod observation;
#[path="owned_mechanics_pose_binding.rs"]pub(crate) mod pose_binding;
#[path="owned_mechanics_joints.rs"]mod joints;
#[path="owned_spatial_events.rs"]mod spatial_events;
#[path="owned_mechanics_force_window.rs"]mod force_window;
#[path="owned_mechanics_initial_impact.rs"]mod initial_impact;
#[path="owned_mechanics_impact_friction.rs"]mod impact_friction;
#[path="owned_mechanics_affine_impact.rs"]mod affine_impact;

fn real(value:&Value)->Result<f64>{let number=value.as_f64().filter(|x|x.is_finite()).ok_or("E_TYPE: finite actual mechanical scalar")?;
    if value.as_i64().is_some_and(|i|number as i128!=i as i128)||value.as_u64().is_some_and(|i|number as i128!=i as i128){return Err("E_NUMERIC: mechanical integer is not exactly representable in binary64".into());}Ok(number)}
fn size(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: actual mechanical extent")?)?)}
fn bytes(count:usize,width:usize)->Result<u64>{Ok(u64::try_from(count.checked_mul(width).ok_or("E_LIMIT: mechanical allocation extent")?)?)}
fn optional<'a>(value:&'a Value,key:&str)->Option<&'a Value>{value.get(key).filter(|v|!v.is_null())}
fn vector(value:&Value,length:usize,budget:&mut Budget)->Result<Vec<f64>>{
    let rows=value.as_array().filter(|rows|rows.len()==length).ok_or("E_TYPE: actual mechanical vector extent")?;
    budget.reserve(bytes(length,8)?)?;let mut result=Vec::new();result.try_reserve_exact(length)?;for row in rows{result.push(real(row)?);}Ok(result)
}
fn dot(left:&[f64],right:&[f64])->Result<f64>{
    if left.len()!=right.len(){return Err("E_TYPE: mechanical vector pairing".into());}
    let value=left.iter().zip(right).map(|(a,b)|a*b).sum::<f64>();
    if !value.is_finite(){return Err("E_NUMERIC: mechanical dot overflow".into());}Ok(value)
}
fn held(value:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<u64>{
    let amount=crate::native_program::value_bytes(value,budget.max_bytes,0)?;
    budget.charge(amount/16+1,cancel)?;Ok(amount)
}
fn copy(value:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{let amount=held(value,budget,cancel)?;budget.reserve(amount)?;Ok(value.clone())}
pub(crate) fn clock_projection(start:&Value,end:&Value)->Result<(f64,f64)>{cycle::clock_projection(start,end)}

pub fn execute(program:&Value,inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    budget.charge(1,cancel)?;
    if program["schema"]!="asterion.mechanics/1"||program["numericPolicy"]!="strict-reference-v1"{return Err("E_TYPE: actual owned mechanical integration program".into());}
    let baseline=budget.live_bytes;
    let result=(||->Result<Value>{match program["operation"].as_str(){
        Some("constrained-step")=>affine_impact::solve(program,inputs,budget,cancel),
        Some("constrained-step-stage")=>if optional(inputs,"discoverContactImpact").is_some(){
            // The two free-flight cells are one bounded atomic stage; never
            // publish a partial discovered event or reuse another frontier.
            let solution=affine_impact::solve(program,inputs,budget,cancel)?;
            budget.reserve(1024)?;
            Ok(json!({"state":"completed","frontier":null,"solution":solution}))
        }else{integration::stage(program,inputs,budget,cancel)},
        Some("periodic-cycle")=>cycle::solve(program,inputs,budget,cancel),
        Some("periodic-cycle-stage")=>cycle::stage(program,inputs,budget,cancel),
        Some("observe-spatial-events")=>spatial_events::observe(program,inputs,budget,cancel),
        Some("observe-planar-force-window")=>force_window::observe(program,inputs,budget,cancel),
        Some("observe-planar-feedback-curve")=>force_window::observe_feedback(program,inputs,budget,cancel),
        Some("observe-path")=>{
            let count=inputs["previous"]["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual retained observation path extent")?.len();
            let previous=vector(&inputs["previous"]["coordinates"],count,budget)?;let previous_velocity=vector(&inputs["previous"]["velocity"],count,budget)?;
            let current=vector(&inputs["current"]["coordinates"],count,budget)?;let current_velocity=vector(&inputs["current"]["velocity"],count,budget)?;
            Ok(json!({"observations":observation::step(program,inputs,&previous,&previous_velocity,&current,&current_velocity,budget,cancel)?}))
        },
        Some("expression-gradient")=>{
            let source=inputs["coordinates"].as_array().ok_or("E_TYPE: actual expression coordinates")?;budget.charge(source.len()as u64,cancel)?;
            let coordinates=vector(&inputs["coordinates"],source.len(),budget)?;
            let velocity=inputs.get("velocity").map(|v|vector(v,source.len(),budget)).transpose()?.unwrap_or_default();
            let time=inputs.get("time").map(real).transpose()?;
            let(value,gradient)=expression::gradient(&inputs["expression"],expression::State{coordinates:&coordinates,velocity:&velocity,time},program,budget,cancel)?;
            budget.reserve(bytes(gradient.len(),64)?.checked_add(4096).ok_or("E_LIMIT: actual derivative output")?)?;Ok(json!({"value":value,"gradient":gradient}))
        },
        _=>Err("E_UNSUPPORTED: owned mechanical numerical operation".into()),
    }})();
    // All operation-local typed workspaces are dead. Account for the retained
    // actual JSON result, preserving work and the peak reached by every trial.
    budget.live_bytes=baseline;
    if let Ok(value)=&result{let amount=held(value,budget,cancel)?;budget.reserve(amount)?;}result
}
