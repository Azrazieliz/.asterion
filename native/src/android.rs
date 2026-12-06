//! JNI transport for the shared native library. Exceptions retain the native diagnostic.
use crate::{host, Result};
use jni::{
    objects::{JClass, JString},
    sys::{jbyteArray, jint, jintArray, jlong, jstring},
    JNIEnv,
};
use std::panic::{catch_unwind, AssertUnwindSafe};
fn boundary<T: Default>(mut env: JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<T>) -> T {
    match catch_unwind(AssertUnwindSafe(|| f(&mut env))) {
        Ok(Ok(value)) => value,
        other => {
            let msg = match other {
                Ok(Err(e)) => e.to_string(),
                _ => "E_INTERNAL: panic".into(),
            };
            let _ = env.throw_new("java/io/IOException", msg);
            T::default()
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_open0(
    env: JNIEnv,
    _: JClass,
    path: JString,
    opts: JString,
) -> jlong {
    boundary(env, |e| {
        let path: String = e.get_string(&path)?.into();
        let opts: String = e.get_string(&opts)?.into();
        if opts.len()>4<<20{return Err("E_LIMIT: native open options".into());}
        Ok(host::open(&path, &host::parse_control(opts.as_bytes())?)? as jlong)
    })
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_request0(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    q: JString,
) -> jstring {
    boundary(env, |e| {
        let q: String = e.get_string(&q)?.into();
        if q.len() > 4 << 20 {
            return Err("E_LIMIT".into());
        }
        let encoded=host::request_encoded(id as u64,q.as_bytes(),4)?;
        Ok(e.new_string(String::from_utf8(encoded)?)?.into_raw())
    })
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_range0(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    name: JString,
    start: jlong,
    end: jlong,
) -> jbyteArray {
    boundary(env, |e| {
        let name: String = e.get_string(&name)?.into();
        let data = host::range(id as u64, &name, start.try_into()?, end.try_into()?)?;
        Ok(e.byte_array_from_slice(&data)?.into_raw())
    })
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_frame0(
    env: JNIEnv,
    _: JClass,
    id: jlong,
    w: jint,
    h: jint,
) -> jintArray {
    boundary(env, |e| {
        let bytes = host::frame(id as u64, w.try_into()?, h.try_into()?)?;
        let pixels: Vec<i32> = bytes
            .chunks_exact(4)
            .map(|p| i32::from_be_bytes([p[3], p[0], p[1], p[2]]))
            .collect();
        let out = e.new_int_array(pixels.len().try_into()?)?;
        e.set_int_array_region(&out, 0, &pixels)?;
        Ok(out.into_raw())
    })
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_close0(
    _: JNIEnv,
    _: JClass,
    id: jlong,
) {
    host::close(id as u64)
}
#[no_mangle]
pub extern "system" fn Java_org_asterion_runtime_NativePackage_cancel0(
    _: JNIEnv,
    _: JClass,
    id: jlong,
) {
    host::cancel(id as u64)
}
