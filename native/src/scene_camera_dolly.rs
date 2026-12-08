//! Native fixed-basis camera translation on an exact authored clock.
//! No target is synthesized at large origins; the admitted original
//! orientation is reused while the actual camera eye moves.
use crate::Result;
use serde_json::{json,Value};
use std::sync::atomic::{AtomicBool,Ordering};

pub(crate) const MAX_KEYS:usize=4096;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Interpolation{Linear,Step}
#[derive(Clone,Copy,Debug)]
pub(crate) struct Key{pub rational:[u64;2],pub time:f64,pub eye:[f32;3]}
#[derive(Clone,Debug)]
pub(crate) struct Dolly{pub keys:Vec<Key>,pub interpolation:Interpolation}
fn compare(a:[u64;2],z:[u64;2])->std::cmp::Ordering{
    (u128::from(a[0])*u128::from(z[1])).cmp(&(u128::from(z[0])*u128::from(a[1])))
}
pub(crate) fn exact_time(value:&Value)->Result<[u64;2]>{
    let n=value["numerator"].as_u64().ok_or("E_CLOCK: exact nonnegative camera rational numerator")?;
    let d=value["denominator"].as_u64().filter(|v|*v!=0).ok_or("E_CLOCK: exact positive camera rational denominator")?;
    if u128::from(n)>u128::from(d)*1_000_000_000_000u128{return Err("E_CLOCK: bounded native camera time".into());}
    Ok([n,d])
}
impl Dolly{
    pub(crate) fn count(value:&Value)->Result<usize>{
        if value["schema"]!="asterion.native-fixed-basis-camera-dolly/1"||value.as_object().is_none_or(|fields|fields.len()!=4){
            return Err("E_TYPE: exact native authored camera translation timeline".into());
        }
        let count=value["times"].as_array().filter(|v|(2..=MAX_KEYS).contains(&v.len())).map(Vec::len)
            .ok_or("E_LIMIT: admitted authored camera keys")?;
        if value["positions"].as_array().is_none_or(|v|v.len()!=count){return Err("E_BINDING: complete camera eye key clock incidence".into());}
        Ok(count)
    }
    pub(crate) fn read(value:&Value,c:&AtomicBool)->Result<Self>{
        let count=Self::count(value)?;
        let interpolation=match value["interpolation"].as_str(){
            Some("linear")=>Interpolation::Linear,Some("step")=>Interpolation::Step,
            _=>return Err("E_TYPE: native camera translation interpolation".into()),
        };
        let mut keys=Vec::new();keys.try_reserve_exact(count)?;
        for i in 0..count{
            if c.load(Ordering::Relaxed){return Err("E_CANCELLED: authored production camera key admission".into());}
            let rational=exact_time(&value["times"][i])?;
            let time=rational[0] as f64/rational[1] as f64;
            let source=value["positions"][i].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual camera eye coordinate extent")?;
            let mut eye=[0.;3];
            for (p,value) in eye.iter_mut().zip(source){
                *p=value.as_f64().filter(|v|v.is_finite()&&v.abs()<=f32::MAX as f64).ok_or("E_TYPE: finite actual camera eye")? as f32;
            }
            if i==0&&rational[0]!=0||keys.last().is_some_and(|last:&Key|
                compare(last.rational,rational)!=std::cmp::Ordering::Less||last.time>=time){
                return Err("E_CLOCK: increasing exact and native camera key clocks starting at zero".into());
            }
            keys.push(Key{rational,time,eye});
        }
        Ok(Self{keys,interpolation})
    }
    pub(crate) fn validate_extent(&self,first:&Value,last:&Value)->Result<()>{
        if compare(self.keys[0].rational,exact_time(first)?)!=std::cmp::Ordering::Equal
            ||compare(self.keys[self.keys.len()-1].rational,exact_time(last)?)!=std::cmp::Ordering::Equal{
            return Err("E_CLOCK: actual authored camera must bind the complete retained scene clock".into());
        }
        Ok(())
    }
    pub(crate) fn sample(&self,time:f64)->Result<[f32;3]>{
        let after=self.keys.partition_point(|key|key.time<=time);
        if after==0{return Ok(self.keys[0].eye);}
        let first=self.keys[after-1];
        if after==self.keys.len()||self.interpolation==Interpolation::Step{return Ok(first.eye);}
        let last=self.keys[after];
        let mix=((time-first.time)/(last.time-first.time)).clamp(0.,1.);
        let position=std::array::from_fn(|i|if first.eye[i]==last.eye[i]{first.eye[i]}
            else{((1.-mix)*f64::from(first.eye[i])+mix*f64::from(last.eye[i]))as f32});
        if position.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite interpolated camera eye".into());}
        Ok(position)
    }
    pub(crate) fn step_eye(&self,time:[u64;2])->[f32;3]{
        let at=self.keys.partition_point(|key|compare(key.rational,time)!=std::cmp::Ordering::Greater);
        self.keys[at.saturating_sub(1)].eye
    }
    pub(crate) fn check_step_knots(&self,times:&[Value],b:&mut crate::owned_inference::Budget,c:&AtomicBool)->Result<()>{
        if self.interpolation!=Interpolation::Step{return Ok(());}
        let mut i=0usize;
        for time in times{
            b.charge(32,c)?;
            if i>=self.keys.len(){break;}
            match compare(self.keys[i].rational,exact_time(time)?){
                std::cmp::Ordering::Less=>return Err("E_CLOCK: a moving-camera STEP requires one actual independently verified solver boundary".into()),
                std::cmp::Ordering::Equal=>i+=1,
                _=>(),
            }
        }
        if i!=self.keys.len(){return Err("E_CLOCK: incomplete moving-camera STEP/solver incidence".into());}Ok(())
    }
    pub(crate) fn linear_eye_range(&self,time:crate::owned_mechanics::interval::Range,
        b:&mut crate::owned_inference::Budget,c:&AtomicBool)->Result<[crate::owned_mechanics::interval::Range;3]>{
        use crate::owned_mechanics::interval::Range;
        if !time.defined||self.interpolation!=Interpolation::Linear{return Err("E_BINDING: finite continuous authored camera range".into());}
        let first=time.low.clamp(self.keys[0].time,self.keys[self.keys.len()-1].time);
        let last=time.high.clamp(self.keys[0].time,self.keys[self.keys.len()-1].time);
        let mut low=[f64::INFINITY;3];let mut high=[f64::NEG_INFINITY;3];
        let start=self.keys.partition_point(|key|key.time<first).saturating_sub(1);
        for pair in self.keys[start..].windows(2){
            b.charge(96,c)?;
            if pair[0].time>last{break;}
            if pair[1].time<first{continue;}
            let evaluation=Range::interval(first.max(pair[0].time),last.min(pair[1].time));
            // Follow the same rounded denominator as the viewport. The
            // directed range encloses every binary64 phase/mix expression
            // before the renderer's monotone final binary32 conversion.
            let dt=pair[1].time-pair[0].time;
            let fraction=evaluation.sub(Range::exact(pair[0].time)).div(Range::exact(dt));
            if !fraction.defined{return Err("E_NUMERIC: moving camera interpolation loses its bounded clock".into());}
            let mix=Range::interval(fraction.low.clamp(0.,1.),fraction.high.clamp(0.,1.));
            for i in 0..3{
                let a=Range::exact(f64::from(pair[0].eye[i]));let z=Range::exact(f64::from(pair[1].eye[i]));
                let value=if a.low==z.low{a}else{Range::exact(1.).sub(mix).mul(a).add(mix.mul(z))};
                if !value.defined{return Err("E_NUMERIC: continuous camera eye range unavailable".into());}
                low[i]=low[i].min(f64::from(value.low as f32));high[i]=high[i].max(f64::from(value.high as f32));
            }
        }
        Ok(std::array::from_fn(|i|Range::interval(low[i],high[i])))
    }
    pub(crate) fn value(&self)->Value{
        json!({"schema":"asterion.native-fixed-basis-camera-dolly/1",
            "times":self.keys.iter().map(|k|json!({"numerator":k.rational[0],"denominator":k.rational[1]})).collect::<Vec<_>>(),
            "positions":self.keys.iter().map(|k|k.eye).collect::<Vec<_>>(),
            "interpolation":match self.interpolation{Interpolation::Linear=>"linear",Interpolation::Step=>"step"}})
    }
}
