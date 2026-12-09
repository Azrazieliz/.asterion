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
