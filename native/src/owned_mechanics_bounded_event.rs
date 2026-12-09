//! Execute an isolated physical inward zero at a separately identified
//! representable numerical key. For the admitted one-coordinate stationary
//! affine barrier, its exact spatial root identifies the *same* finite
//! geometry at the algebraic time. The ordinary contact solver verifies
//! that geometry and computes the actual impulse; no bracket-only success.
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
fn root_bracket(start:Rational,end:Rational,p:&Polynomial,grant:(usize,usize,usize),b:&mut Budget,c:&AtomicBool)
    ->Result<(Fraction,Fraction,usize,usize)>{
    let n=degree(p);
    if !(1..=2).contains(&n){return Err("E_SCOPE: bounded stationary affine barrier has at most quadratic flight gap".into());}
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
fn stationary_geometry(value:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    b.charge(8,c)?;
    if value["op"]=="time"||value["op"]=="velocity"{
        return Err("E_SCOPE: bounded stationary barrier cannot hide explicit time or velocity-dependent geometry".into());
    }
    match value{
        Value::Array(rows)=>{for row in rows{stationary_geometry(row,b,c)?;}},
        Value::Object(rows)=>{for row in rows.values(){stationary_geometry(row,b,c)?;}},
        _=>{},
    }
    Ok(())
}
pub(super) struct Event{
    pub(super) clock:Value,
    pub(super) terminal:Vec<f64>,
    pub(super) receipt:Value,
    policy:Policy,
}
impl Event{
    pub(super) fn prepare(program:&Value,interval:&Value,law:&Value,equation:&Value,preview:&Value,
        accel:f64,limits:[usize;2],grant:(usize,usize,usize),policy:Policy,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if law["schema"]!="asterion.native-initial-frictionless-contact-impact/1"||
            preview["coordinates"].as_array().is_none_or(|v|v.len()!=1)||
            interval["coordinateUnits"]!=json!(["m"])||interval["forceUnits"]!=json!(["N"])||
            optional(interval,"forceExpressions").is_some()||optional(interval,"massMatrix").is_some(){
            return Err("E_SCOPE: bounded inward execution currently requires one Cartesian degree and one stationary frictionless affine barrier".into());
        }
        let inverse=real(&interval["inverseMass"]["diagonal"][0])?;
        if inverse<=0.||interval["inverseMass"]["diagonal"].as_array().is_none_or(|v|v.len()!=1){
            return Err("E_SCOPE: positive constant scalar impact inertia".into());
        }
        stationary_geometry(&interval["collisionGeometry"],b,c)?;
        stationary_geometry(&interval["constraints"],b,c)?;
        // Prove the spatial zero exactly, independently of event time. Every
        // geometry expression depends only on this same scalar coordinate.
        let mut visited=0;
        let spatial=rational_gap(equation,&json!({"coordinates":[0.],"velocity":[1.]}),&[0.],&[],[1,1],None,limits,2,0,&mut visited,b,c)?;
        if degree(&spatial.numerators)!=1{return Err("E_SCOPE: bounded event needs an exact affine spatial contact coordinate".into());}
        let zero=expression::State{coordinates:&[0.],velocity:&[0.],time:None};
        let (offset,gradient)=expression::sparse(equation,zero,program,b,c)?;
        let g=gradient.coordinates.first().filter(|_|gradient.coordinates.len()==1)
            .filter(|row|row.0==0&&row.1!=0.).ok_or("E_BINDING: exact active stationary barrier gradient")?.1;
        let q=-offset/g;
        let dyadic=BigInt::from(1u8)<<1074usize;
        let force=real(&interval["forces"][0])?;
        if dyadic_scaled(accel)*&dyadic!=dyadic_scaled(inverse)*dyadic_scaled(force){
            return Err("E_UNIDENTIFIED: source constant acceleration requires an independent exact scalar product".into());
        }
        if !q.is_finite()||&spatial.numerators[0]*&dyadic+&spatial.numerators[1]*dyadic_scaled(q)!=BigInt::from(0)||
            dyadic_scaled(g)*&spatial.denominator!=&spatial.numerators[1]*&dyadic{
            return Err("E_UNIDENTIFIED: actual finite contact coordinate is not represented exactly".into());
        }
        let old=real(&preview["coordinates"][0])?;let v=real(&preview["velocity"][0])?;
        let start=cycle::rational(&interval["clock"]["start"])?;
        let end=cycle::rational(&interval["clock"]["end"])?;
        let mut visited=0;
        let p=along_jets(equation,preview,&[accel],&[],[2,6],Some(start),limits,grant.2,0,&mut visited,b,c)?;
        let (lower,upper,depth,cells)=root_bracket(start,end,&p,grant,b,c)?;
        let (clock,time_error)=key(&lower,&upper,start,end,&policy,b,c)?;
        let absolute_start=fraction(start);
        let lo=ratio(&subtract(&lower,&absolute_start))?;
        let hi=ratio(&subtract(&upper,&absolute_start))?;
        let actual_t=Range::interval(lo.low,hi.high);
        let ex=Range::exact;
        let true_v=ex(v).add(ex(accel).mul(actual_t));
        let true_rate=true_v.mul(ex(g));
        if !true_rate.defined||true_rate.high>=0.{return Err("E_EVIDENCE: physical enclosed root is not strictly inward".into());}
        let (_,dt)=cycle::clock_projection(&interval["clock"]["start"],&clock)?;
        let rclock=cycle::rational(&clock)?;
        let exact_time=rational_clock_key(rclock);
        let nominal=old+dt*v+(0.5*dt*dt)*accel;
        let incoming=v+dt*accel;
        let position_error=bound(ex(q).sub(ex(old).add(ex(v).mul(ex(dt))).add(ex(0.5).mul(ex(accel)).mul(ex(dt)).mul(ex(dt)))),
            policy.position,"stationary contact position error")?;
        let velocity_error=bound(ex(incoming).sub(true_v),policy.velocity,"preimpact velocity error")?;
        let mut contact=copy(interval,b,c)?;
        contact["clock"]["start"]=copy(&clock,b,c)?;
        contact["time"]=json!(exact_time.low);
        contact["initialContactImpact"]=copy(law,b,c)?;
        contact["contactImpactBoundary"]=copy(&clock,b,c)?;
        let (after,impulse)=initial_impact::apply(&contact,program,&[q],&[incoming],b,c)?
            .ok_or("E_INVARIANT: bounded event lost actual finite-geometry impulse")?;
        let e=real(&law["restitution"])?;
        let speed_tol=real(&law["maximumNormalSpeedResidualMetresPerSecond"])?;
        let momentum_tol=real(&law["maximumMomentumResidualNewtonSeconds"])?;
        let lambda=real(&impulse["impulseNewtonSeconds"])?;
        let true_after=true_v.mul(ex(-e));
        let post_error=bound(ex(after[0]).sub(true_after),policy.velocity,"postimpact velocity error")?;
        let normal_error=bound(ex(after[0]).mul(ex(g)).add(true_rate.mul(ex(e))),speed_tol,"physical-root restitution")?;
        let momentum_error=bound(ex(after[0]).sub(true_v).div(ex(inverse)).sub(ex(lambda).mul(ex(g))),
            momentum_tol,"physical-root momentum")?;
        let root_work=if let Some(value)=optional(&program["continuous"],"maximumImpactWorkResidualJoules"){
            let tolerance=real(value)?;
            if tolerance<=0.{return Err("E_SCOPE: positive physical root work tolerance".into());}
            let energy=ex(after[0]).square().sub(true_v.square()).div(ex(2.).mul(ex(inverse)));
            let work=true_rate.add(ex(after[0]).mul(ex(g))).mul(ex(0.5)).mul(ex(lambda));
            let residual=bound(energy.sub(work),tolerance,"physical-root work balance")?;
            json!({"energyChangeJoules":[energy.low,energy.high],"relativeWorkJoules":[work.low,work.high],
                "residualUpperJoules":residual})
        }else{Value::Null};
        b.reserve(bytes(1,16384)?)?;
        Ok(Self{clock:clock.clone(),terminal:vec![q],policy,receipt:json!({
            "schema":"asterion.native-executed-bounded-inward-event/1",
            "physicalRoot":{"lower":wire(&lower),"upper":wire(&upper),"relativeGapPolynomial":p.iter().map(|x|x.to_string()).collect::<Vec<_>>(),
                "origin":interval["clock"]["start"],"partitionDepth":depth,"isolationCellsVisited":cells,
                "earlierInwardRootsExcluded":true,"strictlyInward":true,"exactSpatialContactCoordinate":q},
            "executionClock":clock,"executionClockIsPhysicalRoot":false,"actualTimeErrorUpperSeconds":time_error,
            "actualPositionCorrectionUpperMetres":position_error,"unconstrainedNumericalEndCoordinate":nominal,
            "physicalRootVelocityEnclosure":[true_v.low,true_v.high],"actualIncomingVelocityErrorUpperMetresPerSecond":velocity_error,
            "actualOutgoingVelocityErrorUpperMetresPerSecond":post_error,"physicalRootNormalRestitutionResidualUpperMetresPerSecond":normal_error,
            "physicalRootMomentumResidualUpperNewtonSeconds":momentum_error,"physicalRootWorkBalance":root_work,
            "representativeImpulse":impulse,"sameFiniteContactGeometryAtPhysicalRoot":true,
            "scope":"one-coordinate stationary affine frictionless contact; local event error, not a global accumulated trajectory bound",
            "empiricalAcceptance":"pending"})})
    }
    pub(super) fn verify_flight(&mut self,interval:&Value,preview:&Value,result:&Value,acceleration:f64,b:&mut Budget,c:&AtomicBool)->Result<()>{
        if result["state"]["coordinates"]!=json!(self.terminal)||
            result["state"]["velocity"]!=self.receipt["representativeImpulse"]["originalVelocity"]||
            result["converged"]!=true||result["continuousVerification"]["state"]!="proved"{
            return Err("E_EVIDENCE: bounded event candidate did not retain the actual verified incoming path".into());
        }
        let q0=[real(&preview["coordinates"][0])?];let v0=[real(&preview["velocity"][0])?];
        let q1=[real(&result["state"]["coordinates"][0])?];let v1=[real(&result["state"]["velocity"][0])?];
        let path=Path{previous:&q0,previous_velocity:&v0,current:&q1,current_velocity:&v1,
            dt:real(&interval["dt"])?,cubic:true};
        // Cubic Hermite acceleration is affine in the local parameter:
        // checking both endpoint enclosures proves the entire incoming cell.
        let mut maximum=0f64;
        for u in [0.,1.]{
            b.charge(128,c)?;
            maximum=maximum.max(bound(path.acceleration(0,Range::exact(u))?.sub(Range::exact(acceleration)),
                self.policy.acceleration,"whole incoming flight acceleration")?);
        }
        self.receipt["actualWholeFlightAccelerationErrorUpperMetresPerSecondSquared"]=json!(maximum);
        self.receipt["incomingContinuousCollisionAndConstraintProof"]=json!(true);
        Ok(())
    }
}
