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
        let position=std::array::from_fn(|i|((1.-mix)*f64::from(first.eye[i])+mix*f64::from(last.eye[i]))as f32);
        if position.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: finite interpolated camera eye".into());}
        Ok(position)
    }
    pub(crate) fn value(&self)->Value{
        json!({"schema":"asterion.native-fixed-basis-camera-dolly/1",
            "times":self.keys.iter().map(|k|json!({"numerator":k.rational[0],"denominator":k.rational[1]})).collect::<Vec<_>>(),
            "positions":self.keys.iter().map(|k|k.eye).collect::<Vec<_>>(),
            "interpolation":match self.interpolation{Interpolation::Linear=>"linear",Interpolation::Step=>"step"}})
    }
}
