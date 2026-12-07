//! Coupled same-state force integration and sparse XPBD projection. The
//! constitutive functions and their identities remain actual file-owned input.
use super::{bytes,expression,metric,real,size,vector,Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

struct Constraint<'a>{source:&'a Value,id:&'a str,alpha:f64,scale:f64,unilateral:bool}
#[derive(Clone,Copy)]struct Residual{value:f64,compliant:f64,scaled:f64,satisfied:bool,friction:Option<super::friction::Residual>}
struct Projection{coordinates:Vec<f64>,velocity:Vec<f64>,velocity_change:Vec<f64>,multipliers:Vec<f64>,friction:Vec<[f64;2]>,impulses:Vec<f64>,residuals:Vec<Residual>,trace:Vec<f64>,converged:bool}
impl Projection{
    fn bytes(&self)->Result<u64>{let numeric=self.coordinates.capacity().checked_add(self.velocity.capacity()).and_then(|v|v.checked_add(self.velocity_change.capacity())).and_then(|v|v.checked_add(self.multipliers.capacity())).and_then(|v|v.checked_add(self.impulses.capacity())).and_then(|v|v.checked_add(self.trace.capacity())).ok_or("E_LIMIT: retained physical projection extent")?;
        bytes(numeric,8)?.checked_add(bytes(self.residuals.capacity(),std::mem::size_of::<Residual>())?).and_then(|v|v.checked_add(bytes(self.friction.capacity(),16).ok()?)).ok_or_else(||"E_LIMIT: retained mechanical projection".into())}
}
fn sparse_bytes(values:&Vec<(usize,f64)>)->Result<u64>{bytes(values.capacity(),std::mem::size_of::<(usize,f64)>())}
fn project(inputs:&Value,program:&Value,constraints:&[Constraint<'_>],previous:&[f64],predicted:&[f64],metric:&metric::Metric,time:Option<f64>,dt:f64,b:&mut Budget,c:&AtomicBool)->Result<Projection>{
    let n=previous.len();let iterations=size(&program["maximumIterations"])?;let tolerance=real(&program["residualTolerance"])?;
    if iterations==0||tolerance<=0.{return Err("E_TYPE: actual constraint convergence policy".into());}
    b.reserve(bytes(n,32)?.checked_add(bytes(constraints.len(),24+std::mem::size_of::<Residual>())?).and_then(|v|v.checked_add(bytes(iterations,8).ok()?)).ok_or("E_LIMIT: physical projection admission")?)?;
    let mut coordinates=previous.iter().zip(predicted).map(|(q,v)|q+dt*v).collect::<Vec<_>>();let mut velocity=predicted.to_vec();let mut multipliers=vec![0.;constraints.len()];let mut friction=vec![[0.;2];constraints.len()];let mut impulses=vec![0.;n];
    let mut residuals=Vec::new();residuals.try_reserve_exact(constraints.len())?;let mut trace=Vec::new();trace.try_reserve_exact(iterations)?;
    if coordinates.iter().any(|q|!q.is_finite()){return Err("E_NUMERIC: actual unconstrained coordinate prediction".into());}
    let update=|coordinates:&mut[f64],velocity:&mut[f64],impulses:&mut[f64],gradient:&[(usize,f64)],direction:&[(usize,f64)],delta:f64,b:&mut Budget|->Result<()>{
        for(index,value)in direction{b.charge(4,c)?;coordinates[*index]+=value*delta;velocity[*index]=(coordinates[*index]-previous[*index])/dt;
            if !coordinates[*index].is_finite()||!velocity[*index].is_finite(){return Err("E_NUMERIC: actual constrained state update".into());}}
        for(index,value)in gradient{b.charge(2,c)?;impulses[*index]+=value*delta/dt;if !impulses[*index].is_finite(){return Err("E_NUMERIC: actual constraint impulse accumulation".into());}}Ok(())
    };
    if program["warmStart"]==true{
        let source=inputs["state"]["multipliers"].as_array().filter(|v|v.len()==constraints.len()).ok_or("E_TYPE: complete actual multiplier warm start")?;
        for(index,constraint)in constraints.iter().enumerate(){b.charge(1,c)?;let value=real(&source[index])?;if constraint.unilateral&&value<0.{return Err("E_TYPE: negative actual unilateral warm multiplier".into());}multipliers[index]=value;
            if value!=0.{let(_,gradient)=expression::position_gradient(&constraint.source["expression"],expression::State{coordinates:&coordinates,velocity:&velocity,time},1./dt,program,b,c)?;
                let(_,direction)=metric.direction(&gradient,b,c)?;update(&mut coordinates,&mut velocity,&mut impulses,&gradient,&direction,value,b)?;
                let held=sparse_bytes(&gradient)?.checked_add(sparse_bytes(&direction)?).ok_or("E_LIMIT: warm projection scratch")?;drop(gradient);drop(direction);b.release(held);}
        }
        if constraints.iter().any(|constraint|super::optional(constraint.source,"friction").is_some()){
            let source=inputs["state"]["frictionMultipliers"].as_array().filter(|v|v.len()==constraints.len()).ok_or("E_TYPE: complete actual tangential multiplier warm start")?;
            for(index,constraint)in constraints.iter().enumerate(){let Some(law)=super::optional(constraint.source,"friction")else{continue;};let row=source[index].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual tangent warm-start pair")?;
                friction[index]=[real(&row[0])?,real(&row[1])?];let expressions=law["expressions"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual tangent equations")?;
                for axis in 0..2{let(_,gradient)=expression::position_gradient(&expressions[axis],expression::State{coordinates:&coordinates,velocity:&velocity,time},1./dt,program,b,c)?;
                    let(_,direction)=metric.direction(&gradient,b,c)?;update(&mut coordinates,&mut velocity,&mut impulses,&gradient,&direction,friction[index][axis],b)?;
                    let held=sparse_bytes(&gradient)?.checked_add(sparse_bytes(&direction)?).ok_or("E_LIMIT: actual friction warm scratch")?;drop(gradient);drop(direction);b.release(held);}
            }
        }
    }
    let mut converged=false;
    for _ in 0..iterations{b.charge(1,c)?;
        for(index,constraint)in constraints.iter().enumerate(){
            let(value,gradient)=expression::position_gradient(&constraint.source["expression"],expression::State{coordinates:&coordinates,velocity:&velocity,time},1./dt,program,b,c)?;
            let(weight,direction)=metric.direction(&gradient,b,c)?;let denominator=weight+constraint.alpha;let desired=-value-constraint.alpha*multipliers[index];
            if !denominator.is_finite()||!desired.is_finite(){return Err("E_NUMERIC: actual compliant projection denominator or residual".into());}
            // A finite immovable violated equation is a real unclosed
            // candidate. Preserve its residual for the owned correction
            // mechanism; do not erase it by aborting numerical search.
            if denominator>0.{let proposed=multipliers[index]+desired/denominator;let next=if constraint.unilateral{proposed.max(0.)}else{proposed};let delta=next-multipliers[index];
                if !next.is_finite()||!delta.is_finite(){return Err("E_NUMERIC: actual constraint multiplier update".into());}multipliers[index]=next;update(&mut coordinates,&mut velocity,&mut impulses,&gradient,&direction,delta,b)?;}
            let held=sparse_bytes(&gradient)?.checked_add(sparse_bytes(&direction)?).ok_or("E_LIMIT: local constraint scratch")?;drop(gradient);drop(direction);b.release(held);
        }
        for(index,constraint)in constraints.iter().enumerate(){let Some(law)=super::optional(constraint.source,"friction")else{continue;};
            let actual=super::friction::project(law,constraint.source,multipliers[index],friction[index],expression::State{coordinates:&coordinates,velocity:&velocity,time},metric,dt,program,b,c)?;
            for axis in 0..2{update(&mut coordinates,&mut velocity,&mut impulses,&actual.gradients[axis],&actual.directions[axis],actual.delta[axis],b)?;}friction[index]=actual.multipliers;
            let held=actual.bytes()?;drop(actual);b.release(held);
        }
        residuals.clear();let mut maximum=0f64;
        for(index,constraint)in constraints.iter().enumerate(){let value=expression::scalar(&constraint.source["expression"],expression::State{coordinates:&coordinates,velocity:&velocity,time},program,b,c)?;
            let compliant=value+constraint.alpha*multipliers[index];let residual=if constraint.unilateral&&multipliers[index]==0.{compliant.min(0.).abs()}else{compliant.abs()};let scaled=residual/constraint.scale;
            if !compliant.is_finite()||!scaled.is_finite(){return Err("E_NUMERIC: actual compliant residual verification".into());}maximum=maximum.max(scaled);
            let tangent=super::optional(constraint.source,"friction").map(|law|super::friction::residual(law,constraint.source,multipliers[index],friction[index],expression::State{coordinates:&coordinates,velocity:&velocity,time},dt,program,b,c)).transpose()?;
            if let Some(tangent)=tangent{maximum=maximum.max(tangent.maximum);}
            residuals.push(Residual{value,compliant,scaled,satisfied:if constraint.unilateral{value>=0.}else{value==0.},friction:tangent});
        }
        trace.push(maximum);if maximum<=tolerance{converged=true;break;}
    }
    let mut velocity_change=Vec::new();velocity_change.try_reserve_exact(n)?;
    for (actual,prediction) in velocity.iter().zip(predicted){b.charge(1,c)?;let value=actual-prediction;if !value.is_finite(){return Err("E_NUMERIC: retained constraint velocity change".into());}velocity_change.push(value);}
    Ok(Projection{coordinates,velocity,velocity_change,multipliers,friction,impulses,residuals,trace,converged})
}
fn same_state_verification(inputs:&Value,program:&Value,state:expression::State<'_>,previous_velocity:&[f64],damping_factor:f64,dt:f64,impulses:&[f64],scale:&[f64],b:&mut Budget,c:&AtomicBool)->Result<(Vec<f64>,Vec<f64>,f64)>{
    let metric=metric::Metric::parse(inputs,state,program,b,c)?;let forces=metric::forces(inputs,state,program,b,c)?;b.reserve(bytes(state.velocity.len(),16)?)?;
    let acceleration=state.velocity.iter().zip(previous_velocity).map(|(v,old)|(v-damping_factor*old)/dt).collect::<Vec<_>>();let inertia=metric.momentum(&acceleration,b,c)?;
    let mut residual=Vec::new();residual.try_reserve_exact(forces.len())?;let mut maximum=0f64;
    for index in 0..forces.len(){b.charge(8,c)?;let value=inertia[index]+metric.inertial[index]-forces[index]-impulses[index]/dt;
        if !value.is_finite(){return Err("E_NUMERIC: actual discrete force-balance verification".into());}
        if !metric.fixed(index){maximum=maximum.max(value.abs()/scale[index]);}residual.push(value);
    }
    Ok((forces,residual,maximum))
}
pub(super) fn step(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{integrate(program,inputs,b,c,true)}
pub(super) fn trial(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{integrate(program,inputs,b,c,false)}
fn integrate(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool,verify_continuous:bool)->Result<Value>{
    b.charge(1,c)?;let rows=inputs["state"]["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual mechanical coordinate state")?;let n=rows.len();
    if inputs.get("clock").is_some(){b.charge(32,c)?;super::cycle::validate_step_clock(inputs)?;}
    b.charge((n as u64).checked_mul(8).ok_or("E_LIMIT: mechanical state work")?,c)?;
    let previous=vector(&inputs["state"]["coordinates"],n,b)?;let old_velocity=vector(&inputs["state"]["velocity"],n,b)?;
    let units=inputs["coordinateUnits"].as_array().filter(|v|v.len()==n&&v.iter().all(|u|u.as_str().is_some_and(|s|!s.is_empty()))).ok_or("E_TYPE: actual generalized coordinate units")?;
    let dt=real(&inputs["dt"])?;let damping=real(&inputs["damping"])?;if dt<=0.||damping<0.||!(dt*dt).is_finite()||dt*dt==0.||!(damping*dt).is_finite(){return Err("E_TYPE: representable actual mechanical time/damping policy".into());}
    let damping_factor=libm::exp(-damping*dt);let start_time=inputs.get("time").map(real).transpose()?;let time=start_time.map(|t|t+dt);if time.is_some_and(|t|!t.is_finite()){return Err("E_CLOCK: mechanical end time overflow".into());}
    let source=inputs["constraints"].as_array().ok_or("E_TYPE: actual coupled constraints")?;b.reserve(bytes(source.len(),std::mem::size_of::<Constraint<'_>>()+128)?)?;
    let mut constraints=Vec::new();constraints.try_reserve_exact(source.len())?;let mut identities=BTreeSet::new();
    for constraint in source{b.charge(1,c)?;let id=constraint["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual constraint identity")?;if !identities.insert(id){return Err("E_TYPE: duplicate actual constraint identity".into());}
        let unilateral=match constraint["kind"].as_str(){Some("equal")=>false,Some("nonnegative")=>true,_=>return Err("E_TYPE: actual constraint relation".into())};
        let compliance=real(&constraint["compliance"])?;let scale=real(&constraint["residualScale"])?;let alpha=compliance/(dt*dt);if compliance<0.||scale<=0.||!alpha.is_finite(){return Err("E_TYPE: actual compliance and residual units".into());}
        constraints.push(Constraint{source:constraint,id,alpha,scale,unilateral});
    }
    let dependent=super::optional(inputs,"forceExpressions").is_some()||super::optional(inputs,"potentialExpression").is_some()||super::optional(inputs,"massMatrix").is_some();
    let policy=&program["forceSolve"];let iterations=if dependent{size(&policy["maximumIterations"])?}else{1};let tolerance=if dependent{real(&policy["residualTolerance"])?}else{real(&program["residualTolerance"])?};
    let relaxation=if dependent{real(&policy["relaxation"])?}else{1.};if iterations==0||tolerance<=0.||relaxation<=0.||relaxation>1.{return Err("E_TYPE: actual coupled force convergence policy".into());}
    let state_scale=if let Some(source)=inputs.get("stateScale"){vector(source,n.checked_mul(2).ok_or("E_LIMIT: phase-space scale extent")?,b)?}else{if dependent{return Err("E_TYPE: state-dependent dynamics requires actual phase-space scales".into());}b.reserve(bytes(n,16)?)?;vec![1.;n*2]};
    let force_scale=if let Some(source)=inputs.get("forceScale"){vector(source,n,b)?}else{if dependent{return Err("E_TYPE: state-dependent dynamics requires actual generalized force scales".into());}b.reserve(bytes(n,8)?)?;vec![1.;n]};
    if state_scale.iter().chain(&force_scale).any(|s|*s<=0.){return Err("E_TYPE: positive declared physical residual scales".into());}
    b.reserve(bytes(n,16)?.checked_add(bytes(iterations,128)?).ok_or("E_LIMIT: coupled force state admission")?)?;let mut guess=previous.clone();let mut guess_velocity=old_velocity.clone();let mut force_trace=Vec::new();force_trace.try_reserve_exact(iterations)?;
    let mut selected:Option<Projection>=None;let mut force_residual=Vec::new();let mut evaluated_forces=Vec::new();let mut force_maximum=f64::INFINITY;let mut state_maximum=f64::INFINITY;
    for iteration in 0..iterations{
        let start=b.live_bytes;
        let (projection,forces,residual,maximum,change)=(||->Result<_>{
            let context=expression::State{coordinates:&guess,velocity:&guess_velocity,time};let kinetic=metric::Metric::parse(inputs,context,program,b,c)?;let source_forces=metric::forces(inputs,context,program,b,c)?;
            b.reserve(bytes(n,16)?)?;let effective=source_forces.iter().zip(&kinetic.inertial).map(|(f,inertial)|f-inertial).collect::<Vec<_>>();let acceleration=kinetic.inverse(&effective,b,c)?;
            let predicted=old_velocity.iter().zip(&acceleration).map(|(v,a)|damping_factor*v+dt*a).collect::<Vec<_>>();
            if predicted.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual coupled velocity prediction".into());}
            let projection=project(inputs,program,&constraints,&previous,&predicted,&kinetic,time,dt,b,c)?;
            let mut change=0f64;for index in 0..n{b.charge(4,c)?;change=change.max((projection.coordinates[index]-guess[index]).abs()/state_scale[index]).max((projection.velocity[index]-guess_velocity[index]).abs()/state_scale[n+index]);}
            let(forces,residual,maximum)=same_state_verification(inputs,program,expression::State{coordinates:&projection.coordinates,velocity:&projection.velocity,time},&old_velocity,damping_factor,dt,&projection.impulses,&force_scale,b,c)?;
            Ok((projection,forces,residual,maximum,change))
        })()?;
        // All trial metrics/tapes are dead. Only this concrete candidate and
        // its measured residual vectors remain live; peak/work are preserved.
        let retained=projection.bytes()?.checked_add(bytes(forces.capacity().checked_add(residual.capacity()).ok_or("E_LIMIT: physical verification extent")?,8)?).ok_or("E_LIMIT: retained physical candidate")?;
        b.live_bytes=start;b.reserve(retained)?;
        if let Some(old)=selected.take(){let old_bytes=old.bytes()?;drop(old);b.release(old_bytes);}let old_bytes=bytes(evaluated_forces.capacity().checked_add(force_residual.capacity()).ok_or("E_LIMIT: prior force state")?,8)?;drop(evaluated_forces);drop(force_residual);b.release(old_bytes);
        force_maximum=maximum;state_maximum=change;force_trace.push((iteration,maximum,change));
        let ready=projection.converged&&maximum<=tolerance&&(!dependent||super::optional(inputs,"massMatrix").is_none()||change<=tolerance);
        for index in 0..n{b.charge(4,c)?;guess[index]+=relaxation*(projection.coordinates[index]-guess[index]);guess_velocity[index]+=relaxation*(projection.velocity[index]-guess_velocity[index]);}
        selected=Some(projection);evaluated_forces=forces;force_residual=residual;if ready{break;}
    }
    let selected=selected.ok_or("E_INVARIANT: actual coupled physical candidate is absent")?;let force_converged=force_maximum<=tolerance&&(!dependent||super::optional(inputs,"massMatrix").is_none()||state_maximum<=tolerance);
    let output_bytes=bytes(n,1024)?.checked_add(bytes(source.len(),4096)?).and_then(|v|v.checked_add(bytes(iterations.checked_add(selected.trace.len())?,2048).ok()?)).and_then(|v|v.checked_add(32768)).ok_or("E_LIMIT: actual mechanical output projection")?;b.reserve(output_bytes)?;
    for constraint in &constraints{b.reserve(u64::try_from(constraint.id.len())?.checked_mul(4).ok_or("E_LIMIT: actual constraint label extent")?)?;}
    for unit in units{b.charge(1,c)?;b.reserve(u64::try_from(unit.as_str().ok_or("E_TYPE: actual coordinate unit")?.len())?.checked_mul(2).ok_or("E_LIMIT: coordinate unit projection")?)?;}
    let continuous=if verify_continuous{super::continuous::verify(program,inputs,&previous,&old_velocity,&selected.coordinates,&selected.velocity,b,c)?}
        else{b.reserve(2048)?;json!({"schema":"asterion.mechanical-continuous-verification/1","state":"trial-not-certified","scope":"numerical-shooting-trial-only"})};
    let continuous_converged=!verify_continuous||program.get("continuous").is_none()||continuous["state"]=="proved";
    let source_clock=inputs.get("clock").map(|value|super::copy(value,b,c)).transpose()?;
    let observations=if verify_continuous{super::observation::step(program,inputs,&previous,&old_velocity,&selected.coordinates,&selected.velocity,b,c)?}else{Value::Null};
    let residuals=constraints.iter().zip(&selected.residuals).enumerate().map(|(index,(constraint,residual))|json!({"id":constraint.id,"value":residual.value,"compliantResidual":residual.compliant,"scaledResidual":residual.scaled,"multiplier":selected.multipliers[index],"geometricallySatisfied":residual.satisfied,
        "friction":residual.friction.map(|value|json!({"multipliers":value.multiplier,"coneRadius":value.radius,"stationarity":value.stationarity,"complementarity":value.complementarity,"coneViolation":value.cone_violation,"maximumScaledResidual":value.maximum,"basisResidual":value.basis_residual,"basisScope":"actual-corrected-state"}))})).collect::<Vec<_>>();
    Ok(json!({"state":{"coordinates":selected.coordinates,"velocity":selected.velocity,"multipliers":selected.multipliers,"frictionMultipliers":selected.friction},"coordinateUnits":units,
        "converged":selected.converged&&force_converged&&continuous_converged,"residuals":residuals,"trace":selected.trace.iter().enumerate().map(|(iteration,maximum)|json!({"iteration":iteration,"maximumScaledResidual":maximum})).collect::<Vec<_>>(),
        "constraintVelocityChange":selected.velocity_change,"constraintGeneralizedImpulse":selected.impulses,
        "forceVerification":{"state":if force_converged{"converged"}else{"unresolved"},"evaluatedForces":evaluated_forces,"discreteBalanceResidual":force_residual,"maximumScaledResidual":force_maximum,"maximumScaledStateChange":state_maximum,
            "trace":force_trace.iter().map(|(iteration,force,state)|json!({"iteration":iteration,"maximumScaledForceResidual":force,"maximumScaledStateChange":state})).collect::<Vec<_>>(),"time":time,"residualScale":force_scale,"integrationTruncationErrorBounded":false},
        "continuousVerification":continuous,
        "integration":{"method":"same-state-force-and-sparse-compliant-position-projection","dt":dt,"startTime":start_time,"endTime":time,"sourceClock":source_clock,
            "observations":observations,
            "clockProjection":"explicit-binary64-start-and-dt; exact-source-clock-retained","forceOwnership":"actual-file-owned-expression-at-common-state","expressionOwnership":"file-owned-native-construction","empiricalAcceptance":"pending"}}))
}
