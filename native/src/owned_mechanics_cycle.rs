//! Nonlinear periodic shooting against the actual coupled integration map.
//! A gauge helps locate a candidate; it never replaces the final seam check.
use super::{bytes,copy,dot,held,integration,real,size,vector,Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn eliminate(matrix:&mut[f64],right:&mut[f64],n:usize,tolerance:f64,b:&mut Budget,c:&AtomicBool)->Result<()>{
    for column in 0..n{b.charge(n.checked_mul(n).ok_or("E_LIMIT: periodic Newton elimination")? as u64,c)?;
        let mut pivot=column;for row in column+1..n{if matrix[row*n+column].abs()>matrix[pivot*n+column].abs(){pivot=row;}}
        let scale=matrix[pivot*n..(pivot+1)*n].iter().map(|value|value.abs()).fold(0.,f64::max);
        if scale==0.||matrix[pivot*n+column].abs()<=tolerance*scale{return Err("E_NUMERIC: periodic Jacobian is singular or ill-conditioned".into());}
        if pivot!=column{for item in 0..n{matrix.swap(column*n+item,pivot*n+item);}right.swap(column,pivot);}
        for row in column+1..n{let multiplier=matrix[row*n+column]/matrix[column*n+column];
            for item in column+1..n{let next=matrix[row*n+item]-multiplier*matrix[column*n+item];matrix[row*n+item]=next;if !next.is_finite(){return Err("E_NUMERIC: periodic Newton elimination overflow".into());}}
            matrix[row*n+column]=0.;let next=right[row]-multiplier*right[column];right[row]=next;if !next.is_finite(){return Err("E_NUMERIC: periodic right-hand side overflow".into());}
        }
    }
    for row in(0..n).rev(){b.charge((n-row)as u64,c)?;let mut value=right[row];for column in row+1..n{value-=matrix[row*n+column]*right[column];}right[row]=value/matrix[row*n+row];
        if !right[row].is_finite(){return Err("E_NUMERIC: periodic Newton solution overflow".into());}}Ok(())
}

struct Schedule<'a>{program:&'a Value,steps:&'a[Value],inputs:&'a Value,n:usize,scale:&'a[f64],fixed:Vec<(usize,f64)>,start_time:f64}
impl Schedule<'_>{
    fn integrate(&self,state:&[f64],retain:bool,b:&mut Budget,c:&AtomicBool)->Result<(Vec<f64>,Vec<Value>,bool)>{
        let baseline=b.live_bytes;
        let result=(||->Result<_>{
            b.reserve(bytes(state.len(),8)?.checked_add(if retain{bytes(self.steps.len(),std::mem::size_of::<Value>())?}else{0}).ok_or("E_LIMIT: periodic state/history admission")?)?;
            let mut current=state.to_vec();let mut history=Vec::new();if retain{history.try_reserve_exact(self.steps.len())?;}let mut time=self.start_time;let mut all_converged=true;
            for(sample,definition)in self.steps.iter().enumerate(){b.charge(1,c)?;let live=b.live_bytes;
                let(response,next)=(||->Result<_>{
                    let mut input=copy(definition,b,c)?;if !input.is_object(){return Err("E_TYPE: actual periodic step definition".into());}
                    let count=definition["constraints"].as_array().ok_or("E_TYPE: actual cycle constraints")?.len();
                    b.reserve(bytes(state.len().checked_add(count).ok_or("E_LIMIT: periodic state record")?,80)?.checked_add(8192).ok_or("E_LIMIT: periodic state input")?)?;
                    input["state"]=json!({"coordinates":&current[..self.n],"velocity":&current[self.n..],"multipliers":vec![0.;count]});
                    if let Some(declared)=input.get("time"){if real(declared)?!=time{return Err("E_CLOCK: actual cycle step is not contiguous with its preceding time".into());}}else{input["time"]=json!(time);}
                    if input.get("stateScale").is_none(){b.reserve(bytes(self.scale.len(),64)?.checked_add(1024).ok_or("E_LIMIT: periodic scales")?)?;input["stateScale"]=json!(self.scale);}
                    if input.get("forceScale").is_none(){if let Some(source)=self.inputs.get("forceScale"){input["forceScale"]=copy(source,b,c)?;}}
                    let dt=real(&input["dt"])?;let next=time+dt;if dt<=0.||!next.is_finite()||next<=time{return Err("E_CLOCK: representable increasing actual cycle time".into());}
                    let response=if retain{integration::step(self.program,&input,b,c)?}else{integration::trial(self.program,&input,b,c)?};
                    Ok((response,next))
                })()?;
                let coordinates=response["state"]["coordinates"].as_array().ok_or("E_INVARIANT: actual integrated coordinates")?;
                let velocity=response["state"]["velocity"].as_array().ok_or("E_INVARIANT: actual integrated velocity")?;
                if coordinates.len()!=self.n||velocity.len()!=self.n{return Err("E_INVARIANT: cycle changed its actual phase space".into());}
                for(index,value)in coordinates.iter().chain(velocity).enumerate(){b.charge(1,c)?;current[index]=real(value)?;}
                // A finite unresolved substep is still an actual candidate.
                // Shooting may explore its residual, while final acceptance
                // separately requires every retained coupled solve to close.
                if response["converged"]!=true{all_converged=false;}
                time=next;
                // Input and typed step scratch have been dropped. The actual
                // retained response is admitted before adding its stage index.
                b.live_bytes=live;
                if retain{let amount=held(&response,b,c)?;b.reserve(amount.checked_add(512).ok_or("E_LIMIT: retained periodic frame")?)?;let mut response=response;response["step"]=json!(sample);history.push(response);}else{drop(response);}
            }Ok((current,history,all_converged))
        })();
        b.live_bytes=baseline;
        if let Ok((state,history,_))=&result{b.reserve(bytes(state.capacity(),8)?.checked_add(bytes(history.capacity(),std::mem::size_of::<Value>())?).ok_or("E_LIMIT: periodic retained output")?)?;
            for frame in history{let amount=held(frame,b,c)?;b.reserve(amount)?;}}
        result
    }
    fn residual(&self,state:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        let before=b.live_bytes;
        let result=(||->Result<_>{let(returned,_,_)=self.integrate(state,false,b,c)?;b.reserve(bytes(state.len(),8)?)?;
            let mut error=Vec::new();error.try_reserve_exact(state.len())?;for((returned,initial),scale)in returned.iter().zip(state).zip(self.scale){b.charge(2,c)?;let value=(returned-initial)/scale;if !value.is_finite(){return Err("E_NUMERIC: actual cycle residual overflow".into());}error.push(value);}
            for(index,value)in &self.fixed{error[*index]=(state[*index]-value)/self.scale[*index];if !error[*index].is_finite(){return Err("E_NUMERIC: actual fixed phase-space residual".into());}}Ok(error)
        })();b.live_bytes=before;if let Ok(value)=&result{b.reserve(bytes(value.capacity(),8)?)?;}result
    }
}

pub(super) fn solve(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let rows=inputs["initial"]["coordinates"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: periodic native coordinates")?;
    let n=rows.len();let variables=n.checked_mul(2).ok_or("E_LIMIT: periodic phase space")?;b.charge(variables as u64,c)?;
    b.reserve(bytes(variables,8)?)?;let mut initial=Vec::new();initial.try_reserve_exact(variables)?;
    for key in ["coordinates","velocity"]{let source=inputs["initial"][key].as_array().filter(|rows|rows.len()==n).ok_or("E_TYPE: actual periodic phase-space extent")?;for item in source{initial.push(real(item)?);}}
    let steps=inputs["steps"].as_array().filter(|steps|!steps.is_empty()).ok_or("E_TYPE: actual complete cycle schedule")?;
    let settings=&program["shooting"];let tolerance=real(&settings["residualTolerance"])?;let difference=real(&settings["differenceStep"])?;
    let pivot=real(&settings["pivotTolerance"])?;let iterations=size(&settings["maximumIterations"])?;let searches=size(&settings["maximumLineSearch"])?;
    if tolerance<=0.||difference<=0.||pivot<=0.||pivot>=1.||iterations==0||searches==0{return Err("E_TYPE: explicit periodic solve policy".into());}
    let scale=vector(&inputs["stateScale"],variables,b)?;if scale.iter().any(|value|*value<=0.){return Err("E_TYPE: positive actual phase-space residual scales".into());}
    let fixed=inputs["fixed"].as_array().ok_or("E_TYPE: actual periodic gauges")?;b.reserve(bytes(fixed.len(),160)?)?;let mut fixed_values=Vec::new();fixed_values.try_reserve_exact(fixed.len())?;let mut unique=BTreeSet::new();
    for boundary in fixed{b.charge(1,c)?;let index=size(&boundary["index"])?;let value=real(&boundary["value"])?;if index>=variables||!unique.insert(index){return Err("E_TYPE: actual periodic boundary identity".into());}fixed_values.push((index,value));}
    let start_time=inputs.get("time").map(real).transpose()?.unwrap_or(0.);
    let schedule=Schedule{program,steps,inputs,n,scale:&scale,fixed:fixed_values,start_time};
    b.reserve(bytes(iterations,std::mem::size_of::<(usize,f64)>())?)?;let mut trace=Vec::new();trace.try_reserve_exact(iterations)?;
    let matrix_count=variables.checked_mul(variables).ok_or("E_LIMIT: periodic Jacobian extent")?;
    for iteration in 0..iterations{let before=b.live_bytes;
        let updated=(||->Result<Option<Vec<f64>>>{
            let error=schedule.residual(&initial,b,c)?;let maximum=error.iter().map(|value|value.abs()).fold(0.,f64::max);trace.push((iteration,maximum));if maximum<=tolerance{return Ok(None);}
            b.reserve(bytes(matrix_count,8)?)?;let mut jacobian=vec![0.;matrix_count];
            for column in 0..variables{b.charge(variables as u64,c)?;let temporary=b.live_bytes;
                let derivative=(||->Result<Vec<f64>>>{
                    let delta=difference*scale[column].max(initial[column].abs());if !delta.is_finite()||delta<=0.||initial[column]+delta==initial[column]||initial[column]-delta==initial[column]{return Err("E_NUMERIC: periodic difference step cannot resolve the actual state".into());}
                    b.reserve(bytes(variables,24)?)?;let mut high=initial.clone();let mut low=initial.clone();high[column]+=delta;low[column]-=delta;
                    if !high[column].is_finite()||!low[column].is_finite(){return Err("E_NUMERIC: periodic difference state overflow".into());}
                    let plus=schedule.residual(&high,b,c)?;let minus=schedule.residual(&low,b,c)?;let mut result=Vec::new();result.try_reserve_exact(variables)?;
                    for row in 0..variables{b.charge(2,c)?;let value=(plus[row]-minus[row])/(2.*delta);if !value.is_finite(){return Err("E_NUMERIC: actual periodic Jacobian entry".into());}result.push(value);}Ok(result)
                })()?;
                for(row,value)in derivative.iter().copied().enumerate(){jacobian[row*variables+column]=value;}drop(derivative);b.live_bytes=temporary;
            }
            b.reserve(bytes(variables,8)?)?;let mut change=error.iter().map(|value|-value).collect::<Vec<_>>();eliminate(&mut jacobian,&mut change,variables,pivot,b,c)?;
            b.charge(variables as u64,c)?;let previous=dot(&error,&error)?;let mut fraction=1.;
            for _ in 0..searches{b.charge(1,c)?;let temporary=b.live_bytes;
                let proposal=(||->Result<_>{b.reserve(bytes(variables,8)?)?;let proposal=initial.iter().zip(&change).map(|(value,change)|value+fraction*change).collect::<Vec<_>>();if proposal.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: periodic candidate state overflow".into());}
                    let candidate=schedule.residual(&proposal,b,c)?;b.charge(variables as u64,c)?;Ok((proposal,dot(&candidate,&candidate)?))})();
                b.live_bytes=temporary;let(proposal,error)=proposal?;if error<previous{b.reserve(bytes(proposal.capacity(),8)?)?;return Ok(Some(proposal));}drop(proposal);fraction*=0.5;
            }Ok(None)
        })()?;
        b.live_bytes=before;
        if let Some(value)=updated{let old=bytes(initial.capacity(),8)?;drop(initial);b.release(old);b.reserve(bytes(value.capacity(),8)?)?;initial=value;}else{break;}
    }
    let error=schedule.residual(&initial,b,c)?;let shooting_maximum=error.iter().map(|value|value.abs()).fold(0.,f64::max);
    let(final_state,history,steps_converged)=schedule.integrate(&initial,true,b,c)?;b.reserve(bytes(variables,8)?)?;
    let mut closure=Vec::new();closure.try_reserve_exact(variables)?;for((returned,initial),scale)in final_state.iter().zip(&initial).zip(&scale){b.charge(2,c)?;let value=(returned-initial)/scale;if !value.is_finite(){return Err("E_NUMERIC: actual full phase-space seam".into());}closure.push(value);}
    let maximum=closure.iter().map(|value|value.abs()).fold(0.,f64::max);let converged=steps_converged&&shooting_maximum<=tolerance&&maximum<=tolerance;
    b.reserve(bytes(variables,256)?.checked_add(bytes(trace.len(),1024)?).and_then(|v|v.checked_add(16384)).ok_or("E_LIMIT: actual periodic result")?)?;
    let force_complete=history.iter().all(|frame|frame["forceVerification"]["state"]=="converged");
    let continuous_state=if program.get("continuous").is_none(){"not-requested"}else if history.iter().all(|frame|frame["continuousVerification"]["state"]=="proved"){"proved"}
        else if history.iter().any(|frame|frame["continuousVerification"]["state"]=="violating"){"violating"}else{"unresolved"};
    Ok(json!({"initial":{"coordinates":&initial[..n],"velocity":&initial[n..]},"final":{"coordinates":&final_state[..n],"velocity":&final_state[n..]},
        "converged":converged,"maximumScaledClosureResidual":maximum,"scaledClosureResidual":closure,
        "maximumScaledShootingResidual":shooting_maximum,"scaledShootingResidual":error,
        "trace":trace.iter().map(|(iteration,maximum)|json!({"iteration":iteration,"maximumScaledShootingResidual":maximum})).collect::<Vec<_>>(),"frames":history,
        "method":"nonlinear-periodic-shooting","endpointBlending":false,"empiricalAcceptance":"pending",
        "forceVerification":{"state":if force_complete{"converged"}else{"unresolved"},"scope":"every-retained-actual-substep","integrationTruncationErrorBounded":false},
        "continuousVerification":{"schema":"asterion.mechanical-cycle-continuous-verification/1","state":continuous_state,
            "scope":"every-retained-actual-substep","certificateLocation":"frames/*/continuousVerification","empiricalAcceptance":"pending"}}))
}
