//! Execute an isolated physical inward zero at a separately identified
//! representable numerical key. Geometry-referenced coordinates must have
//! exact finite values at the algebraic root, proved by polynomial reduction.
//! Other Cartesian coordinates retain their actual free-flight state and
//! independent position, velocity, momentum and acceleration bounds.
use super::*;
use super::super::{continuous::Path,interval::{Range,rational_clock_key},expression,initial_impact};
use crate::operative::contracts::Rational;

pub(super) struct Policy{
    clock:f64, position:f64, velocity:f64, acceleration:f64,
}
impl Policy{
    pub(super) fn read(continuous:&Value)->Result<Option<Self>>{
        let Some(row)=optional(continuous,"boundedInwardEventExecution") else{return Ok(None);};
        if row["schema"]!="asterion.native-bounded-inward-event-execution/1"||
            row.as_object().is_none_or(|v|v.len()!=5)||
            continuous["allowPolynomialContactDiscovery"]!=true{
            return Err("E_SCOPE: bounded inward execution requires its own calibrated policy and exact isolation authority".into());
        }
        let p=Self{clock:real(&row["maximumClockErrorSeconds"])?,
            position:real(&row["maximumPositionErrorMetres"])?,
            velocity:real(&row["maximumVelocityErrorMetresPerSecond"])?,
            acceleration:real(&row["maximumFlightAccelerationErrorMetresPerSecondSquared"])?};
        if [p.clock,p.position,p.velocity,p.acceleration].iter().any(|v|*v<=0.){
            return Err("E_SCOPE: positive independent bounded-event error budgets".into());
        }
        Ok(Some(p))
    }
}
type Fraction=(BigInt,BigInt);
fn fraction(v:Rational)->Fraction{(BigInt::from(v.numerator),BigInt::from(v.denominator))}
fn subtract(a:&Fraction,z:&Fraction)->Fraction{(&a.0*&z.1-&z.0*&a.1,&a.1*&z.1)}
fn order(a:&Fraction,z:&Fraction)->std::cmp::Ordering{(&a.0*&z.1).cmp(&(&z.0*&a.1))}
fn wire(v:&Fraction)->Value{json!({"numerator":v.0.to_string(),"denominator":v.1.to_string()})}
fn ratio(v:&Fraction)->Result<Range>{
    // Bracket the exact integer quotient at a 53-bit binary grid before
    // conversion. All floating integer casts below are themselves exact.
    if v.1.sign()!=Sign::Plus{return Err("E_NUMERIC: positive exact event denominator".into());}
    if v.0.sign()==Sign::NoSign{return Ok(Range::exact(0.));}
    let negative=v.0.sign()==Sign::Minus;
    let magnitude=if negative{-&v.0}else{v.0.clone()};
    let shift=52i64+i64::try_from(v.1.bits())?-i64::try_from(magnitude.bits())?;
    if !(-1023..=1022).contains(&shift){return Err("E_NUMERIC: event ratio outside supported normal enclosure".into());}
    let (a,z)=if shift>=0{(magnitude<<shift as usize,v.1.clone())}
        else{(magnitude,&v.1<<(-shift) as usize)};
    let q=&a/&z;
    let low=q.to_string().parse::<u64>()?;
    let high=low.checked_add(u64::from(&a%&z!=BigInt::from(0))).ok_or("E_LIMIT: event ratio grid")?;
    if high>1u64<<53{return Err("E_NUMERIC: exact event quotient grid".into());}
    let scale=2f64.powi(-(shift as i32));
    let out=Range::interval(low as f64,high as f64).mul(Range::exact(scale));
    if !out.defined{return Err("E_NUMERIC: finite event ratio enclosure".into());}
    Ok(if negative{out.neg()}else{out})
}
fn bound(v:Range,limit:f64,label:&str)->Result<f64>{
    if !v.defined||v.low< -limit||v.high>limit{return Err(format!("E_EVIDENCE: bounded inward event exceeds {label}").into());}
    Ok(v.low.abs().max(v.high.abs()))
}
fn add_error(sum:&mut Range,error:Range,limit:f64,label:&str)->Result<()>{
    // A directed L1 bound is also a conservative bound on Euclidean error;
    // a signed vector tolerance must not silently become n scalar grants.
    *sum=sum.add(Range::exact(bound(error,limit,label)?));
    bound(*sum,limit,label)?;
    Ok(())
}
fn root_bracket(start:Rational,end:Rational,p:&Polynomial,grant:(usize,usize,usize),b:&mut Budget,c:&AtomicBool)
    ->Result<(Fraction,Fraction,usize,usize)>{
    let n=degree(p);
    if !(1..=2).contains(&n){return Err("E_SCOPE: bounded finite-contact execution has at most quadratic flight gap".into());}
    let (cells,depth,_)=grant;
    let a=fraction(start);let z=fraction(end);let width=subtract(&z,&a);
    if width.0.sign()!=Sign::Plus{return Err("E_CLOCK: positive physical event interval".into());}
    let controls=bernstein_controls(p,&width.0,&width.1,b,c)?;
    b.reserve(bytes(depth+4,8192)?)?;
    let mut pending=vec![(0u64,0usize,controls)];let mut visited=0usize;
    while let Some((slot,d,controls))=pending.pop(){
        b.charge(512,c)?;visited+=1;
        if visited>cells{return Err("E_LIMIT: bounded inward root isolation work".into());}
        if controls[0].sign()==Sign::Minus{return Err("E_EVIDENCE: earlier inward root was not excluded".into());}
        let at_left=controls[0].sign()==Sign::NoSign&&controls[1].sign()==Sign::Minus;
        let at_right=controls[n].sign()==Sign::NoSign&&controls[n-1].sign()==Sign::Plus&&
            controls[..n].iter().all(|v|v.sign()!=Sign::Minus);
        if at_left||at_right{
            let cell=UnresolvedInwardClock::read(start,end,slot,d,n,visited,b,c)?;
            let exact=if at_left{cell.lower}else{cell.upper};
            if order(&exact,&a).is_le(){return Err("E_EVIDENCE: approaching initial boundary requires supported contact law".into());}
            return Ok((exact.clone(),exact,d,visited));
        }
        if controls[..=n].iter().all(|v|v.sign()!=Sign::Minus){continue;}
        let inward=controls[0].sign()==Sign::Plus&&controls[n].sign()==Sign::Minus&&
            controls[..=n].windows(2).all(|pair|pair[0]>pair[1]);
        if d>=depth{
            if !inward{return Err("E_UNIDENTIFIED: no certified strictly inward root at the admitted isolation depth".into());}
            let cell=UnresolvedInwardClock::read(start,end,slot,d,n,visited,b,c)?;
            return Ok((cell.lower,cell.upper,d,visited));
        }
        let (left,right)=split_controls(controls,n,b,c)?;
        pending.push((slot*2+1,d+1,right));pending.push((slot*2,d+1,left));
    }
    Err("E_EVIDENCE: no physical inward root to execute".into())
}
fn key(lower:&Fraction,upper:&Fraction,start:Rational,end:Rational,policy:&Policy,b:&mut Budget,c:&AtomicBool)->Result<(Value,f64)>{
    let a=fraction(start);let z=fraction(end);
    // Prefer a representable key at or immediately before the root. A
    // rational source key is an execution coordinate, not the physical root.
    for depth in (0..=52usize).rev(){
        b.charge(192,c)?;
        let grid=BigInt::from(1u8)<<depth;
        let number=(&lower.0*&grid)/&lower.1;
        let shared=coefficient_gcd(number.clone(),grid.clone(),b,c)?;
        let Ok(num)=(&number/&shared).to_string().parse::<i64>()else{continue;};
        let Ok(den)=(&grid/shared).to_string().parse::<u64>()else{continue;};
        let value=json!({"numerator":num,"denominator":den});
        let tick=cycle::rational(&value)?;let f=fraction(tick);
        if !order(&a,&f).is_lt()||!order(&f,&z).is_lt()||order(&f,lower).is_gt(){continue;}
        let v=rational_clock_key(tick);
        if !v.defined||v.low!=v.high{continue;}
        let distance=ratio(&subtract(upper,&f))?;
        if distance.defined&&distance.low>=0.&&distance.high<=policy.clock{return Ok((value,distance.high));}
    }
    Err("E_UNIDENTIFIED: no representable interior execution key within signed physical clock error".into())
}
fn stationary_geometry(value:&Value,dependent:&mut[bool],b:&mut Budget,c:&AtomicBool)->Result<()>{
    b.charge(8,c)?;
    if value["op"]=="time"||value["op"]=="velocity"{
        return Err("E_SCOPE: bounded finite geometry cannot depend explicitly on event time or velocity".into());
    }
    if value["op"]=="coordinate"{
        *dependent.get_mut(size(&value["index"])?).ok_or("E_BINDING: bounded geometry references an absent coordinate")?=true;
    }
    match value{
        Value::Array(rows)=>{for row in rows{stationary_geometry(row,dependent,b,c)?;}},
        Value::Object(rows)=>{for row in rows.values(){stationary_geometry(row,dependent,b,c)?;}},
        _=>{},
    }
    Ok(())
}

fn exact_contact_coordinate(position:f64,velocity:f64,acceleration:f64,p:&Polynomial,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    b.with_live_scope(|b|{
        b.reserve(32768)?;b.charge(1024,c)?;
        let d=BigInt::from(1u8)<<1075usize;
        let x=dyadic_scaled(position)*2u8;
        let v=dyadic_scaled(velocity)*2u8;
        let a=dyadic_scaled(acceleration);
        let (mut value,mut divisor)=match degree(p){
            1=>{
                // Substitute the exact rational root, which itself need not
                // have a representable execution clock.
                let first=&p[1]*&p[1];
                (x*&first-v*&p[0]*&p[1]+a*&p[0]*&p[0],d*first)
            },
            2=>{
                // The linear polynomial remainder must vanish. This proves
                // the same constant at the isolated root without rounding
                // a moving tangential coordinate onto a contact feature.
                if &v*&p[2]!=&a*&p[1]{
                    return Err("E_UNIDENTIFIED: actual finite contact geometry retains nonconstant coordinate at the physical root".into());
                }
                (x*&p[2]-a*&p[0],d*&p[2])
            },
            _=>return Err("E_SCOPE: expected an isolated linear or quadratic actual contact polynomial".into()),
        };
        if divisor.sign()==Sign::Minus{value=-value;divisor=-divisor;}
        let enclosure=ratio(&(value.clone(),divisor.clone()))?;
        let dyadic=BigInt::from(1u8)<<1074usize;
        let centre=enclosure.low+0.5*(enclosure.high-enclosure.low);
        [centre,enclosure.low,enclosure.high].into_iter().find(|candidate|
            candidate.is_finite()&&dyadic_scaled(*candidate)*&divisor==&value*&dyadic)
            .ok_or_else(||"E_UNIDENTIFIED: actual finite contact coordinate is not represented exactly".into())
    })
}

fn exact_gradient(program:&Value,equation:&Value,coordinates:&[f64],dependent:&[bool],limits:[usize;2],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
    let n=coordinates.len();
    let mut probe=vec![0.;n];let zero=vec![0.;n];
    let state=expression::State{coordinates,velocity:&zero,time:None};
    let (gap,gradient)=expression::sparse(equation,state,program,b,c)?;
    if gap!=0.||gradient.coordinates.is_empty()||!gradient.velocity.is_empty(){
        return Err("E_EVIDENCE: exact-root contact has no actual stationary active normal".into());
    }
    let mut actual=vec![0.;n];
    for &(i,value) in &gradient.coordinates{
        *actual.get_mut(i).ok_or("E_BINDING: actual finite contact normal coordinate extent")?=value;
    }
    let gradient_bytes=gradient.bytes()?;drop(gradient);b.release(gradient_bytes);
    b.with_live_scope(|b|->Result<()>{
        let mut visited=0;
        let stationary=rational_gap(equation,&json!({"coordinates":coordinates,"velocity":zero}),&zero,&[],[1,1],None,limits,0,0,&mut visited,b,c)?;
        if stationary.numerators[0].sign()!=Sign::NoSign{return Err("E_EVIDENCE: physical root geometry is not exactly active".into());}
        Ok(())
    })?;
    let dyadic=BigInt::from(1u8)<<1074usize;
    for i in 0..n{
        b.charge(16,c)?;
        if !dependent[i]{
            if actual[i]!=0.{return Err("E_EVIDENCE: geometry-independent coordinate has an unexpected impulse direction".into());}
            continue;
        }
        probe[i]=1.;
        b.with_live_scope(|b|->Result<()>{
            let mut visited=0;
            let source=rational_gap(equation,&json!({"coordinates":coordinates,"velocity":probe}),&zero,&[],[1,1],None,limits,6,0,&mut visited,b,c)?;
            if dyadic_scaled(actual[i])*&source.denominator!=&source.numerators[1]*&dyadic{
                return Err("E_UNIDENTIFIED: actual physical-root normal derivative is not exactly represented".into());
            }
            Ok(())
        })?;
        probe[i]=0.;
    }
    Ok(actual)
}

pub(super) struct Event{
    pub(super) clock:Value,
    pub(super) terminal:Vec<f64>,
    pub(super) receipt:Value,
    policy:Policy,
}
impl Event{
    pub(super) fn prepare(program:&Value,interval:&Value,law:&Value,equation:&Value,preview:&Value,
        accel:&[f64],limits:[usize;2],grant:(usize,usize,usize),policy:Policy,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let n=accel.len();
        if law["schema"]!="asterion.native-initial-frictionless-contact-impact/1"||n==0||
            ["coordinateUnits","forceUnits"].iter().zip(["m","N"]).any(|(key,unit)|
                interval[*key].as_array().is_none_or(|v|v.len()!=n||v.iter().any(|value|value!=unit)))||
            optional(interval,"forceExpressions").is_some()||optional(interval,"massMatrix").is_some(){
            return Err("E_SCOPE: bounded inward execution requires Cartesian diagonal inertia and one stationary frictionless finite barrier".into());
        }
        let vector=|value:&Value,b:&mut Budget|super::super::vector(value,n,b);
        let q0=vector(&preview["coordinates"],b)?;
        let v0=vector(&preview["velocity"],b)?;
        let masses=vector(&interval["inverseMass"]["diagonal"],b)?;
        let forces=vector(&interval["forces"],b)?;
        b.reserve(bytes(n,1536)?.checked_add(32768).ok_or("E_LIMIT: actual full-coordinate event witnesses")?)?;
        let mut dependent=vec![false;n];
        stationary_geometry(&interval["collisionGeometry"],&mut dependent,b,c)?;
        stationary_geometry(&interval["constraints"],&mut dependent,b,c)?;
        stationary_geometry(equation,&mut dependent,b,c)?;
        let dyadic=BigInt::from(1u8)<<1074usize;
        for i in 0..n{
            b.charge(512,c)?;
            if masses[i]<=0.||!accel[i].is_finite()||
                dyadic_scaled(accel[i])*&dyadic!=dyadic_scaled(masses[i])*dyadic_scaled(forces[i]){
                return Err("E_UNIDENTIFIED: actual constant diagonal acceleration lacks exact source product".into());
            }
        }
        let start=cycle::rational(&interval["clock"]["start"])?;
        let end=cycle::rational(&interval["clock"]["end"])?;
        let mut visited=0;
        let p=along_jets(equation,preview,accel,&[],[2,6],Some(start),limits,grant.2,0,&mut visited,b,c)?;
        let (lower,upper,depth,cells)=root_bracket(start,end,&p,grant,b,c)?;
        let (clock,time_error)=key(&lower,&upper,start,end,&policy,b,c)?;
        let absolute_start=fraction(start);
        let lo=ratio(&subtract(&lower,&absolute_start))?;
        let hi=ratio(&subtract(&upper,&absolute_start))?;
        let actual_t=Range::interval(lo.low,hi.high);
        let ex=Range::exact;
        let (_,dt)=cycle::clock_projection(&interval["clock"]["start"],&clock)?;
        let numerical_time=ex(dt);
        let mut nominal=Vec::with_capacity(n);
        let mut terminal=Vec::with_capacity(n);
        let mut incoming=Vec::with_capacity(n);
        let mut true_v=Vec::with_capacity(n);
        let mut positions=Vec::with_capacity(n);
        let mut true_geometry=Vec::with_capacity(n);
        let mut position_error=ex(0.);let mut velocity_error=ex(0.);let mut physical_position_error=ex(0.);
        for i in 0..n{
            b.charge(160,c)?;
            let q=q0[i]+dt*v0[i]+(0.5*dt*dt)*accel[i];
            let u=v0[i]+dt*accel[i];
            if !q.is_finite()||!u.is_finite(){return Err("E_NUMERIC: actual finite full-state execution coordinate".into());}
            let q_law=|t:Range|ex(q0[i]).add(ex(v0[i]).mul(t)).add(ex(0.5).mul(ex(accel[i])).mul(t).mul(t));
            let exact_q=if dependent[i]{Some(exact_contact_coordinate(q0[i],v0[i],accel[i],&p,b,c)?)}else{None};
            let admitted_q=exact_q.unwrap_or(q);
            let physical_q=exact_q.map(ex).unwrap_or_else(||q_law(actual_t));
            let physical_v=ex(v0[i]).add(ex(accel[i]).mul(actual_t));
            add_error(&mut position_error,ex(admitted_q).sub(q_law(numerical_time)),policy.position,"full-state execution-key position correction")?;
            add_error(&mut physical_position_error,ex(admitted_q).sub(physical_q),policy.position,"full-state physical-root position error")?;
            add_error(&mut velocity_error,ex(u).sub(physical_v),policy.velocity,"full-state preimpact velocity error")?;
            terminal.push(admitted_q);nominal.push(q);incoming.push(u);true_v.push(physical_v);
            positions.push(json!([physical_q.low,physical_q.high]));true_geometry.push(exact_q);
        }
        // Every coordinate-dependent geometry expression now sees exactly
        // the same finite phase at the true root as the actual impulse. Any
        // non-geometric coordinates need not be rounded to the root.
        let mut equation_scope=vec![false;n];
        stationary_geometry(equation,&mut equation_scope,b,c)?;
        let g=exact_gradient(program,equation,&terminal,&equation_scope,limits,b,c)?;
        let mut true_rate=ex(0.);let mut effective_inverse=ex(0.);
        for i in 0..n{
            b.charge(48,c)?;
            true_rate=true_rate.add(true_v[i].mul(ex(g[i])));
            effective_inverse=effective_inverse.add(ex(masses[i]).mul(ex(g[i]).square()));
        }
        if !true_rate.defined||true_rate.high>=0.||!effective_inverse.defined||effective_inverse.low<=0.{
            return Err("E_EVIDENCE: physical enclosed root lacks strictly inward speed or positive actual effective inertia".into());
        }
        let actual_time=rational_clock_key(cycle::rational(&clock)?);
        let mut contact=copy(interval,b,c)?;
        contact["clock"]["start"]=copy(&clock,b,c)?;
        contact["time"]=json!(actual_time.low);
        contact["initialContactImpact"]=copy(law,b,c)?;
        contact["contactImpactBoundary"]=copy(&clock,b,c)?;
        let (after,impulse)=initial_impact::apply(&contact,program,&terminal,&incoming,b,c)?
            .ok_or("E_INVARIANT: bounded event lost actual finite-geometry impulse")?;
        let e=real(&law["restitution"])?;
        let speed_tol=real(&law["maximumNormalSpeedResidualMetresPerSecond"])?;
        let momentum_tol=real(&law["maximumMomentumResidualNewtonSeconds"])?;
        let lambda=real(&impulse["impulseNewtonSeconds"])?;
        let ideal_lambda=ex(-1.).sub(ex(e)).mul(true_rate).div(effective_inverse);
        if !ideal_lambda.defined||ideal_lambda.low<=0.{return Err("E_EVIDENCE: actual physical-root impulse is not positively enclosed".into());}
        let mut after_rate=ex(0.);let mut energy=ex(0.);
        let mut post_error=ex(0.);let mut momentum_error=ex(0.);
        for i in 0..n{
            b.charge(128,c)?;
            let true_after=true_v[i].add(ex(masses[i]).mul(ex(g[i])).mul(ideal_lambda));
            add_error(&mut post_error,ex(after[i]).sub(true_after),policy.velocity,"full-state postimpact velocity error")?;
            let momentum=ex(after[i]).sub(true_v[i]).div(ex(masses[i])).sub(ex(lambda).mul(ex(g[i])));
            add_error(&mut momentum_error,momentum,momentum_tol,"full-state physical-root momentum")?;
            energy=energy.add(ex(after[i]).square().sub(true_v[i].square()).div(ex(2.).mul(ex(masses[i]))));
            after_rate=after_rate.add(ex(after[i]).mul(ex(g[i])));
        }
        let normal_error=bound(after_rate.add(true_rate.mul(ex(e))),speed_tol,"physical-root restitution")?;
        let root_work=if let Some(value)=optional(&program["continuous"],"maximumImpactWorkResidualJoules"){
            let tolerance=real(value)?;
            if tolerance<=0.{return Err("E_SCOPE: positive physical root work tolerance".into());}
            let work=true_rate.add(after_rate).mul(ex(0.5)).mul(ex(lambda));
            let residual=bound(energy.sub(work),tolerance,"physical-root work balance")?;
            json!({"energyChangeJoules":[energy.low,energy.high],"relativeWorkJoules":[work.low,work.high],"residualUpperJoules":residual})
        }else{Value::Null};
        let root_velocities=true_v.iter().map(|value|json!([value.low,value.high])).collect::<Vec<_>>();
        let scalar_velocity=if n==1{root_velocities[0].clone()}else{Value::Null};
        let scalar_position=if n==1{json!(true_geometry[0])}else{Value::Null};
        let scalar_nominal=if n==1{json!(nominal[0])}else{Value::Null};
        Ok(Self{clock:clock.clone(),terminal,policy,receipt:json!({
            "schema":"asterion.native-executed-bounded-inward-event/1",
            "physicalRoot":{"lower":wire(&lower),"upper":wire(&upper),"relativeGapPolynomial":p.iter().map(|x|x.to_string()).collect::<Vec<_>>(),
                "origin":interval["clock"]["start"],"partitionDepth":depth,"isolationCellsVisited":cells,
                "earlierInwardRootsExcluded":true,"strictlyInward":true,"exactSpatialContactCoordinate":scalar_position,
                "exactGeometryCoordinates":true_geometry,"actualPositionEnclosureEachCoordinate":positions,
                "effectiveInverseMassEnclosure":[effective_inverse.low,effective_inverse.high],"exactNormalDerivative":g,
                "actualImpulseEnclosureNewtonSeconds":[ideal_lambda.low,ideal_lambda.high]},
            "executionClock":clock,"executionClockIsPhysicalRoot":false,"actualTimeErrorUpperSeconds":time_error,
            "actualPositionCorrectionUpperMetres":position_error.high,"unconstrainedNumericalEndCoordinate":scalar_nominal,
            "unconstrainedNumericalEndCoordinates":nominal,"actualPhysicalRootPositionErrorUpperMetres":physical_position_error.high,
            "physicalRootVelocityEnclosure":scalar_velocity,"physicalRootVelocityEnclosureEachCoordinate":root_velocities,
            "actualIncomingVelocityErrorUpperMetresPerSecond":velocity_error.high,
            "actualOutgoingVelocityErrorUpperMetresPerSecond":post_error.high,"physicalRootNormalRestitutionResidualUpperMetresPerSecond":normal_error,
            "physicalRootMomentumResidualUpperNewtonSeconds":momentum_error.high,"physicalRootWorkBalance":root_work,
            "fullStateErrorNorm":"directed-L1-bound-also-bounds-Euclidean-error",
            "representativeImpulse":impulse,"sameFiniteContactGeometryAtPhysicalRoot":true,
            "scope":"multi-coordinate stationary finite frictionless contact; local full-state event errors, not a global accumulated trajectory bound",
            "empiricalAcceptance":"pending"})})
    }
    pub(super) fn verify_flight(&mut self,interval:&Value,preview:&Value,result:&Value,acceleration:&[f64],b:&mut Budget,c:&AtomicBool)->Result<()>{
        if result["state"]["coordinates"]!=json!(self.terminal)||
            result["state"]["velocity"]!=self.receipt["representativeImpulse"]["originalVelocity"]||
            result["converged"]!=true||result["continuousVerification"]["state"]!="proved"{
            return Err("E_EVIDENCE: bounded event candidate did not retain the actual verified incoming path".into());
        }
        let n=acceleration.len();
        let vector=|value:&Value,b:&mut Budget|super::super::vector(value,n,b);
        let q0=vector(&preview["coordinates"],b)?;let v0=vector(&preview["velocity"],b)?;
        let q1=vector(&result["state"]["coordinates"],b)?;let v1=vector(&result["state"]["velocity"],b)?;
        let path=Path{previous:&q0,previous_velocity:&v0,current:&q1,current_velocity:&v1,
            dt:real(&interval["dt"])?,cubic:true};
        // Every coordinate's cubic Hermite acceleration is affine in the
        // local parameter. Checking both endpoints proves the whole cell.
        let mut maximum=0f64;
        for u in [0.,1.]{
            let mut endpoint=Range::exact(0.);
            for (i,&a) in acceleration.iter().enumerate(){
                b.charge(128,c)?;
                add_error(&mut endpoint,path.acceleration(i,Range::exact(u))?.sub(Range::exact(a)),
                    self.policy.acceleration,"whole incoming flight acceleration")?;
            }
            maximum=maximum.max(endpoint.high);
        }
        self.receipt["actualWholeFlightAccelerationErrorUpperMetresPerSecondSquared"]=json!(maximum);
        self.receipt["incomingContinuousCollisionAndConstraintProof"]=json!(true);
        drop((q0,v0,q1,v1));b.release(bytes(n,32)?);
        Ok(())
    }
}

// Exact arithmetic used for replay incidence does not round a rational
// physical event onto the native clock. The second interval is independently
// reconstructed from the signed force and boundary law rather than from
// the stored post-impact velocity.
fn planar_gap(definition:&Value,root:f64,g:f64,limits:[usize;2],b:&mut Budget,c:&AtomicBool)->Result<()>{
    let geom=&definition["collisionGeometry"];
    let rows=geom["triangles"].as_array().filter(|v|v.len()==2).ok_or("E_SCOPE: one physical finite triangle pair")?;
    let vertices=geom["vertices"].as_array().filter(|v|v.len()==6).ok_or("E_SCOPE: separate finite physical triangle vertices")?;
    let relations=definition["constraints"].as_array().filter(|v|v.len()==1).ok_or("E_SCOPE: one physical stationary barrier")?;
    let relation=&relations[0];
    let sources=&relation["friction"]["geometryBinding"];
    if geom["schema"]!="asterion.mechanical-collision-geometry/1"||geom["frame"]!="world"||geom["positionUnit"]!="m"
        ||geom.as_object().is_none_or(|v|v.len()!=5)||!g.is_finite()||g==0.{
        return Err("E_SCOPE: complete stationary world triangle-pair geometry".into());
    }
    let mut used=[false;6];
    let mut planes:Vec<RationalGap>=Vec::with_capacity(2);
    let mut thickness=BigInt::from(0);
    let state=json!({"coordinates":[0.],"velocity":[1.]});
    let polynomial=|expr:&Value,b:&mut Budget| {
        let mut visited=0;
        rational_gap(expr,&state,&[0.],&[],[1,1],None,limits,1,0,&mut visited,b,c)
    };
    for side in ["first","second"]{
        let face=rows.iter().find(|row|row["source"]==sources[side]).ok_or("E_BINDING: exact physical contact triangle source")?;
        let indices=face["vertices"].as_array().filter(|v|v.len()==3).ok_or("E_SCOPE: exact finite triangle index roster")?;
        let radius=real(&face["thickness"])?;
        if radius<0.{return Err("E_SCOPE: nonnegative physical thickness".into());}
        thickness+=dyadic_scaled(radius);
        for (i,index) in indices.iter().enumerate(){
            let index=size(index)?;
            let slot=used.get_mut(index).ok_or("E_BINDING: physical triangle vertex outside exact roster")?;
            if *slot{return Err("E_SCOPE: no shared vertex or alternative triangle pair in physical replay".into());}
            *slot=true;
            let position=vertices[index]["position"].as_array().filter(|v|v.len()==3).ok_or("E_SCOPE: actual world triangle position")?;
            for axis in &position[..2]{
                b.with_live_scope(|b|->Result<()>{
                    if degree(&polynomial(axis,b)?.numerators)!=0{
                        return Err("E_SCOPE: physical replay requires horizontal rigid faces with invariant tangential geometry".into());
                    }
                    Ok(())
                })?;
            }
            if i==0{planes.push(polynomial(&position[2],b)?);}
            else{
                b.with_live_scope(|b|->Result<()>{
                    let plane=polynomial(&position[2],b)?;let expected=&planes[planes.len()-1];
                    if (0..2).any(|k|&plane.numerators[k]*&expected.denominator!=&expected.numerators[k]*&plane.denominator){
                        return Err("E_SCOPE: physical replay requires horizontal rigid faces".into());
                    }
                    Ok(())
                })?;
            }
        }
    }
    let mut gap=planes.remove(0);
    gap.add(planes.remove(0),true,b,c)?;
    let dyadic=BigInt::from(1u8)<<1074usize;
    gap.add(RationalGap::sparse([(0,thickness)],dyadic.clone()),true,b,c)?;
    let relation=polynomial(&relation["expression"],b)?;
    if (0..2).any(|k|&gap.numerators[k]*&relation.denominator!=&relation.numerators[k]*&gap.denominator)
        ||&gap.numerators[0]*&dyadic+&gap.numerators[1]*dyadic_scaled(root)!=BigInt::from(0)
        ||&gap.numerators[1]*&dyadic!=dyadic_scaled(g)*&gap.denominator{
        return Err("E_EVIDENCE: oriented normal gap is not the independent finite physical separation".into());
    }
    Ok(())
}

fn pos_controls(q0:Range,v0:Range,q1:Range,v1:Range,dt:Range)->[Range;4]{
    let third=dt.div(Range::exact(3.));
    [q0,q0.add(v0.mul(third)),q1.sub(v1.mul(third)),q1]
}
fn vel_controls(q0:Range,v0:Range,q1:Range,v1:Range,dt:Range)->[Range;3]{
    [v0,q1.sub(q0).mul(Range::exact(3.)).div(dt).sub(v0).sub(v1),v1]
}

fn certify_cell(cell:&Value,actual:[Range;5],physical_start:Range,acceleration:f64,
    policy:&Policy,b:&mut Budget,c:&AtomicBool)->Result<[f64;4]>{
    b.charge(1024,c)?;
    let path=&cell["continuousVerification"]["path"];
    let scalar=|key:&str|->Result<Range>{
        let row=path[key].as_array().filter(|v|v.len()==1).ok_or("E_BINDING: exact retained scalar Hermite phase")?;
        Ok(Range::exact(real(&row[0])?))
    };
    if cell["converged"]!=true||cell["continuousVerification"]["state"]!="proved"
        ||cell["continuousVerification"]["coverageComplete"]!=true||path["kind"]!="cubic-hermite-coordinate"
        ||cell["continuousVerification"]["geometry"]["state"]!="proved"
        ||cell["continuousVerification"]["geometry"]["coverageComplete"]!=true{
        return Err("E_EVIDENCE: actual retained replay cell lacks complete continuous finite geometry".into());
    }
    let [q0,v0,q1,v1,dt]=actual;
    let [x0,u0,x1,u1]=[scalar("startCoordinates")?,scalar("startVelocity")?,scalar("endCoordinates")?,scalar("endVelocity")?];
    let dx=Range::exact(real(&path["dt"])?);
    let at=Range::exact(real(&path["startTime"])?);
    if !dt.defined||dt.low<=0.||dx.low<=0.{return Err("E_EVIDENCE: strictly positive certified physical and replay flight duration".into());}
    let mut position:f64=0.;
    let mut velocity:f64=0.;
    // Hermite control differences enclose the entire common [0,1] cell.
    // Velocity derivatives use each curve's own clock span. This is a
    // monotone event-aligned replay, not pointwise equality at unequal jumps.
    for (x,q) in pos_controls(x0,u0,x1,u1,dx).into_iter().zip(pos_controls(q0,v0,q1,v1,dt)){
        position=position.max(bound(x.sub(q),policy.position,"globally aligned flight position")?);
    }
    let native=vel_controls(x0,u0,x1,u1,dx);
    for (u,v) in native.into_iter().zip([v0,v0.add(v1).mul(Range::exact(0.5)),v1]){
        velocity=velocity.max(bound(u.sub(v),policy.velocity,"globally aligned flight velocity")?);
    }
    let mut accel:f64=0.;
    for i in 0..2{
        let d=native[i+1].sub(native[i]).mul(Range::exact(2.)).div(dx);
        accel=accel.max(bound(d.sub(Range::exact(acceleration)),policy.acceleration,"globally aligned flight acceleration")?);
    }
    let start_error=bound(at.sub(physical_start),policy.clock,"first actual replay clock endpoint")?;
    let end_error=bound(at.add(dx).sub(physical_start.add(dt)),policy.clock,"last actual replay clock endpoint")?;
    Ok([position,velocity,accel,start_error.max(end_error)])
}

pub(in super::super) fn verify_cycle(program:&Value,definition:&Value,initial:&[f64],frame:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        let policy=Policy::read(&program["continuous"])?.ok_or("E_SCOPE: no signed physical replay error budgets")?;
        if program["shooting"]["allowBoundedInwardEventCycle"]!=true||initial.len()!=2||
            definition["discoverContactImpact"]["schema"]!="asterion.native-initial-frictionless-contact-impact/1"||
            real(&definition["discoverContactImpact"]["restitution"])?!=1.||
            real(&definition["damping"])?!=0.||
            ["forceExpressions","massMatrix","viscousMetric","potentialExpression"].into_iter().any(|key|optional(definition,key).is_some()){
            return Err("E_SCOPE: bounded cyclic physical replay needs signed single elastic constant-force scalar authority".into());
        }
        let cells=frame["segmentFrames"].as_array().filter(|v|v.len()==2).ok_or("E_SCOPE: one bounded physical impact and two retained flight cells")?;
        let event=&cells[0]["integration"]["boundedInwardEvent"];
        if event["schema"]!="asterion.native-executed-bounded-inward-event/1"||
            event["incomingContinuousCollisionAndConstraintProof"]!=true||
            event["representativeImpulse"]!=cells[1]["integration"]["initialContactImpact"]
            ||optional(&cells[1]["integration"],"terminalContactImpact").is_some()
            ||optional(&cells[1]["integration"],"boundedInwardEvent").is_some(){
            return Err("E_BINDING: exact incidence of the single local event receipt and both actual replay cells".into());
        }
        let one=|row:&Value|->Result<f64>{
            let v=row.as_array().filter(|v|v.len()==1).ok_or("E_SCOPE: scalar certified physical replay value")?;
            real(&v[0])
        };
        let accel=one(&definition["inverseMass"]["diagonal"])?*one(&definition["forces"])?;
        let inv=one(&definition["inverseMass"]["diagonal"])?;
        let forces=one(&definition["forces"])?;
        let dyadic=BigInt::from(1u8)<<1074usize;
        b.reserve(65536)?;b.charge(4096,c)?;
        let aa=dyadic_scaled(accel);
        if inv<=0.||!accel.is_finite()||accel==0.||&aa*&dyadic!=dyadic_scaled(inv)*dyadic_scaled(forces){
            return Err("E_SCOPE: exact nonzero constant scalar acceleration".into());
        }
        let start=cycle::rational(&definition["clock"]["start"])?;
        let end=cycle::rational(&definition["clock"]["end"])?;
        let duration=subtract(&fraction(end),&fraction(start));
        let nominal=cycle::rational(&event["executionClock"])?;
        let limits=[size(&program["maximumExpressionDepth"])?,size(&program["maximumExpressionNodes"])?];
        let q_hit=one(&event["physicalRoot"]["exactGeometryCoordinates"])?;
        let g=one(&event["physicalRoot"]["exactNormalDerivative"])?;
        planar_gap(definition,q_hit,g,limits,b,c)?;
        let inward=Range::exact(g).mul(Range::exact(accel));
        if !inward.defined||inward.high>=0.{return Err("E_EVIDENCE: physical periodic flight must curve toward its wall".into());}
        let [q0,v0]=[initial[0],initial[1]];
        // Exact full phase closure for this elastic constant-force orbit
        // implies t_hit = T/2 - v0/a from the final velocity equation.
        let mut hit=(&duration.0*&aa-BigInt::from(2u8)*dyadic_scaled(v0)*&duration.1,
            BigInt::from(2u8)*&duration.1*&aa);
        if hit.1.sign()==Sign::Minus{hit=(-hit.0,-hit.1);}
        let zero=(BigInt::from(0),BigInt::from(1));
        if !order(&zero,&hit).is_lt()||!order(&hit,&duration).is_lt(){
            return Err("E_EVIDENCE: exact physical closing event is outside the actual replay period".into());
        }
        let read_fraction=|row:&Value|->Result<Fraction>{
            let parse=|key:&str|->Result<BigInt>{
                let raw=row[key].as_str().filter(|t|!t.is_empty()&&t.len()<=256).ok_or("E_BINDING: admitted rational physical root endpoint")?;
                Ok(raw.parse::<BigInt>()?)
            };
            let pair=(parse("numerator")?,parse("denominator")?);
            if pair.1.sign()!=Sign::Plus{return Err("E_BINDING: positive physical root endpoint denominator".into());}
            Ok(pair)
        };
        let root=&event["physicalRoot"];
        let origin=fraction(start);
        let low=subtract(&read_fraction(&root["lower"])?,&origin);
        let high=subtract(&read_fraction(&root["upper"])?,&origin);
        if order(&hit,&low).is_lt()||order(&hit,&high).is_gt(){
            return Err("E_EVIDENCE: exact closing orbit is not the isolated actual physical event".into());
        }
        let d2=&hit.1*&hit.1;
        if BigInt::from(2u8)*dyadic_scaled(q0)*&d2+BigInt::from(2u8)*dyadic_scaled(v0)*&hit.0*&hit.1+&aa*&hit.0*&hit.0
            !=BigInt::from(2u8)*dyadic_scaled(q_hit)*&d2{
            return Err("E_EVIDENCE: exact closing clock misses the reconstructed physical wall".into());
        }
        let dt=ratio(&duration)?;
        let t=ratio(&hit)?;
        let remaining=ratio(&subtract(&duration,&hit))?;
        let exact=Range::exact;
        let incoming=exact(v0).add(exact(accel).mul(t));
        let outgoing=incoming.neg();
        let departure=outgoing.mul(exact(g));
        let endpoint=exact(q0).sub(exact(q_hit)).mul(exact(g));
        if !departure.defined||departure.low<=0.||!endpoint.defined||endpoint.low<=0.||!dt.defined{
            return Err("E_EVIDENCE: no independent strictly separated physical orbit except for one inward event".into());
        }
        // With exact velocity return and equal energy in the same time-
        // independent linear potential, nonzero force implies exact
        // position return. Each strictly concave oriented wall gap is >=
        // its chord, so no additional pre- or post-impact crossing exists.
        let clock_error=bound(ratio(&subtract(&hit,&subtract(&fraction(nominal),&origin)))?,
            policy.clock,"continuous event-aligned replay clock")?;
        let source_origin=ratio(&origin)?;
        let pre=certify_cell(&cells[0],[exact(q0),exact(v0),exact(q_hit),incoming,t],
            source_origin,accel,&policy,b,c)?;
        let post=certify_cell(&cells[1],[exact(q_hit),outgoing,exact(q0),exact(v0),remaining],
            source_origin.add(t),accel,&policy,b,c)?;
        Ok(json!({"schema":"asterion.native-physical-hybrid-replay-proof/1","state":"proved",
            "physicalPhaseReturnsExactly":true,"physicalAdditionalContactExcluded":true,
            "nonAccumulatingPhysicalSeam":true,"verifiedCells":2,"exactEventTimeAfterOrigin":wire(&hit),
            "maximumEventAlignedClockErrorSeconds":clock_error.max(pre[3]).max(post[3]),
            "maximumWholeReplayPositionErrorMetres":pre[0].max(post[0]),
            "maximumWholeReplayVelocityErrorMetresPerSecond":pre[1].max(post[1]),
            "maximumWholeReplayAccelerationErrorMetresPerSecondSquared":pre[2].max(post[2]),
            "outgoingNormalSpeedLowerMetresPerSecond":departure.low,
            "seamFiniteClearanceLowerMetres":endpoint.low,
            "scope":"single elastic scalar constant-force orbit; entire event-aligned piecewise Hermite replay"}))
    })
}

#[cfg(test)]
mod deferred{
    use super::*;
    fn coupled_fixture()->(Value,Value){
        let e=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let k=|v:f64|json!({"op":"constant","value":v});
        let q=|i:usize|json!({"op":"coordinate","index":i});
        let xy=[[0.,0.],[2.,0.],[0.,2.]];
        // Both actual horizontal triangles translate in x. The upper one
        // also falls in z. At t=sqrt(1/2), x=0 and z=1 exactly; an unrelated
        // third coordinate remains moving and is independently bounded.
        let first=xy.map(|p|[e("add",vec![k(p[0]),q(0)]),k(p[1]),q(1)]);
        let second=xy.map(|p|[e("add",vec![k(p[0]),q(0)]),k(p[1]),k(0.)]);
        let weights=[0.25,0.25,0.5];
        let anchor=|face:&[[Value;3];3],j:usize|e("add",(0..3).map(|i|
            e("mul",vec![k(weights[i]),face[i][j].clone()])).collect());
        let edge=|i:usize,j:usize|e("sub",vec![second[i][j].clone(),second[0][j].clone()]);
        let cross=(0..3).map(|j|{
            let (a,z)=((j+1)%3,(j+2)%3);
            e("sub",vec![e("mul",vec![edge(1,a),edge(2,z)]),e("mul",vec![edge(1,z),edge(2,a)])])
        }).collect::<Vec<_>>();
        let norm=e("sqrt",vec![e("add",cross.iter().map(|value|e("mul",vec![value.clone(),value.clone()])).collect())]);
        let normal=cross.iter().map(|value|e("div",vec![value.clone(),norm.clone()])).collect::<Vec<_>>();
        let displacement=(0..3).map(|j|e("sub",vec![anchor(&first,j),anchor(&second,j)])).collect::<Vec<_>>();
        let gap=e("add",vec![e("add",(0..3).map(|i|e("mul",vec![normal[i].clone(),displacement[i].clone()])).collect()),k(-1.)]);
        let tangent=[[k(1.),k(0.),k(0.)],[k(0.),k(1.),k(0.)]];
        let tangent_equations=tangent.iter().map(|direction|e("add",(0..3).map(|i|
            e("mul",vec![direction[i].clone(),displacement[i].clone()])).collect())).collect::<Vec<_>>();
        let a=json!({"component":"upper","triangle":0});let z=json!({"component":"lower","triangle":0});
        let geometry=json!({"schema":"asterion.mechanical-collision-geometry/1","frame":"world","positionUnit":"m",
            "vertices":first.iter().chain(&second).enumerate().map(|(i,p)|json!({"id":format!("vertex-{i}"),"position":p})).collect::<Vec<_>>(),
            "triangles":[{"id":"upper-triangle","source":a,"vertices":[0,1,2],"thickness":0.25},
                         {"id":"lower-triangle","source":z,"vertices":[3,4,5],"thickness":0.75}]});
        let input=json!({"constraints":[{"id":"boundary","kind":"nonnegative","unit":"m","compliance":0.,
            "expression":gap,"residualScale":1.,"friction":{"coefficient":0.,"normalOffset":k(-1.),
                "normalVector":normal,"relativeDisplacement":displacement,"basisVectors":tangent,"expressions":tangent_equations,
                "basis":"orthonormal-material-displacement","unit":"m","frame":"world-contact-tangents",
                "compliance":0.,"residualScale":1.,"multiplierScale":1.,
                "geometryBinding":{"frame":"world","units":"m","normal":"oriented-second-face","first":a,"second":z,
                    "anchors":{"first":{"component":"upper","triangle":0,"barycentric":weights},
                        "second":{"component":"lower","triangle":0,"barycentric":weights}}}}}],
            "collisionGeometry":geometry,"time":0.,"dt":1.,"damping":0.,"forces":[-4.,-4.,-2.],
            "state":{"coordinates":[0.5,1.5,-1.],"velocity":[0.,0.,0.25]},
            "trajectory":{"interpolation":"cubic-hermite"},"coordinateUnits":["m","m","m"],"forceUnits":["N","N","N"],
            "inverseMass":{"diagonal":[0.5,0.5,0.5]},
            "clock":{"start":{"numerator":0,"denominator":1},"end":{"numerator":1,"denominator":1},"units":"s"},
            "discoverContactImpact":{"schema":"asterion.native-initial-frictionless-contact-impact/1","constraint":"boundary",
                "restitution":0.5,"maximumMomentumResidualNewtonSeconds":1e-8,"maximumNormalSpeedResidualMetresPerSecond":1e-8}});
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
            "maximumExpressionNodes":2048,"maximumExpressionDepth":32,"maximumIterations":8,"residualTolerance":1e-8,"warmStart":false,
            "frictionSolve":{"basisTolerance":1e-8,"pivotTolerance":1e-9,"maximumIterations":16,"multiplierTolerance":1e-9},
            "continuous":{"maximumIntervals":128,"maximumDepth":12,"minimumParameterWidth":0.0001,"scaledTolerance":1e-8,
                "allowConstantForceBallisticDiscovery":true,"allowPolynomialContactDiscovery":true,
                "maximumContactIsolationDepth":40,"maximumContactIsolationCells":256,
                "maximumImpactWorkResidualJoules":1e-8,
                "boundedInwardEventExecution":{"schema":"asterion.native-bounded-inward-event-execution/1",
                    "maximumClockErrorSeconds":1e-10,"maximumPositionErrorMetres":1e-10,
                    "maximumVelocityErrorMetresPerSecond":1e-9,"maximumFlightAccelerationErrorMetresPerSecondSquared":1e-8}},
            "collision":{"allowBoundSurfaceContact":true,"maximumIntervals":128,"maximumDepth":12,"minimumParameterWidth":0.0001,
                "maximumVertices":16,"maximumTriangles":8,"leafTriangles":2,"maximumPairs":32,"maximumCoverageCells":64}});
        (input,program)
    }

    #[test]
    fn exact_polynomial_reduction_keeps_only_representable_physical_configuration()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);
        let gap=[1,0,-2,0,0,0,0].map(BigInt::from);
        assert_eq!(exact_contact_coordinate(1.5,0.,-2.,&gap,&mut b,&cancel)?,1.);
        assert_eq!(exact_contact_coordinate(0.5,0.,-2.,&gap,&mut b,&cancel)?,0.);
        assert!(exact_contact_coordinate(0.5,0.125,-2.,&gap,&mut b,&cancel).is_err());
        let non_dyadic_clock=[1,-3,0,0,0,0,0].map(BigInt::from);
        assert_eq!(exact_contact_coordinate(1.,-3.,0.,&non_dyadic_clock,&mut b,&cancel)?,0.);
        assert!(exact_contact_coordinate(0.,1.,0.,&non_dyadic_clock,&mut b,&cancel).is_err());
        Ok(())
    }

    #[test]
    fn actual_coupled_contact_geometry_and_free_coordinate_survive_the_irrational_jump()->Result<()>{
        let (mut input,program)=coupled_fixture();let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<29,1<<33);
        let output=super::super::super::execute(&program,&input,&mut b,&cancel)?;
        let frames=output["segmentFrames"].as_array().ok_or("actual bounded flight cells")?;
        assert_eq!(frames.len(),2);
        let incoming=&frames[0]["integration"]["boundedInwardEvent"];
        assert_eq!(incoming["physicalRoot"]["exactGeometryCoordinates"],json!([0.,1.,null]));
        assert_eq!(incoming["representativeImpulse"],frames[1]["integration"]["initialContactImpact"]);
        assert_eq!(incoming["executionClockIsPhysicalRoot"],false);
        assert!(incoming["physicalRootMomentumResidualUpperNewtonSeconds"].as_f64().unwrap()<1e-8);
        for (actual,expected) in frames[1]["state"]["velocity"].as_array().unwrap().iter().zip([-2.,3.*0.5f64.sqrt()-2.,-0.75]){
            assert!((actual.as_f64().unwrap()-expected).abs()<1e-9);
        }
        let tolerance=&incoming["actualWholeFlightAccelerationErrorUpperMetresPerSecondSquared"];
        assert!(tolerance.as_f64().unwrap()<1e-8);
        input["state"]["velocity"][0]=json!(0.125);
        let error=super::super::super::execute(&program,&input,&mut b,&cancel).unwrap_err();
        assert!(error.to_string().contains("nonconstant coordinate at the physical root"));
        Ok(())
    }
    #[test]
    fn exact_physical_repeat_is_bound_to_retained_whole_flights_not_a_small_native_endpoint() -> Result<()>{
        fn scalarize(v:&mut Value){
            if v["op"]=="coordinate"{
                *v=if v["index"]==0{json!({"op":"constant","value":0.})}else{json!({"op":"coordinate","index":0})};
                return;
            }
            match v{
                Value::Array(values)=>for row in values{scalarize(row);},
                Value::Object(values)=>for row in values.values_mut(){scalarize(row);},
                _=>(),
            }
        }
        let (mut input,mut program)=coupled_fixture();
        scalarize(&mut input["collisionGeometry"]);
        scalarize(&mut input["constraints"]);
        input["inverseMass"]["diagonal"]=json!([1.]);
        input["forces"]=json!([-9.]);
        input["coordinateUnits"]=json!(["m"]);
        input["forceUnits"]=json!(["N"]);
        input["state"]=json!({"coordinates":[5.],"velocity":[-3.]});
        input["discoverContactImpact"]["restitution"]=json!(1.);
        input["time"]=json!(0.25);
        input["dt"]=json!(2.);
        input["clock"]=json!({"start":{"numerator":1000000000000000001i64,"denominator":4000000000000000001u64},
            "end":{"numerator":9000000000000000003i64,"denominator":4000000000000000001u64},"units":"s"});
        program["shooting"]=json!({"allowBoundedInwardEventCycle":true});
        let c=AtomicBool::new(false);
        let mut b=Budget::new(1<<29,1<<34);
        let frame=super::super::super::execute(&program,&input,&mut b,&c)?;
        let proof=verify_cycle(&program,&input,&[5.,-3.],&frame,&mut b,&c)?;
        assert_eq!(proof["physicalPhaseReturnsExactly"],true);
        assert_eq!(proof["verifiedCells"],2);
        let event=&proof["exactEventTimeAfterOrigin"];
        assert_eq!(event["numerator"].as_str().unwrap().parse::<BigInt>()?*3u8,
            event["denominator"].as_str().unwrap().parse::<BigInt>()?*2u8);
        let mut damaged=frame.clone();
        damaged["segmentFrames"][1]["continuousVerification"]["path"]["endVelocity"]=json!([-3.00001]);
        assert!(verify_cycle(&program,&input,&[5.,-3.],&damaged,&mut b,&c).is_err());
        assert!(verify_cycle(&program,&input,&[5.00001,-3.],&frame,&mut b,&c).is_err());
        program["shooting"]["allowBoundedInwardEventCycle"]=json!(false);
        assert!(verify_cycle(&program,&input,&[5.,-3.],&frame,&mut b,&c).is_err());
        Ok(())
    }

}
