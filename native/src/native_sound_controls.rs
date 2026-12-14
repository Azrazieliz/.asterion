//! Shared E05 lowering. Studio and evaluator use the same timeline,
//! deterministic alternative policy, noise schedule and PCM byte projection.
//! A take/journal identity is NOT a seed: it also contains producer identity
//! and learned choices and would confound a crossed comparison.
use super::*;

pub(crate) const POLICY:&str="asterion.sound-arranged-pcm/1";

pub(crate) fn ends(bpm:usize,beats:usize,bars:usize,count:usize,rate:u32)->Result<Vec<usize>>{
    if !(30..=300).contains(&bpm)||!(1..=16).contains(&beats)||!(1..=128).contains(&bars)||!(1..=128).contains(&count)||rate==0{
        return Err("E_TYPE: arrangement clock and section count".into())
    }
    (1..=count).map(|i|{
        Ok(usize::try_from((i as u64*bars as u64*beats as u64*60*u64::from(rate)+bpm as u64/2)/bpm as u64)?)
    }).collect()
}
pub(crate) fn header(frames:usize,rate:u32,channels:usize)->Result<Vec<u8>>{
    let stride=u16::try_from(channels.checked_mul(3).ok_or("E_LIMIT: PCM stride")?)?;
    let data=u32::try_from(frames.checked_mul(usize::from(stride)).ok_or("E_LIMIT: WAV samples")?)?;
    if data==0||rate==0{return Err("E_SHAPE: empty WAV clock".into())}
    let mut out=b"RIFF".to_vec();
    out.extend(data.checked_add(36).ok_or("E_LIMIT: WAV extent")?.to_le_bytes());
    out.extend(b"WAVEfmt ");out.extend(16u32.to_le_bytes());out.extend(1u16.to_le_bytes());out.extend(u16::try_from(channels)?.to_le_bytes());
    out.extend(rate.to_le_bytes());out.extend(rate.checked_mul(u32::from(stride)).ok_or("E_LIMIT: WAV byte rate")?.to_le_bytes());
    out.extend(stride.to_le_bytes());out.extend(24u16.to_le_bytes());out.extend(b"data");out.extend(data.to_le_bytes());
    Ok(out)
}
pub(super) fn grid(q:&Value,layout:&Layout,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    b.charge(16384,0)?;
    let ends=ends(dimension(&q["bpm"])?,dimension(&q["beats"])?,dimension(&q["bars"])?,dimension(&q["sections"])?,layout.rate)?;
    let header=header(*ends.last().ok_or("E_TYPE: missing section")?,layout.rate,layout.channels)?;
    let result=json!({"revision":revision,"policy":POLICY,"ends":ends,"header":header});
    b.output(&result)?;
    Ok(result)
}
pub(super) fn seed(q:&Value)->Result<Vec<u8>>{
    if let Some(stream)=q.get("stream"){
        if q.get("seed").is_some()||stream["policy"]!=POLICY{return Err("E_TYPE: ambiguous Sound stream seed".into())}
        let mut digest=Sha256::new();
        digest.update(POLICY.as_bytes());
        digest.update(super::super::canvas::bytes(operative::field(stream,"root")?,32)?);
        digest.update(stream["position"].as_u64().ok_or("E_CLOCK: retained Sound position")?.to_be_bytes());
        Ok(digest.finalize().to_vec())
    }else{
        super::super::canvas::bytes(operative::field(q,"seed")?,32)
    }
}
pub(crate) fn append(digest:&mut Sha256,code:i32){digest.update(&code.to_le_bytes()[..3]);}
pub(super) fn receipt(q:&Value,result:&mut Value,channels:usize,b:&mut Budget<'_>)->Result<()>{
    if let Some(stream)=q.get("stream"){
        let frames=dimension(&stream["remaining"])?.min(dimension(&result["frames"])?);
        let count=frames.checked_mul(channels).ok_or("E_LIMIT: delivered PCM codes")?;
        b.charge(count as u64*24,0)?;
        let codes=result["pcm24"].as_array().and_then(|v|v.get(..count)).ok_or("E_INTEGRITY: Sound output count")?;
        let mut digest=Sha256::new();
        for code in codes{
            let value=code.as_i64().filter(|v|(-8388608..8388608).contains(v)).ok_or("E_RANGE: signed PCM24")? as i32;
            append(&mut digest,value);
        }
        result["delivery"]=json!({"policy":POLICY,"frames":frames,"sha256":format!("{:x}",digest.finalize())});
    }
    Ok(())
}
pub(super) fn choose(session:&NativeSession,q:&Value,layout:&Layout,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
    let previous=q["previous"].as_array().filter(|v|v.len()<128).ok_or("E_TYPE: previous Sound sections")?;
    let options=q["options"].as_array().filter(|v|(1..=4).contains(&v.len())).ok_or("E_TYPE: Sound alternatives")?;
    let phrase=|v:&Value|->Result<String>{
        let s=v.as_str().filter(|s|!s.trim().is_empty()&&s.len()<=layout.score-2&&s.len()<layout.form)
            .ok_or("E_CAPACITY: complete Sound phrase")?;
        Ok(s.to_owned())
    };
    let extent=crate::native_program::value_bytes(q,b.limits.memory_bytes,0)?;
    let cap=b.limits.memory_bytes.checked_sub(extent.saturating_mul(4)).filter(|n|*n>0)
        .ok_or("E_RESOURCE_EXHAUSTED: Sound section context")?;
    b.charge(extent.saturating_mul(4),0)?;
    b.with_memory_cap(cap,|b|{
        let rows=previous.iter().map(phrase).collect::<Result<Vec<_>>>()?;
        let mut retained=phrase(&options[0])?;
        let (mut best_form,mut best_score)=(f64::INFINITY,f64::INFINITY);
        let mut evidence=Vec::new();
        if options.len()>1{
            for item in options{
                let option=phrase(item)?;
                let mut first=rows.len();let mut count=option.len();
                while first>0&&count+1+rows[first-1].len()<layout.form{
                    first-=1;count+=1+rows[first].len();
                }
                let mut context=rows[first..].to_vec();context.push(option.clone());
                let mut result=session.sound_sequence(&json!({"expected":q["expected"],"mode":"arrange",
                    "instruction":q["instruction"],"form":context.join("\n"),"score":option}),b,cancel.clone())?;
                let loss=|name:&str|result[name].as_f64().filter(|v|v.is_finite()).ok_or("E_NUMERIC: arrangement likelihood");
                let (a,z)=(loss("formNll")?,loss("scoreNll")?);
                if a<=best_form&&z<=best_score&&(a<best_form||z<best_score){
                    best_form=a;best_score=z;retained=option.clone();
                }
                result["proposal"]=json!(option);evidence.push(result);
            }
        }
        let result=json!({"revision":q["expected"],"policy":POLICY,"selected":retained,"comparisons":evidence});
        b.output(&result)?;
        Ok(result)
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn noise_is_matched_across_producer_and_form_changes_but_not_positions(){
        let mut a=json!({"expected":"one","score":"A","stream":{"policy":POLICY,"root":"0".repeat(64),"position":64}});
        let seed0=seed(&a).unwrap();
        a["expected"]=json!("two");a["score"]=json!("B");
        assert_eq!(seed0,seed(&a).unwrap());
        a["stream"]["position"]=json!(65);
        assert_ne!(seed0,seed(&a).unwrap());
        a["seed"]=json!("0".repeat(64));
        assert!(seed(&a).is_err());
    }
    #[test]fn wave_header_is_exact_pcm24_little_endian(){
        let wave=header(2,16000,2).unwrap();
        assert_eq!(&wave[..4],b"RIFF");
        assert_eq!(&wave[4..8],&48u32.to_le_bytes());
        assert_eq!(&wave[24..28],&16000u32.to_le_bytes());
        assert_eq!(&wave[28..32],&96000u32.to_le_bytes());
        assert_eq!(&wave[32..36],&[6,0,24,0]);
        assert_eq!(&wave[40..],&12u32.to_le_bytes());
    }
}
