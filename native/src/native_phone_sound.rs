//! E05 whole-production instrument. The direct produce/sound export is
//! necessary but not sufficient. Run the signed form/score heads and real
//! continuation operator, including reprise from previously emitted samples.
//! No reference audio, classification, target or evaluator signal is ever
//! supplied to those heads. The only retained PCM is a short prefix, the
//! unconsumed portion of one native window and (when requested) one motif.
use super::*;
use sha2::{Digest as _,Sha256};
use std::collections::{BTreeSet,VecDeque};

const RATE:usize=16000;
struct Plan<'p>{
    sections:Vec<Vec<&'p str>>, ends:Vec<usize>, recall:bool,
}
impl<'p> Plan<'p>{
    fn parse(score:&'p str,schedule:&str)->Result<Self>{
        let mut clock=schedule.split('x');
        let mut field=|max:usize|->Result<usize>{
            Ok(clock.next().and_then(|v|v.parse::<usize>().ok()).filter(|v|*v>0&&*v<=max)
                .ok_or("E_TYPE: arrangement needs BPM x beats per bar x bars per section")?)
        };
        let (bpm,beats,bars)=(field(300)?,field(16)?,field(128)?);
        if bpm<30||clock.next().is_some(){return Err("E_TYPE: arrangement tempo".into())}
        let mut sections=Vec::new();
        for line in score.split('/'){
            let options=line.split('|').take(5).map(str::trim).collect::<Vec<_>>();
            if sections.len()>=128||options.len()>4||options.iter().any(|o|o.is_empty()){
                return Err("E_TYPE: use 3–128 sections and 1–4 nonempty options per section".into())
            }
            sections.push(options);
        }
        let count=sections.len();
        if count<3||sections[0].len()!=1||sections[count-1].len()!=1||!sections.iter().any(|p|p.len()>1){
            return Err("E_INCOMPLETE: fixed opening, competing developments and fixed ending required".into())
        }
        let recall=sections[0]==sections[count-1];
        let mut seen=BTreeSet::new();
        for phrase in sections[..count-usize::from(recall)].iter().flatten(){
            if !seen.insert(*phrase){return Err("E_TYPE: only the closing section may reprise the opening".into())}
        }
        let end=|i:usize|->Result<usize>{
            Ok(usize::try_from((i as u64*bars as u64*beats as u64*60*RATE as u64+bpm as u64/2)/bpm as u64)?)
        };
        let ends=(1..=count).map(end).collect::<Result<Vec<_>>>()?;
        if end(count)? as u64>(u32::MAX as u64-36)/6{return Err("E_LIMIT: arrangement exceeds WAV field".into())}
        Ok(Self{sections,ends,recall})
    }
    fn frames(&self)->usize{self.ends[self.ends.len()-1]}
    fn kind(&self)->&'static str{if self.recall{"reprise"}else{"development"}}
}
impl NativeSession{
    pub(crate) fn phone_sound_condition(case:&Value,schedule:&str,frames:u64)->Result<&'static str>{
        if schedule=="window"{return Ok("window")}
        let plan=Plan::parse(operative::field(case,"argument")?,schedule)?;
        if plan.frames() as u64!=frames{return Err("E_SHAPE: arrangement clock and reference disagree".into())}
        Ok(plan.kind())
    }
}

// Identical PCM24 stereo RIFF layout to the ordinary arrangement writer.
fn header(frames:usize)->Result<Vec<u8>>{
    let data=u32::try_from(frames.checked_mul(6).ok_or("E_LIMIT: WAV samples")?)?;
    let mut out=b"RIFF".to_vec();
    out.extend(data.checked_add(36).ok_or("E_LIMIT: WAV extent")?.to_le_bytes());
    out.extend(b"WAVEfmt ");out.extend(16u32.to_le_bytes());out.extend(1u16.to_le_bytes());out.extend(2u16.to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());out.extend((RATE as u32*6).to_le_bytes());
    out.extend(6u16.to_le_bytes());out.extend(24u16.to_le_bytes());out.extend(b"data");out.extend(data.to_le_bytes());
    Ok(out)
}

type Frame=[i32;2];
fn retained(count:usize,fetch:impl Fn(usize)->Frame)->Value{
    let mut values=Vec::with_capacity(count*2);
    for channel in 0..2{for i in 0..count{values.push(json!(fetch(i)[channel]));}}
    Value::Array(values)
}
fn size(row:&Value,key:&str)->Result<usize>{
    Ok(usize::try_from(row[key].as_u64().filter(|v|*v>0).ok_or("E_SHAPE: Sound sequence layout")?)?)
}
pub(super) fn observe(session:&NativeSession,q:&Value,pcm:std::fs::File,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
    let case=&q["case"];
    let schedule=operative::field(q,"soundSchedule")?;
    let plan=Plan::parse(operative::field(case,"argument")?,schedule)?;
    let brief=operative::field(case,"brief")?;
    let frames=plan.frames();
    if q["editionTarget"]!=plan.kind()||q["target"]["shape"]!=json!([1,2,frames]){
        return Err("E_INTEGRITY: Sound sequence condition or clock".into())
    }
    let invoke=|mut request:Value,b:&mut Budget<'_>|->Result<Value>{
        request["expected"]=q["expected"].clone();
        request["instruction"]=json!(brief);
        let result=session.sound_sequence(&request,b,cancel.clone())?;
        if result["revision"]!=q["expected"]{return Err("E_INTEGRITY: Sound sequence revision".into())}
        Ok(result)
    };
    let layout=invoke(json!({"mode":"inspect"}),b)?;
    let prefix=size(&layout,"prefix")?;
    let window=size(&layout,"frames")?;
    let score=size(&layout,"scoreCapacity")?;
    let form=size(&layout,"formCapacity")?;
    let motif=if plan.recall{plan.ends[0]}else{0};
    if layout["sampleRate"]!=RATE||layout["channels"]!=2||prefix<2||prefix>window/2||
        plan.ends[0]<prefix||frames<=window||score<3||plan.sections.iter().flatten().any(|v|v.len()>score-2||v.len()>=form){
        return Err("E_SHAPE: admitted phrase, sample clock and genuine continuation required".into())
    }
    // Reserve all concurrently live evaluator allocations before rendering.
    let rules=q.get("visualKnowledge");
    let held=(motif as u64).checked_mul(8)
        .and_then(|n|n.checked_add((window as u64).checked_mul(512)?))
        .and_then(|n|n.checked_add(crate::native_program::value_bytes(q,b.limits.memory_bytes,0).ok()?.checked_mul(3)?))
        .ok_or("E_LIMIT: sequence observer storage")?;
    let free=b.limits.memory_bytes.checked_sub(held).filter(|n|*n>=1<<20)
        .ok_or("E_RESOURCE_EXHAUSTED: sequence prefix and motif")?;
    b.with_memory_cap(free,|b|{
        let mut selected=Vec::<&str>::new();
        let mut decisions=0usize;
        for options in &plan.sections{
            let mut retained=options[0];
            if options.len()>1{
                let (mut best_form,mut best_score)=(f64::INFINITY,f64::INFINITY);
                for &option in options{
                    let mut first=selected.len();
                    let mut count=option.len();
                    while first>0&&count+1+selected[first-1].len()<form{
                        first-=1;count+=1+selected[first].len();
                    }
                    let mut context=selected[first..].to_vec();
                    context.push(option);
                    let result=invoke(json!({"mode":"arrange","form":context.join("\n"),"score":option}),b)?;
                    let (a,z)=(number(&result["formNll"])?,number(&result["scoreNll"])?);
                    if a<=best_form&&z<=best_score&&(a<best_form||z<best_score){
                        best_form=a;best_score=z;retained=option;
                    }
                    decisions+=1;
                }
            }
            selected.push(retained);
        }
        let mut prefix_pcm=VecDeque::<Frame>::new();
        prefix_pcm.try_reserve_exact(prefix)?;
        let mut recall=Vec::<Frame>::new();
        recall.try_reserve_exact(motif)?;
        let mut pending=VecDeque::<Frame>::new();
        pending.try_reserve_exact(window)?;
        let (mut position,mut section,mut clipped,mut continuations,mut recalls)=(0usize,0usize,0usize,0usize,0usize);
        let mut peak_jump=0f64;
        let mut digest=Sha256::new();
        digest.update(header(frames)?);
        let mut errors=phone_pcm::sequence(&q["target"],frames,RATE,pcm,b,|start,n,b|{
            if start+pending.len()!=position{return Err("E_INTEGRITY: nonsequential sound delivery".into())}
            let mut block=vec![0.;n*2];
            for i in 0..n{
                if pending.is_empty(){
                    while section<plan.ends.len()&&position>=plan.ends[section]{section+=1;}
                    if section==plan.ends.len(){return Err("E_INCOMPLETE: arrangement ended early".into())}
                    let seed=operative::digest_metered("phone-sound-window/1",&json!([case,schedule,q["seed"],position]),&mut |n|b.charge(n,0))?;
                    let mut request=json!({"mode":"continue","score":selected[section],"seed":seed});
                    request["knowledge"]=rules.cloned().unwrap_or_else(||json!([]));
                    if position>0{
                        continuations+=1;
                        let pad=prefix-prefix_pcm.len();
                        request["prefix"]=retained(prefix,|j|if j<pad{[0,0]}else{prefix_pcm[j-pad]});
                    }
                    let reprise=plan.recall&&section+1==plan.sections.len();
                    if reprise{
                        if recall.len()!=motif{return Err("E_INCOMPLETE: retained opening".into())}
                        let at=(position-plan.ends[section-1]).min(motif-prefix);
                        request["motif"]=retained(prefix,|j|recall[at+j]);
                        recalls+=1;
                    }
                    let result=invoke(request,b)?;
                    let available=size(&result,"frames")?;
                    if result["sampleRate"]!=RATE||result["channels"]!=2||result["prefixFrames"]!=prefix||
                        result["recalled"]!=reprise||available>window||result["splice"]!=window-available||
                        result["qualityAccepted"]!=false{
                        return Err("E_INTEGRITY: delivered Sound sequence layout".into())
                    }
                    let values=array(&result["pcm24"],window*2)?;
                    if values.len()!=available*2{return Err("E_INCOMPLETE: native PCM window".into())}
                    let take=available.min(plan.ends[section]-position);
                    b.charge(take as u64*128,0)?;
                    for pair in values[..take*2].chunks_exact(2){
                        let mut frame=[0i32;2];
                        for ch in 0..2{
                            let code=pair[ch].as_i64().filter(|v|(-8388608..8388608).contains(v)).ok_or("E_RANGE: signed PCM24")? as i32;
                            if code.abs()>=8388607{clipped+=1;}
                            frame[ch]=code;
                            digest.update(&code.to_le_bytes()[..3]);
                            if let Some(prior)=prefix_pcm.back(){
                                peak_jump=peak_jump.max((code-prior[ch]).abs()as f64/8388608.);
                            }
                        }
                        if position<motif{recall.push(frame);}
                        if prefix_pcm.len()==prefix{prefix_pcm.pop_front();}
                        prefix_pcm.push_back(frame);
                        pending.push_back(frame);
                        position+=1;
                    }
                }
                let frame=pending.pop_front().ok_or("E_INCOMPLETE: missing PCM frame")?;
                for ch in 0..2{block[ch*n+i]=frame[ch]as f64/8388608.;}
            }
            Ok(block)
        })?;
        if position!=frames||!pending.is_empty()||continuations==0||plan.recall!=(recalls>0)||
            decisions<2||errors["durationSamples"]!=0||errors["recurrencePairs"].as_u64().is_none_or(|n|n==0){
            return Err("E_INCOMPLETE: full multisection path and structural evidence required".into())
        }
        errors["clippedFraction"]=json!(clipped as f64/(frames*2)as f64);
        errors["maxSampleJump"]=json!(peak_jump);
        errors["verifiedExport"]=json!(1);
        let mut response=json!({"revision":q["expected"],"outputDigest":format!("{:x}",digest.finalize()),
            "errors":errors,"scope":"complete stereo arrangement and temporal structure, not subjective musical quality",
            "details":{"frames":frames,"sections":selected.len(),"comparisons":decisions,"continuations":continuations,"recalled":recalls},
            "qualityAccepted":false,"canonicalWrite":false});
        if rules.is_some(){response["jointProducerSha256"]=q["producerSha256"].clone();}
        b.output(&response)?;
        Ok(response)
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn arrangement_clock_follows_each_rounded_public_boundary(){
        let score="A / B|C / A";
        let plan=Plan::parse(score,"117x4x1").unwrap();
        assert_eq!(plan.kind(),"reprise");
        assert_eq!(plan.ends,vec![32821,65641,98462]);
        assert_eq!(header(plan.frames()).unwrap().len(),44);
        assert!(NativeSession::phone_sound_condition(&json!({"argument":score}),"117x4x1",98461).is_err());
    }
    #[test]fn a_single_clip_cannot_stand_in_for_form_search_or_motif_return(){
        for score in ["A","A / B / A","A / B|B / A","A / A|C / A","A / B|C / C"]{
            assert!(Plan::parse(score,"120x4x1").is_err());
        }
        assert_eq!(Plan::parse("A / B|C / D","120x4x1").unwrap().kind(),"development");
    }
}
