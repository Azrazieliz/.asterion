//! Signed affine-time physical forcing. The contained source expressions
//! remain authoritative: recover their slope, integrate the actual cubic
//! drift, then independently compare its acceleration with the originals.
use super::{bytes,continuous::Path,interval::{self,Range},optional,real,size,vector,Budget,Result,Value};
use serde_json::json;
use std::sync::atomic::AtomicBool;

pub(super) struct ForceLaw<'a>{rows:&'a [Value],pub slope:Vec<f64>,inverse:Vec<f64>,base:Vec<f64>,tolerance:f64}
fn parse(expr:&Value,depth:usize,remaining:&mut usize,maximum_depth:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<([f64;2],bool)>>{
    b.charge(16,c)?;
    *remaining=remaining.checked_sub(1).ok_or("E_LIMIT: bounded signed affine time-force source")?;
    if depth>maximum_depth{return Err("E_LIMIT: signed affine time-force expression depth".into());}
    if expr.is_number()||expr["op"]=="constant"{
        return Ok(Some(([real(if expr.is_number(){expr}else{&expr["value"]})?,0.],false)));
    }
    if expr["op"]=="time"{return Ok(Some(([0.,1.],true)));}
    let Some(op)=expr["op"].as_str()else{return Ok(None);};
    let Some(args)=expr["args"].as_array().filter(|v|!v.is_empty())else{return Ok(None);};
    let Some((mut result,mut has_time))=parse(&args[0],depth+1,remaining,maximum_depth,b,c)?else{return Ok(None);};
    if op=="neg"&&args.len()==1{return Ok(Some((result.map(|v|-v),has_time)));}
    if !matches!(op,"add"|"sub"|"mul"|"div")||matches!(op,"sub"|"div")&&args.len()!=2{return Ok(None);}
    for term in &args[1..]{
        let Some((next,next_time))=parse(term,depth+1,remaining,maximum_depth,b,c)?else{return Ok(None);};
        result=match op{
            "add"=>[result[0]+next[0],result[1]+next[1]],
            "sub"=>[result[0]-next[0],result[1]-next[1]],
            "mul" if !has_time||!next_time=>[result[0]*next[0],result[0]*next[1]+result[1]*next[0]],
            "div" if !next_time&&next[0]!=0.=>result.map(|v|v/next[0]),
            _=>return Ok(None)
        };
        has_time|=next_time;
        if result.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite signed affine time-force coefficients".into());}
    }
    Ok(Some((result,has_time)))
}
impl<'a> ForceLaw<'a>{
    pub(super) fn read(inputs:&'a Value,program:&Value,n:usize,damping:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        if program["continuous"]["allowAffineTimeForceIntegration"]!=true||damping!=0.||inputs["trajectory"]["interpolation"]!="cubic-hermite"
            ||optional(inputs,"massMatrix").is_some()||optional(inputs,"potentialExpression").is_some()||
            inputs["signedBallisticFlight"]==true||!inputs["clock"].is_object()||
            ["coordinateUnits","forceUnits"].into_iter().zip(["m","N"]).any(|(key,unit)|
                inputs[key].as_array().is_none_or(|rows|rows.len()!=n||rows.iter().any(|v|v!=unit))){
            return Ok(None);
        }
        let Some(rows)=optional(inputs,"forceExpressions").and_then(Value::as_array).filter(|rows|rows.len()==n)else{return Ok(None);};
        let Some(inverse)=inputs["inverseMass"].get("diagonal")else{return Ok(None);};
        let tolerance=real(&program["continuous"]["maximumAffineAccelerationErrorMetresPerSecondSquared"])?;
        if tolerance<=0.||tolerance>0.001{return Err("E_SCOPE: finite explicit acceleration residual tolerance for the authored force".into());}
        let ceiling=size(&program["maximumExpressionNodes"])?;
        let depth=size(&program["maximumExpressionDepth"])?;
        let mut slope=Vec::new();b.reserve(bytes(n,8)?)?;slope.try_reserve_exact(n)?;
        for expr in rows{
            let mut remaining=ceiling;
            let Some(([_,gradient],_))=parse(expr,0,&mut remaining,depth,b,c)?else{drop(slope);b.release(bytes(n,8)?);return Ok(None);};
            slope.push(gradient);
        }
        if slope.iter().all(|v|*v==0.){drop(slope);b.release(bytes(n,8)?);return Ok(None);}
        let inverse=vector(inverse,n,b)?;
        let base=if let Some(source)=inputs.get("forces"){vector(source,n,b)?}else{b.reserve(bytes(n,8)?)?;vec![0.;n]};
        Ok(Some(Self{rows,inverse,base,slope,tolerance}))
    }

    pub(super) fn verify(&self,program:&Value,path:&Path<'_>,time:f64,b:&mut Budget,c:&AtomicBool)->Result<Value>{
        let missing=|_|Err("E_SCOPE: affine time-force proof encountered a hidden state coordinate".into());
        let mut maximum=0.0f64;
        for (i,original) in self.rows.iter().enumerate(){
            b.charge(96,c)?;
            for u in [0.,1.]{
                let u=Range::exact(u);
                let at=Range::exact(time).add(Range::exact(path.dt).mul(u));
                let source=interval::evaluate(original,&interval::State{coordinate:&missing,velocity:&missing,time:Some(at)},program,b,c)?;
                let expected=source.add(Range::exact(self.base[i])).mul(Range::exact(self.inverse[i]));
                let observed=path.acceleration(i,u)?;
                let residual=observed.sub(expected);
                if !residual.defined||residual.low< -self.tolerance||residual.high>self.tolerance{
                    return Err("E_EVIDENCE: actual continuous cubic acceleration does not match the signed affine-time source force".into());
                }
                maximum=maximum.max(residual.low.abs().max(residual.high.abs()));
            }
        }
        b.reserve(2048)?;
        Ok(json!({"state":"independently-observed-actual-affine-time-force-and-cubic-drift",
            "maximumAccelerationErrorMetresPerSecondSquared":maximum,
            "scope":"entire cubic Hermite interval; source and drift acceleration are affine and independently rebound at both endpoints",
            "independentSourceForceExpressionsReopened":true,"stateDependentConstitutiveLawInferred":false}))
    }
}

#[cfg(test)]
mod future_affine_force_source{
    use super::*;
    #[test]
    fn linearly_changing_actual_force_has_true_cubic_position_and_independent_force_balance(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<26);
        let clock=|n|json!({"numerator":n,"denominator":1});
        let force=json!({"op":"mul","args":[12.,{"op":"time"}]});
        let input=json!({"state":{"coordinates":[0.],"velocity":[0.],"multipliers":[]},"coordinateUnits":["m"],"forceUnits":["N"],
            "forceExpressions":[force],"forces":[0.],"inverseMass":{"diagonal":[0.5]},"time":0.,"dt":1.,"damping":0.,
            "stateScale":[1.,1.],"forceScale":[1.],"constraints":[],"trajectory":{"interpolation":"cubic-hermite"},
            "clock":{"start":clock(0),"end":clock(1),"units":"s"}});
        let mut program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
            "maximumExpressionNodes":64,"maximumExpressionDepth":8,"maximumIterations":4,"residualTolerance":1e-8,"warmStart":false,
            "continuous":{"maximumIntervals":64,"maximumDepth":8,"minimumParameterWidth":0.001,"scaledTolerance":1e-8,
                "allowAffineTimeForceIntegration":true,"maximumAffineAccelerationErrorMetresPerSecondSquared":1e-8}});
        let actual=super::super::execute(&program,&input,&mut b,&c).unwrap();
        assert_eq!(actual["state"]["coordinates"],json!([1.]));
        assert_eq!(actual["state"]["velocity"],json!([3.]));
        assert_eq!(actual["forceVerification"]["evaluatedForces"],json!([12.]));
        assert_eq!(actual["integration"]["affineTimeForceObservation"]["independentSourceForceExpressionsReopened"],true);
        let forged=Path{previous:&[0.],previous_velocity:&[0.],current:&[2.],current_velocity:&[3.],dt:1.,cubic:true};
        let law=ForceLaw::read(&input,&program,1,0.,&mut b,&c).unwrap().unwrap();
        assert!(law.verify(&program,&forged,0.,&mut b,&c).is_err());
        // A rounded zero in a time-dependent slope never authorizes a
        // nonlinear product as an affine source.
        let nested=json!({"op":"mul","args":[{"op":"sub","args":[{"op":"time"},{"op":"time"}]},{"op":"time"}]});
        assert!(parse(&nested,0,&mut 20,8,&mut b,&c).unwrap().is_none());
        program["continuous"]["allowAffineTimeForceIntegration"]=json!(false);
        assert!(ForceLaw::read(&input,&program,1,0.,&mut b,&c).unwrap().is_none());
    }
}
