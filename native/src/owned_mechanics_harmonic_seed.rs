//! Bounded native steady harmonic phase candidates for periodic shooting.
//! These are initial hypotheses only. They cannot change the active force,
//! material, constraint, collision, or actual final replay authorities.
use super::{cycle,real,size,Budget,Result,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

pub(super) fn propose(policy:&Value,steps:&[Value],fixed:&[(usize,f64)],scale:&[f64],
    initial:&mut [f64],b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let schema="asterion.native-linear-harmonic-phase-seed/1";
    if policy["schema"]!=schema||policy.as_object().is_none_or(|v|v.len()!=5)
        ||initial.is_empty()||initial.len()%2!=0||initial.len()!=scale.len(){
        return Err("E_SCOPE: separately signed mechanical harmonic seed, in actual phase-space dimensions".into());
    }
    let n=initial.len()/2;
    let maximum=size(&policy["maximumTerms"])?;
    let threshold=real(&policy["minimumResponseMagnitudeNewtonsPerMetre"])?;
    let displacement=real(&policy["maximumScaledSeedDisplacement"])?;
    if maximum==0||threshold<=0.||displacement<=0.{
        return Err("E_SCOPE: positive actual harmonic candidate work, response and displacement bounds".into());
    }
    let rows=policy["coordinateProfiles"].as_array().filter(|v|!v.is_empty()&&v.len()<=n)
        .ok_or("E_SCOPE: actual admitted distinct harmonic seed coordinates")?;
    let first=steps.first().ok_or("E_CLOCK: actual source opening cycle")?;
    let last=steps.last().ok_or("E_CLOCK: actual source terminal cycle")?;
    let (_,duration)=cycle::clock_projection(&first["clock"]["start"],&last["clock"]["end"])?;
    let applied=b.with_live_scope(|b|{
        b.reserve(u64::try_from(initial.len())?.checked_mul(24).and_then(|v|v.checked_add(u64::try_from(rows.len()).ok()?.checked_mul(128)?))
            .ok_or("E_LIMIT: retained physical harmonic phase candidate")?)?;
        let mut candidate=initial.to_vec();let mut coordinates=BTreeSet::new();let mut total=0usize;
        for row in rows{
            b.charge(160,c)?;
            if row.as_object().is_none_or(|v|v.len()!=6){return Err("E_TYPE: exact actual harmonic coordinate profile".into());}
            let position=size(&row["coordinate"])?;
            if position>=n||!coordinates.insert(position){return Err("E_BINDING: unique actual harmonic coordinate identity".into());}
            for step in steps{
                b.charge(24,c)?;
                if step["coordinateUnits"].as_array().is_none_or(|units|units.len()!=n||units[position]!="m"){
                    return Err("E_SCOPE: actual signed harmonic preconditioning applies only to its retained metric coordinate".into());
                }
            }
            let mass=real(&row["massKilograms"])?;let stiffness=real(&row["stiffnessNewtonsPerMetre"])?;
            let damping=real(&row["viscousDampingNewtonSecondsPerMetre"])?;
            let mean=real(&row["meanPositionMetres"])?;
            let terms=row["harmonics"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: actual sinusoidal force harmonics")?;
            total=total.checked_add(terms.len()).filter(|value|*value<=maximum).ok_or("E_LIMIT: all admitted harmonic seed force terms")?;
            if mass<=0.||stiffness<=0.||damping<0.{return Err("E_SCOPE: actual stable harmonic mechanical candidate coefficients".into());}
            let mut sum=[mean,0.];
            let mut frequencies=BTreeSet::new();
            for term in terms{
                b.charge(384,c)?;b.reserve(96)?;
                if term.as_object().is_none_or(|v|v.len()!=3){return Err("E_TYPE: actual signed cycle harmonic source fields".into());}
                let cycles=term["cyclesPerSourcePeriod"].as_u64().filter(|v|*v>0&&*v<=9_007_199_254_740_992)
                    .ok_or("E_CLOCK: exact positive integer force cycles per actual source period")?;
                if !frequencies.insert(cycles){return Err("E_BINDING: duplicate original sinusoidal force harmonic".into());}
                let cos=real(&term["cosineForceNewtons"])?;
                let sin=real(&term["sineForceNewtons"])?;
                if cos==0.&&sin==0.{continue;}
                let omega=std::f64::consts::TAU*(cycles as f64)/duration;
                let dynamic=stiffness-mass*omega*omega;let loss=damping*omega;
                let response=dynamic.hypot(loss);
                if !omega.is_finite()||!response.is_finite()||response<=threshold{return Ok(None);}
                // x=A cos(wt)+B sin(wt). Scale complex division by its
                // norm rather than squaring a very large response.
                let a=((dynamic/response)*cos-(loss/response)*sin)/response;
                let z=((loss/response)*cos+(dynamic/response)*sin)/response;
                sum[0]+=a;sum[1]+=omega*z;
            }
            if sum.iter().any(|n|!n.is_finite()){return Ok(None);}
            candidate[position]=sum[0];candidate[position+n]=sum[1];
        }
        if fixed.iter().any(|&(i,value)|candidate.get(i)!=Some(&value))||candidate.iter().zip(&*initial).zip(scale).any(|((p,q),s)|
            !s.is_finite()||*s<=0.||!((p-q).abs()/s).is_finite()||(p-q).abs()/s>displacement){
            return Ok(None);
        }
        Ok(Some(candidate))
    })?;
    if let Some(candidate)=applied{initial.copy_from_slice(&candidate);Ok(true)}else{Ok(false)}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn d10_steady_garment_seed_uses_the_real_six_second_clock_without_replacing_actual_dynamics(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<22,1<<24);
        let steps=[serde_json::json!({"clock":{"start":{"numerator":0,"denominator":1},
            "end":{"numerator":6,"denominator":1},"units":"s"},"coordinateUnits":["m"]})];
        let policy=serde_json::json!({"schema":"asterion.native-linear-harmonic-phase-seed/1","maximumTerms":4,
            "minimumResponseMagnitudeNewtonsPerMetre":1e-9,"maximumScaledSeedDisplacement":1.,
            "coordinateProfiles":[{"coordinate":0,"massKilograms":1.,"stiffnessNewtonsPerMetre":40.,
                "viscousDampingNewtonSecondsPerMetre":0.7,"meanPositionMetres":0.,
                "harmonics":[{"cyclesPerSourcePeriod":3,"cosineForceNewtons":2.,"sineForceNewtons":0.}]}]});
        let mut candidate=[0.,0.];
        assert!(propose(&policy,&steps,&[],&[1.,1.],&mut candidate,&mut b,&c).unwrap());
        let omega=std::f64::consts::PI;
        let dynamic=40.-omega*omega;let loss=0.7*omega;
        let normal=dynamic*dynamic+loss*loss;
        assert!((candidate[0]-2.*dynamic/normal).abs()<1e-14);
        assert!((candidate[1]-2.*loss*omega/normal).abs()<1e-14);
        let mut rejected=[0.,0.];
        assert!(!propose(&policy,&steps,&[(0,0.)],&[1.,1.],&mut rejected,&mut b,&c).unwrap());
        assert_eq!(rejected,[0.,0.]);
    }
}
