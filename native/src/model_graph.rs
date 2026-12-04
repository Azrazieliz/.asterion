//! Canonical typed model objects and bounded reference execution. Numerical
//! engines may consume the portable resource spans without an external runtime
//! becoming a dependency of the document reader. No implicit device transfer.
use crate::{canonical,executor::Environment,persistence::{hash,ident},session::{string,Session},Package,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::{AtomicBool,Ordering}};
const BACKEND:&str="tensor-graph/reference-cpu-v1";
const EXEC_ELEMENTS:usize=4_000_000;
const EXEC_BYTES:usize=64<<20;
const WORK:u64=100_000_000;
fn check(c:&AtomicBool)->Result<()>{
    if c.load(Ordering::Relaxed){Err("E_CANCELLED".into())}else{Ok(())}
}
fn shape(v:&Value)->Result<Vec<u64>>{
    let a=v.as_array().filter(|a|a.len()<=16).ok_or("E_MODEL: tensor rank")?;
    a.iter().map(|n|n.as_u64().filter(|n|(1..=9_007_199_254_740_991).contains(n)).ok_or_else(||"E_MODEL: tensor dimension".into())).collect()
}
fn count(s:&[u64])->Result<u64>{s.iter().try_fold(1u64,|a,n|a.checked_mul(*n).filter(|n|*n<=9_007_199_254_740_991).ok_or_else(||"E_LIMIT: tensor extent".into()))}
fn numeric(v:&Value,k:&str)->Result<u64>{v[k].as_u64().ok_or_else(||format!("E_MODEL: {k}").into())}
fn dtype_bits(d:&str)->Result<u64>{match d{
    "f32le"=>Ok(32),"f16le"|"bf16le"=>Ok(16),"i8"|"u8"=>Ok(8),"i4"|"u4"=>Ok(4),
    _=>Err("E_CAPABILITY: tensor encoding".into())
}}
fn quant(d:&str,v:&Value)->Result<Option<(f64,i32)>>{
    if !matches!(d,"i8"|"u8"|"i4"|"u4"){
        if v.get("quantization").is_some(){return Err("E_MODEL: float quantization metadata".into());}return Ok(None);
    }
    let q=&v["quantization"];
    if q["scheme"]!="affine-per-tensor"{return Err("E_CAPABILITY: quantization scheme".into());}
    let num=numeric(q,"numerator")?;let den=numeric(q,"denominator")?;
    let z=q["zeroPoint"].as_i64().ok_or("E_MODEL: zero point")?;
    let (lo,hi)=match d{"i8"=>(-128,127),"u8"=>(0,255),"i4"=>(-8,7),_=>(0,15)};
    if num==0||den==0||num>9_007_199_254_740_991||den>9_007_199_254_740_991||z<lo||z>hi{return Err("E_MODEL: quantization range".into());}
    Ok(Some((num as f64/den as f64,z as i32)))
}
struct Tensor<'a>{
    package:&'a Package,revision:String,address:String,resource:String,
    dims:Vec<u64>,dtype:String,offset:u64,bytes:u64,n:u64,digest:String,quant:Option<(f64,i32)>,quantization:Option<Value>
}
impl<'a> Tensor<'a>{
    fn open(env:&Environment<'a>,caller:&str,address:&str)->Result<Self>{
        let o=env.resolve(caller,address)?;
        if o["type"]!="model:tensor"||o["value"]["version"]!=1{return Err("E_MODEL: tensor descriptor".into());}
        let (owner,_)=address.split_once('/').ok_or("E_SCOPE")?;
        let (package,revision,m)=env.snapshot(owner)?;
        let v=&o["value"];let dims=shape(&v["shape"])?;let n=count(&dims)?;
        let dtype=string(v,"dtype")?.to_owned();let bits=dtype_bits(&dtype)?;
        let bytes=n.checked_mul(bits).ok_or("E_LIMIT: tensor bits")?.div_ceil(8);
        let offset=v.get("offset").map_or(Some(0),Value::as_u64).ok_or("E_MODEL: offset")?;
        let resource=string(v,"resource")?.to_owned();
        if !ident(&resource)||offset.checked_add(bytes).is_none_or(|end|end>m["resources"][&resource]["size"].as_u64().unwrap_or(0)){
            return Err("E_MODEL: tensor resource extent".into());
        }
        if !crate::schema::digest(&v["sha256"]){return Err("E_MODEL: tensor content digest".into());}
        if bits>=8&&offset%(bits/8)!=0{return Err("E_MODEL: unaligned tensor offset".into());}
        Ok(Self{package,revision:revision.to_owned(),address:address.to_owned(),resource,dims,dtype,offset,bytes,n,
            digest:string(v,"sha256")?.to_owned(),quant:quant(string(v,"dtype")?,v)?,quantization:v.get("quantization").cloned()})
    }
    fn describe(&self)->Value{
        json!({"address":self.address,"revision":self.revision,"resource":self.resource,"shape":self.dims,
            "dtype":self.dtype,"elements":self.n,"offset":self.offset,"byteLength":self.bytes,"sha256":self.digest,
            "storage":"verified immutable resource ranges","device":"cpu","layout":"row-major","quantization":self.quantization,
            "wholeTensorDigestVerified":false})
    }
    fn span(&self,start:u64,end:u64)->Result<Vec<u8>>{
        if start>end||end>self.bytes||end-start>4<<20{return Err("E_RANGE: tensor bytes".into());}
        let mut b=Vec::with_capacity((end-start)as usize);
        self.package.range(&self.revision,&self.resource,self.offset+start,self.offset+end,&mut b)?;
        if b.len()as u64!=end-start{return Err("E_INTEGRITY: tensor extent".into());}Ok(b)
    }
    fn verify(&self,c:&AtomicBool)->Result<()>{
        let mut at=0;let mut h=Sha256::new();
        while at<self.bytes{check(c)?;let end=(at+(1<<20)).min(self.bytes);h.update(self.span(at,end)?);at=end;}
        if format!("{:x}",h.finalize())!=self.digest{return Err("E_INTEGRITY: tensor digest".into());}Ok(())
    }
    fn load(&self,c:&AtomicBool)->Result<Vec<f32>>{
        if self.n>EXEC_ELEMENTS as u64{return Err("E_LIMIT: reference tensor execution".into());}
        let mut out=Vec::with_capacity(self.n as usize);
        let mut h=Sha256::new();let mut offset=0;
        while offset<self.bytes{
            check(c)?;let end=(offset+(1<<20)).min(self.bytes);let raw=self.span(offset,end)?;h.update(&raw);
            match self.dtype.as_str(){
                "f32le"=>for b in raw.chunks_exact(4){out.push(f32::from_le_bytes(b.try_into()?));},
                "f16le"=>for b in raw.chunks_exact(2){out.push(half(u16::from_le_bytes(b.try_into()?)));},
                "bf16le"=>for b in raw.chunks_exact(2){out.push(f32::from_bits(u32::from(u16::from_le_bytes(b.try_into()?))<<16));},
                "i8"|"u8"|"i4"|"u4"=>{
                    let (scale,zero)=self.quant.ok_or("E_MODEL: quantization")?;
                    for b in raw{
                        let signed=self.dtype.starts_with('i');
                        if self.dtype.ends_with('4'){
                            for v in [b&15,b>>4]{
                                if out.len()==self.n as usize{break;}
                                let x=if signed&&v>=8{i32::from(v)-16}else{i32::from(v)};
                                out.push(((x-zero)as f64*scale)as f32);
                            }
                        }else{
                            let x=if signed{i32::from(b as i8)}else{i32::from(b)};out.push(((x-zero)as f64*scale)as f32);
                        }
                    }
                }
                _=>return Err("E_CAPABILITY: dtype".into()),
            }
            if out.len()>self.n as usize{return Err("E_INTEGRITY: tensor decode".into());}
            offset=end;
        }
        if out.len()!=self.n as usize||format!("{:x}",h.finalize())!=self.digest{return Err("E_INTEGRITY: tensor digest or count".into());}
        if out.iter().any(|n|!n.is_finite()){return Err("E_MODEL: nonfinite tensor".into());}
        Ok(out)
    }
}
fn half(b:u16)->f32{
    let sign=(u32::from(b&0x8000))<<16;let exponent=(b>>10)&31;let fraction=u32::from(b&1023);
    if exponent==0{
        if fraction==0{f32::from_bits(sign)}else{
            let v=(fraction as f32)*2f32.powi(-24);if sign!=0{-v}else{v}
        }
    }else if exponent==31{f32::from_bits(sign|0x7f800000|(fraction<<13))}
    else{f32::from_bits(sign|((u32::from(exponent)+112)<<23)|(fraction<<13))}
}
fn name(v:&Value,k:&str)->Result<String>{let s=string(v,k)?;if !ident(s){return Err("E_MODEL: graph name".into());}Ok(s.to_owned())}
fn dims_at(map:&BTreeMap<String,Vec<u64>>,v:&Value)->Result<Vec<u64>>{
    map.get(v.as_str().ok_or("E_MODEL: graph edge")?).cloned().ok_or_else(||"E_MODEL: unresolved or forward graph edge".into())
}
fn compatible_interface(v:&Value)->Result<()>{
    let label=string(v,"interface")?;
    if label.is_empty()||label.len()>180||v["dtype"]!="f32le"{return Err("E_MODEL: reference conditioning interface".into());}
    shape(&v["shape"])?;Ok(())
}
struct Graph<'a>{
    descriptor:Value,revision:String,address:String,digest:String,
    parameters:BTreeMap<String,Tensor<'a>>,shapes:BTreeMap<String,Vec<u64>>
}
impl<'a> Graph<'a>{
    fn open(env:&Environment<'a>,caller:&str,address:&str,c:&AtomicBool)->Result<Self>{
        let o=env.resolve(caller,address)?;
        if o["type"]!="model:graph"||o["value"]["version"]!=1{return Err("E_MODEL: graph descriptor".into());}
        let owner=address.split_once('/').ok_or("E_SCOPE")?.0.to_owned();
        let (_,rev,_)=env.snapshot(&owner)?;let descriptor=o["value"].clone();
        if descriptor["backend"]!=BACKEND{return Err("E_CAPABILITY: graph backend unavailable".into());}
        let mut shapes=BTreeMap::new();let mut params=BTreeMap::new();
        for(k,v)in descriptor["inputs"].as_object().filter(|m|(1..=64).contains(&m.len())).ok_or("E_LIMIT: graph inputs")?{
            if !ident(k){return Err("E_MODEL: input name".into());}compatible_interface(v)?;
            shapes.insert(k.to_owned(),shape(&v["shape"])?);
        }
        for(k,v)in descriptor["parameters"].as_object().filter(|m|m.len()<=256).ok_or("E_LIMIT: graph parameters")?{
            check(c)?;
            if !ident(k)||shapes.contains_key(k){return Err("E_MODEL: duplicate graph parameter".into());}
            let t=Tensor::open(env,&owner,v.as_str().ok_or("E_MODEL: parameter address")?)?;
            shapes.insert(k.to_owned(),t.dims.clone());params.insert(k.to_owned(),t);
        }
        let nodes=descriptor["nodes"].as_array().filter(|a|a.len()<=256).ok_or("E_LIMIT: graph nodes")?;
        for node in nodes{
            check(c)?;let id=name(node,"id")?;
            if shapes.contains_key(&id){return Err("E_MODEL: duplicate graph node".into());}
            let args=node["inputs"].as_array().filter(|a|(1..=16).contains(&a.len())).ok_or("E_MODEL: node inputs")?;
            let a=dims_at(&shapes,&args[0])?;
            let output=match string(node,"op")?{
                "identity"|"relu" if args.len()==1=>a,
                "reshape" if args.len()==1=>{let b=shape(&node["shape"])?;if count(&a)?!=count(&b)?{return Err("E_MODEL: reshape extent".into());}b}
                "add"|"multiply" if args.len()==2=>{if a!=dims_at(&shapes,&args[1])?{return Err("E_MODEL: elementwise shape".into());}a}
                "linear" if args.len()==2||args.len()==3=>{
                    let b=dims_at(&shapes,&args[1])?;
                    if b.len()!=2||a.last()!=Some(&b[1]){return Err("E_MODEL: linear shape".into());}
                    if args.len()==3&&dims_at(&shapes,&args[2])?!=vec![b[0]]{return Err("E_MODEL: bias shape".into());}
                    let mut output=a;*output.last_mut().ok_or("E_MODEL: scalar linear")?=b[0];output
                }
                _=>return Err("E_CAPABILITY: reference graph operator".into()),
            };
            count(&output)?;shapes.insert(id,output);
        }
        let outputs=descriptor["outputs"].as_object().filter(|a|(1..=64).contains(&a.len())).ok_or("E_MODEL: graph outputs")?;
        for(k,v)in outputs{
            if !ident(k){return Err("E_MODEL: output name".into());}compatible_interface(v)?;
            if dims_at(&shapes,&v["source"])?!=shape(&v["shape"])?{return Err("E_MODEL: output shape".into());}
        }
        Ok(Self{descriptor,revision:rev.to_owned(),address:address.to_owned(),digest:hash(canonical(&o)?.as_bytes()),parameters:params,shapes})
    }
    fn describe(&self)->Value{
        json!({"address":self.address,"revision":self.revision,"graphHash":self.digest,"backend":BACKEND,"device":"cpu",
            "inputs":self.descriptor["inputs"],"outputs":self.descriptor["outputs"],"shapes":self.shapes,
            "parameters":self.parameters.iter().map(|(k,t)|(k.clone(),t.describe())).collect::<BTreeMap<_,_>>(),
            "validation":"reference graph topology, extents, encoding and interface; resource digest checked by tensorVerify or execution"})
    }
    fn execute(&self,conditioning:&Value,c:&AtomicBool)->Result<Value>{
        let mut bytes=0usize;
        for dims in self.shapes.values(){
            let n=usize::try_from(count(dims)?)?;
            if n>EXEC_ELEMENTS{return Err("E_LIMIT: reference graph tensor".into());}
            bytes=bytes.checked_add(n*4).filter(|b|*b<=EXEC_BYTES).ok_or("E_LIMIT: graph memory")?;
        }
        let mut values:BTreeMap<String,Vec<f32>>=BTreeMap::new();
        let inputs=self.descriptor["inputs"].as_object().ok_or("E_MODEL")?;
        if conditioning.as_object().map_or(0,|m|m.len())!=inputs.len(){return Err("E_MODEL: conditioning names".into());}
        for(k,v)in inputs{
            let x=&conditioning[k];
            if x["interface"]!=v["interface"]||x["shape"]!=v["shape"]||x["dtype"]!=v["dtype"]{return Err("E_MODEL: conditioning contract".into());}
            let a=x["values"].as_array().filter(|a|a.len()as u64==count(&self.shapes[k]).unwrap_or(0)).ok_or("E_MODEL: conditioning extent")?;
            let a=a.iter().map(|v|v.as_f64().map(|v|v as f32).filter(|x|x.is_finite()).ok_or("E_MODEL: conditioning number")).collect::<std::result::Result<Vec<_>,_>>()?;
            values.insert(k.to_owned(),a);
        }
        for(k,t)in &self.parameters{values.insert(k.clone(),t.load(c)?);}
        let mut work=WORK;
        for n in self.descriptor["nodes"].as_array().ok_or("E_MODEL")?{
            check(c)?;
            let id=string(n,"id")?;let args=n["inputs"].as_array().ok_or("E_MODEL")?;
            let get=|i:usize|->Result<&Vec<f32>>{values.get(args[i].as_str().ok_or("E_MODEL")?).ok_or_else(||"E_MODEL: runtime edge".into())};
            let a=get(0)?;let op=string(n,"op")?;
            let result=match op{
                "identity"|"reshape"=>{work=work.checked_sub(a.len()as u64).ok_or("E_LIMIT: graph work")?;a.clone()}
                "relu"=>{work=work.checked_sub(a.len()as u64).ok_or("E_LIMIT: graph work")?;a.iter().map(|x|x.max(0.)).collect()}
                "add"|"multiply"=>{work=work.checked_sub(a.len()as u64).ok_or("E_LIMIT: graph work")?;let b=get(1)?;
                    a.iter().zip(b).map(|(x,y)|if op=="add"{x+y}else{x*y}).collect()}
                "linear"=>{
                    let b=get(1)?;let wd=&self.shapes[args[1].as_str().ok_or("E_MODEL")?];let(rows,cols)=(wd[0]as usize,wd[1]as usize);
                    let batch=a.len()/cols;
                    let units=(batch as u64).checked_mul(rows as u64).and_then(|n|n.checked_mul(cols as u64)).ok_or("E_LIMIT: graph work")?;
                    work=work.checked_sub(units).ok_or("E_LIMIT: graph work")?;
                    let bias=if args.len()==3{Some(get(2)?)}else{None};
                    let mut out=Vec::with_capacity(batch*rows);
                    for x in a.chunks_exact(cols){
                        check(c)?;
                        for(i,row)in b.chunks_exact(cols).enumerate(){
                            let v=row.iter().zip(x).map(|(a,b)|(*a as f64) * (*b as f64)).sum::<f64>()+bias.map_or(0.,|b|b[i]as f64);
                            out.push(v as f32);
                        }
                    }
                    out
                }
                _=>return Err("E_CAPABILITY: graph op".into()),
            };
            if result.len()as u64!=count(&self.shapes[id])?||result.iter().any(|v|!v.is_finite()){return Err("E_MODEL: invalid graph result".into());}
            values.insert(id.to_owned(),result);
        }
        let mut output=serde_json::Map::new();let mut emitted=0usize;
        for(k,v)in self.descriptor["outputs"].as_object().ok_or("E_MODEL")?{
            let a=values.get(string(v,"source")?).ok_or("E_MODEL")?;
            emitted=emitted.checked_add(a.len()).filter(|n|*n<=65536).ok_or("E_LIMIT: inline model output; use external binary backend for large results")?;
            output.insert(k.to_owned(),json!({"interface":v["interface"],"shape":v["shape"],"dtype":"f32le","values":a}));
        }
        Ok(json!({"outputs":output,"graph":self.address,"modelRevision":self.revision,"graphHash":self.digest,
            "backend":BACKEND,"device":"cpu","work":WORK-work,"parameters":self.parameters.iter().map(|(k,t)|(k.clone(),t.digest.clone())).collect::<BTreeMap<_,_>>()}))
    }
}
fn model_state(env:&Environment,address:&str,c:&AtomicBool)->Result<Value>{
    let o=env.resolve(env.root_id(),address)?;
    let v=&o["value"];
    if o["type"]!="model:state"||v["version"]!=1{return Err("E_MODEL: training state".into());}
    let owner=address.split_once('/').ok_or("E_SCOPE")?.0;
    let graph=Graph::open(env,owner,string(v,"graph")?,c)?;
    if v["graphHash"]!=graph.digest{return Err("E_MODEL: checkpoint graph hash mismatch".into());}
    numeric(v,"step")?;numeric(v,"seed")?;
    if !crate::schema::digest(&v["dataset"])||!crate::schema::digest(&v["experiment"]){return Err("E_MODEL: reproducibility pins".into());}
    let mut groups=BTreeSet::new();let mut seen=BTreeSet::new();
    for g in v["groups"].as_array().filter(|a|(1..=256).contains(&a.len())).ok_or("E_MODEL: parameter groups")?{
        check(c)?;let id=name(g,"name")?;
        if !groups.insert(id)||!g["trainable"].is_boolean(){return Err("E_MODEL: group identity".into());}
        let members=g["members"].as_array().filter(|a|!a.is_empty()).ok_or("E_MODEL: group members")?;
        for p in members{
            let p=p.as_str().ok_or("E_MODEL: member")?;
            if !graph.parameters.contains_key(p)||!seen.insert(p.to_owned()){return Err("E_MODEL: group overlap or unknown parameter".into());}
        }
        if let Some(state)=g.get("optimizer"){
            if g["trainable"]!=true{return Err("E_MODEL: optimizer for frozen group".into());}
            string(state,"algorithm")?;
            for (p,slots) in state["slots"].as_object().ok_or("E_MODEL: optimizer slots")?{
                if !members.contains(&json!(p)){return Err("E_MODEL: optimizer member".into());}
                for addr in slots.as_object().ok_or("E_MODEL: slot tensors")?.values(){
                    let slot=Tensor::open(env,owner,addr.as_str().ok_or("E_MODEL: slot address")?)?;
                    if slot.dims!=graph.parameters[p].dims{return Err("E_MODEL: optimizer tensor shape".into());}
                }
            }
        }
    }
    if seen.len()!=graph.parameters.len(){return Err("E_MODEL: ungrouped parameters".into());}
    Ok(json!({"state":v,"graph":graph.describe(),"validated":true,"optimizerExecution":"external compatible backend required; state and parameter contract verified"}))
}
fn stage_value(binding:&Value,inputs:&Value,results:&BTreeMap<String,Value>)->Result<(Value,bool)>{
    if let Some(k)=binding["input"].as_str(){
        if binding.get("stage").is_some()||binding.get("output").is_some(){return Err("E_MODEL: ambiguous pipeline edge".into());}
        return Ok((inputs.get(k).ok_or("E_SCOPE: pipeline input")?.clone(),false));
    }
    let k=string(binding,"stage")?;
    let r=results.get(k).ok_or("E_SCOPE: pipeline stage dependency")?;
    if let Some(output)=binding["output"].as_str(){
        let value=r["outputs"].get(output).ok_or("E_SCOPE: model output")?.clone();return Ok((value,true));
    }
    Ok((r.get("core").ok_or("E_SCOPE: explicit model output required")?.clone(),false))
}
fn fixed(v:&Value,b:&Value)->Result<Value>{
    let scale=numeric(b,"fixedPoint")?;
    if !(1..=1_000_000_000).contains(&scale){return Err("E_MODEL: fixed point scale".into());}
    let interface=string(b,"interface")?;
    if v["interface"]!=interface||v["shape"]!=b["shape"]{return Err("E_MODEL: fixed point interface".into());}
    let a=v["values"].as_array().ok_or("E_MODEL: tensor values")?;
    let list=a.iter().map(|x|{
        let f=(x.as_f64().ok_or("E_MODEL")?*scale as f64).round();
        if !f.is_finite()||f.abs()>9_007_199_254_740_991f64{return Err("E_MODEL: fixed point overflow".into());}Ok(json!(f as i64))
    }).collect::<Result<Vec<_>>>()?;
    Ok(json!(list))
}
fn bridge(v:&Value,b:&Value)->Result<Value>{
    let divisor=numeric(b,"divisor")?;
    if !(1..=1_000_000_000).contains(&divisor){return Err("E_MODEL: tensor divisor".into());}
    let dims=shape(&b["shape"])?;let a=v.as_array().ok_or("E_MODEL: procedural vector")?;
    if count(&dims)?!=a.len()as u64{return Err("E_MODEL: procedural tensor extent".into());}
    let values=a.iter().map(|v|v.as_i64().map(|x|x as f64/divisor as f64).ok_or("E_MODEL: procedural integer feature")).collect::<std::result::Result<Vec<_>,_>>()?;
    Ok(json!({"interface":string(b,"interface")?,"shape":dims,"dtype":"f32le","values":values}))
}
fn hybrid(s:&Session,q:&Value,c:&AtomicBool)->Result<Value>{
    let env=s.env()?;
    let address=string(q,"address")?;
    let (owner,_)=address.split_once('/').ok_or("E_SCOPE")?;
    if owner!=env.root_id(){return Err("E_SCOPE: pipeline belongs to executing root".into());}
    let o=env.resolve(owner,address)?;
    let v=&o["value"];
    if o["type"]!="core:pipeline"||v["version"]!=1{return Err("E_MODEL: hybrid pipeline".into());}
    let supplied=q["inputs"].as_object().ok_or("E_MODEL: pipeline inputs")?;
    let declared=v["inputs"].as_array().filter(|a|a.len()<=64).ok_or("E_MODEL: pipeline input names")?;
    let input_names=declared.iter().map(|k|k.as_str().filter(|k|ident(k)).ok_or("E_MODEL: pipeline input name")).collect::<std::result::Result<BTreeSet<_>,_>>()?;
    if input_names.len()!=declared.len()||declared.len()!=supplied.len()||input_names.iter().any(|k|!supplied.contains_key(*k)){return Err("E_MODEL: pipeline input contract".into());}
    let stages=v["stages"].as_array().filter(|a|(1..=24).contains(&a.len())).ok_or("E_LIMIT: pipeline stages")?;
    let mut results=BTreeMap::new();let mut receipts=Vec::new();let mut budget=8usize<<20;
    for stage in stages{
        check(c)?;let id=name(stage,"id")?;
        if results.contains_key(&id){return Err("E_MODEL: duplicate pipeline stage".into());}
        let model=match string(stage,"kind")?{"core"=>false,"model"=>true,_=>return Err("E_CAPABILITY: pipeline stage".into())};
        let mut args=serde_json::Map::new();
        for(k,b)in stage["bindings"].as_object().filter(|m|m.len()<=64).ok_or("E_MODEL: stage bindings")?{
            let (mut value,from_model)=stage_value(b,&q["inputs"],&results)?;
            if model&&!from_model&&b.get("stage").is_some(){value=bridge(&value,b)?;}
            if !model&&from_model{value=fixed(&value,b)?;}
            args.insert(k.to_owned(),value);
        }
        let args=Value::Object(args);
        let (result,receipt)=if model{
            let graph=Graph::open(&env,owner,string(stage,"graph")?,c)?;
            let r=graph.execute(&args,c)?;
            (json!({"outputs":r["outputs"]}),r)
        }else{
            canonical(&args)?;
            let r=env.run_with(string(stage,"entry")?,&args,0,false,c)?;
            (json!({"core":r["result"]}),r)
        };
        // Bounded inline execution; source packages never change.
        if serde_json::to_vec(&result)?.len()>2<<20{return Err("E_LIMIT: pipeline output".into());}
        budget=budget.checked_sub(serde_json::to_vec(&receipt)?.len()).ok_or("E_LIMIT: pipeline receipt budget")?;
        receipts.push(json!({"stage":id,"receipt":receipt}));results.insert(id,result);
    }
    let output=results.get(string(v,"output")?).ok_or("E_SCOPE: pipeline output")?;
    Ok(json!({"pipeline":address,"revision":s.revision,"result":output,"stages":receipts,"committed":false}))
}
pub(crate) fn request(s:&Session,q:&Value,c:&AtomicBool)->Result<Value>{
    check(c)?;
    if q.get("device").is_some_and(|v|v!="cpu"){return Err("E_CAPABILITY: device unavailable for reference backend".into());}
    if q["method"]=="hybridRun"{return hybrid(s,q,c);}
    let env=s.env()?;let address=string(q,"address")?;
    match string(q,"method")?{
        "tensorDescribe"=>Ok(Tensor::open(&env,env.root_id(),address)?.describe()),
        "tensorVerify"=>{
            let t=Tensor::open(&env,env.root_id(),address)?;t.verify(c)?;let mut r=t.describe();r["wholeTensorDigestVerified"]=json!(true);Ok(r)
        }
        "tensorRead"=>{
            // Bounded SDK response; bulk native consumers use verified resource ranges.
            let t=Tensor::open(&env,env.root_id(),address)?;
            let start=numeric(q,"start")?;let end=numeric(q,"end")?;
            if end.checked_sub(start).is_none_or(|n|n>65536){return Err("E_LIMIT: inline tensor range".into());}
            let data=t.span(start,end)?;
            let hex=data.iter().map(|b|format!("{b:02x}")).collect::<String>();
            Ok(json!({"tensor":t.describe(),"start":start,"end":end,"encoding":"hex","bytes":hex}))
        }
        "modelGraph"=>Ok(Graph::open(&env,env.root_id(),address,c)?.describe()),
        "modelRun"=>Graph::open(&env,env.root_id(),address,c)?.execute(&q["conditioning"],c),
        "modelState"=>model_state(&env,address,c),
        _=>Err("E_CAPABILITY: model request".into()),
    }
}
