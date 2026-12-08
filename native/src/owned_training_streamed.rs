//! Storage-backed acquisition. No global resident parameter, tape or optimizer
//! arrays. Each graph edge is an immutable f32 checkpoint or a bounded,
//! deterministic layout recomputation verified against the original bytes.
//! The existing host grant, content digests and evidence authority remain in force.
use super::*;
type Rows=serde_json::Map<String,Value>;
type Records=BTreeMap<String,Value>;
type Parse<'a>=dyn Fn(&Value,&Value)->Result<Tensor>+'a;

fn meta(v:&Value,b:&Budget)->Result<u64>{crate::native_program::value_bytes(v,b.max_bytes,0)?.checked_add(512).ok_or_else(||"E_LIMIT: streamed record metadata".into())}
fn put(map:&mut Records,name:String,v:Value,b:&mut Budget)->Result<()>{
    b.reserve(meta(&v,b)?)?;
    if let Some(old)=map.insert(name,v){b.release(meta(&old,b)?);}
    Ok(())
}
fn remove(map:&mut Records,name:&str,b:&mut Budget)->Result<Option<Value>>{
    let old=map.remove(name);if let Some(v)=&old{b.release(meta(v,b)?);}Ok(old)
}
fn load32(store:&dyn CheckpointStorage,record:&Value,b:&mut Budget,c:&AtomicBool)->Result<Tensor>{
    let shape=integers(&record["shape"])?;
    b.reserve(bytes(extent(&shape)?,4)?.checked_add(256+8*shape.len()as u64).ok_or("E_LIMIT: loaded activation")?)?;
    let t=store.load_f32(record,b,c)?;if t.shape!=shape{return Err("E_INTEGRITY: streamed activation shape".into());}Ok(t)
}
fn load64(store:&dyn CheckpointStorage,record:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
    let shape=integers(&record["shape"])?;
    b.reserve(bytes(extent(&shape)?,8)?.checked_add(256).ok_or("E_LIMIT: loaded adjoint")?)?;
    store.load_f64(record,&shape,b,c)
}
fn record32(store:&dyn CheckpointStorage,t:&Tensor,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|store.save_f32(t,b,c))
}
fn record64(store:&dyn CheckpointStorage,v:&[f64],shape:&[usize],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|store.save_f64(v,shape,b,c))
}
fn activation_digest(t:&Tensor,b:&mut Budget,c:&AtomicBool)->Result<String>{
    b.charge(t.bytes()?,c)?;let mut h=Sha256::new();
    for block in t.values.chunks(16384){b.charge(1,c)?;for v in block{h.update(v.to_le_bytes());}}Ok(format!("{:x}",h.finalize()))
}
fn lineage(row:&Value)->Result<()>{
    let a=&row["acquisition"];
    if row["step"].as_u64().is_none()||a["updates"].as_u64().is_none()||!a["evidence"].is_array()||!a["objectives"].is_array(){return Err("E_INTEGRITY: actual streamed acquisition lineage".into());}Ok(())
}
pub(super) struct Parameters<'a>{store:&'a dyn CheckpointStorage,rows:Rows,held:u64}
impl<'a> Parameters<'a>{
    pub(super) fn open(store:&'a dyn CheckpointStorage,needed:&BTreeSet<String>,trainable:&BTreeSet<String>,catalog:&Rows,checkpoint:&Value,seed:&Value,source:&dyn ParameterSource,parse:&Parse<'_>,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let mut rows=Rows::new();let mut held=0u64;
        for name in needed{
            b.charge(1,c)?;let d=catalog.get(name).ok_or("E_INCOMPLETE: actual selected parameter descriptor")?;
            let shape=integers(&d["shape"])?;let n=extent(&shape)?;
            if !trainable.contains(name){
                if !d["chunks"].is_array(){return Err("E_INCOMPLETE: unacquired parameter cannot be frozen as competence".into());}continue;
            }
            let prior=checkpoint["parameters"].get(name);
            if !checkpoint.is_null()&&prior.is_none(){return Err("E_INTEGRITY: acquisition checkpoint omitted an owned parameter".into());}
            let row=b.with_live_scope(|b|->Result<Value>{
                if let Some(prior)=prior{
                    lineage(prior)?;
                    for (key,width,dtype) in [("tensor",4,"f32le"),("first",8,"f64le"),("second",8,"f64le")]{
                        if integers(&prior[key]["shape"])?!=shape||prior[key]["dtype"]!=dtype{return Err("E_INTEGRITY: streamed parameter/slot topology".into());}
                        if prior[key]["nativeSpans"].is_array()&&prior[key]["bytes"].as_u64()!=Some(bytes(n,width)?){return Err("E_INTEGRITY: streamed parameter/slot extent".into());}
                    }
                    if ["tensor","first","second"].iter().all(|key|prior[*key]["nativeSpans"].is_array()){
                        for key in ["tensor","first","second"]{store.validate_record(&prior[key],key=="second",b,c)?;}
                        b.reserve(meta(prior,b)?)?;return Ok(prior.clone());
                    }
                    // Read legacy inline checkpoint fields one at a time; no migration
                    // or canonical write. The returned private checkpoint uses spans.
                    let mut row=json!({"step":prior["step"],"acquisition":prior["acquisition"]});
                    row["tensor"]=b.with_live_scope(|b|{
                        let t=if prior["tensor"]["nativeSpans"].is_array(){load32(store,&prior["tensor"],b,c)?}
                            else{b.reserve(bytes(n,4)?)?;parse(&prior["tensor"],&Value::Null)?};
                        if t.shape!=shape{return Err("E_INTEGRITY: restored tensor shape".into());}store.save_f32(&t,b,c)
                    })?;
                    for key in ["first","second"]{
                        row[key]=b.with_live_scope(|b|{
                            let v=if prior[key]["nativeSpans"].is_array(){load64(store,&prior[key],b,c)?}
                                else{b.reserve(bytes(n,8)?)?;slot(&prior[key],&shape)?};
                            if key=="second"&&v.iter().any(|x|*x<0.0){return Err("E_INTEGRITY: negative AdamW variance".into());}
                            store.save_f64(&v,&shape,b,c)
                        })?;
                    }return Ok(row);
                }
                let tensor=b.with_live_scope(|b|{
                    if d["chunks"].is_array(){
                        b.reserve(bytes(n,4)?.checked_add(2048).ok_or("E_LIMIT: inherited parameter")?)?;
                        let t=source.load(name,d,b,c)?;if t.shape!=shape{return Err("E_INTEGRITY: acquired parameter topology".into());}store.save_f32(&t,b,c)
                    }else{
                        let init=Initializer::new(name,d,seed,b,c)?;
                        store.generate_f32(&shape,init.work(),&mut |i|init.value(i),b,c)
                    }
                })?;
                let zero=b.with_live_scope(|b|store.zero_f64(&shape,b,c))?;
                let a=d.get("acquisition").cloned().unwrap_or_else(||json!({"updates":0,"evidence":[],"objectives":[]}));
                let row=json!({"step":0,"acquisition":a,"tensor":tensor,"first":zero,"second":zero});lineage(&row)?;Ok(row)
            })?;
            let m=meta(&row,b)?;b.reserve(m)?;held=held.checked_add(m).ok_or("E_LIMIT: streamed checkpoint metadata")?;rows.insert(name.clone(),row);
        }
        Ok(Self{store,rows,held})
    }
    pub(super) fn step_count(&self,name:&str)->u64{self.rows.get(name).and_then(|v|v["step"].as_u64()).unwrap_or(0)}
    pub(super) fn into_rows(self)->Rows{self.rows}
    fn value(&self,edge:&str,values:&Records,locals:&Rows,catalog:&Rows,source:&dyn ParameterSource,b:&mut Budget,c:&AtomicBool)->Result<Tensor>{
        if let Some(v)=values.get(edge){
            if v["recompute"]!=true{return load32(self.store,v,b,c);}
            let op=field(v,"op")?;
            if !matches!(op,"reshape"|"transpose"|"slice"|"pad"|"expand"){return Err("E_INTEGRITY: nonlayout recomputation".into());}
            let input=v["inputs"].as_array().filter(|x|x.len()==1).ok_or("E_INTEGRITY: bounded recomputation arity")?[0].as_str().ok_or("E_INTEGRITY: recomputation input")?;
            let saved=values.get(input).filter(|r|r["nativeSpans"].is_array()).ok_or("E_INTEGRITY: recomputation must retain its immutable direct input")?;
            let shape=integers(&v["shape"])?;
            let baseline=b.live_bytes;
            let t=b.with_live_scope(|b|{
                let x=load32(self.store,saved,b,c)?;
                b.reserve(bytes(extent(&shape)?,4)?.checked_add(1024).ok_or("E_LIMIT: layout recomputation")?)?;
                b.charge(bytes(extent(&shape)?,4)?,c)?;
                let t=forward::primitive_reference(op,&[&x],&v["attrs"],b,c)?;
                if t.shape!=shape||activation_digest(&t,b,c)?!=field(v,"sha256")?{return Err("E_INTEGRITY: recomputation changed forward bytes".into());}Ok(t)
            })?;
            debug_assert_eq!(b.live_bytes,baseline);admit_tensor(&t,b)?;return Ok(t);
        }
        let local=locals.get(edge).ok_or("E_MODEL: unresolved/forward streamed edge")?;
        let key=field(local,"acquisitionKey")?;let shape=integers(&local["shape"])?;
        let t=if let Some(row)=self.rows.get(key){load32(self.store,&row["tensor"],b,c)?}else{
            let d=catalog.get(key).ok_or("E_MODEL: frozen owned parameter")?;
            b.reserve(bytes(extent(&shape)?,4)?.checked_add(1024).ok_or("E_LIMIT: frozen parameter")?)?;
            source.load(key,d,b,c)?
        };
        if t.shape!=shape{return Err("E_INTEGRITY: streamed shared parameter shape".into());}Ok(t)
    }
    fn prune(&self,values:&Records,gradients:&Records,merged:&Records,b:&mut Budget,c:&AtomicBool)->Result<()>{
        let mut live=Vec::new();
        for row in self.rows.values(){for key in ["tensor","first","second"]{live.push(&row[key]);}}
        live.extend(values.values().filter(|v|v["recompute"]!=true));live.extend(gradients.values());live.extend(merged.values());
        self.store.retain_live(&live,b,c)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step(&mut self,graph:&Value,stage:&Value,sample:&Value,step:u64,ordinal:u64,trainable:&BTreeSet<String>,catalog:&Rows,source:&dyn ParameterSource,parse:&Parse<'_>,controls:[f64;6],changed:&mut BTreeSet<String>,b:&mut Budget,c:&AtomicBool)->Result<Value>{
        let base=b.live_bytes;let previous=self.held;
        let result=(||->Result<Value>{
            if graph["version"]!=1||graph["origin"]!="asterion-developed"{return Err("E_MODEL: owned typed graph required for streamed acquisition".into());}
            let signatures=graph["inputs"].as_object().ok_or("E_MODEL: acquisition graph inputs")?;
            let locals=graph["parameters"].as_object().ok_or("E_MODEL: acquisition graph parameters")?;
            let nodes=graph["nodes"].as_array().ok_or("E_MODEL: actual acquisition graph nodes")?;
            let mut values=Records::new();let mut gradients=Records::new();let mut merged=Records::new();
            for (input,location) in stage["inputs"].as_object().ok_or("E_MODEL: stage input bindings")?{
                let record=b.with_live_scope(|b|{
                    let d=signatures.get(input).ok_or("E_MODEL: unknown graph input")?;
                    let shape=integers(&d["shape"])?;b.reserve(bytes(extent(&shape)?,4)?.checked_add(1024).ok_or("E_LIMIT: sample input")?)?;
                    let raw=sample["fields"].pointer(location.as_str().ok_or("E_MODEL: actual sample input pointer")?).ok_or("E_EVIDENCE: required actual native sample field missing")?;
                    let t=parse(raw,d)?;if t.shape!=shape{return Err("E_TYPE: actual sample input shape".into());}self.store.save_f32(&t,b,c)
                })?;
                put(&mut values,input.clone(),record,b)?;
            }
            for node in nodes{
                b.charge(1,c)?;let id=field(node,"id")?;
                if values.contains_key(id)||locals.contains_key(id)||signatures.contains_key(id){return Err("E_MODEL: duplicate acquisition edge identity".into());}
                let names=node["inputs"].as_array().ok_or("E_MODEL: actual acquisition edges")?;
                let record=b.with_live_scope(|b|{
                    let args=names.iter().map(|name|self.value(name.as_str().ok_or("E_MODEL: edge identity")?,&values,locals,catalog,source,b,c)).collect::<Result<Vec<_>>>()?;
                    let args=args.iter().collect::<Vec<_>>();let shape=integers(&node["shape"])?;let op=field(node,"op")?;
                    if forward::primitive_shape(op,&args,&node["attrs"])?!=shape{return Err("E_MODEL: acquisition primitive typed shape".into());}
                    b.reserve(bytes(extent(&shape)?,4)?.checked_add(256+8*shape.len()as u64).ok_or("E_LIMIT: streamed output")?)?;
                    let t=forward::primitive(op,&args,&node["attrs"],b,c)?;if t.shape!=shape{return Err("E_MODEL: actual acquisition activation shape".into());}
                    b.charge(bytes(t.values.len(),4)?,c)?;
                    // Keep the source edge, not a second copy, for small pure
                    // layout transforms. Never recompute approximate device
                    // output, or chain recomputation into an unbounded tape.
                    if matches!(op,"reshape"|"transpose"|"slice"|"pad"|"expand")&&names.len()==1&&
                        names[0].as_str().and_then(|n|values.get(n)).is_some_and(|r|r["nativeSpans"].is_array())&&
                        t.bytes()?.checked_add(args[0].bytes()?).is_some_and(|n|n<=(8<<20).min(b.max_bytes/16)){
                        Ok(json!({"recompute":true,"op":op,"inputs":names,"attrs":node["attrs"],"shape":shape,"sha256":activation_digest(&t,b,c)?}))
                    }else{self.store.save_f32(&t,b,c)}
                })?;
                put(&mut values,id.to_owned(),record,b)?;
            }
            let mut loss=0.0;
            for spec in stage["objectives"].as_array().ok_or("E_MODEL: stage objectives")?{
                let edge=graph["outputs"][field(spec,"output")?].as_str().ok_or("E_MODEL: objective output edge")?;
                let (v,record)=b.with_live_scope(|b|{
                    let prediction=self.value(edge,&values,locals,catalog,source,b,c)?;
                    let target=sample["fields"].pointer(field(spec,"target")?).ok_or("E_EVIDENCE: actual objective target absent")?;
                    b.reserve(bytes(prediction.values.len(),8)?.checked_add(4096).ok_or("E_LIMIT: targets and validity residency")?)?;
                    let conversion=if spec["kind"]=="cross_entropy"&&!matches!(target["dtype"].as_str(),None|Some("float32"|"f32"|"<f4"|"f32le")){json!({"conversion":{"to":"f32","from":["int8","int16","int32","int64","uint8","uint16","uint32","uint64"],"rounding":"exact","purpose":"lossless-integer-index"}})}else{Value::Null};
                    let target=parse(target,&conversion)?;
                    let validity=spec["validity"].as_str().map(|p|sample["fields"].pointer(p).ok_or("E_EVIDENCE: validity evidence absent").and_then(|v|parse(v,&Value::Null).map_err(|_|"E_TYPE: actual validity tensor"))).transpose()?;
                    let(v,mut g)=objective(&prediction,&target,validity.as_ref(),spec,b,c)?;
                    if let Some(prior)=gradients.get(edge){let mut old=load64(self.store,prior,b,c)?;if old.len()!=g.len(){return Err("E_INTEGRITY: objective adjoint shape".into());}
                        for(a,z)in old.iter_mut().zip(g){*a+=z;}g=old;}
                    Ok((v,self.store.save_f64(&g,&prediction.shape,b,c)?))
                })?;
                loss+=v;put(&mut gradients,edge.to_owned(),record,b)?;
            }
            if !loss.is_finite(){return Err("E_NUMERIC: combined acquisition loss".into());}
            for (ordinal,node) in nodes.iter().rev().enumerate(){
                b.charge(1,c)?;let id=field(node,"id")?;
                if let Some(adjoint)=gradients.get(id){
                    let names=node["inputs"].as_array().ok_or("E_MODEL: reverse edges")?.iter().map(|v|v.as_str().ok_or("E_MODEL: reverse edge identity")).collect::<std::result::Result<Vec<_>,_>>()?;
                    let records=b.with_live_scope(|b|{
                        let gradient=load64(self.store,adjoint,b,c)?;
                        let args=names.iter().map(|name|self.value(name,&values,locals,catalog,source,b,c)).collect::<Result<Vec<_>>>()?;
                        let refs=args.iter().collect::<Vec<_>>();let output=self.value(id,&values,locals,catalog,source,b,c)?;let op=field(node,"op")?;
                        let differentiable=|i:usize|!matches!(op,"constant"|"position_grid"|"not_equal"|"threshold_mask")&&!(op=="embedding"&&i==0)&&!(op=="attention"&&i==3);
                        let mut accum=BTreeMap::<&str,(usize,Vec<f64>)>::new();
                        for (i,name) in names.iter().enumerate(){
                            if !differentiable(i)||accum.contains_key(name){continue;}
                            let n=args[i].values.len();
                            let v=if let Some(record)=gradients.get(*name){load64(self.store,record,b,c)?}else{b.reserve(bytes(n,8)?.checked_add(256).ok_or("E_LIMIT: streamed adjoint")?)?;vec![0.0;n]};
                            if v.len()!=n{return Err("E_INTEGRITY: accumulated adjoint shape".into());}accum.insert(*name,(i,v));
                        }
                        crate::owned_backward::backward(op,&refs,&output,&gradient,&node["attrs"],b,c,|argument,index,value|{
                            if !value.is_finite(){return Err("E_NUMERIC: nonfinite derivative".into());}
                            if !differentiable(argument){if value!=0.0{return Err("E_INVARIANT: discrete input derivative".into());}return Ok(());}
                            let target=accum.get_mut(names[argument]).ok_or("E_INVARIANT: admitted adjoint")?.1.get_mut(index).ok_or("E_INVARIANT: derivative index")?;
                            *target+=value;if !target.is_finite(){return Err("E_NUMERIC: accumulated derivative overflow".into());}Ok(())
                        })?;
                        let mut saved=Vec::new();for(name,(i,v))in accum{let r=record64(self.store,&v,&args[i].shape,b,c)?;b.reserve(meta(&r,b)?)?;saved.push((name.to_owned(),r));}Ok(saved)
                    })?;
                    remove(&mut gradients,id,b)?;
                    for (name,record) in records{put(&mut gradients,name,record,b)?;}
                }
                remove(&mut values,id,b)?;
                // Drop consumed graph edges, never an input-generation span.
                if ordinal%16==15{self.prune(&values,&gradients,&merged,b,c)?;}
            }
            for (local,d) in locals{
                let name=field(d,"acquisitionKey")?;if !trainable.contains(name){continue;}
                if let Some(record)=gradients.get(local){
                    let combined=b.with_live_scope(|b|{
                        if let Some(prior)=merged.get(name){
                            let mut a=load64(self.store,prior,b,c)?;let z=load64(self.store,record,b,c)?;
                            if a.len()!=z.len(){return Err("E_INTEGRITY: shared parameter adjoint shape".into());}
                            for (a,z) in a.iter_mut().zip(z){*a+=z;}self.store.save_f64(&a,&integers(&record["shape"])?,b,c)
                        }else{b.reserve(meta(record,b)?)?;Ok(record.clone())}
                    })?;
                    put(&mut merged,name.to_owned(),combined,b)?;
                }
            }
            if merged.is_empty(){return Err("E_EVIDENCE: objective has no differentiable path to a selected owned parameter".into());}
            for key in values.keys().cloned().collect::<Vec<_>>(){remove(&mut values,&key,b)?;}
            for key in gradients.keys().cloned().collect::<Vec<_>>(){remove(&mut gradients,&key,b)?;}
            self.prune(&values,&gradients,&merged,b,c)?;
            let mut sum=0.0f64;for record in merged.values(){self.store.accumulate_squares(record,&mut sum,b,c)?;}
            let norm=libm::sqrt(sum);if !norm.is_finite(){return Err("E_NUMERIC: finite observed gradient norm required".into());}
            let [rate,decay,beta1,beta2,epsilon,clipping]=controls;
            let scale=(clipping/(norm+1e-6)).min(1.0);
            let digest=hash_value("native-acquisition-objectives",&json!({"graph":stage["graph"],"objectives":stage["objectives"]}),b,c)?;
            // All adjoints and the global clipping scale are now frozen. Each
            // update consumes the same pre-step parameter generation. No later
            // derivative can observe a partially updated parameter.
            for name in merged.keys().cloned().collect::<Vec<_>>(){
                let record=merged.get(&name).ok_or("E_INVARIANT: exact staged gradient")?;
                let old=self.rows.get(&name).ok_or("E_INVARIANT: streamed selected parameter state")?;
                let next=b.with_live_scope(|b|{
                    let next_step=old["step"].as_u64().ok_or("E_INTEGRITY: optimizer step")?.checked_add(1).ok_or("E_LIMIT: optimizer step")?;
                    let c1=1.0-libm::pow(beta1,next_step as f64);let c2=1.0-libm::pow(beta2,next_step as f64);
                    let [tensor,first,second]=self.store.update_adamw(old,record,[rate,decay,beta1,beta2,epsilon,0.0,scale,c1,c2],b,c)?;
                    let mut a=old["acquisition"].clone();b.reserve(meta(&a,b)?.checked_mul(4).ok_or("E_LIMIT: acquisition lineage")?)?;
                    a["updates"]=json!(a["updates"].as_u64().ok_or("E_INTEGRITY: acquisition update count")?.checked_add(1).ok_or("E_LIMIT: acquisition updates")?);
                    let mut evidence=BTreeSet::new();for v in a["evidence"].as_array().ok_or("E_INTEGRITY: prior evidence")?.iter().chain(sample["evidence"].as_array().ok_or("E_EVIDENCE: sample roots")?){evidence.insert(v.as_str().ok_or("E_EVIDENCE: evidence identity")?.to_owned());}
                    a["evidence"]=json!(evidence);
                    let mut objectives=a["objectives"].as_array().ok_or("E_INTEGRITY: prior objectives")?.iter().map(|v|v.as_str().map(str::to_owned).ok_or("E_INTEGRITY: objective digest")).collect::<std::result::Result<BTreeSet<_>,_>>()?;
                    objectives.insert(digest.clone());a["objectives"]=json!(objectives);
                    Ok(json!({"step":next_step,"acquisition":a,"tensor":tensor,"first":first,"second":second}))
                })?;
                let new_m=meta(&next,b)?;let old_m=meta(old,b)?;b.reserve(new_m)?;
                self.rows.insert(name.clone(),next);b.release(old_m);self.held=self.held.checked_sub(old_m).and_then(|v|v.checked_add(new_m)).ok_or("E_LIMIT: retained checkpoint metadata")?;
                changed.insert(name.clone());remove(&mut merged,&name,b)?;
            }
            self.prune(&values,&gradients,&merged,b,c)?;
            Ok(json!({"step":step+1,"stage":field(stage,"name")?,"sample":ordinal,"evidence":sample["evidence"],"loss":loss,"gradientNorm":norm,"objective":digest}))
        })();
        // On error the caller aborts the invocation; no output checkpoint is
        // published. The signed input generation remains intact.
        b.live_bytes=base;
        if self.held>=previous{b.reserve(self.held-previous)?;}else{b.release(previous-self.held);}
        result
    }
}
