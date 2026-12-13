//! Reconcile an imported edition with its original private optimizer journal.
//! No weights, optimizer state or enrollment authority leave the package here.
use super::*;
use sha2::{Digest as _,Sha256};

impl NativeSession {
    fn original_tensor(&self,d:&Value,b:&mut Budget<'_>)->Result<Value>{
        let size=d["bytes"].as_u64().filter(|n|*n>0).ok_or("E_MODEL: parameter extent")?;
        let mut hash=Sha256::new();
        let mut end=0;
        for item in d["chunks"].as_array().ok_or("E_MODEL: parameter spans")? {
            if item["kind"]!=6 || item.as_object().is_none_or(|o|o.len()!=3) {
                return Err("E_INTEGRITY: expected whole native parameter spans".into())
            }
            let span=resource_span(&self.source.reader,item,end,size,b)?;
            let chunk={
                let available=b.limits.memory_bytes;
                let cancel=b.cancellation();
                let debit=std::cell::RefCell::new(&mut *b);
                self.source.reader.get_metered(span.digest,available,cancel,&|work,bytes|debit.borrow_mut().charge(work,bytes))?
            };
            for block in chunk.bytes.chunks(65536){
                b.charge((block.len() as u64).div_ceil(64),0)?;
                hash.update(block);
            }
            end=span.end;
        }
        if end!=size || d["dtype"]!="<f4" || d["sha256"]!=format!("{:x}",hash.finalize()) {
            return Err("E_INTEGRITY: imported parameter bytes differ".into())
        }
        Ok(json!({"dtype":"f32le","bytes":size,"shape":d["shape"],"sha256":d["sha256"]}))
    }

    pub(super) fn learning_origin(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let manifest=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!manifest.dependencies.is_empty()||
            !matches!(manifest.profile,Some(Profile::Executable(1..=9))){
            return Err("E_PERMISSION: current signed standalone executable required".into())
        }
        let writing=matches!(manifest.profile,Some(Profile::Executable(7)));
        let mut out=json!({"parameters":{},"parameter_acquisition":{}});
        let mut seen:BTreeMap<String,Value>=BTreeMap::new();
        let mut heads=0;
        let ceiling=b.limits.memory_bytes/5;
        for (name,export) in &manifest.exports {
            if !(if writing {name.starts_with("writing/")||name=="produce/document"} else {name.starts_with("owned/")}) {continue}
            let m=self.source.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_MODEL: missing exported head")?;
            let payload=&m["payload"];
            if payload["acquisitionState"]!="trained_candidate" {
                if payload.get("parameters").is_some(){return Err("E_MODEL: unauthenticated parameter set".into())}
                continue
            }
            crate::native_program::value_bytes(payload,ceiling,0)?;
            let lineage=&payload["acquisition"];
            if lineage.as_array().is_none_or(|a|a.len()!=1)||lineage[0]["schema"]!="asterion.initial-native-owned-lineage/1"{
                return Err("E_MODEL: unsupported acquisition lineage".into())
            }
            for (dst,src) in [("modelRevision","nativeModelRevision"),("lineage","acquisition"),("evidence_roots","evidence")]{
                if heads==0 {out[dst]=payload[src].clone()}
                else if out[dst]!=payload[src]{return Err("E_INTEGRITY: mixed parameter origins".into())}
            }
            let program=self.source.record("objects",operative::field(payload,"program")?,b)?.ok_or("E_MODEL: missing program")?;
            crate::native_program::value_bytes(&program,ceiling,0)?;
            let mut used=BTreeSet::new();
            for pointer in ["","/field","/forward","/encoder"]{
                let Some(graph)=program["payload"].pointer(pointer) else {continue};
                let Some(parameters)=graph["parameters"].as_object() else {continue};
                for desc in parameters.values(){
                    let key=operative::field(desc,"owned_name")?;
                    let d=&payload["parameters"][key];
                    let history=&payload["parameterAcquisition"][key];
                    let mut registered=d.clone();
                    if !registered.is_object()||!history.is_object(){return Err("E_MODEL: incomplete parameter provenance".into())}
                    registered["owned_name"]=json!(key);
                    if &registered!=desc{return Err("E_INTEGRITY: mismatched graph parameter".into())}
                    used.insert(key);
                    if let Some(old)=seen.get(key){
                        if old!=d||&out["parameter_acquisition"][key]!=history{return Err("E_INTEGRITY: inconsistent shared weight".into())}
                    }else{
                        out["parameters"][key]=self.original_tensor(d,b)?;
                        out["parameter_acquisition"][key]=history.clone();
                        seen.insert(key.to_owned(),d.clone());
                    }
                }
            }
            if used.is_empty()||payload["parameters"].as_object().is_none_or(|t|t.len()!=used.len()){
                return Err("E_INTEGRITY: graph parameter coverage".into())
            }
            let live=crate::native_program::value_bytes(&out,ceiling.min(b.limits.output_bytes),0)?;
            b.charge(live.div_ceil(64),0)?;
            heads+=1;
        }
        if heads==0{return Err("E_UNAVAILABLE: no acquired model lineage".into())}
        out["heads"]=json!(heads);
        Ok(out)
    }
}
