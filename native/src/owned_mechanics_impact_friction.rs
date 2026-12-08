//! Signed Coulomb impact with actual anisotropic tangent mobility and a
//! bounded monotone single-contact normal/tangent solve. These are momentum
//! jumps, not XPBD multipliers.
use super::{expression,friction,interval,metric::Metric,real,Budget,Result,Value};
use serde_json::json;
use std::sync::atomic::AtomicBool;

type Range=interval::Range;
fn norm(x:[f64;2])->f64{libm::hypot(x[0],x[1])}
fn scalar_pair(a:&[(usize,f64)],z:&[(usize,f64)],b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let mut result=0.;
    for (i,v) in a{
        b.charge(12,c)?;
        if let Ok(j)=z.binary_search_by_key(i,|v|v.0){result+=*v*z[j].1;}
    }
    if !result.is_finite(){return Err("E_NUMERIC: actual impact tangent metric".into());}
    Ok(result)
}
pub(super) struct Tangent<'a>{
    pub equations:[&'a Value;2],
    pub impulse:[f64;2],
    radius:f64,
    slip_factor:f64,
    effective:[f64;3],
    coupling:[f64;2],
    normal_margin:f64,
    sliding:bool,
}
pub(super) fn apply<'a>(constraint:&'a Value,normal:&expression::SparseGradient,normal_direction:&[(usize,f64)],
    normal_support:[f64;2],state:expression::State<'_>,after:&mut[f64],metric:&Metric,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(f64,Tangent<'a>)>{
    let law=&constraint["friction"];
    friction::basis(law,constraint,state,program,b,c)?;
    let coefficient=real(&law["coefficient"])?;
    if coefficient<=0.||normal_support[0]<=0.||normal_support[1]<=0.{
        return Err("E_SCOPE: actual compressive Coulomb impact demand and effective mass".into());
    }
    let list=law["expressions"].as_array().filter(|v|v.len()==2).ok_or("E_SCOPE: exact source contact tangent equations")?;
    let equations=[&list[0],&list[1]];
    let mut gradients=Vec::new();
    let mut directions=Vec::new();
    let mut diagonal=[0.;2];
    let mut slip=[0.;2];
    let mut coupling=[0.;2];
    for (axis,equation) in equations.iter().enumerate(){
        let (_,gradient)=expression::sparse(equation,state,program,b,c)?;
        if !gradient.velocity.is_empty(){return Err("E_SCOPE: physical displacement may not depend on impulse velocity".into());}
        let (effective,direction)=metric.direction(&gradient.coordinates,b,c)?;
        if effective<=0.||!effective.is_finite(){return Err("E_SCOPE: actual movable material tangent".into());}
        diagonal[axis]=effective;
        slip[axis]=gradient.time;
        for &(key,value) in &gradient.coordinates{
            b.charge(12,c)?;slip[axis]+=value*state.velocity[key];
        }
        let left=scalar_pair(&normal.coordinates,&direction,b,c)?;
        let right=scalar_pair(&gradient.coordinates,normal_direction,b,c)?;
        let scale=effective.max(normal_support[1]);
        if (left-right).abs()>scale*1e-12{return Err("E_EVIDENCE: asymmetric normal and tangent effective mass".into());}
        coupling[axis]=0.5*left+0.5*right;
        gradients.push(gradient);
        directions.push(direction);
    }
    let scale=diagonal[0].max(diagonal[1]);
    let cross0=scalar_pair(&gradients[0].coordinates,&directions[1],b,c)?;
    let cross1=scalar_pair(&gradients[1].coordinates,&directions[0],b,c)?;
    if (cross0-cross1).abs()>scale*1e-12{
        return Err("E_EVIDENCE: asymmetric actual tangent effective inertia".into());
    }
    let cross=0.5*cross0+0.5*cross1;
    let effective=[diagonal[0],cross,diagonal[1]];
    let w=normal_support[1];
    let demand=normal_support[0];
    let interval_norm=|v:[f64;2],b:&mut Budget|->Result<Range>{
        if v==[0.;2]{Ok(Range::exact(0.))}else{
            interval::sqrt_range(Range::exact(v[0]).square().add(Range::exact(v[1]).square()),b,c)
        }
    };
    let cn=interval_norm(coupling,b)?;
    if !cn.defined{return Err("E_EVIDENCE: actual normal/tangent coupling extent".into());}
    let (normal_impulse,impulse,slip_factor,sliding,normal_margin)=if cn.high==0.{
        let normal=demand/w;
        let (impulse,eta,sliding)=tangent_candidate(effective,slip,coefficient*normal,b,c)?;
        (normal,impulse,eta,sliding,w)
    }else{
        // Variational inequality sensitivity bounds tangential response to
        // a forcing change by 1/lambda_min. On the active disk, spectral
        // ratio bounds the response to a change in its positive radius.
        // Together they give a sufficient strictly increasing normal
        // residual. Weak/strongly coupled singular cases stay unresolved.
        let e=Range::exact;
        let high_cross=e(cross0.abs().max(cross1.abs()));
        let minimum=e(diagonal[0].min(diagonal[1])).sub(high_cross);
        let maximum=e(diagonal[0].max(diagonal[1])).add(high_cross);
        let sensitivity=cn.div(minimum).add(e(coefficient).mul(maximum.div(minimum)));
        let margin=e(w).sub(cn.mul(sensitivity));
        let compressive=e(w).sub(cn.mul(e(coefficient)));
        if !margin.defined||!compressive.defined||minimum.low<=scale*1e-12||margin.low<=w*1e-10||compressive.low<=0.{
            return Err("E_UNIDENTIFIED: coupled Coulomb impact lacks an admitted strictly monotone normal residual".into());
        }
        let mut low=0.;
        let mut high=2.*(demand/compressive.low);
        if !high.is_finite()||high<=0.{return Err("E_NUMERIC: actual normal impulse bracket".into());}
        let probe=|pressure:f64,b:&mut Budget|->Result<_>{
            let driven=std::array::from_fn(|i|slip[i]+pressure*coupling[i]);
            let (impulse,eta,sliding)=tangent_candidate(effective,driven,coefficient*pressure,b,c)?;
            let residual=w*pressure+coupling[0]*impulse[0]+coupling[1]*impulse[1]-demand;
            if !residual.is_finite(){return Err("E_NUMERIC: coupled normal restitution residual".into());}
            Ok((residual,impulse,eta,sliding))
        };
        let mut candidate=probe(high,b)?;
        if candidate.0<0.{return Err("E_EVIDENCE: actual coupled Coulomb normal bracket".into());}
        for _ in 0..64{
            b.charge(96,c)?;
            let middle=0.5*low+0.5*high;
            if middle<=low||middle>=high{break;}
            let trial=probe(middle,b)?;
            if trial.0>=0.{high=middle;candidate=trial;}else{low=middle;}
        }
        (high,candidate.1,candidate.2,candidate.3,margin.low)
    };
    let radius=coefficient*normal_impulse;
    if !normal_impulse.is_finite()||normal_impulse<=0.||!radius.is_finite()||radius<=0.{
        return Err("E_SCOPE: actual compressive Coulomb impulse radius".into());
    }
    for &(index,value) in normal_direction{b.charge(16,c)?;after[index]+=normal_impulse*value;}
    for axis in 0..2{for &(index,value) in &directions[axis]{
        b.charge(16,c)?;after[index]+=impulse[axis]*value;
    }}
    Ok((normal_impulse,Tangent{equations,impulse,radius,slip_factor,effective,coupling,normal_margin,sliding}))
}
fn tangent_candidate(effective:[f64;3],slip:[f64;2],radius:f64,b:&mut Budget,c:&AtomicBool)->Result<([f64;2],f64,bool)>{
    if !radius.is_finite()||radius<=0.{return Err("E_SCOPE: positive material impulse disk".into());}
    let solve=|shift:f64|friction::solve_disk_linear_system(effective,slip.map(|v|-v),shift,1e-12);
    let speed=norm(slip);
    if !speed.is_finite(){return Err("E_NUMERIC: actual material tangential speed after normal projection".into());}
    let free=solve(0.)?.ok_or("E_EVIDENCE: actual tangent effective inertia is singular")?;
    let result=if norm(free)<=radius{(free,0.,false)}else{
        let mut upper=speed/radius;
        if !upper.is_finite()||upper<=0.{return Err("E_NUMERIC: actual impact cone multiplier bracket".into());}
        let mut inside=None;
        for _ in 0..8{
            b.charge(64,c)?;
            if let Some(value)=solve(upper)?{if norm(value)<=radius{inside=Some(value);break;}}
            upper*=2.;
            if !upper.is_finite(){break;}
        }
        let mut contained=inside.ok_or("E_EVIDENCE: admissible upper bound on Coulomb impact multiplier")?;
        let mut lower=0.;
        for _ in 0..64{
            b.charge(64,c)?;
            let middle=0.5*lower+0.5*upper;
            if middle<=lower||middle>=upper{break;}
            match solve(middle)?{
                Some(value) if norm(value)<=radius=>{contained=value;upper=middle;},
                _=>lower=middle,
            }
        }
        (contained,upper,true)
    };
    Ok(result)
}


impl Tangent<'_>{
    pub(super) fn observe(&self,before:&interval::State<'_>,after:&interval::State<'_>,
        tolerances:[f64;2],program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Range,Value)>{
        let e=Range::exact;
        let mut observed_before=[[0.;2];2];let mut observed_after=[[0.;2];2];
        let mut work=e(0.);
        for axis in 0..2{
            let (_,a)=interval::evaluate_with_rate(self.equations[axis],before,&|_|Ok(e(0.)),program,b,c)?;
            let (_,z)=interval::evaluate_with_rate(self.equations[axis],after,&|_|Ok(e(0.)),program,b,c)?;
            let residual=z.add(e(self.slip_factor).mul(e(self.impulse[axis])));
            if !a.defined||!residual.defined||residual.low< -tolerances[0]||residual.high>tolerances[0]{
                return Err("E_EVIDENCE: independently measured postimpact slip violates Coulomb stationarity".into());
            }
            observed_before[axis]=[a.low,a.high];observed_after[axis]=[z.low,z.high];
            work=work.add(a.add(z).mul(e(0.5)).mul(e(self.impulse[axis])));
        }
        let squared=e(self.impulse[0]).square().add(e(self.impulse[1]).square());
        let actual_norm=if self.impulse==[0.;2]{e(0.)}else{interval::sqrt_range(squared,b,c)?};
        if !actual_norm.defined||actual_norm.high>self.radius+tolerances[1]||
            self.sliding&&actual_norm.low<self.radius-tolerances[1]||
            !work.defined||work.high>tolerances[0]*self.radius{
            return Err("E_EVIDENCE: actual tangential jump fails independent cone, complementarity, or work bounds".into());
        }
        let output=json!({"kind":if self.sliding{"sliding"}else{"sticking"},"actualTangentImpulseNewtonSeconds":self.impulse,
            "coneRadiusNewtonSeconds":self.radius,"beforeRelativeMetresPerSecond":observed_before,
            "afterRelativeMetresPerSecond":observed_after,"tangentInverseMassPackedSymmetric":self.effective,
            "normalTangentEffectiveCoupling":self.coupling,"monotoneNormalResidualSlopeLowerBound":self.normal_margin,
            "workJoules":[work.low,work.high],"independentConeAndStationarity":true});
        Ok((work,output))
    }
}
