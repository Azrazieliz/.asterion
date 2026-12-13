//! Pure bounded graph construction for the existing authenticated acquisition
//! host. The result still requires normal intake, signatures and native replay.
use super::*;

#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_InitialAcquisition_expand0(
    mut env:JNIEnv,_:JClass,proposal:JByteArray,plan:JByteArray)->jbyteArray{
    let result=catch_unwind(AssertUnwindSafe(||->Result<jbyteArray>{
        let admission=host::begin_abi_admission()?;
        for value in [&proposal,&plan]{
            if !(1..=REQUEST as i32).contains(&env.get_array_length(value)?){return Err("E_LIMIT: architecture construction input".into());}
        }
        let proposal=env.convert_byte_array(&proposal)?;let plan=env.convert_byte_array(&plan)?;
        let cancel=AtomicBool::new(false);
        let mut limits=Limits::default();limits.memory_bytes=limits.memory_bytes.min(admission.memory_limit());
        let mut budget=Budget::new(limits,&cancel);
        budget.charge((proposal.len()+plan.len())as u64,0)?;
        let proposal:StrictValue=serde_json::from_slice(&proposal)?;let plan:StrictValue=serde_json::from_slice(&plan)?;
        let built=construct_architecture(&proposal.0,&plan.0,&mut budget)?;
        let size=host::count_json(&built,REQUEST as u64,&cancel)?;
        let bytes=host::encode_json(&built,size,&cancel)?;
        Ok(env.byte_array_from_slice(&bytes)?.into_raw())
    }));
    match result{
        Ok(Ok(reply))=>reply,
        failure=>{
            let message=match failure{Ok(Err(error))=>error.to_string(),_=>"E_INTERNAL: architecture construction interrupted".into()};
            let _=env.throw_new("java/io/IOException",message);std::ptr::null_mut()
        }
    }
}
