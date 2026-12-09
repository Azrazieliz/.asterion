//! One durable authored nonperiodic liquid window per renderer task stage.
//! The task runtime authenticates the frontier. The native equation digest
//! additionally prevents reusing a valid stage with a different source plan.
use super::*;

fn merge_conservation(mut before:Value,mut win:Value,step:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    for key in ["state","actualGrid","actualCellBedLevelsMetres","stationaryOriginalBaffleFaces",
        "independentlyRecountedLiquidCompartments","admittedOvertoppingCrests","wetOnly","closureRequired","materialIncidence","actualPrescribedMovingCrests","prescribedCrestKinematics"]{
        if before[key]!=win[key]{return Err("E_BINDING: resumed liquid topology or source profile changed".into());}
    }
    energy::merge(&mut before["mechanicalEnergy"],&win["mechanicalEnergy"])?;
    if !(before["independentMomentum"].is_null()&&win["independentMomentum"].is_null()){
        momentum::merge(&mut before["independentMomentum"],&win["independentMomentum"],b,c)?;
    }
    for key in ["observedVolumeAndTracerResidualCubicMetres","observedCompartmentVolumeAndTracerResidualCubicMetres"]{
        if before[key].is_null()&&win[key].is_null(){continue;}
        for i in 0..2{
            before[key][i]=json!(real(&before[key][i])?.max(real(&win[key][i])?));
        }
    }
    let sweep="maximumObservedMovingCrestSweepPerSubstepMetres";
    if !(before[sweep].is_null()&&win[sweep].is_null()){
        before[sweep]=json!(real(&before[sweep])?.max(real(&win[sweep])?));
    }
    let merge_interval=|old:&Value,new:&Value,absolute:bool|->Result<Value>{
        let read=|v:&Value|->Result<interval::Range>{
            let lo=real(&v[0])?;let hi=real(&v[1])?;
            if lo>hi||absolute&&lo<0.{return Err("E_BINDING: actual directed liquid diagnostic interval".into());}
            Ok(interval::Range::interval(lo,hi))
        };
        let range=read(old)?.add(read(new)?);
        if !range.defined{return Err("E_NUMERIC: aggregate native liquid reaction or crest transfer".into());}
        Ok(json!([if absolute{range.low.max(0.)}else{range.low},range.high]))
    };
    for key in ["stationaryBaffleReactionImpulsePerDensity","crestAndBedReactionImpulsePerDensity"]{
        if before[key].is_null()&&win[key].is_null(){continue;}
        for i in 0..2{
            b.charge(48,c)?;
            before[key][i]=merge_interval(&before[key][i],&win[key][i],false)?;
        }
    }
    if !(before["absoluteCrestTransferCubicMetres"].is_null()&&win["absoluteCrestTransferCubicMetres"].is_null()){
        for i in 0..2{for j in 0..2{
            b.charge(48,c)?;
            before["absoluteCrestTransferCubicMetres"][i][j]=merge_interval(
                &before["absoluteCrestTransferCubicMetres"][i][j],&win["absoluteCrestTransferCubicMetres"][i][j],true)?;
        }}
    }
    let end=win["exactSourceClock"][1].take();
    let old=before["exactSourceClock"].as_array_mut().filter(|v|v.len()==step+1)
        .ok_or("E_CLOCK: retained native liquid source intervals")?;
    if old.last()!=Some(&win["exactSourceClock"][0]){
        return Err("E_CLOCK: native liquid window cannot skip or duplicate an actual key".into());
    }
    old.push(super::super::copy(&end,b,c)?);
    let material=&mut before["dyeMaterialChannels"];let current=&mut win["dyeMaterialChannels"];
    if material.is_null()!=current.is_null(){return Err("E_BINDING: native liquid material channel presence changed".into());}
    if !current.is_null(){
        if material["schema"]!=current["schema"]||material["times"][step]!=current["times"][0]{
            return Err("E_CLOCK: actual native liquid material checkpoint clock".into());
        }
        material["times"].as_array_mut().filter(|v|v.len()==step+1)
            .ok_or("E_CLOCK: complete prior liquid material time extent")?.push(end);
        let rows=material["channels"].as_array_mut().ok_or("E_BINDING: previous liquid material channels")?;
        let next=current["channels"].as_array_mut().filter(|v|v.len()==rows.len()).ok_or("E_BINDING: unchanged native liquid material incidence")?;
        for (old,new) in rows.iter_mut().zip(next){
            b.charge(96,c)?;
            for key in ["component","material","property","interpolation"]{
                if old[key]!=new[key]{return Err("E_BINDING: original liquid material authority changed on resume".into());}
            }
            if old["values"][step]!=new["values"][0]{return Err("E_BINDING: liquid channel has a discontinuous restarted phase".into());}
            let tail=new["values"][1].take();
            old["values"].as_array_mut().filter(|v|v.len()==step+1).ok_or("E_BINDING: exact retained material trajectory extent")?.push(tail);
        }
    }
    let mut captured=win["frames"].take();
    let row=captured.as_array_mut().filter(|v|v.len()==1).ok_or("E_BINDING: actual single liquid source interval")?.pop()
        .ok_or("E_BINDING: actual verified liquid endpoint")?;
    before["frames"].as_array_mut().filter(|v|v.len()==step).ok_or("E_BINDING: exact prior liquid-state coverage")?.push(row);
    // Nonperiodic closure is diagnostic, compared to the original entry,
    // never to the latest resumed window's initial conditions.
    let baseline=array(&before["initialState"])?;
    let terminal=array(&before["frames"][step]["state"])?;
    if baseline.len()!=terminal.len(){return Err("E_BINDING: retained liquid field extent changed".into());}
    let fields=array(baseline.first().ok_or("E_BINDING: nonempty actual liquid field")?)?.len();
    if !(3..=4).contains(&fields){return Err("E_BINDING: actual native liquid channel arity".into());}
    let mut closure=vec![0f64;fields];
    for (a,z) in baseline.iter().zip(terminal){
        b.charge(96,c)?;
        for k in 0..fields{
            let delta=interval::Range::exact(real(&a[k])?).sub(interval::Range::exact(real(&z[k])?));
            if !delta.defined{return Err("E_NUMERIC: complete original native liquid displacement ledger".into());}
            closure[k]=closure[k].max(delta.low.abs().max(delta.high.abs()));
        }
    }
    before["observedClosureResidual"]=json!(closure);
    Ok(before)
}

pub(in crate::owned_mechanics) fn stage(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let source=&inputs["source"];
    let prior=&inputs["frontier"];
    let times=array(&source["times"])?;
    if source["periodic"]!=false||times.len()<2||times.len()>4097||cycle::rational(&times[0])?.numerator!=0||
        source["channel"]["maximumWarmCycles"].as_u64().unwrap_or(0)!=0||
        array(&source["channel"]["accelerationMetresPerSecondSquared"])?.len()+1!=times.len()||
        !source["channel"]["grid"].is_null()&&array(&source["channel"]["grid"]["accelerationAcrossMetresPerSecondSquared"])?.len()+1!=times.len(){
        return Err("E_SCOPE: original authored nonperiodic liquid clock and complete source forcing".into());
    }
    let plan=super::super::integration::journal_digest(program,source,b,c)?;
    let axes=if source["channel"]["grid"].is_null(){1}else{2};
    let (step,used)=if prior.is_null(){(0,0)}else{
        let step=size(&prior["sourceStep"])?;
        let used=size(&prior["verifiedSubsteps"])?;
        if prior["schema"]!="asterion.native-liquid-window-frontier/2"||prior["planDigest"]!=plan||
            !(1..times.len()-1).contains(&step)||used<step||prior["clock"]!=times[step]||
            prior["conservation"]["verifiedSubsteps"]!=prior["verifiedSubsteps"]||
            prior["conservation"]["publishedVerifiedSubsteps"]!=prior["verifiedSubsteps"]||
            prior["conservation"]["discardedWarmVerifiedSubsteps"]!=0||
            prior["conservation"]["exactSourceClock"].as_array().is_none_or(|v|v.as_slice()!=&times[..=step])||
            prior["conservation"]["frames"].as_array().is_none_or(|v|v.len()!=step)||
            prior["conservation"]["frames"][step-1]["time"]!=prior["clock"]{
            return Err("E_BINDING: stale or incomplete original native liquid checkpoint".into());
        }
        momentum::bind_receipt(&prior["conservation"]["independentMomentum"],&source["channel"],axes,used,b,c)?;
        energy::bind_receipt(&prior["conservation"]["mechanicalEnergy"],&source["channel"],&prior["conservation"]["actualCellBedLevelsMetres"],used,b,c)?;
        (step,used)
    };
    let bound=size(&program["fluid"]["maximumSubsteps"])?;
    let remaining=bound.checked_sub(used).filter(|v|*v>0).ok_or("E_LIMIT: original cumulative liquid substep grant")?;
    let mut solved=b.with_live_scope(|b|->Result<_>{
        let mut actual=super::super::copy(source,b,c)?;
        let mut actual_program=super::super::copy(program,b,c)?;
        b.reserve(4096)?;
        actual_program["fluid"]["maximumSubsteps"]=json!(remaining);
        actual["times"]=json!([times[step],times[step+1]]);
        actual["channel"]["accelerationMetresPerSecondSquared"]=json!([source["channel"]["accelerationMetresPerSecondSquared"][step]]);
        if !actual["channel"]["grid"].is_null(){
            actual["channel"]["grid"]["accelerationAcrossMetresPerSecondSquared"]=json!([source["channel"]["grid"]["accelerationAcrossMetresPerSecondSquared"][step]]);
        }
        crest::slice_for_stage(&mut actual,step)?;
        if step!=0{
            actual["channel"]["initialState"]=super::super::copy(&prior["conservation"]["frames"][step-1]["state"],b,c)?;
            actual["initial"]=super::super::copy(&prior["state"],b,c)?;
        }
        animate_window(&actual_program,&actual,Some(&source["channel"]["initialState"]),b,c)
    })?;
    let retained=super::super::held(&solved,b,c)?;b.reserve(retained)?;
    let win=solved["conservation"].take();
    let actual=size(&win["verifiedSubsteps"])?;
    let total=used.checked_add(actual).filter(|v|actual>0&&*v<=bound).ok_or("E_LIMIT: verified summed liquid substeps")?;
    let mut conservation=if step==0{win}else{
        merge_conservation(super::super::copy(&prior["conservation"],b,c)?,win,step,b,c)?
    };
    momentum::bind_receipt(&conservation["independentMomentum"],&source["channel"],axes,total,b,c)?;
    energy::bind_receipt(&conservation["mechanicalEnergy"],&source["channel"],&conservation["actualCellBedLevelsMetres"],total,b,c)?;
    conservation["verifiedSubsteps"]=json!(total);
    conservation["publishedVerifiedSubsteps"]=json!(total);
    conservation["sourceWindowsJournaled"]=json!(step+1);
    conservation["substepCheckpointGranularity"]=json!("atomic finite-volume interval between consecutive original source keys");
    let complete=step+2==times.len();
    let mut frontier=if complete{Value::Null}else{
        json!({"schema":"asterion.native-liquid-window-frontier/2","planDigest":plan,"sourceStep":step+1,
            "clock":times[step+1],"verifiedSubsteps":total})
    };
    let mut result=json!({"complete":complete,"frame":null,"frontier":null,"conservation":null});
    result["frame"]=solved["frames"].as_array_mut().filter(|v|v.len()==1).ok_or("E_BINDING: one actual observed liquid posing window")?
        .pop().ok_or("E_BINDING: missing actual verified liquid pose")?;
    if complete{result["conservation"]=conservation;}else{
        frontier["state"]=solved["state"].take();
        frontier["conservation"]=conservation;
        result["frontier"]=frontier;
    }
    Ok(result)
}

#[cfg(test)]
mod future_source_window_fixtures{
    use super::*;

    #[test]
    fn exact_nonperiodic_resume_retains_real_surface_dye_and_original_conservation(){
        let c=AtomicBool::new(false);
        let make_budget=||Budget::new(1<<26,1<<27);
        let times=[json!({"numerator":0,"denominator":1}),json!({"numerator":1,"denominator":32}),json!({"numerator":1,"denominator":16})];
        let positions=[[0.,0.25,0.],[1.,0.15625,0.],[0.,0.125,1.]];
        let bindings=(0..9).map(|i|json!({"kind":"component","id":"water","vertex":i/3,"axis":i%3,"frame":"world","unit":"m"})).collect::<Vec<_>>();
        let vertices=(0..3).map(|i|json!({"id":{"component":"water","vertex":i},"source":{"component":"water","vertex":i},
            "position":(0..3).map(|k|json!({"op":"coordinate","index":3*i+k})).collect::<Vec<_>>()})).collect::<Vec<_>>();
        let target=(0..3).map(|i|json!({"cell":i,"coordinate":3*i+1,"bedLevelMetres":0.})).collect::<Vec<_>>();
        let source=json!({"periodic":false,"trajectory":{"interpolation":"linear"},"times":times,"coordinates":9,
            "collidingNativeSurface":true,"bindings":bindings,
            "initial":{"coordinates":positions.into_iter().flatten().collect::<Vec<_>>(),"velocity":([0.;9]),"multipliers":[]},
            "collisionGeometry":{"schema":"asterion.mechanical-collision-geometry/1","positionUnit":"m","frame":"world",
                "sourceBindings":bindings,"vertices":vertices,
                "triangles":[{"id":{"component":"water","triangle":0},"source":{"component":"water","triangle":0},
                    "vertices":[0,1,2],"thickness":0.,"sourceMaterial":0}],"surfacePhysics":{"water":{"domain":"surface"}}},
            "channel":{"schema":"asterion.native-conserved-shallow-liquid-channel/1","boundary":"reflecting",
                "component":"water","verticalAxis":1,"initialState":[[0.25,0.,0.125],[0.15625,0.,0.05],[0.125,0.,0.]],
                "minimumDepthMetres":0.001,"cellLengthMetres":1.,"channelWidthMetres":1.,"gravityMetresPerSecondSquared":8.,
                "linearDragPerSecond":0.125,"courantLimit":0.3,"accelerationMetresPerSecondSquared":[0.,0.2],
                "maximumVolumeResidualCubicMetres":1e-8,"maximumTracerResidualCubicMetres":1e-8,
                "materialIncidence":{"schema":"asterion.native-liquid-material-incidence/1","maximumNeighbourCellSteps":1},
                "momentumVerification":{"schema":"asterion.native-shallow-liquid-momentum-policy/1",
                    "maximumMomentumResidualPerDensityPerSubstep":1e-9},
                "energyVerification":{"schema":"asterion.native-shallow-liquid-energy-policy/1",
                    "maximumAdvectionEnergyIncreasePerDensityPerSubstep":1e-7,"maximumCumulativeAdvectionEnergyIncreasePerDensity":1e-6},
                "maximumPeriodicDepthDifferenceMetres":1e-6,"maximumPeriodicDischargeDifference":1e-6,
                "maximumPeriodicDyeDifference":1e-6,"coordinateTargets":target,
                "dyeMaterialTargets":[{"cell":1,"material":0,"clearLinearRGB":[0.2,0.3,0.4],"fullLinearRGB":[0.6,0.15,0.05]}]}});
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"conserved-liquid-channel-stage",
            "fluid":{"maximumCells":8,"maximumSubsteps":32},
            "maximumExpressionNodes":128,"maximumExpressionDepth":8,
            "continuous":{"maximumIntervals":48,"maximumDepth":8,"minimumParameterWidth":0.003,"scaledTolerance":0.},
            "collision":{"maximumVertices":8,"maximumTriangles":4,"maximumPairs":16,"leafTriangles":4,
                "maximumCoverageCells":16,"maximumDepth":8,"maximumIntervals":48,"minimumParameterWidth":0.003}});
        let run=|input:&Value,cancel:&AtomicBool|super::super::super::execute(&program,input,&mut make_budget(),cancel);
        let first=run(&json!({"source":source,"frontier":null}),&c).unwrap();
        assert_eq!(first["complete"],false);
        assert!(first["conservation"].is_null());
        c.store(true,std::sync::atomic::Ordering::Relaxed);
        let restart=json!({"source":source,"frontier":first["frontier"]});
        assert!(run(&restart,&c).is_err());
        c.store(false,std::sync::atomic::Ordering::Relaxed);
        let mut miscounted=restart.clone();
        miscounted["frontier"]["conservation"]["independentMomentum"]["observedSubsteps"]=json!(0);
        assert!(run(&miscounted,&c).unwrap_err().to_string().contains("substep frontier"));
        let mut changed_bed=restart.clone();
        changed_bed["frontier"]["conservation"]["actualCellBedLevelsMetres"][0]=json!(-0.25);
        assert!(run(&changed_bed,&c).unwrap_err().to_string().contains("original cell levels"));
        let mut false_allowance=restart.clone();
        false_allowance["frontier"]["conservation"]["mechanicalEnergy"]["allowedPositiveAdvectionGainPerDensityPerSubstep"]=json!(1.);
        assert!(run(&false_allowance,&c).unwrap_err().to_string().contains("original liquid energy policy"));
        let final_stage=run(&restart,&c).unwrap();
        assert_eq!(final_stage["complete"],true);
        let whole=animate(&program,&source,&mut make_budget(),&c).unwrap();
        assert_eq!(first["frame"],whole["frames"][0]);
        assert_eq!(final_stage["frame"],whole["frames"][1]);
        assert_eq!(final_stage["conservation"]["dyeMaterialChannels"],whole["conservation"]["dyeMaterialChannels"]);
        assert_eq!(final_stage["conservation"]["verifiedSubsteps"],whole["conservation"]["verifiedSubsteps"]);
        assert_eq!(final_stage["conservation"]["materialIncidence"],whole["conservation"]["materialIncidence"]);
        assert_eq!(final_stage["conservation"]["materialIncidence"]["actualSourceMaterialFaces"][0]["actualSourceFaces"],1);
        assert_eq!(final_stage["conservation"]["mechanicalEnergy"]["observedSubsteps"],
            whole["conservation"]["mechanicalEnergy"]["observedSubsteps"]);
        assert!(final_stage["conservation"]["mechanicalEnergy"]["driveEnergyChangePerDensity"].is_array());
        let momentum=&final_stage["conservation"]["independentMomentum"];
        assert_eq!(momentum["observedSubsteps"],whole["conservation"]["independentMomentum"]["observedSubsteps"]);
        assert_eq!(momentum["observedSubsteps"],final_stage["conservation"]["verifiedSubsteps"]);
        assert!(real(&momentum["bodyDriveImpulsePerDensity"][0][0]).unwrap()>0.);
        let mut changed=restart;changed["source"]["channel"]["accelerationMetresPerSecondSquared"][1]=json!(0.4);
        assert!(run(&changed,&c).is_err());
    }
    #[test]
    fn durable_source_windows_accumulate_actual_crest_transfer_without_changing_original_topology(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<23);
        let t=|n|json!({"numerator":n,"denominator":1});
        let prior=json!({"state":"native-conserved-channel-dynamics","actualGrid":[2,2],
            "admittedOvertoppingCrests":1,"independentlyRecountedLiquidCompartments":1,
            "exactSourceClock":[t(0),t(1)],"initialState":[[1.,0.,0.,0.]],
            "frames":[{"time":t(1),"state":[[1.,0.,0.,0.]]}],
            "crestAndBedReactionImpulsePerDensity":[[1.,1.],[0.,0.]],
            "absoluteCrestTransferCubicMetres":[[[0.25,0.25],[0.125,0.125]],[[0.,0.],[0.,0.]]]});
        let next=json!({"state":"native-conserved-channel-dynamics","actualGrid":[2,2],
            "admittedOvertoppingCrests":1,"independentlyRecountedLiquidCompartments":1,
            "exactSourceClock":[t(1),t(2)],"frames":[{"time":t(2),"state":[[1.,0.,0.,0.]]}],
            "crestAndBedReactionImpulsePerDensity":[[2.,2.],[0.,0.]],
            "absoluteCrestTransferCubicMetres":[[[0.5,0.5],[0.125,0.125]],[[0.,0.],[0.,0.]]]});
        let ledger=merge_conservation(prior.clone(),next.clone(),1,&mut b,&c).unwrap();
        for (row,expected) in [(&ledger["absoluteCrestTransferCubicMetres"][0][0],0.75),
            (&ledger["absoluteCrestTransferCubicMetres"][0][1],0.25),(&ledger["crestAndBedReactionImpulsePerDensity"][0],3.)]{
            assert!(row[0].as_f64().unwrap()<=expected&&row[1].as_f64().unwrap()>=expected);
        }
        let mut changed=next;changed["admittedOvertoppingCrests"]=json!(2);
        assert!(merge_conservation(prior,changed,1,&mut b,&c).is_err());
    }

}
