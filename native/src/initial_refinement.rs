//! Authenticated cumulative acquisition of the same owned computational graph.
//! The host supplies both signed journals and isolated storage capabilities.
//! Inherited state is never accepted from a generated request or public URI.
use super::*;
use crate::native_session::{acquisition_storage::span_path,learning_cycle::Work};
use std::{collections::BTreeMap,fs,io::{Read,Write}};

pub(super) struct Parent<'a>{pub request:&'a [u8],pub progress:&'a [u8],pub grant:&'a Grant}

fn same_moment_dynamics(previous:&Value,next:&Value)->bool{
    // Learning rate, regularization, epsilon and clipping may be refined
    // within the newly admitted numerical policy. Adam's moments and bias
    // correction retain their original beta dynamics and cumulative clocks.
    previous["kind"]==next["kind"]&&[("beta1",0.9),("beta2",0.999)].iter().all(|(name,default)|
        previous[*name].as_f64().unwrap_or(*default)==next[*name].as_f64().unwrap_or(*default))
}

pub(super) fn prepare(parent:&Parent<'_>,request:&Value,checked:&owned_graph::Checked,
    key:Digest,target:&Work,initial:bool,b:&mut Budget<'_>)->Result<(Value,Value)>{
    let source=parse(parent.request,b)?;
    authorize(&source,Some(parent.grant),b)?;
    let mut proof=parse(parent.progress,b)?;
    let saved=checkpoint(&mut proof,&source,&format!("{:x}",Sha256::digest(parent.request)),&key.to_string(),Some(parent.grant))?;
    proof["checkpoint"]=saved;
    if source["profile"]!=request["profile"]||source["job"]==request["job"]||proof["complete"]!=true{
        return Err("E_PERMISSION: distinct completed acquisition of the same intelligence required".into());
    }
    let prior=admit(&source,b)?;
    let mut resident=value_bytes(&source,b.limits.memory_bytes,0)?.checked_add(value_bytes(&proof,b.limits.memory_bytes,0)?)
        .ok_or("E_LIMIT: refinement verification workspace")?;
    for value in prior.graphs.values().chain([&prior.program,&prior.parameters,&prior.recipe]){
        resident=resident.checked_add(value_bytes(value,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: inherited graph workspace")?;
    }
    if resident>b.limits.memory_bytes/2{return Err("E_RESOURCE_EXHAUSTED: compatible parent verification workspace".into());}

    // No implicit topology migration, parameter truncation or optimizer reset.
    // Rejection preserves the operational revision and its complete journal.
    if prior.parameters!=checked.parameters||prior.graphs!=checked.graphs||
        !same_moment_dynamics(&prior.program["policy"]["optimizer"],&checked.program["policy"]["optimizer"]){
        return Err("E_INCOMPATIBLE: native graph or optimizer changed; explicit parameter migration is required".into());
    }
    bootstrap_component_admission::admit(&source,&proof,b)?;
    let rows=proof["checkpoint"]["parameters"].as_object().ok_or("E_TYPE: inherited parameter bank")?;
    let mut lineage=serde_json::Map::new();
    for(name,row)in rows{
        b.branch()?;
        let mut old=json!({"step":row["step"],"acquisition":row["acquisition"],"tensorSha256":row["tensor"]["sha256"]});
        if checked.recipe.get("exclusiveParameters").is_some(){
            old["firstSha256"]=row["first"]["sha256"].clone();
            old["secondSha256"]=row["second"]["sha256"].clone();
        }
        lineage.insert(name.clone(),old);
    }
    let base=json!({"schema":"asterion.native-refinement-base/1","requestSha256":format!("{:x}",Sha256::digest(parent.request)),
        "checkpointSha256":format!("{:x}",Sha256::digest(parent.progress)),"signerSha256":key.to_string(),"parameters":lineage});
    if !initial{return Ok((Value::Null,base));}
    let work=parent.grant.open(&source,b)?;
    storage::verify(&work,&source,&proof["checkpoint"],b)?;
    let mut references=BTreeMap::new();
    for row in rows.values(){for slot in ["tensor","first","second"]{
        for reference in row[slot]["nativeSpans"].as_array().ok_or("E_INTEGRITY: inherited native spans")?{
            b.branch()?;let name=operative::field(reference,"sha256")?.to_owned();
            if references.insert(name,reference).is_some_and(|old|old!=reference){return Err("E_INTEGRITY: inherited span alias".into());}
        }
    }}
    let mut footprint=target.storage_footprint(b)?.bytes;
    let mut block=[0u8;65536];
    for reference in references.values(){
        let destination=span_path(&target.root,reference)?;
        let count=reference["bytes"].as_u64().ok_or("E_TYPE: inherited span extent")?;
        if destination.exists(){
            let info=fs::symlink_metadata(&destination)?;
            if !info.file_type().is_file()||info.len()!=count{return Err("E_INTEGRITY: refinement destination span".into());}
            continue;
        }
        footprint=footprint.checked_add(count).filter(|n|*n<=target.storage).ok_or("E_RESOURCE_EXHAUSTED: cumulative acquisition storage")?;
        // Native spans are immutable and content addressed. A retained link
        // survives retirement of the parent's name and avoids doubling disk
        // writes for large tensors. Cross-volume storage uses bounded copying.
        if fs::hard_link(span_path(&work.root,reference)?,&destination).is_ok(){b.charge(1,0)?;continue;}
        let stage=target.root.join(format!("acquisition-stage-{}",operative::field(reference,"sha256")?));
        if stage.exists(){
            if !fs::symlink_metadata(&stage)?.file_type().is_file(){return Err("E_PERMISSION: refinement staging type".into());}
            fs::remove_file(&stage)?;
        }
        let result=(||->Result<()>{
            let mut input=fs::File::open(span_path(&work.root,reference)?)?;
            let mut output=fs::OpenOptions::new().create_new(true).write(true).open(&stage)?;
            let mut remaining=count;
            while remaining>0{
                let n=usize::try_from(remaining.min(block.len()as u64))?;
                b.charge((n as u64)*2,n as u64)?;input.read_exact(&mut block[..n])?;output.write_all(&block[..n])?;remaining-=n as u64;
            }
            let mut extra=[0u8;1];if input.read(&mut extra)?!=0{return Err("E_INTEGRITY: inherited span changed extent".into());}
            output.sync_all()?;fs::rename(&stage,&destination)?;Ok(())
        })();
        if result.is_err(){let _=fs::remove_file(&stage);}result?;
    }
    fs::File::open(&target.root)?.sync_all()?;
    // Verify copied bytes as complete tensor and optimizer records, including
    // finite values, nonnegative variance, full digests and exact extents.
    crate::native_session::acquisition_storage::verify_retained_checkpoint(&target.root,&proof["checkpoint"],b)?;
    Ok((proof["checkpoint"].take(),base))
}

#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_InitialAcquisition_refined0(
    mut env:JNIEnv,_:JClass,request:JByteArray,previous:JByteArray,key:JByteArray,root:JByteArray,
    maximum:jni::sys::jlong,parent_request:JByteArray,parent_progress:JByteArray,parent_root:JByteArray)->jbyteArray{
    let run=catch_unwind(AssertUnwindSafe(||->Result<jbyteArray>{
        let admission=host::begin_abi_admission()?;
        for(array,low,high)in [(&request,1,REQUEST),(&previous,0,PROGRESS),(&key,32,32),(&root,1,4096),
            (&parent_request,1,REQUEST),(&parent_progress,1,PROGRESS),(&parent_root,1,4096)]{
            let n=env.get_array_length(array)?;if n<low||n as usize>high{return Err("E_LIMIT: cumulative acquisition wire".into());}
        }
        let signer=Digest(env.convert_byte_array(&key)?.try_into().map_err(|_|"E_TYPE: enrolled key digest")?);
        let target=Grant{root:String::from_utf8(env.convert_byte_array(&root)?)?.into(),maximum:u64::try_from(maximum)?,verify:false};
        let inherited=Grant{root:String::from_utf8(env.convert_byte_array(&parent_root)?)?.into(),maximum:target.maximum,verify:true};
        let parent_request=env.convert_byte_array(&parent_request)?;let parent_progress=env.convert_byte_array(&parent_progress)?;
        let parent=Parent{request:&parent_request,progress:&parent_progress,grant:&inherited};
        let bytes=advance(&env.convert_byte_array(&request)?,&env.convert_byte_array(&previous)?,signer,admission.memory_limit(),
            Some(&target),None,Some(&parent),&AtomicBool::new(false))?;
        Ok(env.byte_array_from_slice(&bytes)?.into_raw())
    }));
    match run{Ok(Ok(reply))=>reply,failure=>{
        let message=match failure{Ok(Err(e))=>e.to_string(),_=>"E_INTERNAL: cumulative acquisition error".to_owned()};
        #[cfg(target_os="android")]crate::android::report_diagnostic(&mut env,&message);
        #[cfg(not(target_os="android"))]{let _=env.throw_new("java/io/IOException",message);}
        std::ptr::null_mut()
    }}
}
