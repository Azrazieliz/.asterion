//! An owned time-discretized periodic boundary fallback. Every block
//! walks the existing coupled integrator from an independent knot;
//! continuity equations, the physical seam and pinned gauges are
//! distinct. Finite-difference probes do not become accepted frames.
use super::{bytes,dot,eliminate,json,real,size,Budget,Result,Schedule,Value};
use std::sync::atomic::AtomicBool;

struct Policy{blocks:usize,variables:usize,iterations:usize,search:usize,damping:f64}
fn policy(raw:&Value)->Result<Policy>{
    if raw["schema"]!="asterion.native-multiple-shooting-policy/1"||raw.as_object().is_none_or(|v|v.len()!=6){
        return Err("E_TYPE: actual bounded periodic boundary solver authority".into());
    }
    let blocks=size(&raw["maximumBlocks"])?;let variables=size(&raw["maximumVariables"])?;
    let iterations=size(&raw["maximumIterations"])?;let search=size(&raw["maximumLineSearch"])?;
    let damping=real(&raw["regularization"])?;
    if blocks<2||variables<2||iterations==0||search==0||damping<=0.{
        return Err("E_TYPE: positive real periodic boundary work and regularization grant".into());
    }
    Ok(Policy{blocks,variables,iterations,search,damping})
}
pub(super) fn allowed(settings:&Value)->Result<bool>{
    let Some(raw)=super::super::optional(settings,"multipleShooting")else{return Ok(false);};
    policy(raw).map(|_|true)
}
struct Blocks<'a,'b>{schedule:&'a Schedule<'b>,indices:Vec<usize>,stride:usize}
impl Blocks<'_,'_>{
    fn integrate(&self,block:usize,from:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        let live=b.live_bytes;
        let result=(||->Result<_>{
            let begin=self.indices[block];let end=self.indices[block+1];
            let clocks=self.schedule.clocks.as_ref().ok_or("E_CLOCK: exact periodic boundary block clocks")?;
            b.reserve(bytes(from.len(),16)?)?;
            let mut state=from.to_vec();
            for step in begin..end{
                let base=b.live_bytes;
                let sample=(||->Result<()>{
                    let(result,_)=self.schedule.single(step,&state,clocks[step].0,false,b,c)?;
                    let coordinates=result["state"]["coordinates"].as_array().filter(|v|v.len()==self.schedule.n)
                        .ok_or("E_INVARIANT: actual block coordinate extent")?;
                    let velocity=result["state"]["velocity"].as_array().filter(|v|v.len()==self.schedule.n)
                        .ok_or("E_INVARIANT: actual block velocity extent")?;
                    for (dst,src) in state.iter_mut().zip(coordinates.iter().chain(velocity)){
                        b.charge(4,c)?;*dst=real(src)?;
                    }
                    Ok(())
                })();
                b.live_bytes=base;sample?;
            }
            Ok(state)
        })();
        b.live_bytes=live;
        if let Ok(value)=&result{b.reserve(bytes(value.capacity(),8)?)?;}
        result
    }
    fn residual(&self,knots:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        let blocks=self.indices.len()-1;
        b.reserve(bytes(knots.len(),8)?)?;
        let mut residual=Vec::new();residual.try_reserve_exact(knots.len())?;
        for block in 0..blocks{
            let here=block*self.stride;let next=((block+1)%blocks)*self.stride;
            let live=b.live_bytes;
            let last=self.integrate(block,&knots[here..here+self.stride],b,c)?;
            for k in 0..self.stride{
                b.charge(4,c)?;
                let winding=if block==blocks-1{self.schedule.windings.get(&k).map_or(0.,|winding|winding.target())}else{0.};
                let error=(last[k]-knots[next+k]-winding)/self.schedule.scale[k];
                if !error.is_finite(){return Err("E_NUMERIC: actual per-block periodic continuity error".into());}
                residual.push(error);
            }
            drop(last);b.live_bytes=live;
        }
        Ok(residual)
    }
}
fn maximum(values:&[f64])->f64{values.iter().map(|value|value.abs()).fold(0.,f64::max)}
fn globally_closed(schedule:&Schedule<'_>,state:&[f64],tolerance:f64,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let live=b.live_bytes;
    let result=(||->Result<_>{
        let (end,_,converged)=schedule.integrate(state,false,b,c)?;
        let mut actual=0f64;
        for (i,(a,z)) in state.iter().zip(end).enumerate(){
            b.charge(8,c)?;
            let turn=schedule.windings.get(&i).map_or(0.,|winding|winding.target());
            let residual=(z-a-turn)/schedule.scale[i];
            if !residual.is_finite(){return Err("E_NUMERIC: actual replay closure residual".into());}
            actual=actual.max(residual.abs());
        }
        let gauges=schedule.fixed.iter().all(|(i,value)|(state[*i]-value).abs()/schedule.scale[*i]<=tolerance);
        Ok(converged&&gauges&&actual<=tolerance)
    })();
    b.live_bytes=live;result
}
pub(super) fn try_close(schedule:&Schedule<'_>,settings:&Value,start:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<(Vec<f64>,Value)>>{
    let Some(raw)=super::super::optional(settings,"multipleShooting")else{return Ok(None);};
    let policy=policy(raw)?;
    if schedule.clocks.is_none()||schedule.steps.len()<2{return Ok(None);}
    let tolerance=real(&settings["residualTolerance"])?;
    if globally_closed(schedule,start,tolerance,b,c)?{return Ok(None);}
    let base=b.live_bytes;
    let result=(||->Result<Option<(Vec<f64>,Value)>>{
        let stride=start.len();
        let count=(policy.variables/stride).min(policy.blocks).min(schedule.steps.len());
        if count<2{return Ok(None);}
        let total=count.checked_mul(stride).ok_or("E_LIMIT: actual independent periodic knot extent")?;
        let mut indices=Vec::new();indices.try_reserve_exact(count+1)?;
        for i in 0..=count{indices.push(i.checked_mul(schedule.steps.len()).ok_or("E_LIMIT: exact periodic block partition")?/count);}
        let blocks=Blocks{schedule,indices,stride};
        b.reserve(bytes(total,256)?.checked_add(bytes(policy.iterations,1024)?).ok_or("E_LIMIT: actual periodic boundary workspace")?)?;
        let mut knots=Vec::new();knots.try_reserve_exact(total)?;
        knots.extend_from_slice(start);
        for (i,pin) in &schedule.fixed{knots[*i]=*pin;}
        for block in 0..count-1{
            let live=b.live_bytes;
            let offset=block*stride;
            let next=blocks.integrate(block,&knots[offset..offset+stride],b,c)?;
            knots.extend(next);b.live_bytes=live;
        }
        let variables=(0..total).filter(|i|!schedule.fixed.iter().any(|(fixed,_)|i==fixed)).collect::<Vec<_>>();
        let columns=variables.len();
        if columns==0{return Ok(None);}
        let degree=columns.checked_mul(columns).ok_or("E_LIMIT: actual periodic boundary normal matrix extent")?;
        let jac_size=columns.checked_mul(total).ok_or("E_LIMIT: exact periodic boundary residual Jacobian extent")?;
        let differences=real(&settings["differenceStep"])?;
        let pivot=real(&settings["pivotTolerance"])?;
        let mut trace=Vec::new();
        for iteration in 0..=policy.iterations{
            let live=b.live_bytes;
            let next=(||->Result<Option<Vec<f64>>>{
                let residual=blocks.residual(&knots,b,c)?;
                let maximum=maximum(&residual);
                b.reserve(1024)?;trace.push(json!({"iteration":iteration,"maximumScaledBlockLinkResidual":maximum}));
                if maximum<=tolerance||iteration==policy.iterations{return Ok(None);}
                b.reserve(bytes(jac_size.checked_add(degree).ok_or("E_LIMIT: actual bounded block Newton matrices")?,8)?
                    .checked_add(bytes(columns+stride,256)?).ok_or("E_LIMIT: actual simultaneous block solve workspace")?)?;
                let mut jacobian=vec![0.;jac_size];
                for (j,&column) in variables.iter().enumerate(){
                    let stage=b.live_bytes;
                    let block=column/stride;let d=column%stride;
                    let original=&knots[block*stride..(block+1)*stride];
                    let delta=differences*(original[d].abs()/schedule.scale[d]).max(1.);
                    let physical=delta*schedule.scale[d];
                    if !delta.is_finite()||delta<=0.||!physical.is_finite()||original[d]+physical==original[d]||original[d]-physical==original[d]{
                        return Err("E_NUMERIC: actual block boundary probe must distinguish neighboring states".into());
                    }
                    b.reserve(bytes(stride,24)?)?;let mut hi=original.to_vec();let mut lo=original.to_vec();
                    hi[d]+=physical;lo[d]-=physical;
                    let plus=blocks.integrate(block,&hi,b,c)?;let minus=blocks.integrate(block,&lo,b,c)?;
                    for k in 0..stride{
                        b.charge(8,c)?;
                        let difference=(plus[k]-minus[k])/(2.*delta*schedule.scale[k]);
                        if !difference.is_finite(){return Err("E_NUMERIC: actual block response Jacobian overflow".into());}
                        jacobian[j*total+block*stride+k]=difference;
                    }
                    jacobian[j*total+((block+count-1)%count)*stride+d]-=1.;
                    drop((hi,lo,plus,minus));b.live_bytes=stage;
                }
                let mut matrix=vec![0.;degree];let mut rhs=vec![0.;columns];
                for i in 0..columns{
                    b.charge(u64::try_from(total)?,c)?;
                    let xi=&jacobian[i*total..(i+1)*total];rhs[i]=-dot(xi,&residual)?;
                    for j in i..columns{
                        b.charge(u64::try_from(total)?,c)?;
                        let value=dot(xi,&jacobian[j*total..(j+1)*total])?;
                        matrix[i*columns+j]=value;matrix[j*columns+i]=value;
                    }
                    matrix[i*columns+i]+=policy.damping;
                }
                if let Err(error)=eliminate(&mut matrix,&mut rhs,columns,pivot,b,c){
                    if error.to_string().starts_with("E_NUMERIC: periodic Jacobian is singular"){return Ok(None);}
                    return Err(error);
                }
                let before=dot(&residual,&residual)?;let mut fraction=1.;
                for _ in 0..policy.search{
                    let stage=b.live_bytes;
                    b.reserve(bytes(total,16)?)?;
                    let mut candidate=knots.clone();
                    for (&column,&change) in variables.iter().zip(&rhs){
                        b.charge(8,c)?;candidate[column]+=fraction*change*schedule.scale[column%stride];
                    }
                    if candidate.iter().all(|value|value.is_finite()){
                        let next=blocks.residual(&candidate,b,c)?;
                        b.charge(u64::try_from(total)?,c)?;
                        if dot(&next,&next)?<before{
                            drop(next);b.live_bytes=stage;b.reserve(bytes(candidate.capacity(),8)?)?;
                            return Ok(Some(candidate));
                        }
                    }
                    drop(candidate);b.live_bytes=stage;fraction*=0.5;
                }
                Ok(None)
            })();
            b.live_bytes=live;
            match next?{
                Some(candidate)=>{knots=candidate;}
                None=>break,
            }
        }
        let residual=blocks.residual(&knots,b,c)?;
        let maximum=maximum(&residual);
        if maximum>tolerance||!globally_closed(schedule,&knots[..stride],tolerance,b,c)?{return Ok(None);}
        let answer=knots[..stride].to_vec();
        let receipt=json!({"state":"independent-periodic-boundary-seed-found","actualBlockStepBoundaries":blocks.indices,
            "maximumScaledBlockLinkResidual":maximum,"trace":trace,"replayUsesSingleActualTrajectory":true,
            "endpointBlending":false,"requiresIndependentContinuousReplay":true});
        Ok(Some((answer,receipt)))
    })();
    b.live_bytes=base;
    if let Ok(Some((seed,receipt)))=&result{b.reserve(bytes(seed.capacity(),8)?.checked_add(super::held(receipt,b,c)?)
        .ok_or("E_LIMIT: actual periodic boundary accepted seed and receipt")?)?;}
    result
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn actual_discrete_boundary_fallback_solves_alternating_forced_blocks_without_endpoint_blending()->Result<()>{
        use super::super::rotation_seam::Windings;
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let policy=json!({"maximumExpressionNodes":64,"maximumExpressionDepth":8,"maximumIterations":8,
            "residualTolerance":1e-10,"warmStart":false});
        let time=|n|json!({"numerator":n,"denominator":1});
        let step=|i:usize,load:f64|json!({"time":i as f64,"dt":1.,"damping":std::f64::consts::LN_2,
            "forces":[load],"coordinateUnits":["m"],"constraints":[],"inverseMass":{"diagonal":[1.]},
            "clock":{"start":time(i),"end":time(i+1),"units":"s"}});
        let steps=[step(0,1.),step(1,-1.)];let input=json!({});
        let schedule=Schedule{program:&policy,steps:&steps,inputs:&input,n:1,scale:&[1.,1.],fixed:vec![(0,0.)],
            start_time:0.,clocks:Some(vec![(0.,1.),(1.,1.)]),windings:Windings::new()};
        let settings=json!({"residualTolerance":1e-8,"differenceStep":0.00001,"pivotTolerance":1e-12,
            "multipleShooting":{"schema":"asterion.native-multiple-shooting-policy/1","maximumBlocks":2,"maximumVariables":8,
                "maximumIterations":8,"maximumLineSearch":8,"regularization":1e-10}});
        let (initial,receipt)=try_close(&schedule,&settings,&[0.,0.],&mut b,&c)?.ok_or("fixture actual block solution")?;
        assert_eq!(initial[0],0.);
        assert!((initial[1]+2./3.).abs()<1e-8);
        assert!(globally_closed(&schedule,&initial,1e-8,&mut b,&c)?);
        assert_eq!(receipt["actualBlockStepBoundaries"],json!([0,1,2]));
        assert_eq!(receipt["endpointBlending"],false);
        Ok(())
    }
}
