//! Attributed observations and matched controls. The crossover frequencies
//! are defined in Hz so the program remains meaningful at a different rate.
use crate::{operative::Budget,Result};
use serde_json::{json,Value};

type Bands=[f64;4];
pub(crate) struct Recording{pub samples:Vec<f64>,pub rate:u32}
pub(crate) fn read(raw:&[u8],b:&mut Budget<'_>)->Result<Recording>{
    let mut wav=hound::WavReader::new(std::io::Cursor::new(raw))?;
    let spec=wav.spec();
    let rate=spec.sample_rate;
    if !(8000..=192000).contains(&rate)||!(1..=2).contains(&spec.channels)||
        !(8..=32).contains(&spec.bits_per_sample)||wav.len() as usize>raw.len(){
        return Err("E_TYPE: mono or stereo WAV at 8–192 kHz required".into())
    }
    let channels=spec.channels as usize;
    b.charge(raw.len()as u64*24,0)?;
    let mut samples=Vec::new();
    let mut push=|i:usize,x:f64|{
        if i%channels==0{samples.push(0.)}
        samples[i/channels]+=x/channels as f64;
    };
    if spec.sample_format==hound::SampleFormat::Float{
        for (i,s) in wav.samples::<f32>().enumerate(){push(i,s? as f64);}
    }else{
        let scale=(1u64<<(spec.bits_per_sample-1))as f64;
        for (i,s) in wav.samples::<i32>().enumerate(){push(i,s? as f64/scale);}
    }
    if samples.len()<rate as usize/10||samples.iter().any(|v|!v.is_finite()||v.abs()>8.){
        return Err("E_INCOMPLETE: need at least 100 ms of finite audio".into())
    }
    Ok(Recording{samples,rate})
}
fn split(rate:u32)->impl FnMut(f64)->Bands{
    let response=[200.,900.,3000.].map(|hz|1.-libm::exp(-std::f64::consts::TAU*hz/rate as f64));
    let mut y=[0.;3];
    move|x|{
        for k in 0..3{y[k]+=response[k]*(x-y[k]);}
        [y[0],y[1]-y[0],y[2]-y[1],x-y[2]]
    }
}
pub(crate) fn measure(samples:&[f64],rate:u32,b:&mut Budget<'_>)->Result<Bands>{
    b.charge(samples.len()as u64*70,0)?;
    let mut energy=[0.;4];let mut filter=split(rate);
    for chunk in samples.chunks(4096){
        b.check()?;
        for &x in chunk{let y=filter(x);for j in 0..4{energy[j]+=y[j]*y[j];}}
    }
    let total=energy.iter().sum::<f64>();
    if !total.is_finite()||total<1e-10{return Err("E_INCONCLUSIVE: no measurable audio".into())}
    Ok(energy.map(|v|0.5*libm::log((v/total).max(1e-8))))
}
pub(crate) fn fit(pairs:&[Bands])->Result<(Bands,Value)>{
    let (check,train)=pairs.split_last().ok_or("E_INCOMPLETE: matched recordings")?;
    let mut unsupported=Vec::new();let mut offset=[0.;4];let mut ranges=Vec::new();
    for k in 0..4{
        let mut v=train.iter().map(|x|x[k]).collect::<Vec<_>>();v.sort_by(f64::total_cmp);
        let median=0.5*(v[v.len()/2]+v[(v.len()-1)/2]);
        ranges.push([v[0],v[v.len()-1]]);
        let shift=median.clamp(-0.69,0.69);
        if v.iter().any(|x|x*median<=0.)||(check[k]-shift).abs()>=check[k].abs(){
            unsupported.push(k);
        }else{offset[k]=shift;}
    }
    if unsupported.len()==4{return Err("E_CONFLICT: no repeatable spectral difference against controls".into())}
    Ok((offset,json!({"offset":offset,"unsupported":unsupported,"trainingRange":ranges,
        "selectionDifference":check,"quantity":"log relative RMS amplitude","crossoversHz":[200,900,3000]})))
}
pub(crate) fn voice(rows:&[Bands])->Result<Value>{
    if rows.len()<2{return Err("E_INCOMPLETE: need multiple attributed samples".into())}
    let mut targets=[None;4];
    for k in 0..4{
        let mut v=rows.iter().map(|x|x[k]).collect::<Vec<_>>();v.sort_by(f64::total_cmp);
        // Keep only ranges with less than a factor of two amplitude spread.
        if v[v.len()-1]-v[0]<=std::f64::consts::LN_2{
            targets[k]=Some(0.5*(v[v.len()/2]+v[(v.len()-1)/2]));
        }
    }
    if targets.iter().all(Option::is_none){return Err("E_CONFLICT: vocal spectral ranges disagree".into())}
    Ok(json!({"kind":"VocalEnvelope","target":targets}))
}
pub(crate) fn apply(mut tensor:Value,models:&Value,rate:u32,vocal:bool,b:&mut Budget<'_>)->Result<Value>{
    if models.is_null(){return Ok(tensor)}
    let ops=models.as_array().filter(|v|v.len()<=1).ok_or("E_CONFLICT: one auditory role required")?;
    let Some(row)=ops.first()else{return Ok(tensor)};
    let model=&row["model"];
    let gain=row["strength"].as_f64().filter(|x|(0.0..=1.0).contains(x)).ok_or("E_RANGE: acoustic strength")?;
    if !(8000..=192000).contains(&rate)||model["kind"]!=if vocal{"VocalEnvelope"}else{"ArtistContrast"}{
        return Err("E_TYPE: incompatible acoustic operator".into())
    }
    let shape=tensor["shape"].as_array().filter(|s|s.len()==3&&s[0]==1).ok_or("E_SHAPE: audio tensor")?;
    let channels=shape[1].as_u64().filter(|n|(1..=32).contains(n)).ok_or("E_SHAPE: channels")? as usize;
    let n=shape[2].as_u64().filter(|n|(1..=1<<24).contains(n)).ok_or("E_SHAPE: samples")? as usize;
    if n as u64*16+65536>b.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: acoustic study".into())}
    let values=tensor["values"].as_array_mut().filter(|v|v.len()==channels*n).ok_or("E_TYPE: audio extent")?;
    b.charge(values.len()as u64*96,0)?;
    let mut mono=vec![0.;n];
    for (i,x) in values.iter().enumerate(){mono[i%n]+=x.as_f64().filter(|v|v.is_finite()&&v.abs()<1e12).ok_or("E_NUMERIC: audio")?/channels as f64;}
    let current=if vocal{measure(&mono,rate,b)?}else{[0.;4]};
    let params=model[if vocal{"target"}else{"offset"}].as_array().filter(|a|a.len()==4).ok_or("E_TYPE: four band law")?;
    let mut gains=[1.;4];
    for k in 0..4{
        if vocal&&params[k].is_null(){continue}
        let delta=params[k].as_f64().filter(|x|x.is_finite()).ok_or("E_NUMERIC: acoustic parameter")?-current[k];
        gains[k]=libm::exp(gain*delta.clamp(-0.69,0.69));
    }
    for channel in values.chunks_exact_mut(n){
        let mut filter=split(rate);
        for (i,x) in channel.iter_mut().enumerate(){
            if i%4096==0{b.check()?}
            let y=filter(x.as_f64().ok_or("E_TYPE: audio")?);
            *x=json!(y.iter().zip(gains).map(|(a,g)|a*g).sum::<f64>()as f32);
        }
    }
    Ok(tensor)
}
