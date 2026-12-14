//! E09 composition study and actual K03 operation. Independent references,
//! ratings, signing material and disk paths never enter these operations.
use super::*;

impl NativeSession {
    pub(crate) fn phone_compose(&self,side:&Value,instruction:&str,namespace:&str,study:Value,
                               b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(9))||
            side["namespace"]!=self.source.namespace()||side["revision"]!=self.source.revision()||
            !self.source.reader.preserved_sha256().is_some_and(|sha|side["sha256"]==sha.to_string()){
            return Err("E_STALE: exact self-contained File Creator required".into())
        }
        let mut request=study;
        if request.as_object().is_none_or(|fields|fields.len()!=2)||!request["surveys"].is_array()||!request["originals"].is_array(){
            return Err("E_SCOPE: observed compositions only, without prior, written material or parent".into())
        }
        request["method"]=json!("nativeVisualStudy");
        request["derivative"]=json!("K03");
        request["instruction"]=json!(instruction);
        request["target"]=json!(namespace);
        request["expected"]=side["revision"].clone();
        request["parents"]=json!([]);
        request["fps"]=json!(0);
        let candidate=self.visual_study(&request,b,cancel)?;
        let root=operative::field(&candidate["exports"]["asterion.profile"],"object")?;
        let data=&candidate["records"]["objects"][root]["payload"]["data"]["visualStudy"];
        if candidate["namespace"]!=namespace||candidate["derivative"]!="K03"||candidate["dependencies"]!=json!([])||
            data["creator"]!=self.source.namespace()||data["revision"]!=self.source.revision()||
            data["instruction"]!=instruction||data["accepted"]!=false||data["originals"]!=request["originals"]||
            data["surveys"]!=request["surveys"]||data["parents"]!=json!([])||
            !candidate["exports"]["visual.condition"].is_object()||!candidate["exports"]["visual.apply"].is_object(){
            return Err("E_INTEGRITY: incomplete or substituted composition study".into())
        }
        Ok(candidate)
    }

    // Reopen the issued bytes under their own signing authority, check
    // structural admissibility again and obtain the actual executable rule.
    // No caller-supplied projection can stand in for visual.condition.
    pub(crate) fn phone_composition_rule(&self,pin:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let manifest=self.source.reader.manifest();
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            !manifest.manifest.dependencies.is_empty()||manifest.manifest.profile!=Some(Profile::Knowledge(3))||
            pin["profile"]!="K03"||pin["revision"]!=self.source.revision()||pin["namespace"]!=self.source.namespace()||
            !self.source.reader.preserved_sha256().is_some_and(|sha|pin["sha256"]==sha.to_string())||
            pin["manifestChunk"]!=manifest.chunk_digest()?.to_string(){
            return Err("E_STALE: exact self-contained composition file required".into())
        }
        {
            let request=json!({"method":"derivativeValidate"});
            let snapshot=self.snapshot_derivative_bounded(&request,b,cancel.clone())?;
            let memory=crate::native_program::value_bytes(&snapshot,b.limits.memory_bytes,0)?;
            let _hold=self.reserve_external(memory)?;
            let cap=b.limits.memory_bytes.checked_sub(memory).ok_or("E_RESOURCE_EXHAUSTED: reopened composition snapshot")?;
            let result=b.with_memory_cap(cap,|b|crate::derivatives::validate_bounded(&snapshot,&request,b))?;
            if result["state"]!="structurally-admissible"{return Err("E_INCOMPLETE: composition failed native admission".into())}
        }
        let mut response=self.invoke_metered(&json!({"operation":"visual.condition","inputs":{"strength":1}}),b,cancel.clone())?;
        self.check_output_retention(&response["dependencies"],"local",&cancel)?;
        let mut rule=response["result"]["condition"].take();
        if response["revision"]!=self.source.revision()||response["namespace"]!=self.source.namespace()||
            !response["receipt"].is_object()||rule["strength"].as_f64()!=Some(1.)||rule["model"]["kind"]!="Layout"||
            !rule["structure"].is_object(){
            return Err("E_INTEGRITY: actual composition invocation missing".into())
        }
        for name in ["profile","namespace","revision","sha256","manifestChunk"]{rule[name]=pin[name].clone();}
        Ok(rule)
    }
}
