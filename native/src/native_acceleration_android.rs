//! Android host binding for generic accelerator configuration and disposable
//! compiled cache bytes. No file-owned program can call this ambient host API.
use crate::{native_acceleration as acceleration,Result};
use jni::{objects::{JByteArray,JClass,JString},sys::{jbyteArray,jint,jlong,jstring},JNIEnv};
use std::panic::{catch_unwind,AssertUnwindSafe};
fn boundary<T:Default>(mut env:JNIEnv,f:impl FnOnce(&mut JNIEnv)->Result<T>)->T{match catch_unwind(AssertUnwindSafe(||f(&mut env))){Ok(Ok(value))=>value,other=>{let reason=match other{Ok(Err(error))=>error.to_string(),_=>"E_INTERNAL: accelerator host boundary".to_owned()};let _=env.throw_new("java/io/IOException",reason);T::default()}}}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_initialize0(env:JNIEnv,_:JClass,path:JString){boundary(env,|env|{let path:String=env.get_string(&path)?.into();acceleration::configure_android_library_directory(&path)})}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_import0(env:JNIEnv,_:JClass,backend:JString,bytes:JByteArray){boundary(env,|env|{let name:String=env.get_string(&backend)?.into();let length=env.get_array_length(&bytes)?;if length<0||length>64<<20{return Err("E_RESOURCE_EXHAUSTED: bounded compiled cache import".into());}let bytes=env.convert_byte_array(&bytes)?;acceleration::import_cache(&name,&bytes)})}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_export0(env:JNIEnv,_:JClass,backend:JString,maximum:jlong)->jbyteArray{boundary(env,|env|{let name:String=env.get_string(&backend)?.into();let maximum=u64::try_from(maximum)?;if maximum>64<<20{return Err("E_RESOURCE_EXHAUSTED: compiled cache export grant".into());}let bytes=acceleration::export_cache(&name,maximum)?;Ok(env.byte_array_from_slice(&bytes)?.into_raw())})}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_thermal0(env:JNIEnv,_:JClass,status:jint){boundary(env,|_|acceleration::set_thermal_status(u32::try_from(status)?))}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_trim0(_:JNIEnv,_:JClass){acceleration::trim();}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativeAcceleration_assemble0(env:JNIEnv,_:JClass,plan:JString,observations:JString,options:JString,now:jlong,maximum:jlong)->jstring{boundary(env,|env|{
    let maximum=usize::try_from(maximum)?;if maximum==0{return Err("E_RESOURCE: independent qualification assembly memory grant".into());}
    let plan:String=env.get_string(&plan)?.into();let observations:String=env.get_string(&observations)?.into();let options:String=env.get_string(&options)?.into();
    if plan.len().checked_add(observations.len()).and_then(|v|v.checked_add(options.len())).and_then(|v|v.checked_mul(8)).is_none_or(|v|v>maximum){return Err("E_RESOURCE_EXHAUSTED: bounded independent qualification source data".into());}
    let plan:serde_json::Value=serde_json::from_str(&plan)?;let observations:Vec<serde_json::Value>=serde_json::from_str(&observations)?;let options:serde_json::Value=serde_json::from_str(&options)?;
    let trust=crate::native_construct::trust(&options)?;let result=acceleration::assemble_qualification_candidate(&plan,&observations,&trust,u64::try_from(now)?)?;
    let encoded=serde_json::to_string(&result)?;if encoded.len()>maximum/4{return Err("E_RESOURCE_EXHAUSTED: numerical qualification candidate output".into());}Ok(env.new_string(encoded)?.into_raw())
})}
