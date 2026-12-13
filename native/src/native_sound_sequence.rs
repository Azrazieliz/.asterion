//! Streaming the acquired stereo curriculum. No external latent, clock,
//! decoder or prefix size can be selected by a caller.
use super::*;
use sha2::{Sha256,Digest as _};

const FRAMES:usize=2048;
const PREFIX:usize=512;
const RATE:u32=16000;
fn tokens(raw:&str,n:usize,complete:bool)->Result<Value>{
    if raw.trim().is_empty()||raw.len()+1+usize::from(complete)>n{return Err("E_CAPACITY: full Sound phrase required".into())}
    let mut ids=vec![1u32];
    ids.extend(raw.bytes().map(|x|x as u32+8));
    if complete{ids.push(2)}
    ids.resize(n,0);
    Ok(json!({"shape":[1,n],"dtype":"int32","values":ids}))
}
fn evidence(logits:&Value,phrase:&str,capacity:usize,b:&mut Budget<'_>)->Result<f64>{
    let s=&logits["shape"];
    let classes=s[2].as_u64().filter(|v|(264..=65536).contains(v)).ok_or("E_SHAPE: Sound vocabulary")? as usize;
    let v=logits["values"].as_array().filter(|v|s==&json!([1,capacity,classes])&&v.len()==capacity*classes)
        .ok_or("E_SHAPE: arranged sequence")?;
    let mut loss=0.;
    for (i,id) in phrase.bytes().map(|x|x as usize+8).chain(std::iter::once(2)).enumerate(){
        b.charge(classes as u64*24,0)?;
        let row=&v[i*classes..(i+1)*classes];
        let mut max=f64::NEG_INFINITY;
        for x in row{max=max.max(x.as_f64().ok_or("E_NUMERIC: arrangement")?)}
        let mut norm=0.;
        for x in row{norm+=libm::exp(x.as_f64().ok_or("E_NUMERIC: arrangement")?-max);}
        loss+=libm::log(norm)+max-row[id].as_f64().ok_or("E_NUMERIC: arrangement")?;
    }
    Ok(loss/(phrase.len()+1)as f64)
}
fn context(mut brief:Value)->Result<Value>{
    let width=brief["context"]["shape"][2].as_u64().filter(|x|*x>0&&*x<=1024).ok_or("E_SHAPE: Sound context")? as usize;
    for (key,n,shape) in [("context",width,json!([1,100,width])),("mask",1,json!([1,1,1,100]))]{
        let v=brief[key]["values"].as_array_mut().filter(|v|v.len()==96*n).ok_or("E_SHAPE: Sound prompt")?;
        v.resize(100*n,json!(0));brief[key]["shape"]=shape;
    }
    Ok(json!({"native":brief["context"],"native_mask":brief["mask"]}))
}
impl NativeSession{
    pub(super) fn sound_sequence(&self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let m=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!m.dependencies.is_empty()||m.profile!=Some(Profile::Executable(5)){
            return Err("E_PERMISSION: current signed E05 required".into())
        }
        let _held=self.reserve_external(16<<20)?;
        let call=|key:&str,inputs:Value,b:&mut Budget<'_>|->Result<Value>{
            let op=format!("owned/nexus.sound.stereo.v1/{key}");
            if !m.exports.contains_key(&op){return Err("E_INCOMPATIBLE: acquired stereo curriculum required".into())}
            let mut r=self.invoke_metered(&json!({"operation":op,"inputs":inputs}),b,cancel.clone())?;
            if r["revision"]!=self.source.revision()||r["namespace"]!=self.source.namespace(){
                return Err("E_STALE: sound source".into())
            }
            self.check_output_retention(&r["dependencies"],"export",&cancel)?;
            Ok(r["result"].take())
        };
        let prompt=operative::field(q,"instruction")?;
        let mut ctx=context(call("context",json!({"text":prompt}),b)?)?;
        let phrase=operative::field(q,"score")?;
        if q["mode"]=="arrange"{
            let form=operative::field(q,"form")?;
            ctx["tokens"]=tokens(form,96,false)?;
            let sequence=call("long-form",ctx.clone(),b)?;
            let form_loss=evidence(&sequence["outputs"]["logits"],form,96,b)?;
            drop(sequence);
            ctx["tokens"]=tokens(phrase,128,false)?;
            let score=call("structure",ctx,b)?;
            let score_loss=evidence(&score["outputs"]["logits"],phrase,128,b)?;
            let result=json!({"revision":self.source.revision(),"formNll":form_loss,"scoreNll":score_loss});
            b.output(&result)?;return Ok(result)
        }
        if q["mode"]!="continue"{return Err("E_TYPE: Sound operation".into())}
        ctx["tokens"]=tokens(phrase,128,true)?;
        let mut condition=call("score-context",ctx,b)?;
        let mut args=json!({"native":condition["outputs"]["context"].take(),"native_mask":condition["outputs"]["mask"].take(),
            "time":{"shape":[1],"values":[0]}});
        let mut seed=Sha256::new();
        seed.update(b"asterion.sound-continuation/1");seed.update(super::canvas::bytes(operative::field(q,"seed")?,32)?);
        let mut noise=Vec::new();
        for ch in 0..2{for i in 0..256{noise.push(super::canvas::gaussian(&seed,ch,i,0)as f32);}}
        args["state"]=json!({"shape":[1,2,256],"values":noise});
        let mut prior=[[0f64;PREFIX];2];
        let continued=q.get("prefix").is_some();
        let recalled=q.get("motif").is_some();
        if recalled&&!continued{return Err("E_TYPE: recurrence requires retained sound".into())}
        if continued{
            let prefix=q["prefix"].as_array().filter(|v|v.len()==PREFIX*2).ok_or("E_SHAPE: exact retained prefix")?;
            let mut padded=vec![0f32;2*FRAMES];
            for ch in 0..2{for i in 0..PREFIX{
                let x=prefix[ch*PREFIX+i].as_i64().filter(|v|(-8388608..8388608).contains(v)).ok_or("E_RANGE: prefix PCM")?;
                let x=x as f64/8388608.;
                prior[ch][i]=x;padded[ch*FRAMES+i]=x as f32;
            }}
            if recalled{
                b.charge(65536,0)?;
                let motif=q["motif"].as_array().filter(|v|v.len()==PREFIX*2).ok_or("E_SHAPE: stereo recurrence")?;
                let mut level=0.;let mut energy=0.;
                for ch in 0..2{for i in 0..PREFIX{
                    let x=motif[ch*PREFIX+i].as_i64().filter(|v|(-8388608..8388608).contains(v)).ok_or("E_RANGE: recalled PCM")? as f64/8388608.;
                    level+=prior[ch][i].powi(2);energy+=x*x;
                    padded[ch*FRAMES+PREFIX+i]=x as f32;
                }}
                // Put a tapered, level-bounded hint into the source encoder.
                // Keep both the retained prefix and the decoded output independent of copying.
                let gain=(0.45*libm::sqrt((level+0.001)/(energy+0.001))).min(0.65);
                for i in 0..PREFIX{
                    let t=i.min(PREFIX-1-i).min(64)as f64/64.;
                    for ch in 0..2{padded[ch*FRAMES+PREFIX+i]*=(gain*t*t*(3.-2.*t))as f32;}
                }
            }
            let mut src=call("source-audio-context",json!({"media":{"shape":[1,2,FRAMES],"values":padded}}),b)?;
            args["source"]=src["outputs"]["latent"].take();
        }
        let mut flow=call(if continued{"flow-continuation"}else{"flow"},args,b)?;
        let mut decoded=call("decode",json!({"latent":flow["outputs"]["state"].take()}),b)?;
        let wave=crate::knowledge_audio::apply(decoded["outputs"]["media"].take(),&q["knowledge"],RATE,false,b)?;
        let values=wave["values"].as_array().filter(|v|v.len()==FRAMES*2&&wave["shape"]==json!([1,2,FRAMES]))
            .ok_or("E_SHAPE: acquired Sound decoder")?;
        b.charge(4_000_000,0)?;
        let mut pcm=[[0f64;FRAMES];2];let mut peak=1f64;
        for (i,x) in values.iter().enumerate(){
            let v=x.as_f64().filter(|v|v.is_finite()).ok_or("E_NUMERIC: Sound output")?;
            pcm[i/FRAMES][i%FRAMES]=v;peak=peak.max(v.abs());
        }
        for row in &mut pcm{for x in row{*x/=peak;}}
        // Seek a shared stereo phase around the acquired boundary. Compare
        // both sample and first-difference errors on the known tail.
        let mut start=0;
        if continued{
            let mut best=f64::INFINITY;
            for k in PREFIX-48..=PREFIX+48{
                let mut mismatch=0.;
                for ch in 0..2{for j in 1..=96{
                    let a=prior[ch][PREFIX-j]-pcm[ch][k-j];
                    let z=prior[ch][PREFIX-j-1]-pcm[ch][k-j-1];
                    mismatch+=a*a+(a-z)*(a-z);
                }}
                if mismatch<best{best=mismatch;start=k;}
            }
            for ch in 0..2{
                // Cubic taper of value and finite-difference mismatch.
                // No previously retained sample is rewritten.
                let a=prior[ch][PREFIX-1];
                let slope=a-prior[ch][PREFIX-2];
                let correction=a-pcm[ch][start-1];
                let delta=slope-(pcm[ch][start]-pcm[ch][start-1]);
                for i in 0..48{
                    let t=(i+1)as f64/48.;
                    pcm[ch][start+i]+=(1.-t).powi(2)*((1.+2.*t)*correction+48.*t*delta.clamp(-0.02,0.02));
                }
            }
        }
        let mut codes=Vec::with_capacity((FRAMES-start)*2);
        for i in start..FRAMES{for row in &pcm{codes.push((row[i]*8388608.).round().clamp(-8388608.,8388607.)as i32);}}
        let result=json!({"revision":self.source.revision(),"sampleRate":RATE,"frames":FRAMES-start,
            "recalled":recalled,"splice":start,"pcm24":codes,"qualityAccepted":false});
        b.output(&result)?;Ok(result)
    }
}
