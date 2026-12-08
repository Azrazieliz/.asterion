//! Complete audio over authenticated retained task artifacts. The working set
//! contains a bounded original-byte cache, one codec frame and literal clock
//! descriptors. Full waveform/output bytes never pass through the native VM.
use super::{number,size,blocks};
use crate::{operative::{Budget,tasks::{TaskReadBinding,TaskOutputWriter}},Result};
use serde_json::{json,Value};
use std::collections::VecDeque;

const CACHE_BYTES:usize=64<<10;
const CACHE_SLOTS:usize=4;
struct Part{id:String,bytes:usize,start:usize,samples:usize}
struct Cache{part:usize,start:usize,bytes:Vec<u8>}
struct Stream<'a>{binding:&'a TaskReadBinding,parts:Vec<Part>,cache:VecDeque<Cache>,rate:usize,channels:usize,samples:usize,reserved:u64}
fn checked(a:usize,b:usize)->Result<usize>{a.checked_mul(b).ok_or_else(||"E_LIMIT: streamed audio extent".into())}
fn reserve(bytes:u64,b:&mut Budget<'_>)->Result<()>{
    b.limits.memory_bytes=b.limits.memory_bytes.checked_sub(bytes).filter(|remaining|*remaining>=16<<20).ok_or("E_RESOURCE_EXHAUSTED: streamed audio plus authenticated journal working memory")?;Ok(())
}
impl<'a> Stream<'a>{
    fn read(value:&Value,program:&Value,binding:&'a TaskReadBinding,b:&mut Budget<'_>)->Result<Self>{
        let rows=value.as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual retained audio stream blocks")?;
        if rows.len()>size(&program["maximumBlocks"])?{return Err("E_RESOURCE_EXHAUSTED: actual complete audio block descriptors".into());}
        let reserved=(checked(rows.len(),320)? as u64).checked_add((CACHE_BYTES*CACHE_SLOTS+8192)as u64).ok_or("E_LIMIT: actual audio cache")?;reserve(reserved,b)?;
        let mut result=Self{binding,parts:Vec::with_capacity(rows.len()),cache:VecDeque::with_capacity(CACHE_SLOTS),rate:0,channels:0,samples:0,reserved};
        for row in rows{
            b.charge(1,0)?;let handle=&row["retained"];let actual=binding.actual_handle(handle)?;
            if actual.media_type!="audio/wav"||row["startSample"].as_u64()!=Some(result.samples as u64){return Err("E_CLOCK: exact contiguous retained audio blocks required".into());}
            let id=crate::operative::field(handle,"artifact")?;let bytes=usize::try_from(actual.bytes)?;
            let header=binding.read(id,0,80,b)?;let(channels,samples,rate)=blocks::header(&header,bytes)?;
            if result.rate!=0&&(rate!=result.rate||channels!=result.channels){return Err("E_CLOCK: complete stream channel order/rate changed".into());}
            result.rate=rate;result.channels=channels;result.parts.push(Part{id:id.to_owned(),bytes,start:result.samples,samples});
            result.samples=result.samples.checked_add(samples).filter(|samples|*samples<=size(&program["maximumSamples"]).unwrap_or(0)).ok_or("E_RESOURCE_EXHAUSTED: complete audio duration")?;
        }Ok(result)
    }
    fn sample(&mut self,sample:usize,channel:usize,b:&mut Budget<'_>)->Result<f64>{
        if sample>=self.samples||channel>=self.channels{return Err("E_RANGE: actual complete audio sample".into());}
        b.charge(self.parts.len().ilog2()as u64+2,0)?;
        let part=self.parts.partition_point(|part|part.start<=sample).checked_sub(1).ok_or("E_CLOCK: retained stream position")?;
        let row=&self.parts[part];let offset=80+((sample-row.start)*self.channels+channel)*8;
        let cache_start=80+((offset-80)/CACHE_BYTES)*CACHE_BYTES;
        let present=self.cache.iter().position(|cache|cache.part==part&&cache.start==cache_start);
        let selected=if let Some(index)=present{self.cache.remove(index).ok_or("E_INTERNAL: actual audio cache")?}else{
            let end=(cache_start+CACHE_BYTES).min(row.bytes);
            let bytes=self.binding.read(&row.id,cache_start as u64,end as u64,b)?;
            Cache{part,start:cache_start,bytes}
        };
        let start=offset-selected.start;let sample=f64::from_le_bytes(selected.bytes.get(start..start+8).ok_or("E_INTEGRITY: retained audio scalar extent")?.try_into()?);
        if !sample.is_finite(){return Err("E_NUMERIC: actual finite retained waveform".into());}
        if self.cache.len()==CACHE_SLOTS{self.cache.pop_back();}self.cache.push_front(selected);Ok(sample)
    }
    fn peak(&mut self,factor:usize,support:usize,b:&mut Budget<'_>)->Result<f64>{
        if factor<2||support==0{return Err("E_TYPE: actual complete audio reconstruction policy".into());}
        let taps=support.checked_mul(2).and_then(|n|n.checked_add(1)).ok_or("E_LIMIT: peak reconstruction support")?;
        let scratch=checked(taps,8)? as u64;reserve(scratch,b)?;
        let mut weights=vec![0.;taps];let mut peak=0f64;
        for point in 0..checked(self.samples,factor)?{
            b.charge(checked(taps,16)? as u64+1,0)?;let whole=point/factor;let phase=(point%factor)as f64/factor as f64;let mut total=0.;
            for(tap,weight)in weights.iter_mut().enumerate(){let distance=phase-(tap as f64-support as f64);let angle=std::f64::consts::PI*distance;
                let sinc=if angle.abs()<1e-14{1.}else{libm::sin(angle)/angle};let window=if distance.abs()<support as f64{.5+.5*libm::cos(std::f64::consts::PI*distance/support as f64)}else{0.};
                *weight=sinc*window;total+=*weight;
            }
            if !total.is_finite()||total.abs()<1e-15{return Err("E_NUMERIC: complete audio reconstruction normalization".into());}
            for channel in 0..self.channels{let mut value=0.;for(tap,weight)in weights.iter().enumerate(){let sample=whole as i128+tap as i128-support as i128;
                if sample>=0&&sample<self.samples as i128{value+=self.sample(sample as usize,channel,b)?*weight/total;}}
                if !value.is_finite(){return Err("E_NUMERIC: complete audio reconstruction overflow".into());}peak=peak.max(value.abs());}
        }drop(weights);b.limits.memory_bytes+=scratch;Ok(peak)
    }
    fn release(self,b:&mut Budget<'_>){let reserved=self.reserved;drop(self);b.limits.memory_bytes+=reserved;}
}

struct StreamFingerprint<'a,'b,'c>{source:Stream<'a>,budget:&'b mut Budget<'c>,gain:f64}
impl super::music_fingerprint::FingerprintTrace for StreamFingerprint<'_, '_, '_>{
    fn sample(&mut self,channel:usize,index:usize)->Result<f64>{Ok(self.source.sample(index,channel,self.budget)?*self.gain)}
    fn charge(&mut self,work:u64)->Result<()>{self.budget.charge(work,0)}
    fn reserve(&mut self,bytes:u64)->Result<()>{reserve(bytes,self.budget)}
    fn release(&mut self,bytes:u64){self.budget.limits.memory_bytes+=bytes;}
}

/// Verify gain-adjusted real samples with the same law as the single-window
/// renderer. Source windows and matching runs continue across artifact edges.
pub(crate) fn fingerprint(program:&Value,inputs:&Value,binding:&TaskReadBinding,b:&mut Budget<'_>)->Result<Value>{
    let before=b.limits.memory_bytes;
    let result=fingerprint_inner(program,inputs,binding,b);
    if result.is_err(){b.limits.memory_bytes=before;}
    result
}

fn fingerprint_inner(program:&Value,inputs:&Value,binding:&TaskReadBinding,b:&mut Budget<'_>)->Result<Value>{
    if program["schema"]!="asterion.signal/1"||program["numericPolicy"]!="strict-reference-v1"||
        program["operation"]!="music-fingerprint-verify-stream"||inputs["signal"]["schema"]!="asterion.audio-blocks/1"{
        return Err("E_TYPE: actual complete-stream sample fingerprint program".into());
    }
    let media=&inputs["signal"];
    let rate=size(&inputs["sampleRate"])?;
    let source=Stream::read(&media["blocks"],program,binding,b)?;
    let gain=number(&media["gain"])?;
    if rate!=source.rate||media["sampleRate"].as_u64()!=Some(rate as u64)||
        media["channels"].as_u64()!=Some(source.channels as u64)||media["samples"].as_u64()!=Some(source.samples as u64)||
        !(0.0..=1.0).contains(&gain){
        return Err("E_SCOPE: actual mastered sample stream for fingerprint comparison".into());
    }
    let channels=source.channels;let samples=source.samples;
    let mut trace=StreamFingerprint{source,budget:b,gain};
    let result=super::music_fingerprint::verify_trace(program,&inputs["references"],rate,channels,samples,&mut trace);
    let StreamFingerprint{source,budget,..}=trace;
    source.release(budget);
    result
}

pub(crate) fn master(program:&Value,inputs:&Value,binding:&TaskReadBinding,b:&mut Budget<'_>)->Result<Value>{
    if program["schema"]!="asterion.signal/1"||program["numericPolicy"]!="strict-reference-v1"||program["operation"]!="master-blocks"{
        return Err("E_TYPE: actual owned complete-stream mastering program".into());}
    let mut source=Stream::read(&inputs["blocks"],program,binding,b)?;
    let rate=size(&inputs["sampleRate"])?;let factor=size(&program["oversampling"])?;let support=size(&program["support"])?;let ceiling=number(&inputs["ceiling"])?;
    if source.rate!=rate||ceiling<=0.||ceiling>1.{return Err("E_SCOPE: actual streamed mastering clock or ceiling".into());}
    let mix_peak=source.peak(factor,support,b)?;let samples=source.samples;let channels=source.channels;source.release(b);
    let rows=inputs["references"].as_array().ok_or("E_TYPE: actual isolated source streams")?;
    if rows.len()>size(&program["maximumSources"])?{return Err("E_RESOURCE_EXHAUSTED: isolated source stream population".into());}
    let mut references=Vec::new();let mut maximum=mix_peak;
    for row in rows{let mut source=Stream::read(&row["blocks"],program,binding,b)?;
        if source.rate!=rate||source.samples!=samples{return Err("E_CLOCK: isolated source stream must share the complete time origin and duration".into());}
        let peak=source.peak(factor,support,b)?;maximum=maximum.max(peak);references.push(json!({"id":row["id"],"sampleCount":samples,"truePeak":peak}));source.release(b);
    }
    let gain=if maximum>ceiling{ceiling/maximum}else{1.};
    Ok(json!({"signal":{"schema":"asterion.audio-blocks/1","sampleRate":rate,"channels":channels,"samples":samples,"gain":gain,"blocks":inputs["blocks"]},
        "sampleRate":rate,"clock":{"start":{"numerator":0,"denominator":1},"samples":samples,"rate":rate},"state":null,
        "measurement":{"method":"continuous-windowed-sinc","support":support,"oversampling":factor,"boundary":"zero-only-at-whole-output-edges",
            "before":mix_peak,"after":mix_peak*gain,"maximumRetainedStemOrMixPeak":maximum,"masterGain":gain,"referenceStems":references,
            "bufferedOriginalBytes":CACHE_BYTES*CACHE_SLOTS,"independentStandardValidation":"pending"}}))
}

fn wave(source:&mut Stream<'_>,depth:usize,gain:f64,writer:&mut TaskOutputWriter,b:&mut Budget<'_>)->Result<()>{
    let data=checked(checked(source.samples,source.channels)?,depth/8)?;let padding=data%2;
    let riff=u32::try_from(data.checked_add(padding+60).ok_or("E_LIMIT: conventional WAVE extent")?)?;
    let mut header=Vec::with_capacity(68);header.extend_from_slice(b"RIFF");header.extend_from_slice(&riff.to_le_bytes());header.extend_from_slice(b"WAVEfmt ");header.extend_from_slice(&40u32.to_le_bytes());
    header.extend_from_slice(&0xfffeu16.to_le_bytes());header.extend_from_slice(&(source.channels as u16).to_le_bytes());header.extend_from_slice(&u32::try_from(source.rate)?.to_le_bytes());
    header.extend_from_slice(&u32::try_from(checked(checked(source.rate,source.channels)?,depth/8)?)?.to_le_bytes());header.extend_from_slice(&u16::try_from(source.channels*(depth/8))?.to_le_bytes());
    header.extend_from_slice(&(depth as u16).to_le_bytes());header.extend_from_slice(&22u16.to_le_bytes());header.extend_from_slice(&(depth as u16).to_le_bytes());
    header.extend_from_slice(&crate::owned_codec::conventional_wave_mask(source.channels)?.to_le_bytes());let mut guid=blocks::FLOAT_GUID;guid[0]=1;header.extend_from_slice(&guid);
    header.extend_from_slice(b"data");header.extend_from_slice(&u32::try_from(data)?.to_le_bytes());writer.write(&header,b)?;
    reserve(CACHE_BYTES as u64,b)?;let mut buffer=Vec::with_capacity(CACHE_BYTES);
    for sample in 0..source.samples{for channel in 0..source.channels{let value=blocks::quantize(source.sample(sample,channel,b)?*gain,depth)?;
        if buffer.len()+depth/8>CACHE_BYTES{writer.write(&buffer,b)?;buffer.clear();}buffer.extend_from_slice(&value.to_le_bytes()[..depth/8]);}}
    writer.write(&buffer,b)?;if padding!=0{writer.write(&[0],b)?;}drop(buffer);b.limits.memory_bytes+=CACHE_BYTES as u64;Ok(())
}

fn flac(program:&Value,source:&mut Stream<'_>,depth:usize,gain:f64,writer:&mut TaskOutputWriter,b:&mut Budget<'_>)->Result<()>{
    use flacenc::{component::BitRepr,error::Verify,source::Fill};
    let block=size(&program["blockSize"])?;let order=size(&program["predictorOrder"])?;
    if !matches!(depth,16|24)||!(16..=65535).contains(&block)||!(1..=32).contains(&order){return Err("E_TYPE: actual streamed FLAC profile".into());}
    let scratch=checked(checked(block,source.channels)?,192)? as u64;reserve(scratch,b)?;
    let mut config=flacenc::config::Encoder::default();config.block_size=block;config.multithread=false;config.subframe_coding.qlpc.lpc_order=order;
    let config=config.into_verified().map_err(|error|format!("E_TYPE: FLAC encoder profile {error:?}"))?;
    let mut framebuf=flacenc::source::FrameBuf::with_size(source.channels,block)?;let mut context=flacenc::source::Context::new(depth,source.channels);
    let mut info=flacenc::component::StreamInfo::new(source.rate,source.channels,depth)?;info.set_block_sizes(block,block)?;
    // The unfinalized placeholder is private. A complete STREAMINFO with actual
    // frame extents, full sample clock and decoded PCM MD5 replaces it below.
    writer.write(&[0u8;42],b)?;
    for(ordinal,start)in(0..source.samples).step_by(block).enumerate(){let length=block.min(source.samples-start);
        b.charge(checked(checked(length,source.channels)?,order*order+128)? as u64,0)?;
        let mut pcm=Vec::with_capacity(length*source.channels);
        for sample in start..start+length{for channel in 0..source.channels{pcm.push(blocks::quantize(source.sample(sample,channel,b)?*gain,depth)?);}}
        framebuf.fill_interleaved(&pcm)?;context.fill_interleaved(&pcm)?;
        let frame=flacenc::encode_fixed_size_frame(&config,&framebuf,ordinal,&info)?;
        let bits=frame.count_bits();if bits.checked_add(7).is_none_or(|n|n/8>scratch as usize/4){return Err("E_RESOURCE_EXHAUSTED: single actual FLAC frame encoding".into());}
        b.charge(bits as u64+1,0)?;let mut sink=flacenc::bitsink::ByteSink::with_capacity(bits);frame.write(&mut sink)?;
        writer.write(&sink.into_inner(),b)?;info.update_frame_info(&frame);
    }
    if context.total_samples()!=source.samples{return Err("E_INTEGRITY: complete streamed FLAC PCM clock".into());}
    info.set_total_samples(source.samples);info.set_md5_digest(&context.md5_digest());
    let stream=flacenc::component::Stream::with_stream_info(info);let mut header=flacenc::bitsink::ByteSink::with_capacity(42*8);stream.write(&mut header)?;
    let header=header.into_inner();if header.len()!=42{return Err("E_INTEGRITY: exact FLAC STREAMINFO header".into());}writer.write_at(0,&header,b)?;
    drop(stream);drop(context);drop(framebuf);b.limits.memory_bytes+=scratch;Ok(())
}

pub(crate) fn encode(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    if program["schema"]!="asterion.codec/1"||program["layout"]!="audio-blocks"||program["input"]!="media"{return Err("E_TYPE: actual owned complete-stream audio codec".into());}
    let media=&inputs["media"];if media["schema"]!="asterion.audio-blocks/1"{return Err("E_TYPE: actual complete audio stream".into());}
    let mut source=Stream::read(&media["blocks"],program,binding,b)?;let depth=size(&program["bitDepth"])?;let gain=number(&media["gain"])?;
    if !matches!(depth,16|24|32)||gain<0.||gain>1.||media["sampleRate"].as_u64()!=Some(source.rate as u64)||program["sampleRate"]!=media["sampleRate"]||
        media["channels"].as_u64()!=Some(source.channels as u64)||media["samples"].as_u64()!=Some(source.samples as u64){return Err("E_SCOPE: actual complete audio export clock and gain".into());}
    let mut writer=binding.output_writer(namespace,revision,b)?;
    let(format,mime)=match program["format"].as_str(){Some("wav")=>{wave(&mut source,depth,gain,&mut writer,b)?;("wav","audio/wav")},
        Some("flac")=>{flac(program,&mut source,depth,gain,&mut writer,b)?;("flac","audio/flac")},_=>return Err("E_UNSUPPORTED: complete audio stream codec".into())};
    source.release(b);let reference=writer.finish(b)?;
    Ok(json!({"sha256":reference["sha256"],"mime":mime,"bytes":reference,"format":format}))
}

/// A generated window already has an admitted numerical representation. Keep
/// its exact f64 values in a real WAVE artifact without expanding each of its
/// eight octets into a second native JSON tree while all source stems are live.
pub(crate) fn retain_float(program:&Value,inputs:&Value,binding:&TaskReadBinding,namespace:&str,revision:&str,b:&mut Budget<'_>)->Result<Value>{
    if program["schema"]!="asterion.codec/1"||program["format"]!="wav"||program["layout"]!="NCT"||program["sampleFormat"]!="float64"||program["bitDepth"]!=64||program["input"]!="media"{
        return Err("E_TYPE: actual owned retained float64 WAVE codec".into());}
    let media=&inputs["media"];let shape=media["shape"].as_array().filter(|shape|shape.len()==3&&shape[0]==1).ok_or("E_TYPE: actual retained waveform shape")?;
    let channels=size(&shape[1])?;let samples=size(&shape[2])?;let rate=u32::try_from(size(&program["sampleRate"] )?)?;
    let values=media["values"].as_array().ok_or("E_TYPE: actual retained waveform values")?;
    if !(1..=8).contains(&channels)||samples==0||rate==0||values.len()!=checked(channels,samples)?{return Err("E_TYPE: actual retained waveform clock/layout".into());}
    let data=u32::try_from(checked(checked(channels,samples)?,8)?)?;let riff=data.checked_add(72).ok_or("E_LIMIT: retained WAVE extent")?;
    let mut header=Vec::with_capacity(80);header.extend_from_slice(b"RIFF");header.extend_from_slice(&riff.to_le_bytes());header.extend_from_slice(b"WAVEfmt ");header.extend_from_slice(&40u32.to_le_bytes());
    header.extend_from_slice(&0xfffeu16.to_le_bytes());header.extend_from_slice(&(channels as u16).to_le_bytes());header.extend_from_slice(&rate.to_le_bytes());
    header.extend_from_slice(&rate.checked_mul(u32::try_from(channels*8)?).ok_or("E_LIMIT: retained WAVE byte rate")?.to_le_bytes());header.extend_from_slice(&(channels as u16*8).to_le_bytes());
    header.extend_from_slice(&64u16.to_le_bytes());header.extend_from_slice(&22u16.to_le_bytes());header.extend_from_slice(&64u16.to_le_bytes());
    header.extend_from_slice(&crate::owned_codec::conventional_wave_mask(channels)?.to_le_bytes());header.extend_from_slice(&blocks::FLOAT_GUID);
    header.extend_from_slice(b"fact");header.extend_from_slice(&4u32.to_le_bytes());header.extend_from_slice(&u32::try_from(samples)?.to_le_bytes());header.extend_from_slice(b"data");header.extend_from_slice(&data.to_le_bytes());
    let mut writer=binding.output_writer(namespace,revision,b)?;writer.write(&header,b)?;reserve(CACHE_BYTES as u64,b)?;
    let mut buffer=Vec::with_capacity(CACHE_BYTES);
    for sample in 0..samples{b.charge(channels as u64+1,0)?;for channel in 0..channels{
        let value=number(&values[channel*samples+sample])?;buffer.extend_from_slice(&value.to_le_bytes());
        if buffer.len()==CACHE_BYTES{writer.write(&buffer,b)?;buffer.clear();}
    }}if !buffer.is_empty(){writer.write(&buffer,b)?;}drop(buffer);b.limits.memory_bytes+=CACHE_BYTES as u64;
    let reference=writer.finish(b)?;Ok(json!({"sha256":reference["sha256"],"mime":"audio/wav","bytes":reference,"format":"wav"}))
}
