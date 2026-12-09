//! Axis-local mixed second- and first-order native dynamics. M+dt C is
//! the discrete constraint metric even on a truly zero-inertia mode.
//! Never represent massless cloth by a pinned or fictitiously massive DOF.
use super::{bytes,expression,interval::Range,metric,optional,real,vector,Budget,Result,Value};
use serde_json::json;
use std::sync::atomic::AtomicBool;

pub(super) struct Viscous{mass:Vec<f64>,drag:Vec<f64>,massless:usize}
impl Viscous{
    pub(super) fn read(inputs:&Value,program:&Value,n:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let Some(row)=optional(inputs,"viscousMetric")else{return Ok(None);};
        if row["schema"]!="asterion.native-mixed-inertial-viscous-metric/1"||row.as_object().is_none_or(|v|v.len()!=3)
            ||program["forceSolve"]["allowMixedInertialViscousMetric"]!=true
            ||optional(inputs,"inverseMass").is_some()||optional(inputs,"massMatrix").is_some()
            ||real(&inputs["damping"])?!=0.||inputs["signedBallisticFlight"]==true
            ||optional(inputs,"initialContactImpact").is_some()||optional(inputs,"discoverContactImpact").is_some()
            ||optional(&program["continuous"],"forceBalance").is_some(){
            return Err("E_SCOPE: signed mixed viscous metric cannot replace inertia, discrete damping, or established continuous/impact laws".into());
        }
        for (field,unit) in [("coordinateUnits","m"),("forceUnits","N")]{
            let rows=inputs[field].as_array().filter(|v|v.len()==n)
                .ok_or("E_BINDING: actual mixed linear mechanics unit extent")?;
            for value in rows{b.charge(16,c)?;if value!=unit{return Err("E_BINDING: mixed linear mechanics uses metres and newtons".into());}}
        }
        let mass=vector(&row["diagonalMassKg"],n,b)?;
        let drag=vector(&row["diagonalDragKgPerSecond"],n,b)?;
        let mut massless=0;
        for (&m,&d) in mass.iter().zip(&drag){
            b.charge(16,c)?;
            if m<0.||d<0.||m==0.&&d==0.{return Err("E_TYPE: actual passive mixed inertia and strictly positive massless damping".into());}
            massless+=usize::from(m==0.);
        }
        if massless==0{return Err("E_SCOPE: mixed viscous metric must include an actual overdamped coordinate".into());}
        Ok(Some(Self{mass,drag,massless}))
    }

    pub(super) fn effective(&self,dt:f64,b:&mut Budget,c:&AtomicBool)->Result<metric::Metric>{
        let n=self.mass.len();b.reserve(bytes(n,8)?)?;
        let mut values=Vec::new();values.try_reserve_exact(n)?;
        for (&m,&d) in self.mass.iter().zip(&self.drag){
            b.charge(24,c)?;
            let effective=m+dt*d;
            let inverse=1./effective;
            if effective<=0.||!effective.is_finite()||inverse<=0.||!inverse.is_finite(){
                return Err("E_NUMERIC: effective mixed time-discrete kinetic metric".into());
            }
            values.push(inverse);
        }
        metric::Metric::from_effective_inverse(values,b)
    }

    pub(super) fn predict(&self,actual:&metric::Metric,prior:&[f64],forces:&[f64],dt:f64,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        b.reserve(bytes(self.mass.len(),8)?)?;
        let mut impulse=Vec::new();impulse.try_reserve_exact(self.mass.len())?;
        for (i,&m) in self.mass.iter().enumerate(){
            b.charge(32,c)?;
            let moment=m*prior[i]+dt*forces[i];
            if !moment.is_finite(){return Err("E_NUMERIC: actual mixed momentum right side".into());}
            impulse.push(moment);
        }
        let result=actual.inverse(&impulse,b,c);
        let held=bytes(impulse.capacity(),8)?;
        drop(impulse);
        b.release(held);
        result
    }

    pub(super) fn observe(&self,inputs:&Value,program:&Value,state:expression::State<'_>,prior:&[f64],dt:f64,impulses:&[f64],
        scale:&[f64],b:&mut Budget,c:&AtomicBool)->Result<(Vec<f64>,Vec<f64>,f64)>{
        let actual=metric::forces(inputs,state,program,b,c)?;
        let n=self.mass.len();b.reserve(bytes(n,8)?)?;
        let s=Range::exact;
        let mut residual=Vec::new();residual.try_reserve_exact(n)?;
        let mut maximum=0f64;
        for i in 0..n{
            b.charge(128,c)?;
            // Independently recover the original inertia and dissipative
            // force, not the combined numerical preconditioner M+dt C.
            let inertia=s(self.mass[i]).mul(s(state.velocity[i]).sub(s(prior[i])).div(s(dt)));
            let drag=s(self.drag[i]).mul(s(state.velocity[i]));
            let error=inertia.add(drag).sub(s(actual[i])).sub(s(impulses[i]).div(s(dt)));
            let scaled=error.div(s(scale[i]));
            if !scaled.defined{return Err("E_NUMERIC: independently enclosed mixed viscous force balance".into());}
            maximum=maximum.max(scaled.low.abs()).max(scaled.high.abs());
            residual.push(error.low*0.5+error.high*0.5);
        }
        Ok((actual,residual,maximum))
    }

    pub(super) fn observe_continuous(&self,inputs:&Value,program:&Value,path:&super::continuous::Path<'_>,
        b:&mut Budget,c:&AtomicBool)->Result<Value>{
        use super::{interval,size};
        let Some(policy)=optional(&program["forceSolve"],"independentViscousContinuousBalance")else{return Ok(Value::Null);};
        let threshold=real(&policy["maximumAbsoluteResidualNewtons"])?;
        let maximum=size(&policy["maximumIntervals"])?;
        let depth_limit=size(&policy["maximumDepth"])?;
        let axes=policy["coordinates"].as_array().filter(|v|!v.is_empty()&&v.len()<=self.mass.len())
            .ok_or("E_BINDING: signed actual mixed continuous-equation coordinate scope")?;
        if policy["schema"]!="asterion.native-independent-mixed-viscous-continuous-balance/1"
            ||threshold<=0.||maximum==0||depth_limit==0||depth_limit>53{
            return Err("E_TYPE: actual independent mixed equation continuous work and residual grant".into());
        }
        let start=if optional(inputs,"clock").is_some(){
            interval::rational_clock_key(super::cycle::rational(&inputs["clock"]["start"])?)
        }else{Range::exact(real(&inputs["time"])?)};
        let threshold=Range::exact(threshold);
        let mut selected=std::collections::BTreeSet::new();
        let mut reports=Vec::new();
        let mut checked=0usize;let mut complete=true;
        let constraints=inputs["constraints"].as_array().ok_or("E_BINDING: actual continuous mixed constraint incidence")?;
        let expressions=optional(inputs,"forceExpressions").map(|v|v.as_array().filter(|v|v.len()==self.mass.len())
            .ok_or("E_BINDING: actual continuous mixed force expression extent")).transpose()?;
        let force=optional(inputs,"forces").map(|v|v.as_array().filter(|v|v.len()==self.mass.len())
            .ok_or("E_BINDING: actual continuous mixed force extent")).transpose()?;
        let potential=optional(inputs,"potentialExpression");
        let prescribed=if let Some(spec)=optional(policy,"activeEqualityReaction"){
            let id=spec["constraint"].as_str().filter(|v|!v.is_empty()).ok_or("E_BINDING: signed actual mixed reaction identity")?;
            let pivot=size(&spec["pivotCoordinate"])?;
            let maximum_force=real(&spec["maximumAbsoluteReactionNewtons"])?;
            let maximum_gap=real(&spec["maximumConstraintResidualMetres"])?;
            let minimum_pivot=real(&spec["minimumAbsolutePivotGradient"])?;
            let mut rows=constraints.iter().filter(|row|row["id"]==id);
            let row=rows.next().ok_or("E_BINDING: signed mixed equality reaction missing from actual constraints")?;
            if spec["schema"]!="asterion.native-independent-mixed-equality-reaction/1"
                ||rows.next().is_some()||pivot>=self.mass.len()||!axes.iter().any(|node|node.as_u64()==Some(pivot as u64))
                ||maximum_force<=0.||maximum_gap<0.||minimum_pivot<=0.||row["kind"]!="equal"||row["unit"]!="m"
                ||real(&row["compliance"])?!=0.||optional(row,"friction").is_some()
                ||optional(row,"normalDampingNewtonSecondsPerMetre").is_some()||optional(row,"prescribedCompliance").is_some(){
                return Err("E_SCOPE: one explicit hard frictionless equality and a separately measured mixed pivot are required".into());
            }
            Some((row,pivot,maximum_force,maximum_gap,minimum_pivot))
        }else{None};
        b.reserve(bytes(depth_limit+2,86)?.checked_add(bytes(axes.len(),2048)?)
            .ok_or("E_LIMIT: actual mixed continuous proof workspace")?)?;
        for coordinate in axes{
            b.charge(96,c)?;
            let index=size(coordinate)?;
            if index>=self.mass.len()||!selected.insert(index){return Err("E_BINDING: unique actual mixed coordinate in continuous observer".into());}
            let mut work=Vec::new();work.try_reserve_exact(depth_limit+2)?;work.push(([0.,1.],0usize));
            let mut verified=0usize;let mut maximum_error=0f64;let mut maximum_reaction=0f64;let mut unresolved=None;
            while let Some((cell,depth))=work.pop(){
                b.charge(16,c)?;
                if checked==maximum{unresolved=Some((cell,"signed-proof-work-limit"));break;}
                checked+=1;
                let u=Range::interval(cell[0],cell[1]);
                let coordinates=|axis|path.value(axis,u,false);
                let velocity=|axis|path.value(axis,u,true);
                let state=interval::State{coordinate:&coordinates,velocity:&velocity,time:Some(start.add(u.mul(Range::exact(path.dt))))};
                let unaffected=|degree:usize,b:&mut Budget|->Result<bool>{
                    for constraint in constraints{
                        b.charge(48,c)?;
                        if prescribed.is_some_and(|(active,_,_,_,_)|active["id"]==constraint["id"]){continue;}
                        let (gap,partial)=interval::evaluate_with_coordinate_partial(&constraint["expression"],&state,degree,program,b,c)?;
                        if constraint["kind"]=="nonnegative"&&gap.defined&&gap.low>0.{
                            // A strictly open unilateral gap carries neither
                            // the normal reaction nor its Coulomb drag.
                            continue;
                        }
                        if !partial.defined||partial.low!=0.||partial.high!=0.{return Ok(false);}
                        if let Some(law)=optional(constraint,"friction"){
                            let tangent=law["expressions"].as_array().ok_or("E_BINDING: actual mixed constraint tangent expression incidence")?;
                            for equation in tangent{
                                let (_,v)=interval::evaluate_with_coordinate_partial(equation,&state,degree,program,b,c)?;
                                if !v.defined||v.low!=0.||v.high!=0.{return Ok(false);}
                            }
                        }
                    }
                    Ok(true)
                };
                let original_residual=|degree:usize,b:&mut Budget|->Result<Range>{
                    let mut authored=Range::exact(force.map(|row|real(&row[degree])).transpose()?.unwrap_or(0.));
                    if let Some(rows)=expressions{authored=authored.add(interval::evaluate(&rows[degree],&state,program,b,c)?);}
                    if let Some(expression)=potential{
                        let (_,gradient)=interval::evaluate_with_coordinate_partial(expression,&state,degree,program,b,c)?;
                        authored=authored.sub(gradient);
                    }
                    let inertia=Range::exact(self.mass[degree]).mul(path.acceleration(degree,u)?);
                    let drag=Range::exact(self.drag[degree]).mul(velocity(degree)?);
                    Ok(inertia.add(drag).sub(authored))
                };
                let mut reason="not-proved-uncoupled-from-continuous-constraint-load";
                let mut definitely_outside=false;
                let candidate=if !unaffected(index,b)?{None}
                    else if let Some((active,pivot,max_reaction,max_gap,min_pivot))=prescribed{
                        reason="unproved-actual-hard-equality-or-conditioned-reaction";
                        let constraint=&active["expression"];
                        let (gap,axis)=interval::evaluate_with_coordinate_partial(constraint,&state,pivot,program,b,c)?;
                        if gap.defined&&gap.low>= -max_gap&&gap.high<=max_gap&&axis.defined
                            &&(axis.low>=min_pivot||axis.high<= -min_pivot)&&
                            (pivot==index||unaffected(pivot,b)?){
                            let load=original_residual(pivot,b)?.div(axis);
                            if load.defined&&load.low>= -max_reaction&&load.high<=max_reaction{
                                let residual=if pivot==index{Range::exact(0.)}else{
                                    let (_,gradient)=interval::evaluate_with_coordinate_partial(constraint,&state,index,program,b,c)?;
                                    original_residual(index,b)?.sub(gradient.mul(load))
                                };
                                Some((residual,load))
                            }else{None}
                        }else{None}
                    }else{Some((original_residual(index,b)?,Range::exact(0.)))};
                if let Some((residual,load))=candidate{
                    if residual.defined&&residual.low>= -threshold.low&&residual.high<=threshold.low{
                        maximum_error=maximum_error.max(residual.low.abs()).max(residual.high.abs());
                        maximum_reaction=maximum_reaction.max(load.low.abs()).max(load.high.abs());
                        verified+=1;continue;
                    }
                    definitely_outside=residual.defined&&(residual.low>threshold.high||residual.high< -threshold.high);
                    reason=if definitely_outside{"continuous-equation-residual-violates-grant"}else{"continuous-equation-residual-not-bounded"};
                }
                let mid=cell[0]+(cell[1]-cell[0])*0.5;
                if definitely_outside||depth==depth_limit||!(cell[0]<mid&&mid<cell[1]){
                    unresolved=Some((cell,reason));break;
                }
                work.push(([mid,cell[1]],depth+1));work.push(([cell[0],mid],depth+1));
            }
            complete&=unresolved.is_none();
            reports.push(json!({"coordinate":index,"provedCells":verified,"maximumObservedAbsoluteResidualNewtons":maximum_error,
                "completePartition":unresolved.is_none(),"maximumObservedAbsoluteEqualityReactionNewtons":prescribed.is_some().then_some(maximum_reaction),
                "firstUnprovedCell":unresolved.map(|(cell,reason)|json!({"parameter":cell,"reason":reason}))}));
        }
        Ok(json!({"schema":"asterion.native-mixed-viscous-continuous-observation/1",
            "state":if complete{"proved"}else{"unresolved"},"wholeIntervalCovered":complete,"actualObservedCells":checked,
            "maximumAbsoluteResidualNewtons":threshold.low,"actualCoordinateReports":reports,
            "independentlyReconstructedEquality":prescribed.map(|(row,pivot,_,_,_)|json!({"constraint":row["id"],
                "forcePivotCoordinate":pivot,"source":"retained-pivot-trajectory-and-original-SI-forces-not-producer-multipliers"})),
            "unobservedConstraintLoadsInferred":false,"exactForceIdentityOrTruncationErrorClaimed":false}))
    }

    pub(super) fn receipt(&self)->Value{
        json!({"physicalInertialMassKg":self.mass,"physicalViscousDragKgPerSecond":self.drag,
            "trueZeroInertiaCoordinateCount":self.massless,"exactDiscreteBalance":"M delta-v / dt + D v = F + constraint impulse / dt",
            "artificialMassAdded":false,"continuousForceOrImpactCertified":false})
    }
}


#[cfg(test)]
mod future_mixed_motion_fixtures{
    use super::*;
    use crate::owned_mechanics::execute;

    fn program()->Value{
        json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
            "maximumExpressionNodes":64,"maximumExpressionDepth":8,"maximumIterations":16,"residualTolerance":1e-10,
            "forceSolve":{"allowMixedInertialViscousMetric":true,"maximumIterations":64,"residualTolerance":1e-9,
                "relaxation":1.,"maximumForceIterationsPerStage":1}})
    }
    fn input()->Value{
        json!({"state":{"coordinates":[0.,0.],"velocity":[123.,1.],"multipliers":[]},"time":0.,"dt":0.125,
            "damping":0.,"forces":[2.,3.],"forceExpressions":null,"constraints":[],
            "coordinateUnits":["m","m"],"forceUnits":["N","N"],"stateScale":[1.,1.,1.,1.],"forceScale":[1.,1.],
            "viscousMetric":{"schema":"asterion.native-mixed-inertial-viscous-metric/1",
                "diagonalMassKg":[0.,2.],"diagonalDragKgPerSecond":[4.,0.]},
            "trajectory":{"interpolation":"cubic-hermite"}})
    }
    fn run(p:&Value,q:&Value)->Result<Value>{
        execute(p,q,&mut Budget::new(1<<27,1<<28),&AtomicBool::new(false))
    }
    #[test]
    fn zero_inertia_is_a_movable_dissipative_coordinate_not_a_pin(){
        let mut q=input();
        let actual=run(&program(),&q).unwrap();
        assert_eq!(actual["converged"],true);
        assert_eq!(actual["state"]["velocity"],json!([0.5,1.1875]));
        assert_eq!(actual["state"]["coordinates"],json!([0.0625,0.1484375]));
        assert_eq!(actual["integration"]["viscousMetric"]["trueZeroInertiaCoordinateCount"],1);
        assert_eq!(actual["integration"]["viscousMetric"]["artificialMassAdded"],false);
        q["constraints"]=json!([{"id":"cloth-root-contact","kind":"equal","compliance":0.,
            "residualScale":1.,"unit":"m","expression":{"op":"sub","args":[{"op":"coordinate","index":0},0.125]}}]);
        let projected=run(&program(),&q).unwrap();
        assert_eq!(projected["converged"],true);
        assert_eq!(projected["state"]["velocity"][0],1.);
        assert_eq!(projected["constraintGeneralizedImpulse"][0],0.25);
        q["initialContactImpact"]=json!({"id":"not-an-inertial-contact"});
        assert!(run(&program(),&q).unwrap_err().to_string().contains("viscous metric"));
    }
    #[test]
    fn continuous_original_viscous_equilibrium_requires_the_actual_entry_and_exit_velocities(){
        let mut p=program();
        p["forceSolve"]["independentViscousContinuousBalance"]=json!({
            "schema":"asterion.native-independent-mixed-viscous-continuous-balance/1",
            "coordinates":[0],"maximumAbsoluteResidualNewtons":1e-8,"maximumIntervals":128,"maximumDepth":16});
        let mut q=input();
        q["state"]["velocity"][0]=json!(0.5);
        let accepted=run(&p,&q).unwrap();
        assert_eq!(accepted["converged"],true);
        assert_eq!(accepted["integration"]["independentViscousContinuousBalance"]["wholeIntervalCovered"],true);
        assert_eq!(accepted["integration"]["independentViscousContinuousBalance"]["actualCoordinateReports"][0]["provedCells"],1);
        q["state"]["velocity"][0]=json!(5.);
        let refused=run(&p,&q).unwrap();
        assert_eq!(refused["forceVerification"]["state"],"converged");
        assert_eq!(refused["state"]["velocity"][0],0.5);
        assert_eq!(refused["converged"],false);
        assert_eq!(refused["integration"]["independentViscousContinuousBalance"]["wholeIntervalCovered"],false);
    }
    #[test]
    fn one_actual_equality_reaction_explains_both_mixed_dynamic_coordinates(){
        let mut p=program();
        p["forceSolve"]["independentViscousContinuousBalance"]=json!({
            "schema":"asterion.native-independent-mixed-viscous-continuous-balance/1","coordinates":[0,1],
            "maximumAbsoluteResidualNewtons":1e-8,"maximumIntervals":512,"maximumDepth":16,
            "activeEqualityReaction":{"schema":"asterion.native-independent-mixed-equality-reaction/1",
                "constraint":"coupled-root","pivotCoordinate":0,"maximumAbsoluteReactionNewtons":2.01,
                "maximumConstraintResidualMetres":0.001,"minimumAbsolutePivotGradient":0.5}});
        let mut q=input();
        q["state"]["velocity"]=json!([0.5,0.]);q["forces"]=json!([0.,-2.]);
        q["constraints"]=json!([{"id":"coupled-root","kind":"equal","compliance":0.,
            "residualScale":1.,"unit":"m","expression":{"op":"sub","args":[{"op":"add","args":[
                {"op":"coordinate","index":0},{"op":"coordinate","index":1}]},
                {"op":"mul","args":[0.5,{"op":"time"}]}]}}]);
        let actual=run(&p,&q).unwrap();
        assert_eq!(actual["converged"],true);
        assert!(real(&actual["state"]["velocity"][1]).unwrap().abs()<1e-12);
        let proof=&actual["integration"]["independentViscousContinuousBalance"];
        assert_eq!(proof["independentlyReconstructedEquality"]["constraint"],"coupled-root");
        for row in proof["actualCoordinateReports"].as_array().unwrap(){
            assert_eq!(row["completePartition"],true);
            assert!((real(&row["maximumObservedAbsoluteEqualityReactionNewtons"]).unwrap()-2.).abs()<1e-8);
        }
        p["forceSolve"]["independentViscousContinuousBalance"]["activeEqualityReaction"]["maximumAbsoluteReactionNewtons"]=json!(1.9);
        let refused=run(&p,&q).unwrap();
        assert_eq!(refused["forceVerification"]["state"],"converged");
        assert_eq!(refused["converged"],false);
    }

    #[test]
    fn resumed_actual_state_dependent_overdamped_step_matches_direct_solve(){
        let mut q=input();
        q["forceExpressions"]=json!([{"op":"mul","args":[-4.,{"op":"coordinate","index":0}]},0.]);
        let p=program();
        let whole=run(&p,&q).unwrap();
        assert_eq!(whole["converged"],true);
        assert!((real(&whole["state"]["coordinates"][0]).unwrap()-1./18.).abs()<1e-9);
        let mut staged=p.clone();staged["operation"]=json!("constrained-step-stage");
        let mut completed=None;
        for ordinal in 0..64{
            let part=run(&staged,&q).unwrap();
            if part["state"]=="completed"{assert!(ordinal>0);completed=Some(part["solution"].clone());break;}
            assert_eq!(part["state"],"yielded");
            if ordinal==0{
                let mut substituted=q.clone();
                substituted["frontier"]=part["frontier"].clone();
                substituted["viscousMetric"]["diagonalDragKgPerSecond"][0]=json!(5.);
                assert!(run(&staged,&substituted).unwrap_err().to_string().contains("different step"));
            }
            q["frontier"]=part["frontier"].clone();
        }
        let resumed=completed.unwrap();
        assert_eq!(resumed["state"],whole["state"]);
        assert_eq!(resumed["forceVerification"],whole["forceVerification"]);
    }
}
