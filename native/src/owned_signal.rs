//! Bounded generic signal mathematics for immutable file-owned programs.
//! This module contains no score, voice, timbre model, trained parameter or
//! source-selection policy. The invoking closure supplies actual signals,
//! clocks, coefficients, channel maps and retained continuation state.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

fn size(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: positive signal extent")?)?)}
fn number(value:&Value)->Result<f64>{value.as_f64().filter(|v|v.is_finite()).ok_or_else(||"E_TYPE: finite signal value".into())}
fn amount(count:usize,bytes:usize)->Result<u64>{Ok(u64::try_from(count.checked_mul(bytes).ok_or("E_LIMIT: signal allocation extent")?)?)}

struct Signal{channels:usize,samples:usize,values:Vec<f64>}
impl Signal{
    fn read(value:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Self>{
        let shape=value["shape"].as_array().filter(|v|v.len()==3&&v[0]==1).ok_or("E_TYPE: actual NCT signal")?;
        let channels=size(&shape[1])?;let samples=size(&shape[2])?;let count=channels.checked_mul(samples).ok_or("E_LIMIT: signal extent")?;
        if channels==0||samples==0{return Err("E_TYPE: nonempty actual signal".into());}
        let raw=value["values"].as_array().filter(|v|v.len()==count).ok_or("E_TYPE: actual signal extent")?;
        budget.reserve(amount(count,8)?)?;budget.charge(u64::try_from(count)?,cancel)?;
        let values=raw.iter().map(number).collect::<Result<Vec<_>>>()?;Ok(Self{channels,samples,values})
    }
    fn zeros(channels:usize,samples:usize,budget:&mut Budget)->Result<Self>{
        let count=channels.checked_mul(samples).ok_or("E_LIMIT: signal extent")?;budget.reserve(amount(count,8)?)?;
        Ok(Self{channels,samples,values:vec![0.;count]})
    }
    fn release(&self,budget:&mut Budget){budget.release((self.values.len()as u64)*8);}
    fn value(&self,channel:usize,sample:usize)->f64{self.values[channel*self.samples+sample]}
    fn output(&self,budget:&mut Budget)->Result<Value>{
        budget.reserve(amount(self.values.len(),std::mem::size_of::<Value>()+4)?)?;
        let values=self.values.iter().map(|value|{
            if !value.is_finite()||value.abs()>f32::MAX as f64{return Err("E_NUMERIC: finite signal output required".into());}Ok(*value as f32)
        }).collect::<Result<Vec<_>>>()?;Ok(json!({"shape":[1,self.channels,self.samples],"values":values}))
    }
}

fn resample(source:&Signal,source_rate:usize,target_rate:usize,support:usize,budget:&mut Budget,cancel:&AtomicBool)->Result<Signal>{
    if source_rate==0||target_rate==0||support==0{return Err("E_TYPE: positive sample clocks and filter support".into());}
    let count=source.samples.checked_mul(target_rate).and_then(|n|n.checked_add(source_rate-1)).ok_or("E_LIMIT: resampled extent")?/source_rate;
    let cutoff=(target_rate as f64/source_rate as f64).min(1.);
    let radius=libm::ceil(support as f64/cutoff)as usize;
    if radius>i64::MAX as usize{return Err("E_LIMIT: signal support".into());}
    let mut output=Signal::zeros(source.channels,count,budget)?;
    let taps=radius.checked_mul(2).and_then(|n|n.checked_add(1)).ok_or("E_LIMIT: signal tap extent")?;
    budget.reserve(amount(taps,8)?)?;let mut weights=vec![0.;taps];
    for frame in 0..count{
        budget.charge(u64::try_from(taps.checked_mul(source.channels+1).ok_or("E_LIMIT: resampling work")?)?,cancel)?;
        let numerator=(frame as u128)*(source_rate as u128);let whole=usize::try_from(numerator/target_rate as u128)?;
        let phase=(numerator%target_rate as u128)as f64/target_rate as f64;
        let mut total=0.;for(tap,weight)in weights.iter_mut().enumerate(){
            let offset=tap as i64-radius as i64;let distance=phase-offset as f64;
            let angle=std::f64::consts::PI*distance*cutoff;
            let sinc=if angle.abs()<1e-14{1.}else{libm::sin(angle)/angle};
            let window=if distance.abs()<radius as f64{.5+.5*libm::cos(std::f64::consts::PI*distance/radius as f64)}else{0.};
            *weight=cutoff*sinc*window;total+=*weight;
        }
        if !total.is_finite()||total.abs()<1e-15{return Err("E_NUMERIC: signal reconstruction normalization".into());}
        for channel in 0..source.channels{let mut sum=0.;for(tap,weight)in weights.iter().enumerate(){
            let index=whole as i128+tap as i128-radius as i128;
            if index>=0&&index<source.samples as i128{sum+=source.value(channel,index as usize)*weight/total;}
        }output.values[channel*count+frame]=sum;}
    }budget.release(amount(taps,8)?);Ok(output)
}

#[derive(Clone,Copy,Default)]struct Complex{real:f64,imaginary:f64}
impl Complex{
    fn multiply(self,other:Self)->Self{Self{real:self.real*other.real-self.imaginary*other.imaginary,imaginary:self.real*other.imaginary+self.imaginary*other.real}}
}
fn fft(values:&mut[Complex],inverse:bool,budget:&mut Budget,cancel:&AtomicBool)->Result<()>{
    let count=values.len();if count==0||!count.is_power_of_two(){return Err("E_TYPE: radix-two transform extent".into());}
    if count==1{return Ok(());}
    let bits=count.trailing_zeros();for index in 0..count{let reversed=index.reverse_bits()>>(usize::BITS-bits);if index<reversed{values.swap(index,reversed);}}
    let mut block=2;while block<=count{
        budget.charge(u64::try_from(count)?,cancel)?;let angle=(if inverse{std::f64::consts::TAU}else{-std::f64::consts::TAU})/block as f64;
        for start in (0..count).step_by(block){for offset in 0..block/2{
            let phase=angle*offset as f64;let weight=Complex{real:libm::cos(phase),imaginary:libm::sin(phase)};
            let left=values[start+offset];let right=values[start+offset+block/2].multiply(weight);
            values[start+offset]=Complex{real:left.real+right.real,imaginary:left.imaginary+right.imaginary};
            values[start+offset+block/2]=Complex{real:left.real-right.real,imaginary:left.imaginary-right.imaginary};
        }}if block==count{break;}block=block.checked_mul(2).ok_or("E_LIMIT: FFT extent")?;
    }
    if inverse{for value in values{value.real/=count as f64;value.imaginary/=count as f64;}}Ok(())
}

fn convolve(source:&Signal,impulse:&Signal,block:usize,budget:&mut Budget,cancel:&AtomicBool)->Result<Signal>{
    if block==0||impulse.channels!=1&&impulse.channels!=source.channels{return Err("E_TYPE: actual convolution channel map/block".into());}
    let count=source.samples.checked_add(impulse.samples).and_then(|n|n.checked_sub(1)).ok_or("E_LIMIT: actual response tail")?;
    let needed=block.checked_add(impulse.samples).and_then(|n|n.checked_sub(1)).ok_or("E_LIMIT: transform extent")?;
    let extent=needed.checked_next_power_of_two().ok_or("E_LIMIT: transform extent")?;
    budget.reserve(amount(extent,32)?)?;let mut kernel=vec![Complex::default();extent];let mut transformed=vec![Complex::default();extent];
    let mut output=Signal::zeros(source.channels,count,budget)?;
    for channel in 0..source.channels{
        kernel.fill(Complex::default());let selected=if impulse.channels==1{0}else{channel};
        for(index,value)in kernel.iter_mut().take(impulse.samples).enumerate(){value.real=impulse.value(selected,index);}fft(&mut kernel,false,budget,cancel)?;
        for start in (0..source.samples).step_by(block){
            transformed.fill(Complex::default());let length=block.min(source.samples-start);
            for(index,value)in transformed.iter_mut().take(length).enumerate(){value.real=source.value(channel,start+index);}fft(&mut transformed,false,budget,cancel)?;
            for(value,coefficient)in transformed.iter_mut().zip(&kernel){*value=value.multiply(*coefficient);}fft(&mut transformed,true,budget,cancel)?;
            for(index,value)in transformed.iter().take(length+impulse.samples-1).enumerate(){output.values[channel*count+start+index]+=value.real;}
        }
    }budget.release(amount(extent,32)?);Ok(output)
}

fn biquad(source:&Signal,coefficients:&Value,state:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<(Signal,Value)>{
    let feed=coefficients["b"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: three feed-forward coefficients")?.iter().map(number).collect::<Result<Vec<_>>>()?;
    let feedback=coefficients["a"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: three feedback coefficients")?.iter().map(number).collect::<Result<Vec<_>>>()?;
    if feedback[0]==0.{return Err("E_NUMERIC: nonzero filter normalization".into());}
    let(feed,feedback)=(feed.iter().map(|v|v/feedback[0]).collect::<Vec<_>>(),feedback.iter().map(|v|v/feedback[0]).collect::<Vec<_>>());
    // Jury conditions for strict second-order stability, including conjugate
    // poles. An unstable coefficient set is never silently clipped.
    if feedback[2].abs()>=1.||1.+feedback[1]+feedback[2]<=0.||1.-feedback[1]+feedback[2]<=0.{return Err("E_NUMERIC: unstable actual biquad".into());}
    let mut memory=vec![vec![0.;source.channels];2];
    if !state.is_null(){for row in 0..2{let values=state[row].as_array().filter(|v|v.len()==source.channels).ok_or("E_TYPE: retained filter state")?;for(channel,value)in values.iter().enumerate(){memory[row][channel]=number(value)?;}}}
    let mut output=Signal::zeros(source.channels,source.samples,budget)?;
    for channel in 0..source.channels{for frame in 0..source.samples{
        budget.charge(5,cancel)?;let value=source.value(channel,frame);let result=feed[0]*value+memory[0][channel];
        memory[0][channel]=feed[1]*value-feedback[1]*result+memory[1][channel];memory[1][channel]=feed[2]*value-feedback[2]*result;
        output.values[channel*source.samples+frame]=result;
    }}Ok((output,json!(memory)))
}

fn time(value:&Value)->Result<f64>{
    if value.is_object(){let numerator=value["numerator"].as_i64().map(|v|v as f64).or_else(||value["numerator"].as_u64().map(|v|v as f64)).ok_or("E_TYPE: native control time")?;
        let denominator=value["denominator"].as_u64().filter(|v|*v>0).ok_or("E_TYPE: native control clock")?;Ok(numerator/denominator as f64)
    }else{number(value)}
}
fn gain(points:&Value,samples:usize,rate:usize,budget:&mut Budget,cancel:&AtomicBool)->Result<Vec<f64>>{
    let points=points.as_array().filter(|p|!p.is_empty()).ok_or("E_TYPE: actual gain field")?;
    let controls=points.iter().map(|p|Ok((time(&p["time"])?*rate as f64,number(&p["gain"])?))).collect::<Result<Vec<_>>>()?;
    if controls.iter().any(|(t,g)|*t<0.||*g<0.)||controls.windows(2).any(|p|p[0].0>=p[1].0){return Err("E_TYPE: monotone nonnegative gain controls".into());}
    budget.reserve(amount(samples,8)?)?;let mut values=Vec::with_capacity(samples);let mut cursor=0;
    for sample in 0..samples{
        budget.charge(1,cancel)?;let position=sample as f64;
        while cursor+1<controls.len()&&controls[cursor+1].0<=position{cursor+=1;}
        let value=if cursor+1==controls.len()||position<=controls[0].0{controls[cursor].1}else{
            let phase=(position-controls[cursor].0)/(controls[cursor+1].0-controls[cursor].0);controls[cursor].1*(1.-phase)+controls[cursor+1].1*phase
        };values.push(value);
    }Ok(values)
}

fn mix(inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Signal>{
    let samples=size(&inputs["samples"])?;let rate=size(&inputs["sampleRate"])?;let channels=size(&inputs["channels"])?;
    if samples==0||rate==0||channels==0{return Err("E_TYPE: actual mixed signal clock".into());}
    let mut output=Signal::zeros(channels,samples,budget)?;
    for stem in inputs["stems"].as_array().filter(|s|!s.is_empty()).ok_or("E_TYPE: actual component stems")?{
        let source=Signal::read(&stem["signal"],budget,cancel)?;let start=size(&stem["startSample"])?;
        if start.checked_add(source.samples).is_none_or(|stop|stop>samples){return Err("E_TYPE: stem tail outside exact mix clock".into());}
        let matrix=stem["matrix"].as_array().filter(|v|v.len()==channels).ok_or("E_TYPE: explicit output channel matrix")?;
        let mut channel_matrix=Vec::new();for row in matrix{
            let values=row.as_array().filter(|v|v.len()==source.channels).ok_or("E_TYPE: source channel matrix")?;
            channel_matrix.push(values.iter().map(number).collect::<Result<Vec<_>>>()?);
        }
        let envelope=gain(&stem["gain"],source.samples,rate,budget,cancel)?;
        for channel in 0..channels{for frame in 0..source.samples{
            budget.charge(u64::try_from(source.channels)?,cancel)?;
            let sum=(0..source.channels).map(|from|source.value(from,frame)*channel_matrix[channel][from]).sum::<f64>();
            output.values[channel*samples+start+frame]+=sum*envelope[frame];
        }}budget.release(amount(envelope.len(),8)?);source.release(budget);
    }Ok(output)
}

pub fn execute(program:&Value,inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    if program["schema"]!="asterion.signal/1"||program["numericPolicy"]!="strict-reference-v1"{return Err("E_TYPE: owned numerical signal program".into());}
    let operation=program["operation"].as_str().ok_or("E_TYPE: actual signal operator")?;
    let rate=size(&inputs["sampleRate"])?;if rate==0{return Err("E_TYPE: positive native signal sample rate".into());}
    let mut state=Value::Null;let mut measurement=Value::Null;
    let output=if operation=="mix"{mix(inputs,budget,cancel)?}else{
        let source=Signal::read(&inputs["signal"],budget,cancel)?;
        let output=match operation{
            "resample"=>resample(&source,size(&inputs["sourceRate"] )?,rate,size(&program["support"] )?,budget,cancel)?,
            "convolve"=>{let impulse=Signal::read(&inputs["impulse"],budget,cancel)?;let output=convolve(&source,&impulse,size(&program["block"] )?,budget,cancel)?;impulse.release(budget);output},
            "biquad"=>{let(output,memory)=biquad(&source,&inputs["coefficients"],&inputs["state"],budget,cancel)?;state=memory;output},
            "gain"=>{let gain=number(&inputs["gain"])?;let mut output=Signal::zeros(source.channels,source.samples,budget)?;
                for(value,original)in output.values.iter_mut().zip(&source.values){*value=*original*gain;}output},
            "master-gain"=>{
                let factor=size(&program["oversampling"])?;if factor<2{return Err("E_TYPE: declared true-peak oversampling".into());}
                let support=size(&program["support"])?;let high=resample(&source,rate,rate.checked_mul(factor).ok_or("E_LIMIT: oversampled clock")?,support,budget,cancel)?;
                let mut peak=high.values.iter().map(|v|v.abs()).fold(0.,f64::max);let mix_peak=peak;high.release(budget);
                if let Some(references)=inputs["references"].as_array(){for reference in references{
                    let reference=Signal::read(reference,budget,cancel)?;
                    let high=resample(&reference,rate,rate.checked_mul(factor).ok_or("E_LIMIT: oversampled clock")?,support,budget,cancel)?;
                    peak=high.values.iter().map(|v|v.abs()).fold(peak,f64::max);high.release(budget);reference.release(budget);
                }}
                let ceiling=number(&inputs["ceiling"])?;if ceiling<=0.||ceiling>1.{return Err("E_TYPE: native mastered ceiling".into());}
                let gain=if peak>ceiling{ceiling/peak}else{1.};let mut output=Signal::zeros(source.channels,source.samples,budget)?;
                for(value,original)in output.values.iter_mut().zip(&source.values){*value=*original*gain;}
                measurement=json!({"method":"windowed-sinc","support":support,"oversampling":factor,"boundary":"zero","before":mix_peak,"after":mix_peak*gain,"maximumRetainedStemOrMixPeak":peak,
                    "masterGain":gain,"independentStandardValidation":"pending"});output
            },
            _=>return Err("E_UNSUPPORTED: declared generic signal operator".into()),
        };source.release(budget);output
    };
    let value=output.output(budget)?;Ok(json!({"signal":value,"sampleRate":rate,"clock":{"start":{"numerator":0,"denominator":1},"samples":output.samples,"rate":rate},
        "state":state,"measurement":measurement}))
}
