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
        Less=>{},
        Greater=>return Ok(None),
        Equal=>return Err("E_EVIDENCE: automatic contact exactly at the terminal knot needs an authorized following step".into()),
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
pub(super) fn solve(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let Some(law)=optional(inputs,"discoverContactImpact")else{
        let mut output=integration::step(program,inputs,b,c)?;output["segmentFrames"]=Value::Null;return Ok(output);
    };
    if law["schema"]!="asterion.native-initial-frictionless-contact-impact/1"||
        optional(inputs,"initialContactImpact").is_some()||optional(inputs,"contactImpactBoundary").is_some()||
        ["forceExpressions","potentialExpression","massMatrix","frontier"].iter().any(|key|optional(inputs,key).is_some())||
        inputs["controlReceipts"].as_array().is_some_and(|v|!v.is_empty())||real(&inputs["damping"])?!=0.||
        inputs["trajectory"]["interpolation"]!="cubic-hermite"||program["warmStart"]==true||
        program["continuous"].is_null()||program["collision"]["allowBoundSurfaceContact"]!=true{
        return Err("E_SCOPE: automatic affine impact needs an unforced nonrepeating unstaged cubic free-flight segment with no other control sources".into());
    }
    cycle::validate_step_clock(inputs)?;
    let clock=&inputs["clock"];
    if cycle::rational(&clock["start"])?.numerator<0{return Err("E_CLOCK: nonnegative automatic impact clock".into());}
    let constraints=inputs["constraints"].as_array().filter(|v|v.len()==1).ok_or("E_SCOPE: exactly one enrolled rigid relation for automatic affine impact")?;
    let bound=&constraints[0];
    if bound["id"]!=law["constraint"]||bound["kind"]!="nonnegative"||real(&bound["compliance"])?!=0.||
        law.as_object().is_none_or(|v|v.len()!=5)||!(0.0..=1.0).contains(&real(&law["restitution"])?)
        ||real(&law["maximumMomentumResidualNewtonSeconds"])?<=0.||real(&law["maximumNormalSpeedResidualMetresPerSecond"])?<=0.{
        return Err("E_BINDING: unique actual signed automatic impact law and rigid relation".into());
    }
    if bound["friction"]["coefficient"]!=0.||
        !super::friction::independently_admits_boundary(bound,&inputs["collisionGeometry"],b,c)?{
        return Err("E_SCOPE: affine event needs the actual signed finite frictionless sheet binding".into());
    }
    let state=&inputs["state"];
    let n=state["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: affine impact start coordinate extent")?.len();
    let original_velocity=state["velocity"].as_array().filter(|v|v.len()==n).ok_or("E_SHAPE: affine impact velocity extent")?;
    let forces=inputs["forces"].as_array().filter(|v|v.len()==n).ok_or("E_SHAPE: affine impact source force extent")?;
    for value in forces{b.charge(4,c)?;if real(value)?!=0.{return Err("E_SCOPE: automatic affine impact has nonzero applied force".into());}}
    let boundary=b.with_live_scope(|b|->Result<_>{
        b.reserve(bytes(48,1024)?)?;
        let limits=[size(&program["maximumExpressionDepth"])?.min(64),size(&program["maximumExpressionNodes"])?.min(16384)];
        let mut visited=0;
        let (gap,rate)=along(&bound["expression"],state,n,limits,0,&mut visited,b,c)?;
        exact_interior_clock(&clock["start"],&clock["end"],gap,rate,b,c)
    })?;
    let Some(boundary)=boundary else{
        let mut output=integration::step(program,inputs,b,c)?;output["segmentFrames"]=Value::Null;return Ok(output);
    };
    b.reserve(4096)?;
    let original=copy(clock,b,c)?;
    let mut pre=copy(inputs,b,c)?;
    let (time,dt)=cycle::clock_projection(&clock["start"],&boundary)?;
    pre["clock"]["end"]=boundary.clone();pre["time"]=json!(time);pre["dt"]=json!(dt);
    pre.as_object_mut().ok_or("E_TYPE: actual affine preimpact step")?.remove("discoverContactImpact");
    let mut first=integration::step(program,&pre,b,c)?;
    if first["converged"]!=true||first["state"]["velocity"].as_array().is_none_or(|values|values.len()!=n||
        values.iter().zip(original_velocity).any(|(a,z)|real(a).ok()!=real(z).ok()))||
        first["constraintGeneralizedImpulse"].as_array().is_none_or(|values|values.len()!=n||values.iter().any(|v|v.as_f64()!=Some(0.))){
        return Err("E_EVIDENCE: discovered contact has no independently admitted, impulse-free approaching motion cell".into());
    }
    let mut after=copy(&pre,b,c)?;
    let (time,dt)=cycle::clock_projection(&boundary,&clock["end"])?;
    after["clock"]=json!({"start":boundary,"end":clock["end"],"units":"s"});
    after["time"]=json!(time);after["dt"]=json!(dt);
    after["state"]=copy(&first["state"],b,c)?;
    after["initialContactImpact"]=copy(law,b,c)?;
    after["contactImpactBoundary"]=boundary.clone();
    let mut second=integration::step(program,&after,b,c)?;
    if second["converged"]!=true||second["integration"]["initialContactImpact"].is_null(){
        return Err("E_EVIDENCE: discovered contact lacks an independently admitted signed impulse and outgoing motion cell".into());
    }
    first["integration"]["discoveredImpactSourceClock"]=original;
    second["integration"]["discoveredImpactClock"]=boundary;
    let mut terminal=copy(&second,b,c)?;
    terminal["segmentFrames"]=json!([first,second]);
    Ok(terminal)
}
