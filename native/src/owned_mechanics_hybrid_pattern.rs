//! Derivative-free nomination of candidates for exact hybrid replay.
//! No approximate phase candidate receives a periodic or contact certificate.
use super::{bytes,real,size,Budget,Result,Schedule,Value};
use std::sync::atomic::AtomicBool;

pub(super) struct Policy{rounds:usize,probes:usize,initial:f64,extent:f64}
impl Policy{
    pub(super) fn read(settings:&Value)->Result<Option<Self>>{
        let Some(value)=super::super::optional(settings,"hybridPattern")else{return Ok(None)};
        if value["schema"]!="asterion.native-hybrid-pattern-shooting/1"{
            return Err("E_SCOPE: separately signed hybrid pattern search".into());
        }
        let policy=Self{rounds:size(&value["maximumRounds"])?,probes:size(&value["maximumProbes"])?,
            initial:real(&value["initialScaledStep"])?,extent:real(&value["maximumScaledDisplacement"])?};
        if policy.rounds==0||policy.probes==0||policy.initial<=0.||policy.extent<policy.initial{
            return Err("E_SCOPE: actual bounded hybrid pattern and phase extent".into());
        }
        Ok(Some(policy))
    }
    pub(super) fn admitted(&self,schedule:&Schedule<'_>,origin:&[f64],index:usize,value:f64)->bool{
        value.is_finite()&&match schedule.fixed.binary_search_by_key(&index,|row|row.0){
            Ok(row)=>value==schedule.fixed[row].1,
            Err(_)=>((value-origin[index])/schedule.scale[index]).abs()<=self.extent,
        }
    }
}

#[derive(Clone,Copy)]
struct Score{closure:f64,ends_without_jump:bool}
impl Score{
    fn exact(self)->bool{self.closure==0.&&self.ends_without_jump}
    fn better(self,other:Self)->bool{
        self.closure<other.closure||self.closure==other.closure&&self.ends_without_jump&&!other.ends_without_jump
    }
}

fn observe(schedule:&Schedule<'_>,state:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<Score>>{
    let result=b.with_live_scope(|b|->Result<Option<Score>>{
        b.reserve(bytes(state.len(),8)?)?;
        let mut current=state.to_vec();
        let mut time=schedule.start_time;let mut ends_without_jump=true;
        for i in 0..schedule.steps.len(){
            let value=b.with_live_scope(|b|->Result<Option<(f64,bool)>>{
                // Real signed flight and independently observed impulses
                // even for candidates that will not be retained.
                let (actual,next)=schedule.single(i,&current,time,true,b,c)?;
                if actual["converged"]!=true||actual["continuousVerification"]["state"]!="proved"{
                    return Ok(None);
                }
                let n=schedule.n;
                let q=actual["state"]["coordinates"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: actual hybrid pattern position extent")?;
                let v=actual["state"]["velocity"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: actual hybrid pattern velocity extent")?;
                for (k,value) in q.iter().chain(v).enumerate(){b.charge(4,c)?;current[k]=real(value)?;}
                Ok(Some((next,actual["integration"]["terminalContactImpact"].is_null())))
            })?;
            let Some((next,no_jump))=value else{return Ok(None);};
            time=next;ends_without_jump=no_jump;
        }
        let mut closure=0f64;
        for ((a,z),scale) in state.iter().zip(&current).zip(schedule.scale){
            b.charge(16,c)?;
            let mut residual=((z-a)/scale).abs();
            if !residual.is_finite(){return Ok(None);}
            // The final exact seam compares full native bit identity,
            // including signed zero. Do not report a rounded exact hit.
            if residual==0.&&a.to_bits()!=z.to_bits(){residual=f64::MIN_POSITIVE;}
            closure=closure.max(residual);
        }
        Ok(Some(Score{closure,ends_without_jump}))
    });
    match result{
        Err(error)=>{
            let message=error.to_string();
            if ["E_EVIDENCE:","E_UNIDENTIFIED:","E_NUMERIC:"].into_iter().any(|prefix|message.starts_with(prefix)){
                Ok(None)
            }else{Err(error)}
        },
        other=>other,
    }
}

pub(super) fn select(policy:&Policy,schedule:&Schedule<'_>,seed:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
    let winner=b.with_live_scope(|b|->Result<_>{
        if schedule.fixed.iter().any(|&(i,value)|seed[i]!=value){
            return Err("E_BINDING: hybrid search cannot change an actual signed fixed phase gauge".into());
        }
        b.reserve(bytes(seed.len(),24)?)?;
        let mut candidate=seed.to_vec();
        let mut alternative=seed.to_vec();
        let mut best=observe(schedule,seed,b,c)?;
        let mut radius=policy.initial;let mut used=1;
        for _ in 0..policy.rounds{
            if best.is_some_and(Score::exact)||used>=policy.probes{break;}
            let mut progress=false;
            for index in 0..seed.len(){
                b.charge(u64::from(usize::BITS),c)?;
                if schedule.fixed.binary_search_by_key(&index,|row|row.0).is_ok(){continue;}
                for sign in [-1.,1.]{
                    if used>=policy.probes{break;}
                    let next=candidate[index]+sign*radius*schedule.scale[index];
                    if next==candidate[index]||!policy.admitted(schedule,seed,index,next){continue;}
                    b.charge(u64::try_from(seed.len())?,c)?;
                    alternative.copy_from_slice(&candidate);alternative[index]=next;used+=1;
                    if let Some(score)=observe(schedule,&alternative,b,c)?{
                        if best.is_none_or(|old|score.better(old)){
                            std::mem::swap(&mut candidate,&mut alternative);best=Some(score);progress=true;
                            if score.exact(){return Ok(candidate);}
                        }
                    }
                }
            }
            if !progress{radius*=0.5;if radius==0.{break;}}
        }
        if best.is_none(){return Err("E_UNIDENTIFIED: hybrid pattern did not find an independently admissible exact-event trajectory".into());}
        Ok(candidate)
    })?;
    b.reserve(bytes(winner.capacity(),8)?)?;
    Ok(winner)
}
