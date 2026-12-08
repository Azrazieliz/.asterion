//! Scoped automatic event clock for a constant-velocity Cartesian segment.
//! The exact normal equation proposes a clock, not a contact witness. Both
//! finite geometry cells and the impulse are checked by the ordinary native
//! verifier before a split can become an actual visible timeline.
use super::{bytes,copy,cycle,integration,optional,real,size,Budget,Result,Value};
use num_bigint::{BigInt,Sign};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn dyadic_scaled(value:f64)->BigInt{
    let bits=value.to_bits();
    let exponent=((bits>>52)&2047) as usize;
    let mantissa=(bits&((1u64<<52)-1))|if exponent==0{0}else{1u64<<52};
    let magnitude=BigInt::from(mantissa)<<exponent.saturating_sub(1);
    if bits>>63==0{magnitude}else{-magnitude}
}
fn exact_div(numerator:BigInt,denominator:&BigInt)->Result<BigInt>{
    if denominator.sign()==Sign::NoSign||(&numerator%denominator).sign()!=Sign::NoSign{
        return Err("E_SCOPE: affine contact event has no admitted exact dyadic coefficient".into());
    }
    Ok(numerator/denominator)
}
fn exact_root(value:BigInt,b:&mut Budget,c:&AtomicBool)->Result<BigInt>{
    if value.sign()!=Sign::Plus{return Err("E_SCOPE: positive exact constant normal length required".into());}
    let target=value<<1074usize;
    let mut x=BigInt::from(1)<<usize::try_from((target.bits()+1)/2)?;
    loop{
        b.charge(2048,c)?;
        let next=(&x+&target/&x)>>1usize;
        if next>=x{
            if &x*&x!=target{return Err("E_SCOPE: rotating or irrational exact contact normal is not admitted by this event kernel".into());}
            return Ok(x);
        }
        x=next;
    }
}
fn along(expr:&Value,state:&Value,n:usize,limits:[usize;2],depth:usize,visited:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<(BigInt,BigInt)>{
    // Affine coefficients are held in units of 2^-1074; the actual authored
    // normal/displacement expression is analyzed without replacing its
    // authority, numerical evaluation, or whole-interval geometry proof.
    *visited=visited.checked_add(1).ok_or("E_LIMIT: automatic impact expression nodes")?;
    if depth>limits[0]||*visited>limits[1]{return Err("E_LIMIT: exact affine impact expression grant".into());}
    b.charge(320,c)?;
    b.reserve(4096)?;
    let zero=||BigInt::from(0);
    let one=BigInt::from(1)<<1074usize;
    let value=|input:&Value|->Result<BigInt>{Ok(dyadic_scaled(real(input)?))};
    if expr.is_number()||expr["op"]=="constant"{
        return Ok((value(if expr.is_number(){expr}else{&expr["value"]})?,zero()));
    }
    if expr["op"]=="coordinate"{
        let i=size(&expr["index"])?;
        if i>=n{return Err("E_BINDING: sourced impact equation coordinate extent".into());}
        return Ok((value(&state["coordinates"][i])?,value(&state["velocity"][i])?));
    }
    let op=expr["op"].as_str().ok_or("E_TYPE: actual affine contact equation")?;
    let args=expr["args"].as_array().filter(|v|!v.is_empty()&&v.len()<=limits[1]).ok_or("E_SHAPE: exact affine contact operands")?;
    let mut recurse=|arg:&Value,b:&mut Budget|along(arg,state,n,limits,depth+1,visited,b,c);
    let (a,u)=recurse(&args[0],b)?;
    let result=match op{
        "neg" if args.len()==1=>(-a,-u),
        "sqrt" if args.len()==1&&u.sign()==Sign::NoSign=>(exact_root(a,b,c)?,zero()),
        "sub" if args.len()==2=>{let (z,v)=recurse(&args[1],b)?;(a-z,u-v)},
        "div" if args.len()==2=>{
            let (z,v)=recurse(&args[1],b)?;
            if v.sign()!=Sign::NoSign{return Err("E_SCOPE: changing normal divisor in automatic affine impact".into());}
            (exact_div(a*&one,&z)?,exact_div(u*&one,&z)?)
        },
        "add"|"mul"=>{
            let (mut a,mut u)=(a,u);
            for arg in &args[1..]{
                let (z,v)=recurse(arg,b)?;
                if op=="add"{a+=z;u+=v;}else{
                    if u.sign()!=Sign::NoSign&&v.sign()!=Sign::NoSign{
                        return Err("E_SCOPE: nonlinear contact equation in automatic affine impact".into());
                    }
                    let slope=&a*v+u*&z;
                    a=exact_div(a*z,&one)?;u=exact_div(slope,&one)?;
                }
                if a.bits()>2304||u.bits()>2304{return Err("E_LIMIT: exact affine contact coefficient extent".into());}
            }
            (a,u)
        },
        _=>return Err("E_SCOPE: unsupported operation in an automatic affine contact cell".into()),
    };
    if result.0.bits()>2304||result.1.bits()>2304{return Err("E_LIMIT: exact affine contact coefficient extent".into());}
    Ok(result)
}
fn exact_interior_clock(start:&Value,end:&Value,gap:BigInt,rate:BigInt,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let start=cycle::rational(start)?;let end=cycle::rational(end)?;
    if gap.sign()==Sign::Minus{return Err("E_EVIDENCE: automatic contact search begins penetrated".into());}
    if rate.sign()!=Sign::Minus{return Ok(None);}
    if gap.sign()==Sign::NoSign{return Err("E_EVIDENCE: already-closing boundary contact needs its ordinary signed boundary impulse".into());}
    let speed=-rate;
    let mut z=BigInt::from(start.denominator)*&speed;
    let mut a=BigInt::from(start.numerator)*speed+gap*BigInt::from(start.denominator);
    use std::cmp::Ordering::*;
    match (&a*BigInt::from(end.denominator)).cmp(&(BigInt::from(end.numerator)*&z)){
        Less|Equal=>{},
        Greater=>return Ok(None),
    }
    let mut left=a.clone();let mut right=z.clone();
    while right.sign()!=Sign::NoSign{
        b.charge(512,c)?;
        let r=&left%&right;left=right;right=r;
    }
    a/= &left;z/=left;
    let numerator=a.to_string().parse::<i64>().map_err(|_|"E_CLOCK: discovered impact numerator exceeds signed exact source range")?;
    let denominator=z.to_string().parse::<u64>().map_err(|_|"E_CLOCK: discovered impact denominator exceeds exact source range")?;
    let value=json!({"numerator":numerator,"denominator":denominator});
    cycle::rational(&value)?;
    Ok(Some(value))
}
fn first_clock<'a,'b>(candidates:&'a [(Value,&'b Value)],b:&mut Budget,c:&AtomicBool)->Result<Option<(&'a Value,Vec<&'b Value>)>>{
    let mut selection:Option<(&Value,crate::operative::contracts::Rational)>=None;
    let mut active=Vec::new();active.try_reserve_exact(candidates.len())?;
    for (clock,request) in candidates{
        b.charge(64,c)?;
        let rational=cycle::rational(clock)?;
        let ordering=selection.map(|(_,old)|
            (i128::from(rational.numerator)*i128::from(old.denominator)).cmp(
                &(i128::from(old.numerator)*i128::from(rational.denominator))));
        use std::cmp::Ordering::*;
        match ordering{
            None|Some(Less)=>{selection=Some((clock,rational));active.clear();active.push(*request);},
            Some(Equal)=>active.push(*request),
            Some(Greater)=>{},
        }
    }
    Ok(selection.map(|(value,_)|(value,active)))
}

fn selected_law(law:&Value,active:&[&Value],single:bool,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if single{return copy(law,b,c);}
    b.reserve(bytes(active.len(),2048)?)?;
    if active.len()==1{
        return Ok(json!({"schema":"asterion.native-initial-frictionless-contact-impact/1","constraint":active[0]["constraint"],
            "restitution":active[0]["restitution"],"maximumMomentumResidualNewtonSeconds":law["maximumMomentumResidualNewtonSeconds"],
            "maximumNormalSpeedResidualMetresPerSecond":law["maximumNormalSpeedResidualMetresPerSecond"]}));
    }
    Ok(json!({"schema":"asterion.native-initial-frictionless-impact-manifold/1","contacts":active,
        "maximumMomentumResidualNewtonSeconds":law["maximumMomentumResidualNewtonSeconds"],
        "maximumNormalSpeedResidualMetresPerSecond":law["maximumNormalSpeedResidualMetresPerSecond"]}))
}
pub(super) fn solve(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let Some(law)=optional(inputs,"discoverContactImpact")else{
        let mut output=integration::step(program,inputs,b,c)?;output["segmentFrames"]=Value::Null;return Ok(output);
    };
    let coulomb=law["schema"]=="asterion.native-initial-coulomb-contact-impact/1";
    let single=coulomb||law["schema"]=="asterion.native-initial-frictionless-contact-impact/1";
    let multi=law["schema"]=="asterion.native-initial-frictionless-impact-manifold/1";
    if !(single||multi)||optional(inputs,"initialContactImpact").is_some()||optional(inputs,"contactImpactBoundary").is_some()||
        ["forceExpressions","potentialExpression","massMatrix","frontier"].iter().any(|key|optional(inputs,key).is_some())||
        inputs["controlReceipts"].as_array().is_some_and(|v|!v.is_empty())||real(&inputs["damping"])?!=0.||
        inputs["trajectory"]["interpolation"]!="cubic-hermite"||program["warmStart"]==true||
        program["continuous"].is_null()||program["collision"]["allowBoundSurfaceContact"]!=true{
        return Err("E_SCOPE: automatic affine impact needs an unforced nonrepeating unstaged cubic free-flight segment with no other control sources".into());
    }
    cycle::validate_step_clock(inputs)?;
    let clock=&inputs["clock"];
    if cycle::rational(&clock["start"])?.numerator<0{return Err("E_CLOCK: nonnegative automatic impact clock".into());}
    let requests=if single{std::slice::from_ref(law)}else{
        law["contacts"].as_array().filter(|v|(2..=8).contains(&v.len())).map(Vec::as_slice)
            .ok_or("E_SCOPE: at most eight enrolled contacts for automatic affine impact")?
    };
    let constraints=inputs["constraints"].as_array().filter(|v|v.len()==requests.len())
        .ok_or("E_SCOPE: exact enrolled rigid relation catalog for automatic affine impact")?;
    if law.as_object().is_none_or(|v|v.len()!=if single{5}else{4})||
        real(&law["maximumMomentumResidualNewtonSeconds"])?<=0.||real(&law["maximumNormalSpeedResidualMetresPerSecond"])?<=0.{
        return Err("E_BINDING: actual signed automatic impact law calibration".into());
    }
    let mut staged=Vec::new();let mut ids=std::collections::BTreeSet::new();
    b.reserve(bytes(requests.len(),512)?)?;
    for request in requests{
        b.charge(64,c)?;
        let id=request["constraint"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_BINDING: exact automatic impact relation identity")?;
        if !ids.insert(id)||!(0.0..=1.0).contains(&real(&request["restitution"])?)||
            (multi&&request.as_object().is_none_or(|v|v.len()!=2)){
            return Err("E_BINDING: unique automatic impact relation and actual material restitution".into());
        }
        let mut matched=constraints.iter().filter(|r|r["id"]==id);
        let bound=matched.next().ok_or("E_BINDING: actual signed affine contact relation")?;
        let coefficient=real(&bound["friction"]["coefficient"])?;
        if matched.next().is_some()||bound["kind"]!="nonnegative"||real(&bound["compliance"])?!=0.||
            (coulomb&&coefficient<=0.)||(!coulomb&&coefficient!=0.)||
            !super::friction::independently_admits_boundary(bound,&inputs["collisionGeometry"],b,c)?{
            return Err("E_SCOPE: affine event needs actual independently signed finite surface relations".into());
        }
        staged.push((request,&bound["expression"]));
    }
    let state=&inputs["state"];
    let n=state["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: affine impact start coordinate extent")?.len();
    let _=state["velocity"].as_array().filter(|v|v.len()==n).ok_or("E_SHAPE: affine impact velocity extent")?;
    let forces=inputs["forces"].as_array().filter(|v|v.len()==n).ok_or("E_SHAPE: affine impact source force extent")?;
    for value in forces{b.charge(4,c)?;if real(value)?!=0.{return Err("E_SCOPE: automatic affine impact has nonzero applied force".into());}}
    let limits=[size(&program["maximumExpressionDepth"])?.min(64),size(&program["maximumExpressionNodes"])?.min(16384)];
    let admitted_events=size(&program["continuous"]["maximumIntervals"])?;
    if admitted_events==0{return Err("E_LIMIT: admitted exact impact discovery event extent".into());}
    let mut state=copy(state,b,c)?;
    let mut cursor=copy(&clock["start"],b,c)?;
    let mut pending=copy(&Value::Null,b,c)?;
    let retained_values=|items:[&Value;3],b:&mut Budget|->Result<u64>{
        items.into_iter().try_fold(0u64,|total,value|{
            total.checked_add(super::held(value,b,c)?).ok_or_else(||"E_LIMIT: retained native affine discovery boundary state".into())
        })
    };
    let mut retained_boundary=retained_values([&state,&cursor,&pending],b)?;
    let mut frames=Vec::new();
    loop{
        let (result,next_boundary)=b.with_live_scope(|b|->Result<(Value,Option<(Value,Value)>)>{
            b.charge(128,c)?;
            let (time,remaining)=cycle::clock_projection(&cursor,&clock["end"])?;
            let mut interval=copy(inputs,b,c)?;
            interval.as_object_mut().ok_or("E_TYPE: actual affine event step")?.remove("discoverContactImpact");
            interval["state"]=copy(&state,b,c)?;
            interval["time"]=json!(time);interval["dt"]=json!(remaining);
            interval["clock"]["start"]=cursor.clone();
            let current_velocity=b.with_live_scope(|b|->Result<_>{
                let q=super::vector(&state["coordinates"],n,b)?;
                let v=super::vector(&state["velocity"],n,b)?;
                if pending.is_null(){return Ok(v);}
                let mut impulse_input=copy(&interval,b,c)?;
                impulse_input["initialContactImpact"]=copy(&pending,b,c)?;
                impulse_input["contactImpactBoundary"]=cursor.clone();
                let (after,_)=super::initial_impact::apply(&impulse_input,program,&q,&v,b,c)?
                    .ok_or("E_INVARIANT: admitted current boundary lost its actual frictionless or Coulomb impulse")?;
                Ok(after)
            })?;
            // The current signed law and postimpact velocity now each have a
            // real owning value. Re-evaluate every admitted relation from this
            // new state: an earlier event can create or eliminate a later one.
            b.reserve(bytes(n,96)?.checked_add(1024).ok_or("E_LIMIT: retained affine discovery postimpact state")?)?;
            if !pending.is_null(){
                interval["initialContactImpact"]=copy(&pending,b,c)?;
                interval["contactImpactBoundary"]=cursor.clone();
            }
            let preview=json!({"coordinates":state["coordinates"],"velocity":current_velocity});
            let mut candidates=Vec::new();candidates.try_reserve_exact(staged.len())?;
            for &(request,equation) in &staged{
                let boundary=b.with_live_scope(|b|->Result<_>{
                    b.reserve(bytes(48,1024)?)?;
                    let mut visited=0;
                    let (gap,rate)=along(equation,&preview,n,limits,0,&mut visited,b,c)?;
                    exact_interior_clock(&cursor,&clock["end"],gap,rate,b,c)
                })?;
                if let Some(boundary)=boundary{b.reserve(512)?;candidates.push((boundary,request));}
            }
            let next=first_clock(&candidates,b,c)?;
            if next.is_none()&&frames.is_empty(){
                let mut output=integration::step(program,&interval,b,c)?;output["segmentFrames"]=Value::Null;return Ok((output,None));
            }
            let mut next_law=Value::Null;
            if let Some((boundary,active))=next{
                if frames.len()>=admitted_events{return Err("E_LIMIT: aggregate authored affine contact event count".into());}
                if boundary==&clock["end"]{
                    return Err("E_EVIDENCE: automatic contact exactly at terminal time needs an authorized following step".into());
                }
                let (_,dt)=cycle::clock_projection(&cursor,boundary)?;
                interval["dt"]=json!(dt);
                interval["clock"]["end"]=copy(boundary,b,c)?;
                next_law=selected_law(law,&active,single,b,c)?;
            }
            let mut result=integration::step(program,&interval,b,c)?;
            let observed=&result["integration"]["initialContactImpact"];
            if result["converged"]!=true||
                (!pending.is_null()&&observed["actualPostImpactVelocity"]!=preview["velocity"])||
                result["state"]["velocity"].as_array().is_none_or(|v|v.len()!=n||
                    v.iter().zip(&current_velocity).any(|(j,x)|j.as_f64()!=Some(*x)))||
                result["constraintGeneralizedImpulse"].as_array().is_none_or(|v|v.len()!=n||v.iter().any(|j|j.as_f64()!=Some(0.))){
                return Err("E_EVIDENCE: no independently admitted impulse-free affine flight cell after the actual signed jump".into());
            }
            result["integration"]["affineDiscoveryOriginalWindow"]=copy(clock,b,c)?;
            if !pending.is_null(){result["integration"]["discoveredImpactClock"]=copy(&cursor,b,c)?;}
            if next_law.is_null(){return Ok((result,None));}
            let boundary=copy(&interval["clock"]["end"],b,c)?;
            result["integration"]["discoveredImpactSourceClock"]=copy(&interval["clock"],b,c)?;
            b.reserve(bytes(candidates.len(),1024)?)?;
            result["integration"]["affineCandidateContactClocks"]=json!(candidates.iter().map(|(clock,request)|
                json!({"clock":clock,"constraint":request["constraint"]})).collect::<Vec<_>>());
            Ok((result,Some((boundary,next_law))))
        })?;
        let result_bytes=super::held(&result,b,c)?;
        b.reserve(result_bytes.checked_add(128).ok_or("E_LIMIT: retained independently advanced flight cell")?)?;
        if let Some((next_clock,next_law))=next_boundary{
            let next_state=copy(&result["state"],b,c)?;
            let clock_and_law=super::held(&next_clock,b,c)?.checked_add(super::held(&next_law,b,c)?)
                .ok_or("E_LIMIT: actual next affine contact boundary grant")?;
            b.reserve(clock_and_law)?;
            let next_bytes=retained_values([&next_state,&next_clock,&next_law],b)?;
            state=next_state;cursor=next_clock;pending=next_law;
            b.release(retained_boundary);retained_boundary=next_bytes;
            frames.push(result);
        }else{
            if frames.is_empty(){return Ok(result);}
            // Preserve terminal state in the ordinary result shape used by
            // the continuation, plus every checked physical cell for render.
            let mut terminal=copy(&result,b,c)?;
            frames.push(result);terminal["segmentFrames"]=Value::Array(frames);
            return Ok(terminal);
        }
    }
}

#[cfg(test)]
mod source_fixtures{
    use super::*;
    #[test]
    fn exact_earliest_event_keeps_every_tied_original_and_no_later_contact(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<21,1<<24);
        let start=json!({"numerator":1,"denominator":4});
        let end=json!({"numerator":3,"denominator":2});
        let t=|gap:f64,rate:f64,b:&mut Budget|
            exact_interior_clock(&start,&end,dyadic_scaled(gap),dyadic_scaled(rate),b,&c).unwrap().unwrap();
        let late=json!({"constraint":"late"});let a=json!({"constraint":"first"});let z=json!({"constraint":"simultaneous"});
        let candidates=[(t(1.,-1.,&mut b),&late),(t(0.5,-2.,&mut b),&a),(t(0.25,-1.,&mut b),&z)];
        let (selected,law)=first_clock(&candidates,&mut b,&c).unwrap().unwrap();
        assert_eq!(*selected,json!({"numerator":1,"denominator":2}));
        assert_eq!(law,vec![&a,&z]);
    }
    #[test]
    fn newly_opened_contact_after_impulse_is_not_reused_from_an_old_clock_estimate(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<21,1<<24);
        let a=json!({"numerator":0,"denominator":1});let limit=json!({"numerator":2,"denominator":1});
        let floor=exact_interior_clock(&a,&limit,dyadic_scaled(1.),dyadic_scaled(-2.),&mut b,&c).unwrap().unwrap();
        let ceiling_before=exact_interior_clock(&a,&limit,dyadic_scaled(0.5),dyadic_scaled(2.),&mut b,&c).unwrap();
        assert!(ceiling_before.is_none());
        let ceiling_after=exact_interior_clock(&floor,&limit,dyadic_scaled(1.5),dyadic_scaled(-1.5),&mut b,&c).unwrap().unwrap();
        assert_eq!(ceiling_after,json!({"numerator":3,"denominator":2}));
        assert!(exact_interior_clock(&floor,&limit,dyadic_scaled(0.),dyadic_scaled(1.5),&mut b,&c).unwrap().is_none());
    }

}
