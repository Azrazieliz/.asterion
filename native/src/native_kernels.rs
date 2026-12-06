//! Generic checked kernels over the invoking file's immutable program graph.
//! Domain topology, contracts, adapters, codecs and all learned parameters
//! remain native objects/chunks owned by that file.
use crate::{native_session::PackageSnapshot,neutral::{ChunkRead,ChunkKind,identity::Digest},
    operative::{self,Budget,Snapshot},owned_inference::{self,Tensor,ParameterSource},Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,str::FromStr,sync::atomic::{AtomicBool,Ordering}};
use sha2::{Digest as HashDigest,Sha256};
use std::cell::RefCell;

fn shape(value:&Value)->Result<Vec<usize>>{
    value.as_array().ok_or("E_TYPE: tensor shape")?.iter().map(|n|Ok(usize::try_from(n.as_u64().ok_or("E_TYPE: tensor axis")?)?)).collect()
}
fn tensor(value:&Value)->Result<Tensor>{
    let dimensions=shape(&value["shape"])?;
    let values=value["values"].as_array().ok_or("E_TYPE: tensor values")?.iter()
        .map(|x|x.as_f64().filter(|x|x.is_finite()&&x.abs()<=f32::MAX as f64).map(|x|x as f32).ok_or_else(||"E_TYPE: finite f32 tensor value".into()))
        .collect::<Result<Vec<_>>>()?;
    Tensor::new(dimensions,values)
}
struct NativeParameters<'a>{source:&'a PackageSnapshot}
impl ParameterSource for NativeParameters<'_>{
    fn load(&self,_name:&str,descriptor:&Value,budget:&mut owned_inference::Budget,cancelled:&AtomicBool)->Result<Tensor>{
        if cancelled.load(Ordering::Acquire){return Err("E_CANCELLED: parameter materialization".into());}
        if !matches!(descriptor["dtype"].as_str(),Some("float32"|"f32"|"<f4")){return Err("E_TYPE: parameter dtype".into());}
        let dimensions=shape(&descriptor["shape"])?;
        let extent=dimensions.iter().try_fold(1usize,|a,n|a.checked_mul(*n).ok_or("E_LIMIT: parameter extent"))?;
        let bytes=extent.checked_mul(4).ok_or("E_LIMIT: parameter bytes")?;
        if bytes as u64>budget.max_bytes||descriptor["bytes"].as_u64()!=Some(bytes as u64){return Err("E_RESOURCE_EXHAUSTED: parameter allocation".into());}
        let mut values=Vec::with_capacity(extent);let mut hash=Sha256::new();let mut carry=Vec::new();let mut total=0usize;
        for reference in descriptor["chunks"].as_array().ok_or("E_INCOMPLETE: actual native parameter chunks")?{
            if cancelled.load(Ordering::Acquire){return Err("E_CANCELLED: parameter read".into());}
            let scratch=reference["bytes"].as_u64().ok_or("E_TYPE: parameter chunk extent")?.checked_mul(2).ok_or("E_LIMIT: parameter scratch")?;
            let peak=budget.live_bytes.checked_add(scratch).filter(|n|*n<=budget.max_bytes).ok_or("E_RESOURCE_EXHAUSTED: parameter decode scratch")?;
            budget.peak_bytes=budget.peak_bytes.max(peak);
            let chunk=self.source.reader.get(Digest::from_str(operative::field(reference,"chunk")?)?)?;
            if chunk.kind!=ChunkKind::NATIVE||reference["kind"].as_u64()!=Some(u64::from(chunk.kind.0))||reference["bytes"].as_u64()!=Some(chunk.bytes.len() as u64){return Err("E_INTEGRITY: parameter native reference".into());}
            total=total.checked_add(chunk.bytes.len()).filter(|n|*n<=bytes).ok_or("E_INTEGRITY: parameter overrun")?;
            hash.update(&chunk.bytes);carry.extend_from_slice(&chunk.bytes);
            let complete=carry.len()/4*4;
            for value in carry[..complete].chunks_exact(4){values.push(f32::from_le_bytes(value.try_into()?));}
            carry.drain(..complete);
            budget.work=budget.work.checked_add(chunk.bytes.len() as u64).filter(|n|*n<=budget.max_work).ok_or("E_RESOURCE_EXHAUSTED: parameter read work")?;
        }
        if !carry.is_empty()||total!=bytes||format!("{:x}",hash.finalize())!=operative::field(descriptor,"sha256")?{
            return Err("E_INTEGRITY: parameter extent/hash".into());
        }
        Tensor::new(dimensions,values)
    }
}
pub fn request(q:&Value,source:&PackageSnapshot,mechanism_id:&str,budget:&mut Budget<'_>)->Result<Value>{
    budget.check()?;
    let mechanism=source.record("mechanisms",mechanism_id,budget)?.ok_or("E_INCOMPLETE: invoking mechanism")?;
    let body=mechanism.get("payload").ok_or("E_TYPE: mechanism payload")?;
    let program_id=operative::field(body,"program")?;
    if q["program"]!=program_id{return Err("E_PERMISSION: substitution of owned program".into());}
    let record=source.record("objects",program_id,budget)?.ok_or("E_INCOMPLETE: owned native program")?;
    let program=record.get("payload").ok_or("E_TYPE: owned program payload")?;
    let remaining=budget.limits.work.saturating_sub(budget.work);
    let mut numeric=owned_inference::Budget::new(budget.limits.memory_bytes,remaining);
    let parameters=NativeParameters{source};
    let cancelled=budget.cancellation();
    if q["kernel"]=="signal.program"{
        let value=crate::owned_signal::execute(program,&q["inputs"],&mut numeric,cancelled)?;
        budget.charge(numeric.work,0)?;budget.output(&value)?;return Ok(value);
    }
    if matches!(q["kernel"].as_str(),Some("sequence.decode"|"sequence.encode")){
        let value=if q["kernel"]=="sequence.decode"{crate::owned_decode::decode(program,&q["inputs"],&parameters,&mut numeric,cancelled)?}
            else{crate::owned_decode::encode(program,&q["inputs"],&parameters,&mut numeric,cancelled)?};
        budget.charge(numeric.work,0)?;budget.output(&value)?;return Ok(value);
    }
    if matches!(q["kernel"].as_str(),Some("media.encode"|"media.decode")){
        if q["kernel"]=="media.encode"&&program["layout"]=="native-illustration"{
            if program["format"]!="png"{return Err("E_UNSUPPORTED: native illustration export format".into());}
            let port=program["input"].as_str().unwrap_or("illustration");let native=&q["inputs"][port];
            let extent=program.get("extent").filter(|v|!v.is_null()).map(|v|serde_json::from_value::<[u32;2]>(v.clone())).transpose()?;
            let mut read_limits=budget.limits.clone();read_limits.work=remaining/3;read_limits.read_bytes=read_limits.read_bytes.saturating_sub(budget.read_bytes);
            let reads=RefCell::new(Budget::new(read_limits,cancelled));
            let read=|id:&str,maximum:usize,c:&AtomicBool|->Result<Vec<u8>>{
                if c.load(Ordering::Acquire){return Err("E_CANCELLED: illustration input".into());}
                let mut reads=reads.borrow_mut();
                let record=source.record("objects",id,&mut reads)?.ok_or("E_UNAVAILABLE: owned illustration layer")?;
                let resource=&record["payload"];let size=resource["size"].as_u64().ok_or("E_TYPE: layer byte size")?;
                if size>maximum as u64/2{return Err("E_RESOURCE_EXHAUSTED: illustration layer bytes and decode scratch".into());}
                let mut bytes=Vec::with_capacity(usize::try_from(size)?);
                for item in resource["chunks"].as_array().ok_or("E_TYPE: layer chunk map")?{
                    reads.check()?;let reference=crate::neutral::closure::ChunkRef::from_value(&crate::native_session::native_value(item.get("reference").unwrap_or(item))?)?;
                    let offset=item["offset"].as_u64().unwrap_or(0);let length=item["length"].as_u64().unwrap_or(reference.raw_bytes);
                    if bytes.len() as u64+length>size{return Err("E_INTEGRITY: layer extent".into());}
                    if reference.raw_bytes.checked_mul(2).and_then(|n|n.checked_add(size)).is_none_or(|n|n>maximum as u64){return Err("E_RESOURCE_EXHAUSTED: illustration chunk scratch".into());}
                    reads.charge(reference.raw_bytes,reference.raw_bytes)?;
                    bytes.extend(source.reader.slice(reference,offset,offset.checked_add(length).ok_or("E_RANGE: layer slice")?)?);
                }
                if bytes.len() as u64!=size{return Err("E_INTEGRITY: layer coverage".into());}Ok(bytes)
            };
            let image_size=crate::native_program::value_bytes(native,budget.limits.memory_bytes,0)?;
            let available=budget.limits.memory_bytes.checked_sub(image_size).ok_or("E_RESOURCE_EXHAUSTED: illustration source state")?;
            let(image,work,_peak)=crate::neutral_view::rasterize_illustration_bounded(native,extent,&read,cancelled,available,remaining/3)?;
            let read_receipt=reads.borrow();budget.charge(read_receipt.work,read_receipt.read_bytes)?;drop(read_receipt);
            budget.charge(work,0)?;
            let mut bytes=Vec::new();
            use image::ImageEncoder;
            struct Output<'a>{bytes:&'a mut Vec<u8>,maximum:usize,cancel:&'a AtomicBool}
            impl std::io::Write for Output<'_>{
                fn write(&mut self,chunk:&[u8])->std::io::Result<usize>{
                    if self.cancel.load(Ordering::Acquire){return Err(std::io::Error::other("E_CANCELLED: raster encoding"));}
                    if self.bytes.len().checked_add(chunk.len()).is_none_or(|length|length>self.maximum){return Err(std::io::Error::other("E_RESOURCE_EXHAUSTED: raster encoded output"));}
                    self.bytes.extend_from_slice(chunk);Ok(chunk.len())
                }
                fn flush(&mut self)->std::io::Result<()>{Ok(())}
            }
            let pixels=image.as_raw().len() as u64;let maximum=available.checked_sub(pixels.checked_mul(3).ok_or("E_LIMIT: PNG encoder scratch")?).ok_or("E_RESOURCE_EXHAUSTED: PNG encoder buffers")?;
            budget.charge(pixels.saturating_mul(8),0)?;
            image::codecs::png::PngEncoder::new(Output{bytes:&mut bytes,maximum:usize::try_from(maximum/64)?,cancel:cancelled})
                .write_image(image.as_raw(),image.width(),image.height(),image::ExtendedColorType::Rgba8)?;
            let value=json!({"sha256":format!("{:x}",Sha256::digest(&bytes)),"mime":"image/png","bytes":{"nativeBytes":bytes},"width":image.width(),"height":image.height()});
            budget.output(&value)?;return Ok(value);
        }
        let value=if q["kernel"]=="media.encode"{crate::owned_codec::encode(program,&q["inputs"],&mut numeric,cancelled)?}
            else{crate::owned_codec::decode(program,&q["inputs"],&mut numeric,cancelled)?};
        budget.charge(numeric.work,0)?;budget.output(&value)?;return Ok(value);
    }
    let input=if q["inputs"]["tensors"].is_object(){&q["inputs"]["tensors"]}else{&q["inputs"]};
    let input=input.as_object().ok_or("E_TYPE: native tensor inputs")?;
    let inputs=input.iter().map(|(k,v)|Ok((k.clone(),tensor(v)?))).collect::<Result<BTreeMap<_,_>>>()?;
    let input_bytes=inputs.values().try_fold(0u64,|sum,t|sum.checked_add(t.bytes()?).ok_or_else(||"E_LIMIT: tensor input bytes".into()))?;
    if input_bytes>budget.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: tensor input memory".into());}
    let result=match operative::field(q,"kernel")?{
        "tensor.program"=>owned_inference::execute(program,&inputs,&parameters,&mut numeric,cancelled)?,
        "tensor.flow"=>{
            // The field's topology and names are bound in the owned object.
            // Heun is a generic numeric integrator, not a domain generator.
            let field=program.get("field").ok_or("E_TYPE: owned flow field")?;
            let plan=&program["integration"];
            let state_name=operative::field(plan,"state")?;let time_name=operative::field(plan,"time")?;
            let velocity_name=operative::field(plan,"velocity")?;
            let state=inputs.get(state_name).ok_or("E_TYPE: initial native state")?.clone();
            let steps=usize::try_from(q["inputs"]["controls"]["steps"].as_u64().or_else(||plan["steps"].as_u64()).ok_or("E_TYPE: integration steps")?)?;
            if steps==0||steps as u64>plan["maximumSteps"].as_u64().ok_or("E_TYPE: integration limit")?{return Err("E_RESOURCE_EXHAUSTED: integration steps".into());}
            let time_shape=shape(&plan["timeShape"])?;let time_extent=time_shape.iter().try_fold(1usize,|a,n|a.checked_mul(*n).ok_or("E_LIMIT: time extent"))?;
            let output=owned_inference::integrate(state,steps,&mut numeric,cancelled,|state,time,b|{
                let mut arguments=inputs.clone();arguments.insert(state_name.into(),state.clone());
                arguments.insert(time_name.into(),Tensor::new(time_shape.clone(),vec![time as f32;time_extent])?);
                owned_inference::execute(field,&arguments,&parameters,b,cancelled)?.remove(velocity_name).ok_or_else(||"E_TYPE: field velocity output".into())
            })?;
            BTreeMap::from([(operative::field(plan,"output")?.to_owned(),output)])
        }
        _=>return Err("E_UNSUPPORTED: generic native kernel".into()),
    };
    budget.charge(numeric.work,0)?;
    let outputs=result.into_iter().map(|(name,t)|(name,json!({"shape":t.shape,"values":t.values}))).collect::<serde_json::Map<_,_>>();
    let value=json!({"outputs":outputs,"program":program_id,"namespace":source.namespace(),"revision":source.revision(),
        "numericPolicy":program.get("numerical_policy").or_else(||program.get("numericalPolicy")),"work":numeric.work,"peakBytes":numeric.peak_bytes});
    budget.output(&value)?;Ok(value)
}
