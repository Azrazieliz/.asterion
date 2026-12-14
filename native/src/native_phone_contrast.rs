//! Sealed minimal-pair discrimination. The independent reviewer labels
//! both recordings and the distinguishing intervals BEFORE either arm.
//! No transcript, timing prediction or phone posterior supplied by the
//! producer is used to locate or score those intervals in delivered PCM.
use super::*;
use std::fs::File;
use sha2::{Digest as _,Sha256};
use std::io::{Read, Seek, SeekFrom};

impl NativeSession {
    pub(crate) fn phone_voice_inventory(&self, rows:&[Value], b:&mut Budget<'_>,
                                         flag:Arc<AtomicBool>)->Result<String>{
        let inspection=self.voice_phrase(&json!({"mode":"inspect","expected":self.source.revision()}),b,flag)?;
        let rate=inspection["sampleRate"].as_u64().filter(|n|(8000..=48000).contains(n))
            .ok_or("E_SHAPE: signed vocal clock outside observed pitch range")?;
        let limit=inspection["phoneCapacity"].as_u64().ok_or("E_SHAPE: Voice phone capacity")?;
        let mut vocabulary=std::collections::BTreeMap::new();
        let mut applied=std::collections::BTreeMap::new();
        for phone in array(&inspection["inventory"],observation_capacity(b,384)?)?{
            b.charge(256,0)?;
            let id=phone["id"].as_u64().ok_or("E_SHAPE: Voice phone ID")?;
            let lang=operative::field(phone,"language")?;
            let symbol=operative::field(phone,"symbol")?;
            if lang.trim().is_empty()||symbol.trim().is_empty()||vocabulary.insert(id,(lang,symbol)).is_some(){
                return Err("E_AMBIGUOUS: signed Voice phonetic inventory".into())
            }
        }
        for row in rows{
            let phonemes=array(&row["target"],usize::try_from(limit)?)?;
            let rival=array(&row["contrast"]["phones"],phonemes.len())?;
            if row["contrast"]["wave"]["sampleRate"]!=rate||rival.len()!=phonemes.len(){
                return Err("E_SHAPE: paired Voice clock or transcript".into())
            }
            let mut language=None;
            let mut differences=0;
            for (wanted,other) in phonemes.iter().zip(rival){
                b.charge(768,0)?;
                for item in [wanted,other]{
                    let id=item.as_u64().ok_or("E_SHAPE: phonetic ID")?;
                    let definition=*vocabulary.get(&id).ok_or("E_SCOPE: contrast outside signed inventory")?;
                    if language.replace(definition.0).is_some_and(|lang|lang!=definition.0){
                        return Err("E_SCOPE: independent contrast must use one language".into())
                    }
                    applied.insert(id,definition);
                }
                if wanted!=other{
                    differences+=1;
                    if vocabulary[&wanted.as_u64().ok_or("E_TYPE: phone")?]==vocabulary[&other.as_u64().ok_or("E_TYPE: phone")?]{
                        return Err("E_AMBIGUOUS: a second ID is not a distinct spoken phone".into())
                    }
                }
            }
            if differences!=1{return Err("E_EVIDENCE: change exactly one spoken phone in a contrasting word".into())}
        }
        operative::digest_metered("phone-reviewed-vocabulary/1",&json!([rate,applied]),&mut |n|b.charge(n,0))
    }
}

#[derive(Clone,Copy)]
struct Span{start:usize,end:usize}
impl Span{
    fn new(v:&Value,extent:usize)->Result<Self>{
        let raw=array(v,2)?;
        if raw.len()!=2{return Err("E_SHAPE: independent Voice interval".into())}
        let read=|n:&Value|->Result<usize>{Ok(usize::try_from(n.as_u64().ok_or("E_TYPE: sample frame")?)?)};
        let span=Self{start:read(&raw[0])?,end:read(&raw[1])?};
        if span.start>=span.end||span.end>extent{return Err("E_RANGE: independent Voice annotation".into())}
        Ok(span)
    }
    fn project(self,source:usize,destination:usize)->Result<Self>{
        if source==0||self.end>source{return Err("E_RANGE: comparison clock".into())}
        let at=|i:usize|((i as u128*destination as u128)/source as u128)as usize;
        Ok(Self{start:at(self.start),end:at(self.end)})
    }
    fn len(self)->usize{self.end-self.start}
    fn part(self,index:usize,parts:usize)->Self{
        let at=|i:usize|self.start+((i as u128*self.len()as u128)/parts as u128)as usize;
        Self{start:at(index),end:at(index+1)}
    }
}
fn stereo(file:&mut File,span:Span,b:&mut Budget<'_>)->Result<[Vec<f64>;2]>{
    let mut bytes=vec![0;4*span.len()];
    b.charge(64*span.len()as u64,bytes.len()as u64)?;
    file.seek(SeekFrom::Start(span.start as u64*4))?;
    file.read_exact(&mut bytes)?;
    let mut data=[Vec::with_capacity(span.len()),Vec::with_capacity(span.len())];
    for frame in bytes.chunks_exact(4){
        for (ch,samples) in data.iter_mut().enumerate(){
            samples.push(f64::from(i16::from_le_bytes([frame[2*ch],frame[2*ch+1]]))/32768.);
        }
    }
    Ok(data)
}
fn audible(samples:&[f64])->bool{
    let mean=samples.iter().sum::<f64>()/samples.len()as f64;
    samples.iter().map(|x|(x-mean).powi(2)).sum::<f64>()>samples.len()as f64/(32768.*32768.)
}
fn distance(x:&[f64],y:&[f64],rate:usize,b:&mut Budget<'_>)->Result<f64>{
    let [envelope,drift,recurrence]=path_evidence::observe(x,y,rate,true,b)?;
    let value=envelope+drift+recurrence;
    if !value.is_finite()||value<0.{return Err("E_NUMERIC: vocal contrast path".into())}
    Ok(value)
}

pub(super) fn measure(out:&[f64],frames:usize,rate:usize,target:&Value,reference:&mut File,
                      contrast:&Value,mut foil:File,b:&mut Budget<'_>)->Result<[f64;3]>{
    let other=&contrast["wave"];
    if target["sampleRate"]!=rate||other["sampleRate"]!=rate||!(8000..=48000).contains(&rate)||
        frames.checked_mul(2)!=Some(out.len())||target["pcm"]==other["pcm"]{
        return Err("E_SHAPE: complete distinct stereo contrast at the signed clock".into())
    }
    let extent=|v:&Value|->Result<usize>{Ok(usize::try_from(v["shape"][2].as_u64().ok_or("E_TYPE: WAV extent")?)?)};
    let yes=Span::new(&contrast["positive"],extent(target)?)?;
    let no=Span::new(&contrast["negative"],extent(other)?)?;
    let generated=yes.project(extent(target)?,frames)?;
    // Every complete interval is traversed. Bound alignment to half a
    // second at a time. No resampling or duplication of a short phone.
    let window=(rate/2).min(observation_capacity(b,512)?);
    if window<rate/80{return Err("E_RESOURCE_EXHAUSTED: vocal contrast traces".into())}
    let longest=yes.len().max(no.len()).max(generated.len());
    let parts=longest.div_ceil(window);
    if yes.len().min(no.len()).min(generated.len())/parts<rate/80{
        return Err("E_INCOMPLETE: contrast cannot resolve both annotated intervals".into())
    }
    let mut error=0f64;let mut ratio=0f64;let mut miss=false;
    for i in 0..parts{
        let truth=stereo(reference,yes.part(i,parts),b)?;
        let rival=stereo(&mut foil,no.part(i,parts),b)?;
        let output=generated.part(i,parts);
        for channel in 0..2{
            b.charge((truth[channel].len()+rival[channel].len()+output.len())as u64*64,0)?;
            let expected=&truth[channel];let alternate=&rival[channel];
            let x=&out[channel*frames+output.start..channel*frames+output.end];
            if !audible(expected)||!audible(alternate){
                return Err("E_EVIDENCE: inaudible distinguishing reference".into())
            }
            let separation=distance(expected,alternate,rate,b)?;
            if separation<=f64::EPSILON{return Err("E_AMBIGUOUS: indistinguishable reference vocal paths".into())}
            let wanted=distance(x,expected,rate,b)?;
            let competing=distance(x,alternate,rate,b)?;
            // Every channel must prefer the requested word, not a tie or
            // chance abstention. Do not average a failed phone away.
            miss|=!audible(x)||wanted>=competing;
            error=error.max(wanted);
            ratio=ratio.max(if wanted+competing==0.{1.}else{wanted/(wanted+competing)});
        }
    }
    // The full positive file is re-hashed in phone_pcm::measure.
    // Reopen the rival byte stream here, after its last interval read,
    // because a comparison-only file never reaches the full observer.
    foil.rewind()?;
    let mut checksum=Sha256::new();
    let mut remaining=extent(other)? as u64*4;
    if foil.metadata()?.len()!=remaining{return Err("E_INTEGRITY: changed contrast extent".into())}
    let mut block=[0;16384];
    while remaining>0{
        let n=remaining.min(block.len()as u64);
        b.charge(n*8,n)?;
        foil.read_exact(&mut block[..n as usize])?;
        checksum.update(&block[..n as usize]);remaining-=n;
    }
    if format!("{:x}",checksum.finalize())!=operative::field(other,"pcm")?{
        return Err("E_INTEGRITY: changed contrasting vocal samples".into())
    }
    reference.rewind()?;
    Ok([if miss{1.}else{0.},error,ratio])
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn independently_labelled_time_is_not_a_producer_segment(){
        let interval=Span::new(&json!([160,480]),640).unwrap();
        let observed=interval.project(640,801).unwrap();
        assert_eq!((observed.start,observed.end),(200,600));
        assert_eq!(observed.part(0,3).start,200);
        assert_eq!(observed.part(1,3).end,observed.part(2,3).start);
        assert_eq!(observed.part(2,3).end,600);
        assert!(Span::new(&json!([30,29]),40).is_err());
        assert!(Span::new(&json!([0,41]),40).is_err());
        assert!(!audible(&[0.2;4096]));
    }
}
