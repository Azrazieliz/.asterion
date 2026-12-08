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
pub(super) enum Progress{Unresolved,Yielded(Value),Seed(Vec<f64>,Value)}
fn checkpoint_scope(schedule:&Schedule<'_>,settings:&Value,start:&[f64],b:&mut Budget,c:&AtomicBool)->Result<String>{
    use sha2::{Digest,Sha256};
    let mut sha=Sha256::new();
    sha.update(b"asterion.periodic-multiple-shooting-scope/1");
    let mut absorb=|value:&Value,b:&mut Budget|->Result<()>{
        let available=b.max_bytes.saturating_sub(b.live_bytes);
        let (native,canonical)=crate::native_program::canonical_extent(value,available,0)?;
        let workspace=native.checked_mul(3).and_then(|v|v.checked_add(canonical.checked_mul(3)?))
            .and_then(|v|v.checked_add(1024)).ok_or("E_LIMIT: retained periodic boundary checkpoint input identity")?;
        b.reserve(workspace)?;
        let result=(||->Result<()>{
            b.charge(native.checked_add(canonical).ok_or("E_LIMIT: native periodic boundary checkpoint identity work")?,c)?;
            let exact=crate::operative::canonical(value)?;
            sha.update(u64::try_from(exact.len())?.to_be_bytes());sha.update(exact);Ok(())
        })();
        b.release(workspace);result
    };
    absorb(schedule.program,b)?;absorb(settings,b)?;
    absorb(&schedule.inputs["fixed"],b)?;absorb(&schedule.inputs["stateScale"],b)?;
    absorb(&schedule.inputs["forceScale"],b)?;
    for step in schedule.steps{absorb(step,b)?;}
    drop(absorb);
    b.charge(bytes(start.len(),8)?,c)?;
    for value in start{sha.update(value.to_bits().to_be_bytes());}
    b.reserve(128)?;Ok(format!("{:x}",sha.finalize()))
}
pub(super) fn try_close(schedule:&Schedule<'_>,settings:&Value,start:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<(Vec<f64>,Value)>>{
    match run(schedule,settings,start,None,false,b,c)?{
        Progress::Unresolved=>Ok(None),Progress::Seed(seed,receipt)=>Ok(Some((seed,receipt))),
        Progress::Yielded(_)=>Err("E_INVARIANT: an unstaged multiple-shooting attempt cannot yield".into()),
    }
}
pub(super) fn run(schedule:&Schedule<'_>,settings:&Value,start:&[f64],resume:Option<&Value>,staged:bool,
    b:&mut Budget,c:&AtomicBool)->Result<Progress>{
    let Some(raw)=super::super::optional(settings,"multipleShooting")else{return Ok(Progress::Unresolved);};
    let policy=policy(raw)?;
    if schedule.clocks.is_none()||schedule.steps.len()<2{
        if resume.is_some(){return Err("E_BINDING: a multiple-shooting frontier needs its original exact block clock".into());}
        return Ok(Progress::Unresolved);
    }
    let tolerance=real(&settings["residualTolerance"])?;
    if resume.is_none()&&globally_closed(schedule,start,tolerance,b,c)?{return Ok(Progress::Unresolved);}
    let scope=if staged{Some(checkpoint_scope(schedule,settings,start,b,c)?)}else{None};
    let base=b.live_bytes;
    let result=(||->Result<Progress>{
        let stride=start.len();
        let count=(policy.variables/stride).min(policy.blocks).min(schedule.steps.len());
        if count<2{
            if resume.is_some(){return Err("E_BINDING: a periodic boundary checkpoint no longer has its original block admission".into());}
            return Ok(Progress::Unresolved);
        }
        let total=count.checked_mul(stride).ok_or("E_LIMIT: actual independent periodic knot extent")?;
        let mut indices=Vec::new();indices.try_reserve_exact(count+1)?;
        for i in 0..=count{indices.push(i.checked_mul(schedule.steps.len()).ok_or("E_LIMIT: exact periodic block partition")?/count);}
        let blocks=Blocks{schedule,indices,stride};
        b.reserve(bytes(total,256)?.checked_add(bytes(policy.iterations,1024)?).ok_or("E_LIMIT: actual periodic boundary workspace")?)?;
        let mut knots=Vec::new();knots.try_reserve_exact(total)?;
        let mut trace=Vec::new();trace.try_reserve_exact(policy.iterations.checked_add(1).ok_or("E_LIMIT: retained periodic boundary history")?)?;
        if let Some(resume)=resume{
            if !staged||resume["schema"]!="asterion.native-periodic-boundary-frontier/1"||
                resume["sourceScope"].as_str()!=scope.as_deref()||resume["blockStepBoundaries"]!=json!(&blocks.indices){
                return Err("E_BINDING: actual multiple-shooting checkpoint belongs to a different source schedule or policy".into());
            }
            let state=resume["knotsBits"].as_array().filter(|v|v.len()==total).ok_or("E_SHAPE: actual journaled periodic knots")?;
            for value in state{b.charge(16,c)?;knots.push(super::exact_float(value)?);}
            let history=resume["trace"].as_array().filter(|v|!v.is_empty()&&v.len()<=policy.iterations)
                .ok_or("E_SCOPE: actual journaled periodic boundary iteration")?;
            for (i,entry) in history.iter().enumerate(){
                if size(&entry["iteration"])?!=i||real(&entry["maximumScaledBlockLinkResidual"])?<0.{
                    return Err("E_BINDING: actual multiple-shooting residual history is not ordered".into());
                }
                trace.push(super::copy(entry,b,c)?);
            }
            for (i,pin) in &schedule.fixed{
                if knots[*i].to_bits()!=pin.to_bits(){return Err("E_BINDING: native periodic boundary checkpoint changed a pinned gauge".into());}
            }
        }else{
            knots.extend_from_slice(start);
            for (i,pin) in &schedule.fixed{knots[*i]=*pin;}
            for block in 0..count-1{
                let live=b.live_bytes;
                let offset=block*stride;
                let next=blocks.integrate(block,&knots[offset..offset+stride],b,c)?;
                knots.extend(next);b.live_bytes=live;
            }
        }
        let variables=(0..total).filter(|i|!schedule.fixed.iter().any(|(fixed,_)|i==fixed)).collect::<Vec<_>>();
        let columns=variables.len();
        if columns==0{return Ok(Progress::Unresolved);}
        let degree=columns.checked_mul(columns).ok_or("E_LIMIT: actual periodic boundary normal matrix extent")?;
        let jac_size=columns.checked_mul(total).ok_or("E_LIMIT: exact periodic boundary residual Jacobian extent")?;
        let differences=real(&settings["differenceStep"])?;
        let pivot=real(&settings["pivotTolerance"])?;
        let from=trace.len();
        for iteration in from..=policy.iterations{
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
                Some(candidate)=>{
                    knots=candidate;
                    if staged{
                        b.reserve(bytes(knots.len(),96)?.checked_add(bytes(trace.len(),1024)?)
                            .and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: actual journaled multiple-shooting candidate")?)?;
                        return Ok(Progress::Yielded(json!({"schema":"asterion.native-periodic-boundary-frontier/1",
                            "sourceScope":scope,"blockStepBoundaries":blocks.indices,
                            "knotsBits":knots.iter().map(|value|format!("{:016x}",value.to_bits())).collect::<Vec<_>>(),
                            "trace":trace})));
                    }
                }
                None=>break,
            }
        }
        let residual=blocks.residual(&knots,b,c)?;
        let maximum=maximum(&residual);
        if maximum>tolerance||!globally_closed(schedule,&knots[..stride],tolerance,b,c)?{return Ok(Progress::Unresolved);}
        let answer=knots[..stride].to_vec();
        let receipt=json!({"state":"independent-periodic-boundary-seed-found","actualBlockStepBoundaries":blocks.indices,
            "maximumScaledBlockLinkResidual":maximum,"trace":trace,"replayUsesSingleActualTrajectory":true,
            "endpointBlending":false,"requiresIndependentContinuousReplay":true});
        Ok(Progress::Seed(answer,receipt))
    })();
    b.live_bytes=base;
    match result.as_ref(){
        Ok(Progress::Seed(seed,receipt))=>b.reserve(bytes(seed.capacity(),8)?.checked_add(super::held(receipt,b,c)?)
            .ok_or("E_LIMIT: actual periodic boundary accepted seed and receipt")?)?,
        Ok(Progress::Yielded(frontier))=>b.reserve(super::held(frontier,b,c)?)?,
        _=>{},
    }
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
        let Progress::Yielded(ref mut first)=run(&schedule,&settings,&[0.,0.],None,true,&mut b,&c)?else{
            return Err("fixture first real multiple shooting candidate should be resumable".into());
        };
        let mut wrong=first.clone();wrong["sourceScope"]=json!("another-boundary");
        assert!(run(&schedule,&settings,&[0.,0.],Some(&wrong),true,&mut b,&c).is_err());
        let mut resumed=None;
        for _ in 0..8{
            match run(&schedule,&settings,&[0.,0.],Some(&*first),true,&mut b,&c)?{
                Progress::Yielded(next)=>*first=next,
                Progress::Seed(candidate,report)=>{resumed=Some((candidate,report));break;},
                Progress::Unresolved=>return Err("fixture staged boundary lost its actual known solution".into()),
            }
        }
        let (candidate,report)=resumed.ok_or("fixture native multiple stepping did not finish in its own budget")?;
        assert_eq!(candidate.iter().map(|value|value.to_bits()).collect::<Vec<_>>(),
                   initial.iter().map(|value|value.to_bits()).collect::<Vec<_>>());
        assert_eq!(report["trace"],receipt["trace"]);
        Ok(())
    }
}
