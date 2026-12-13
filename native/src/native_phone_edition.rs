//! Complete deliverables from single-operation production interfaces. The
//! host supplies independently frozen references. No producer summary is
//! substituted for the reopened GLB/WAV, or for an acoustic observation.
use super::*;
use sha2::{Digest as _,Sha256};

impl NativeSession{
    pub(crate) fn phone_edition(&self,profile:&str,resolver:&str,b:&mut Budget<'_>)->Result<()>{
        let role=match profile{"E03"=>"produce/geometry","E06"=>"produce/voice",
            _=>return Err("E_SCOPE: complete production observer unavailable".into())};
        let m=&self.source.reader.manifest().manifest;
        if m.exports.keys().filter(|name|name.starts_with("produce/")).map(String::as_str).collect::<Vec<_>>()!=[role]{
            return Err("E_SCOPE: additional production exports require independent coverage".into())
        }
        let root=m.exports.get("asterion.profile").ok_or("E_INCOMPLETE: signed root")?.object.to_string();
        let record=self.source.record("objects",&root,b)?.ok_or("E_INCOMPLETE: production declaration")?;
        let p=&record["payload"];
        let acquisition=&p["data"]["initialOwnedAcquisition"];
        if acquisition["profile"]!=profile||acquisition["requestResolver"]["checkpointSha256"]!=resolver{
            return Err("E_STALE: embedded interpreter does not match the authorized closure".into())
        }
        let interface=&array(&p["content"]["executable.production"],1)?[0];
        let object=self.source.record("objects",interface.as_str().ok_or("E_TYPE: interface")?,b)?.ok_or("E_INCOMPLETE: production interface")?;
        let actions=&object["payload"]["actions"];
        if actions.as_object().is_none_or(|a|a.len()!=1)||actions["produce"]["operation"]!=role||
            object["payload"]["mechanism"]!=m.exports[role].object.to_string(){
            return Err("E_SCOPE: unsupported or additional production actions".into())
        }
        Ok(())
    }
}
pub(super) fn observe(profile:u8,result:&Value,case:&Value,target:&Value,errors:&mut Value,b:&mut Budget<'_>,c:&AtomicBool)->Result<()>{
    let artifact=&array(&result["artifacts"],1)?[0];
    let payload=&result["objects"][1]["payload"];
    let mut numeric=crate::owned_inference::Budget::new(b.limits.memory_bytes/2,b.limits.work.saturating_sub(b.work));
    let bytes=crate::owned_codec::checked_source_bytes(artifact,&mut numeric,c);
    b.record_observed(numeric.work,0,false)?;
    let bytes=bytes?;
    b.charge(bytes.len()as u64*8,0)?;
    if artifact["sha256"]!=format!("{:x}",Sha256::digest(&bytes)){
        return Err("E_INTEGRITY: finished artifact digest".into())
    }
    if profile==6&&artifact["mime"]=="audio/wav"{
        if let Some(samples)=errors.get("exportedSamples"){
            if samples!=&payload["timeline"]["end"]||errors["clippedFraction"].as_f64().is_none(){
                return Err("E_INTEGRITY: decoded vocal sample count and observed timeline".into())
            }
        }else{
        let mut reader=hound::WavReader::new(std::io::Cursor::new(bytes))?;
        let spec=reader.spec();
        let audio=&payload["audio"];
        let n=payload["timeline"]["end"].as_u64().ok_or("E_SHAPE: vocal timeline")?;
        let stride=usize::try_from(audio["shape"][2].as_u64().ok_or("E_SHAPE: sample stride")?)?;
        if spec.sample_format!=hound::SampleFormat::Int||spec.channels!=2||spec.sample_rate!=8000||
            !matches!(spec.bits_per_sample,16|24|32)||u64::from(reader.duration())!=n||n>stride as u64{
            return Err("E_INTEGRITY: delivered vocal clock".into())
        }
        let scale=(1u64<<(spec.bits_per_sample-1))as f64;
        let mut count=0u64;let mut saturated=0u64;
        for (i,sample) in reader.samples::<i32>().enumerate(){
            if i%1024==0{b.charge(1024*48,0)?;}
            let value=number(&audio["values"][(i%2)*stride+i/2])?;
            let code=f64::from(sample?);
            if !(-1.0..=1.0).contains(&value)||(code-value*scale).abs()>1.0{
                return Err("E_INTEGRITY: measured signal differs from exported samples".into())
            }
            if code.abs()>=scale-1.{saturated+=1;}
            count+=1;
        }
        if count!=2*n{return Err("E_INCOMPLETE: exported stereo waveform".into())}
        errors["clippedFraction"]=json!(saturated as f64/count as f64);
        }
        let segments=array(&payload["timeline"]["segments"],observation_capacity(b,128)?)?;
        let phones=array(target,observation_capacity(b,128)?)?;
        let mut mismatches=segments.len().abs_diff(phones.len());
        for (segment,phone) in segments.iter().zip(phones){
            b.charge(32,0)?;
            if segment["phone"]!=*phone{mismatches+=1;}
        }
        if case["brief"]!=payload["instruction"]{return Err("E_INTEGRITY: changed utterance".into())}
        errors["phoneSequenceErrors"]=json!(mismatches);
    }else if profile==3&&artifact["mime"]=="model/gltf-binary"{
        drop(bytes);
        let mut numeric=crate::owned_inference::Budget::new(b.limits.memory_bytes/2,b.limits.work.saturating_sub(b.work));
        let asset=crate::owned_codec::decode(&json!({"schema":"asterion.codec/1","format":"glb"}),artifact,&mut numeric,c);
        b.record_observed(numeric.work,0,false)?;
        let asset=asset?;
        let part=&array(&asset["parts"],1)?[0];
        let limit=observation_capacity(b,512)?;
        let palette=array(&array(&asset["skins"],1)?[0]["joints"],limit)?.len();
        let mesh=&payload["asset"];
        let input=array(&mesh["vertices"],limit)?;
        let vertices=array(&part["vertices"],limit)?;
        let faces=array(&mesh["faces"],limit)?;
        let index=array(&part["indices"],limit.saturating_mul(3))?;
        if input.len()!=vertices.len()||part["mode"]!="Triangles"||index.len()!=3*faces.len()||!part["material"].is_number()||
            !asset["images"].as_array().is_some_and(|v|!v.is_empty()&&v.iter().all(|i|i["state"]=="materialized")){
            return Err("E_INCOMPLETE: mesh, material or texture export".into())
        }
        let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];let mut centre=[0.;3];
        let mut distortion=0f64;let mut collapsed=0usize;
        for (i,vertex) in vertices.iter().enumerate(){
            b.charge(512,0)?;
            for k in 0..3{
                let x=number(&vertex[k])?;
                if (x-number(&input[i][k])?).abs()>1e-5*(1.+x.abs()){return Err("E_INTEGRITY: exported vertex moved".into())}
                lo[k]=lo[k].min(x);hi[k]=hi[k].max(x);centre[k]+=x/vertices.len()as f64;
            }
            let mut weight=0.;
            for k in 0..4{
                let value=number(&part["weights"][i][k])?;
                if !(0.0..=1.).contains(&value)||part["joints"][i][k].as_u64().is_none_or(|j|j>=palette as u64){
                    return Err("E_SHAPE: invalid exported joint influence".into())
                }
                weight+=value;
            }
            if (weight-1.).abs()>0.001{return Err("E_SHAPE: unnormalized exported joint weights".into())}
        }
        let scale=(0..3).map(|i|hi[i]-lo[i]).fold(0.,f64::max);
        if scale<=1e-12{return Err("E_SHAPE: collapsed export".into())}
        let mut area=0.;
        for (i,face) in faces.iter().enumerate(){
            b.charge(512,0)?;
            let mut points=[[0.;5];3];
            for j in 0..3{
                let id=usize::try_from(index[3*i+j].as_u64().ok_or("E_TYPE: GLB index")?)?;
                if id>=vertices.len()||face[j]!=id{return Err("E_INTEGRITY: exported mesh connectivity".into())}
                for k in 0..3{points[j][k]=number(&vertices[id][k])?/scale;}
                for k in 0..2{points[j][3+k]=number(&part["uv"][id][k])?;}
            }
            let x=points;
            let d=|k:usize,j:usize|x[j][k]-x[0][k];
            let det=|k:usize,l:usize|d(k,1)*d(l,2)-d(k,2)*d(l,1);
            let xyz=libm::sqrt(det(0,1).powi(2)+det(1,2).powi(2)+det(2,0).powi(2));
            let uv=det(3,4).abs();
            if xyz<=1e-10||uv<=1e-10{collapsed+=1;}
            area+=xyz/2.;
            distortion=distortion.max((uv-xyz).abs()/(uv+xyz).max(1e-12));
        }
        let mut offset=0.;
        for i in 0..3{offset+=((centre[i]-lo[i])/scale-number(&target[3+i])?).abs()/3.;}
        errors["exportCentroid"]=json!(offset);
        errors["exportArea"]=json!((area-number(&target[6])?).abs());
        errors["collapsedUV"]=json!(collapsed);
        errors["areaDistortion"]=json!(distortion);
    }else{return Err("E_SCOPE: unmatched finished production form".into())}
    errors["verifiedExport"]=json!(1);
    Ok(())
}
