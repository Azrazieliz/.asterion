//! Sequential independently held PCM. All windows include both channels.
//! Preserve the original feature calculation for short jobs. Longer jobs
//! compare local paths plus changes in dynamics across window boundaries.
use super::*;
use std::io::Read;
use sha2::{Digest as _,Sha256};

pub(super) fn observe(payload:&Value,target:&Value,voice:bool,rate:usize,mut file:std::fs::File,
                      b:&mut Budget<'_>)->Result<Value>{
    let (shape,out)=tensor(&payload["audio"],3,observation_capacity(b,160)?)?;
    let duration=if voice{usize::try_from(payload["timeline"]["end"].as_u64().ok_or("E_SHAPE: vocal crop")?)?}else{shape[2]};
    let frames=usize::try_from(target["shape"][2].as_u64().ok_or("E_SHAPE: PCM extent")?)?;
    if shape[1]!=2||duration<128||duration>shape[2]||frames<128||target["sampleRate"]!=rate{
        return Err("E_SHAPE: complete matched stereo clock required".into())
    }
    let longest=frames.max(duration);
    let window=32768.min(observation_capacity(b,256)?);
    if window<256{return Err("E_RESOURCE_EXHAUSTED: PCM analysis window".into())}
    let count=longest.div_ceil(window);
    // Never manufacture extra samples by stretching a short output. A pair
    // without enough local signal to compare every section is incomplete.
    if frames.min(duration)/count<128{return Err("E_INCOMPLETE: incompatible acoustic durations".into())}
    let mut buffer=vec![0u8;4*window];
    let mut total=BTreeMap::<String,f64>::new();
    let mut previous=[0f64;2];let mut contour=0.;let mut level=0.;let mut worst=0f64;
    let mut digest=Sha256::new();
    let mut history=[[0f64;2];32];let mut returns=0.;let mut pairs=0usize;
    for section in 0..count{
        let cut=|i:usize,n:usize|((i as u128*n as u128)/count as u128)as usize;
        let start=cut(section,duration);
        let n=cut(section+1,duration)-start;
        let m=cut(section+1,frames)-cut(section,frames);
        let block=&mut buffer[..4*m];
        b.charge((n+m)as u64*128,block.len()as u64)?;
        file.read_exact(block)?;digest.update(&*block);
        let mut y=vec![0.;2*m];let mut x=Vec::with_capacity(n*2);
        for channel in 0..2{
            let offset=channel*shape[2]+start;
            x.extend_from_slice(&out[offset..offset+n]);
            for i in 0..m{
                let pos=4*i+2*channel;
                y[channel*m+i]=f64::from(i16::from_le_bytes([block[pos],block[pos+1]]))/32768.;
            }
        }
        let rms=|samples:&[f64]|libm::sqrt(samples.iter().map(|x|x*x).sum::<f64>()/samples.len()as f64);
        let now=[rms(&x),rms(&y)];
        if section>0{contour+=((now[0]-previous[0])-(now[1]-previous[1])).abs();}
        for lag in [1,2,4,8,16,32]{
            if section>=lag{
                let prior=history[(section-lag)%32];
                returns+=((now[0]-prior[0]).abs()-(now[1]-prior[1]).abs()).abs();
                pairs+=1;
            }
        }
        history[section%32]=now;previous=now;
        level+=(now[0]-now[1]).abs();
        // A shared digital rest or constant channel has no observable
        // periodicity. Only exact matched rests may skip the spectral fit.
        if count>1&&x.iter().all(|v|*v==0.)&&y.iter().all(|v|*v==0.){continue}
        let local=acoustic_features(&[1,2,n],&x,&[1,2,m],&y,n,voice,rate,true,b)?;
        for (key,value) in local.as_object().ok_or("E_TYPE: acoustic observation")?{
            let v=number(value)?;
            if key!="durationSamples"{
                let sum=total.entry(key.clone()).or_default();
                if key=="dcOffset"||key=="jumpExcess"{*sum=(*sum).max(v);}else{*sum+=v/count as f64;}
                worst=worst.max(v);
            }
        }
    }
    if total.is_empty()||file.metadata()?.len()!=frames as u64*4||
        format!("{:x}",digest.finalize())!=operative::field(target,"pcm")?{
        return Err("E_INTEGRITY: empty or altered acoustic evidence".into())
    }
    let mut observation=serde_json::to_value(total)?;
    observation["durationSamples"]=json!(duration.abs_diff(frames));
    observation["sectionDynamics"]=json!(contour/count.saturating_sub(1).max(1)as f64);
    observation["sectionRecurrence"]=json!(returns/pairs.max(1)as f64);
    observation["levelError"]=json!(level/count as f64);
    observation["worstSection"]=json!(worst);
    if voice{
        let segments=payload["timeline"]["segments"].as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: scored vocal segments")?;
        let notes=payload["notes"].as_array().ok_or("E_SHAPE: produced note sequence")?;
        let mut cursor=0usize;let mut pitch_error=0.;let mut unknown=0;
        if !notes.is_empty()&&segments.len()!=notes.len(){return Err("E_INCOMPLETE: singing alignment".into())}
        for (i,segment) in segments.iter().enumerate(){
            let end=usize::try_from(segment["end"].as_u64().ok_or("E_SHAPE: segment end")?)?;
            if segment["start"]!=cursor||end<=cursor||end>duration{return Err("E_SHAPE: vocal alignment gap".into())}
            if let Some(note)=notes.get(i){
                let hz=number(&note["frequency_hz"])?;
                if hz<=0.||note["samples"]!=end-cursor{return Err("E_SHAPE: note clock".into())}
                let width=(end-cursor).min(rate*60/1000);let offset=cursor+(end-cursor-width)/2;
                let signal=&out[offset..offset+width];
                let other=&out[shape[2]+offset..shape[2]+offset+width];
                let dominant=if rms(signal)>=rms(other){signal}else{other};
                if width/2<=rate/65{unknown+=1;}
                else if let Some(actual)=crate::native_independent_metrics::vocal_period(dominant,rate as u64,b)?{
                    pitch_error+=(1200.*libm::log2(actual/hz)).abs();
                }else{unknown+=1;}
            }
            cursor=end;
        }
        if cursor!=duration{return Err("E_INCOMPLETE: incomplete voice clock".into())}
        observation["unresolvedNotes"]=json!(unknown);
        observation["noteCents"]=json!(pitch_error/notes.len().max(1)as f64);
    }
    Ok(observation)
}
