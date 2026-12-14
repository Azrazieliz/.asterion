//! Attributed observations and matched controls. The crossover frequencies
//! are defined in Hz so the program remains meaningful at a different rate.
use crate::{operative::Budget,Result};
use serde_json::{json,Value};

#[path="knowledge_audio_stream.rs"] pub(crate) mod stream;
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
fn fit(pairs:&[Bands])->Result<(Bands,Value)>{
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
    Ok((offset,json!({"offset":offset,"unsupported":unsupported,"trainingRange":ranges,
        "selectionDifference":check,"quantity":"log relative RMS amplitude","crossoversHz":[200,900,3000]})))
}
// Estimate local level relative to the whole work in physical time.
// A shared control signal avoids changing the stereo image. No event
// locations from an attributed work are replayed in the generated sound.
fn contour(samples:&[f64],rate:u32)->Vec<f64>{
    let step=(rate as usize/100).max(1);
    let rms=samples.iter().map(|x|x*x).sum::<f64>()/samples.len()as f64;
    let floor=(rms*1e-4).max(1e-15);
    samples.chunks_exact(step).map(|part|{
        let mean=part.iter().map(|x|x*x).sum::<f64>()/step as f64;
        0.5*libm::log((mean+floor)/(rms+floor))
    }).collect()
}
pub(crate) fn dynamics(samples:&[f64],rate:u32)->Option<f64>{
    let mut e=contour(samples,rate);
    e.retain(|v|*v> -4.);
    if e.len()<8{return None}
    e.sort_by(f64::total_cmp);
    Some(e[(e.len()-1)*9/10]-e[(e.len()-1)/10])
}
fn dynamics_gain(pairs:&[[Option<f64>;2]])->f64{
    let mut shifts=Vec::new();
    for pair in pairs{
        let [Some(a),Some(z)]=*pair else{return 0.};
        if a<0.05||z<0.05{return 0.}
        shifts.push(z/a-1.);
    }
    let Some(check)=shifts.pop()else{return 0.};
    if shifts.len()<2||shifts.iter().any(|d|d*check<=0.){return 0.}
    shifts.sort_by(f64::total_cmp);
    let fitted=0.5*(shifts[shifts.len()/2]+shifts[(shifts.len()-1)/2]);
    if (fitted-check).abs()>=check.abs(){0.}else{fitted.clamp(-0.5,0.5)}
}
pub(crate) fn select(pairs:&[Bands],levels:&[[Option<f64>;2]],control:&Recording,goal:Bands,prior:&Value,
    b:&mut Budget<'_>)->Result<(Value,Value)>{
    let reference=levels.last().ok_or("E_INCOMPLETE: audio selection pair")?[1];
    let evaluate=|model:&Value,b:&mut Budget<'_>|->Result<Errors>{
        b.charge(control.samples.len() as u64*256,0)?;
        let tensor=json!({"shape":[1,1,control.samples.len()],"values":control.samples});
        let t=apply(tensor,&json!([{"model":model,"strength":1.}]),control.rate,false,b)?;
        let samples=t["values"].as_array().ok_or("E_TYPE: transferred audio")?.iter()
            .map(|x|x.as_f64().unwrap_or(f64::NAN).clamp(-1.,1.)).collect::<Vec<_>>();
        let current=measure(&samples,control.rate,b)?;
        let error=(0..4).map(|c|(goal[c]-current[c]).abs()).sum::<f64>()/4.;
        Ok((error,reference.zip(dynamics(&samples,control.rate)).map(|(r,v)|(r-v).abs()),None))
    };
    let (models,report)=proposals(pairs,levels,None,prior)?;
    let errors=models.iter().map(|model|evaluate(&model.1,b)).collect::<Result<Vec<_>>>()?;
    choose(models,errors,report,levels,prior.is_object(),false)
}

// Shared prospective model set and loss policy for the historical inline
// and the streamed, full-recording route. The final pair is never a fit pair.
type Errors=(f64,Option<f64>,Option<f64>);
type Proposal=(f64,Value);
fn proposals(pairs:&[Bands],levels:&[[Option<f64>;2]],attacks:Option<&[[Option<f64>;2]]>,prior:&Value)->Result<(Vec<Proposal>,Value)>{
    if pairs.len()<3||levels.len()!=pairs.len(){return Err("E_INCOMPLETE: matched training and selection pairs".into())}
    let (offset,report)=fit(pairs)?;
    let exponent=dynamics_gain(levels);
    let mut models=Vec::new();
    for (weight,level) in [(0.,0.),(0.5,0.),(1.,0.),(0.,exponent),(0.5,exponent),(1.,exponent)]{
        if exponent==0.&&models.len()>=3{break}
        models.push((weight,json!({"kind":"ArtistContrast","offset":offset.map(|v|v*weight),"levelExponent":level})));
    }
    if let Some(rows)=attacks{
        if rows.len()!=levels.len(){return Err("E_INTEGRITY: Artist transient comparisons".into())}
        // Add the attack-only intervention and the corresponding joint
        // interventions only for repeatable training shifts. The selector
        // can veto a shift but never contributes to the fitted coefficient.
        let attack=dynamics_gain(rows);
        if attack!=0.{
            for i in 0..models.len(){
                let mut candidate=models[i].clone();
                candidate.1["attackExponent"]=json!(attack);
                models.push(candidate);
            }
        }
    }
    if prior.is_object(){models.push((0.,prior.clone()));}
    Ok((models,report))
}

fn choose(mut models:Vec<Proposal>,mut evaluated:Vec<Errors>,mut report:Value,
    levels:&[[Option<f64>;2]],prior:bool,measured_attacks:bool)->Result<(Value,Value)>{
    if models.len()!=evaluated.len(){return Err("E_INTEGRITY: incomplete audio comparison".into())}
    if prior{
        models.pop();
        let (error,spread,attack)=evaluated.pop().ok_or("E_INCOMPLETE: previous artist comparison")?;
        report["previous"]=json!({"bandMAE":error,"levelSpreadError":spread});
        if measured_attacks{report["previous"]["attackError"]=json!(attack);}
    }
    let mut alternatives=Vec::new();
    let mut best=None;let mut baseline=None;
    for ((weight,model),errors) in models.into_iter().zip(evaluated){
        let level=&model["levelExponent"];
        let base=*baseline.get_or_insert(errors);
        let comparisons=[(errors.1,base.1),(errors.2,base.2)];
        let improvement=errors.0+1e-6<base.0||comparisons.iter().any(|&(new,old)|
            matches!((new,old),(Some(a),Some(z)) if a+1e-6<z));
        let preserves=errors.0<=base.0+1e-6&&comparisons.iter().all(|&(new,old)|match (new,old){
            (Some(a),Some(z))=>a<=z+1e-6,(None,Some(_))=>false,(_,None)=>true,
        });
        let index=alternatives.len();
        let mut entry=json!({"spectralStrength":weight,"levelExponent":level,"bandMAE":errors.0,
            "levelSpreadError":errors.1,"admissible":preserves&&improvement});
        if measured_attacks{
            entry["attackError"]=json!(errors.2);
            if let Some(attack)=model.get("attackExponent"){entry["attackExponent"]=attack.clone();}
        }
        alternatives.push(entry);
        if preserves&&improvement&&best.as_ref().is_none_or(|(e,_,_):&(Errors,usize,Value)|errors<*e){
            best=Some((errors,index,model));
        }
    }
    let (_,choice,model)=best.ok_or("E_INCONCLUSIVE: no rendered correction improved the paired control without regression")?;
    report["offset"]=model["offset"].clone();
    report["levelExponent"]=model["levelExponent"].clone();
    if let Some(attack)=model.get("attackExponent"){report["attackExponent"]=attack.clone();}
    report["levelRanges"]=json!(levels);
    report["alternatives"]=Value::Array(alternatives);
    report["selected"]=json!(choice);
    Ok((model,report))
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
// Estimate periodic support on the observed signal, independently of
// the requested voice. Preserve noisy consonants and sudden attacks.
fn voicing(mono:&[f64],rate:u32,b:&mut Budget<'_>)->Result<Vec<f64>>{
    let hop=rate as usize/100;
    let stride=(rate as usize/8000).max(1);
    let mut support=Vec::with_capacity(mono.len()/hop+1);
    for start in (0..mono.len()).step_by(hop){
        let end=(start+hop).min(mono.len());
        let mut best=0f64;
        b.charge(850000,0)?;
        let mut rise=0.;let mut before=0.;
        for i in start..end{
            rise+=mono[i]*mono[i];
            if i>=hop{before+=mono[i-hop]*mono[i-hop];}
        }
        let attack=if start==0{1.}else{libm::sqrt((before+1e-9)/(rise+1e-9)).min(1.)};
        let lo=start.saturating_sub(hop);
        let hi=(end+hop).min(mono.len());
        for lag in (rate as usize/650..=rate as usize/70).step_by(stride){
            if hi-lo<lag+hop{break}
            let (mut aa,mut zz,mut az)=(0.,0.,0.);
            for i in (lo+lag+1..hi).step_by(stride){
                let a=mono[i]-mono[i-1];let z=mono[i-lag]-mono[i-lag-1];
                aa+=a*a;zz+=z*z;az+=a*z;
            }
            best=best.max(2.*az/(aa+zz+1e-10));
        }
        support.push(attack*((best-0.18)/0.55).clamp(0.,1.));
    }
    Ok(support)
}

// Level-independent transient articulation. Only a rising edge on
// audible material acts: a louder steady passage is not an attack. This
// transfers a response to new onsets, never times from the artist's work.
fn onset(levels:&[f64],i:usize)->f64{
    if i==0||levels[i]<= -4.{return 0.}
    (levels[i]-levels[i-1]).clamp(0.,1.5)
}
fn attack_spread(levels:&[f64])->Option<f64>{
    let mut rises=Vec::with_capacity(levels.len());
    for i in 1..levels.len(){let d=onset(levels,i);if d>0.02{rises.push(d);}}
    if rises.len()<8{return None}
    let i=(rises.len()-1)*9/10;
    Some(*rises.select_nth_unstable_by(i,f64::total_cmp).1)
}
fn attack_exponent(model:&Value)->Result<f64>{
    match model.get("attackExponent"){
        None=>Ok(0.),
        Some(value)=>value.as_f64().filter(|v|(-0.5..=0.5).contains(v))
            .ok_or_else(||"E_RANGE: Artist transient gain".into())
    }
}
fn transfer_scale(i:usize,rate:u32,levels:&[f64],exponent:f64,attack:f64)->f64{
    if exponent==0.&&attack==0.||levels.len()<2{return 1.}
    let step=(rate/100) as f64;
    let p=((i as f64+0.5)/step-0.5).clamp(0.,(levels.len()-1)as f64);
    let j=(p as usize).min(levels.len()-2);let f=p-j as f64;
    let local=(1.-f)*levels[j]+f*levels[j+1];
    let rise=if attack==0.{0.}else{(1.-f)*onset(levels,j)+f*onset(levels,j+1)};
    libm::exp((exponent*local+attack*rise).clamp(-0.69,0.69))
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
    let exponent=if !vocal&&model.get("levelExponent").is_some(){
        model["levelExponent"].as_f64().filter(|v|(-0.5..=0.5).contains(v)).ok_or("E_RANGE: acoustic dynamics")?*gain
    }else{0.};
    let attack=if vocal{0.}else{attack_exponent(model)?*gain};
    let levels=if exponent!=0.||attack!=0.{
        b.charge(n as u64*120,0)?;
        if attack!=0.{b.charge(values.len()as u64*16,0)?;}
        let v=contour(&mono,rate);
        if v.len()<2{return Err("E_CAPACITY: auditory dynamics need two 10 ms windows".into())}
        v
    }else{Vec::new()};
    if gain==0.{return Ok(tensor)}
    let periodic=if vocal{voicing(&mono,rate,b)?}else{Vec::new()};
    let step=(rate/100) as f64;
    for channel in values.chunks_exact_mut(n){
        let mut filter=split(rate);
        for (i,x) in channel.iter_mut().enumerate(){
            if i%4096==0{b.check()?}
            let y=filter(x.as_f64().ok_or("E_TYPE: audio")?);
            let scale=transfer_scale(i,rate,&levels,exponent,attack);
            let wet=scale*y.iter().zip(gains).map(|(a,g)|a*g).sum::<f64>();
            let result=if vocal{
                let t=((i as f64+0.5)/step-0.5).clamp(0.,(periodic.len()-1)as f64);
                let j=t as usize;let u=t-j as f64;
                let voiced=periodic[j]*(1.-u)+periodic[(j+1).min(periodic.len()-1)]*u;
                let dry=x.as_f64().ok_or("E_TYPE: vocal sample")?;
                let shift=(wet-dry)*(0.12+0.88*voiced);
                let room=if shift>0.{1.-dry}else{1.+dry};
                let fraction=if shift.abs()>room.max(0.)*0.75{
                    let cap=room.max(0.);
                    (cap*0.75+0.25*cap*libm::tanh((shift.abs()-0.75*cap)/(0.25*cap+1e-12)))/(shift.abs()+1e-14)
                }else{1.};
                dry+shift*fraction
            }else{wet};
            *x=json!(result as f32);
        }
    }
    Ok(tensor)
}

#[cfg(test)]
mod transient_tests{
    use super::*;

    #[test]
    fn onset_is_a_transfer_law_not_a_fixed_timeline(){
        let levels=[-2.,0.,0.,0.];
        assert_eq!(onset(&levels,0),0.);
        assert_eq!(onset(&levels,1),1.5);
        assert_eq!(onset(&[0.,-1.],1),0.);
        assert_eq!(onset(&[-6.,-5.],1),0.);
        assert_eq!(attack_spread(&[0.;32]),None);
        assert_eq!(attack_spread(&[-0.25,0.].repeat(8)),Some(0.25));
        assert_eq!(transfer_scale(240,16000,&levels,0.,0.),1.);
        assert!(transfer_scale(240,16000,&levels,0.,0.3)>1.);
        assert_eq!(transfer_scale(561,16000,&levels,0.,0.3),1.);
        assert!(transfer_scale(561,16000,&[0.,0.,-2.,0.],0.,0.3)>1.);
        assert_eq!(attack_exponent(&json!({})).unwrap(),0.);
        assert!(attack_exponent(&json!({"attackExponent":0.51})).is_err());
    }

    #[test]
    fn attack_is_fit_from_teaching_pairs_only_and_requires_agreement(){
        let mut attacks=[[Some(0.25),Some(0.3125)];3];
        let propose=|rows:&[[Option<f64>;2]]|{
            proposals(&[[0.;4];3],&[[None;2];3],Some(rows),&Value::Null).unwrap().0
        };
        attacks[2][1]=Some(0.375);
        let variants=propose(&attacks);
        assert_eq!(variants.len(),6);
        assert_eq!(variants[3].1["attackExponent"],json!(0.25));
        attacks[2][1]=Some(0.125);
        assert_eq!(propose(&attacks).len(),3);
        attacks[2][1]=None;
        assert_eq!(propose(&attacks).len(),3);
    }

    #[test]
    fn spectral_wins_cannot_hide_measured_onset_regressions_or_loss_of_evidence(){
        let proposals=(0..4).map(|_|(0.,json!({"offset":[0,0,0,0],"levelExponent":0}))).collect();
        let errors=vec![(0.1,Some(0.25),Some(0.2)),(0.01,Some(0.24),Some(0.3)),
            (0.02,Some(0.2),None),(0.1,Some(0.25),Some(0.15))];
        let (_,report)=choose(proposals,errors,json!({}),&[],false,true).unwrap();
        assert_eq!(report["selected"],3);
        assert_eq!(report["alternatives"][1]["admissible"],false);
        assert_eq!(report["alternatives"][2]["admissible"],false);
    }
}
