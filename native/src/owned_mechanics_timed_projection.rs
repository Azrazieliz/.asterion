//! Exact signed-window admission for endpoint XPBD. The caller must supply
//! one actual retained solver clock cell; it must not straddle a handoff.
use super::{json,BTreeMap,Value,Budget,Result,AtomicBool};

pub(super) fn roster<'a>(program:&'a Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<BTreeMap<&'a str,bool>>>{
    let policy=&program["continuous"]["forceBalance"];
    if policy["requireFiniteLoadSupportWindows"]!=true{return Ok(None);}
    if policy["schema"]!="asterion.native-affine-manifold-force-balance-policy/1"{
        return Err("E_SCOPE: timed projection needs the independent native finite manifold observer".into());
    }
    let collision=&program["collision"];
    let rows=collision["contactLawWindows"].as_array().filter(|v|!v.is_empty())
        .ok_or("E_SCOPE: timed finite projection requires source-owned contact-law windows")?;
    if rows.iter().any(|row|row.get("startClock").is_none()||row.get("endClock").is_none()){
        return Err("E_CLOCK: generated finite contact steps need exact absolute signed clocks, never phase-relative windows".into());
    }
    let resolved=super::super::collision::contact_windows(collision,inputs,b,c)?;
    let mut roster=BTreeMap::new();
    for (id,phase) in resolved{
        b.charge(16,c)?;b.reserve(128)?;
        let admitted=match phase{
            None=>false,
            Some(range) if range==[0.,1.]=>true,
            Some(_)=>return Err("E_CLOCK: split this XPBD step at the exact authorized finite contact handoff before solving".into()),
        };
        roster.insert(id,admitted);
    }
    Ok(Some(roster))
}

use crate::operative::contracts::Rational;
use std::cmp::Ordering;

// Compare full source rationals before forming any local numerical clock.
// In particular an exact absolute key may lie at a nondyadic outer phase
// (e.g. t=1 in [0,3]); it still becomes an exact endpoint of both children.
fn exact_order(first:&Rational,second:&Rational)->Ordering{
    (i128::from(first.numerator)*i128::from(second.denominator))
        .cmp(&(i128::from(second.numerator)*i128::from(first.denominator)))
}

fn native_clock(first:Rational,second:Rational,b:&mut Budget,c:&AtomicBool)->Result<(f64,f64,Value)>{
    use super::super::interval::rational_clock_key;
    let [a,z]=[first,second].map(rational_clock_key);
    if !a.defined||!z.defined||a.low!=a.high||z.low!=z.high||a.low>=z.low{
        return Err("E_CLOCK: signed finite handoff child endpoints need exact distinct native binary64 keys".into());
    }
    let duration=crate::native_geometry::exact_affine_enclosure(&[-1.,1.],&[a.low,z.low],0.,b,c)?;
    if duration[0]!=duration[1]||duration[0]<=0.||a.low+duration[0]!=z.low{
        return Err("E_CLOCK: signed finite handoff child duration is not exact in the native interval".into());
    }
    b.reserve(1024)?;
    let clock=json!({"start":first,"end":second,"units":"s"});
    let (start,dt)=super::super::cycle::clock_projection(&clock["start"],&clock["end"])?;
    if start!=a.low||dt!=duration[0]{
        return Err("E_CLOCK: signed finite handoff differs from the native source-clock projection".into());
    }
    Ok((start,dt,clock))
}

/// The ordinary constrained-step entrypoint uses this adapter only under
/// a signed opt-in. Nothing is published unless every actual child solve is
/// independently verified and its full ordered frame can be retained.
pub(super) fn split(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let policy=&program["continuous"]["forceBalance"];
    let Some(grant)=super::super::optional(policy,"automaticFiniteContactSubdivision")else{return Ok(None);};
    if policy["requireFiniteLoadSupportWindows"]!=true||
        policy["schema"]!="asterion.native-affine-manifold-force-balance-policy/1"||
        grant.as_object().is_none_or(|fields|fields.len()!=1||!fields.contains_key("maximumSegments")){
        return Err("E_SCOPE: automatic finite subdivision needs a signed positive segment grant and finite force observer".into());
    }
    let maximum=super::super::size(&grant["maximumSegments"])?;
    if maximum==0||maximum>8193{return Err("E_LIMIT: actual finite subdivision segment grant".into());}
    let collision=&program["collision"];
    if collision["allowBoundSurfaceContact"]!=true{
        return Err("E_SCOPE: finite subdivision cannot supply authority absent a signed bound contact".into());
    }
    let rows=collision["contactLawWindows"].as_array().filter(|v|!v.is_empty()&&v.len()<=4096)
        .ok_or("E_SCOPE: bounded signed absolute finite contact windows")?;
    let clock=&inputs["clock"];
    if clock["units"]!="s"{return Err("E_CLOCK: automatic finite subdivision requires its exact source clock".into());}
    super::super::cycle::validate_step_clock(inputs)?;
    let rational=super::super::cycle::rational;
    let [first,last]=[rational(&clock["start"])?,rational(&clock["end"])?];
    let capacity=rows.len().checked_mul(2).and_then(|v|v.checked_add(2)).ok_or("E_LIMIT: signed finite contact clock cuts")?;
    let mut keys=Vec::new();
    b.reserve(super::super::bytes(capacity,64)?)?;
    keys.try_reserve_exact(capacity)?;
    keys.extend([first,last]);
    let mut names=super::BTreeSet::new();
    for row in rows{
        b.charge(32,c)?;
        let name=row["constraint"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: finite cut source constraint identity")?;
        if row.as_object().is_none_or(|v|v.len()!=3)||!names.insert(name){
            return Err("E_SCOPE: finite cuts are uniquely enrolled exact absolute contact clocks".into());
        }
        let [a,z]=[rational(&row["startClock"])?,rational(&row["endClock"])?];
        if exact_order(&a,&z)!=Ordering::Less{return Err("E_CLOCK: finite support enrollment must advance".into());}
        for key in [a,z]{
            if exact_order(&first,&key)==Ordering::Less&&exact_order(&key,&last)==Ordering::Less{
                keys.push(key);
            }
        }
    }
    b.charge(u64::try_from(keys.len())?.checked_mul(u64::from(usize::BITS)).ok_or("E_LIMIT: exact finite cut ordering")?,c)?;
    keys.sort_unstable_by(exact_order);
    keys.dedup();
    if keys.len()==2{return Ok(None);}
    if keys.len()-1>maximum{return Err("E_BUDGET: signed finite contact subdivision exceeds its segment grant".into());}
    if inputs["signedBallisticFlight"]==true{
        return Err("E_SCOPE: finite subdivision cannot reuse an independently admitted ballistic step".into());
    }
    for field in ["frontier","discoverContactImpact","initialContactImpact","contactImpactBoundary"]{
        if super::super::optional(inputs,field).is_some(){
            return Err("E_SCOPE: finite subdivision does not replay an existing frontier or combine with an impact/ballistic step".into());
        }
    }
    // Validate every exact numerical child key before doing this operation's
    // first physical projection. Approximate/indistinct child clocks fail.
    let mut clocks=Vec::new();
    b.reserve(super::super::bytes(keys.len(),128)?)?;
    clocks.try_reserve_exact(keys.len()-1)?;
    for pair in keys.windows(2){clocks.push(native_clock(pair[0],pair[1],b,c)?);}
    let count=inputs["constraints"].as_array().ok_or("E_TYPE: finite subdivision actual constraint roster")?.len();
    let mut frames=Vec::new();
    b.reserve(super::super::bytes(clocks.len(),64)?)?;
    frames.try_reserve_exact(clocks.len())?;
    for (time,dt,source_clock) in clocks{
        let frame=b.with_live_scope(|b|{
            let mut child=super::super::copy(inputs,b,c)?;
            if let Some(previous)=frames.last(){
                let previous:&Value=previous;
                child["state"]=super::super::copy(&previous["state"],b,c)?;
            }
            // XPBD multipliers are scaled by the containing time-step.
            // Do not feed stale outer-cell or earlier-child warm impulses
            // into a new duration or a different finite seat.
            b.reserve(super::super::bytes(count,256)?.checked_add(1024).ok_or("E_LIMIT: exact subdivision cold warm-state reset")?)?;
            child["state"]["multipliers"]=json!(vec![0.;count]);
            child["state"]["frictionMultipliers"]=json!(vec![[0.;2];count]);
            child["time"]=json!(time);child["dt"]=json!(dt);child["clock"]=source_clock;
            let frame=super::step(program,&child,b,c)?;
            if frame["converged"]!=true||frame["continuousVerification"]["state"]!="proved"
                ||frame["forceVerification"]["finiteContactProjection"]["state"]!="proved"{
                return Err("E_EVIDENCE: an actual independently checked finite contact child did not converge; no stitched path published".into());
            }
            Ok(frame)
        })?;
        b.reserve(super::super::held(&frame,b,c)?)?;
        frames.push(frame);
    }
    let mut terminal=super::super::copy(frames.last().ok_or("E_INVARIANT: nonempty exact finite subdivision")?,b,c)?;
    b.reserve(super::super::bytes(keys.len(),1024)?.checked_add(4096).ok_or("E_LIMIT: actual finite subdivision receipt")?)?;
    terminal["integration"]["finiteContactSubdivision"]=json!({"state":"proved","sourceClock":{
        "start":first,"end":last,"units":"s"},"exactKeys":keys,"segmentCount":frames.len(),
        "terminalFieldsScope":"last independently verified child; complete path and per-child impulses are in segmentFrames",
        "warmMultipliersResetPerChild":true,"coverageComplete":true});
    terminal["segmentFrames"]=Value::Array(frames);
    Ok(Some(terminal))
}
