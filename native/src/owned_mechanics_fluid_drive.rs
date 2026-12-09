//! Signed one-way forcing from retargeted K06 laws to a fixed fluid domain.
//! Force is converted to uniform horizontal acceleration via an explicit
//! effective mass. No solid reaction or spatially distributed load is inferred.
use super::*;

pub(super) fn resolve(program:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<(Value,Value)>>{
    let raw=&input["clippedForceWindows"];
    if raw.is_null(){return Ok(None);}
    let windows=array(raw)?;
    if windows.is_empty(){return Ok(None);}
    let config=&input["channel"];
    // Do not publish a force receipt for an unobserved reaction on the
    // fluid. The existing independent operators validate their complete
    // signed parameters again against the actual admitted cell domain.
    if config["momentumVerification"].is_null()||config["energyVerification"].is_null(){
        return Err("E_EVIDENCE: clipped liquid force needs independent momentum and energy observations".into());
    }
    let times=array(&input["times"])?;
    if windows.len()+1!=times.len(){return Err("E_CLOCK: complete clipped-force liquid schedule".into());}
    let policy=&program["fluid"]["clippedForcePolicy"];
    if policy["schema"]!="asterion.native-liquid-clipped-constant-force/1"{
        return Err("E_SCOPE: liquid has no signed clipped-force conversion authority".into());
    }
    let routes=array(&policy["routes"])?;
    let bindings=array(&input["bindings"])?;
    if routes.is_empty(){return Err("E_SCOPE: nonempty signed liquid force routes".into());}
    let vertical=size(&config["verticalAxis"])?;
    if vertical>=3{return Err("E_BINDING: liquid vertical axis".into());}
    let across=!config["grid"].is_null();
    let mut horizontal=(0..3).filter(|axis|*axis!=vertical);
    let primary=horizontal.next().ok_or("E_BINDING: first liquid horizontal axis")?;
    let secondary=horizontal.next().ok_or("E_BINDING: second liquid horizontal axis")?;
    let mut indexed=std::collections::BTreeMap::new();
    b.reserve(bytes(routes.len(),256)?)?;
    for route in routes{
        b.charge(96,c)?;
        let source=&route["source"];
        let ns=label(&source["namespace"],b,c)?;
        let revision=label(&source["revision"],b,c)?;
        let object=label(&source["object"],b,c)?;
        let driver=label(&route["driver"],b,c)?;
        let coordinate=size(&route["coordinate"])?;
        let bind=bindings.get(coordinate).ok_or("E_BINDING: liquid driver receiver coordinate")?;
        let axis=size(&bind["axis"])?;
        let lane=if axis==primary{0}else if across&&axis==secondary{1}else{
            return Err("E_SCOPE: clipped liquid drive must act on an admitted horizontal axis".into());
        };
        let mass=real(&route["effectiveMassKg"])?;
        let cap=real(&route["maximumAbsoluteForceNewtons"])?;
        if bind["kind"]!="component"||bind["id"]!=config["component"]||
            bind["frame"]!="world"||bind["unit"]!="m"||mass<=0.||cap<=0.||
            indexed.insert((ns,revision,object,driver,coordinate),(lane,mass,cap)).is_some(){
            return Err("E_BINDING: unique signed native-world liquid force route with positive mass and limit".into());
        }
    }
    let along=array(&config["accelerationMetresPerSecondSquared"])?;
    let transverse=if across{Some(array(&config["grid"]["accelerationAcrossMetresPerSecondSquared"])?)}else{None};
    if along.len()!=windows.len()||transverse.is_some_and(|v|v.len()!=windows.len()){
        return Err("E_CLOCK: base liquid acceleration has one value per signed interval".into());
    }
    let mut resolved=super::super::copy(config,b,c)?;
    b.reserve(bytes(windows.len(),768)?)?;
    let mut receipts=Vec::with_capacity(windows.len());
    for (i,window) in windows.iter().enumerate(){
        b.charge(96,c)?;
        let clock=&window["clock"];
        cycle::clock_projection(&times[i],&times[i+1])?;
        if clock["units"]!="s"||clock["start"]!=times[i]||clock["end"]!=times[i+1]{
            return Err("E_CLOCK: clipped liquid force does not cover its exact original interval".into());
        }
        let forces=array(&window["forces"])?;
        if forces.len()!=routes.len(){return Err("E_SCOPE: every actual liquid force and every signed route must be accounted for".into());}
        let (effective,observed)=b.with_live_scope(|b|->Result<_>{
            b.reserve(bytes(forces.len(),1280)?)?;
            let mut observed=std::collections::BTreeMap::new();
            for force in forces{
                b.charge(96,c)?;
                let source=&force["source"];
                let key=(label(&source["namespace"],b,c)?,label(&source["revision"],b,c)?,
                    label(&source["object"],b,c)?,label(&force["driver"],b,c)?,size(&force["coordinate"])?);
                let &(lane,mass,cap)=indexed.get(&key).ok_or("E_BINDING: unadmitted pinned K06 force or coordinate in liquid")?;
                if force["forceUnit"]!="N"{return Err("E_BINDING: liquid force conversion requires native newtons".into());}
                let expression=&force["expression"];
                if expression["op"]!="constant"||expression.as_object().is_none_or(|v|v.len()!=2){
                    return Err("E_SCOPE: liquid drive must be constant over the entire interval, not sampled from a state/time law".into());
                }
                let newtons=real(&expression["value"])?;
                let acceleration=newtons/mass;
                if newtons.abs()>cap||!acceleration.is_finite()||
                    observed.insert(key,(lane,newtons,mass,acceleration)).is_some(){
                    return Err("E_RANGE: bounded and unique actual K06 liquid force contribution".into());
                }
            }
            if !window["observers"].is_null(){
                let mut drivers=std::collections::BTreeSet::new();
                for &(ns,revision,object,driver,_) in observed.keys(){
                    b.charge(32,c)?;b.reserve(128)?;drivers.insert((ns,revision,object,driver));
                }
                for control in array(&window["observers"])?{
                    b.charge(24,c)?;
                    for field in array(&control["fields"])?{
                        b.charge(48,c)?;
                        let source=&field["source"];
                        let key=(label(&source["namespace"],b,c)?,label(&source["revision"],b,c)?,
                            label(&source["object"],b,c)?,label(&field["id"],b,c)?);
                        if !drivers.remove(&key){
                            return Err("E_BINDING: duplicate or unadmitted clipped liquid observer".into());
                        }
                    }
                }
            }
            // Sum in signed-key order so changing equivalent selection order
            // cannot change the numerical trajectory or reproducibility.
            let mut effective=[real(&along[i])?,transverse.map(|v|real(&v[i])).transpose()?.unwrap_or(0.)];
            let mut receipt=Vec::with_capacity(observed.len());
            for ((namespace,revision,object,driver,coordinate),(lane,n,m,a)) in observed{
                b.charge(48,c)?;
                effective[lane]+=a;
                if !effective[lane].is_finite(){return Err("E_NUMERIC: aggregate K06 liquid acceleration".into());}
                for label in [namespace,revision,object,driver]{b.reserve(label.len() as u64)?;}
                receipt.push(json!({"source":{"namespace":namespace,"revision":revision,"object":object},
                    "driver":driver,"coordinate":coordinate,"forceNewtons":n,"effectiveMassKg":m,
                    "worldAxis":if lane==0{primary}else{secondary},"accelerationMetresPerSecondSquared":a}));
            }
            Ok((effective,receipt))
        })?;
        let observed=Value::Array(observed);
        let retained=super::super::held(&observed,b,c)?;b.reserve(retained)?;
        resolved["accelerationMetresPerSecondSquared"][i]=json!(effective[0]);
        if across{resolved["grid"]["accelerationAcrossMetresPerSecondSquared"][i]=json!(effective[1]);}
        receipts.push(json!({"start":times[i],"end":times[i+1],"sources":observed,
            "effectiveAlongAcrossAcceleration":effective}));
    }
    Ok(Some((resolved,Value::Array(receipts))))
}

fn label<'a>(value:&'a Value,b:&mut Budget,c:&AtomicBool)->Result<&'a str>{
    let s=value.as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual pinned liquid force identity")?;
    b.charge(1+s.len() as u64,c)?;
    Ok(s)
}
