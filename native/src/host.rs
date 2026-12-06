//! Stable host ABI. Only host-supplied paths enter the linker. Package expressions cannot open handles.
use crate::{
    scene::{render, AccessibleNode, Hit},
    session::Session,
    Result,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
};
struct State {
    session: HostSession,
    hits: Vec<Hit>,
    semantics: Vec<AccessibleNode>,
    frame_id: u64,
    viewport:[u32;2],
}
struct Host {
    state: Mutex<State>,
    cancel: Arc<AtomicBool>,
}
enum HostSession { Legacy(Session), Native(crate::native_session::NativeSession) }
type Registry = Mutex<BTreeMap<u64, Arc<Host>>>;
static REGISTRY: OnceLock<Registry> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
fn handles() -> &'static Registry {
    REGISTRY.get_or_init(Default::default)
}
fn get(id: u64) -> Result<Arc<Host>> {
    handles()
        .lock()
        .map_err(|_| "E_INTERNAL")?
        .get(&id)
        .cloned()
        .ok_or_else(|| "E_HANDLE: closed".into())
}
pub fn open(path: &str, options: &Value) -> Result<u64> {
    if let Some(create) = options.get("create") {
        if !create.is_object() || options["edit"] != true {
            return Err("E_PERMISSION: explicit edit grant required for creation".into());
        }
        let id = create["id"].as_str().ok_or("E_TYPE: package identity")?;
        let profile = create
            .get("profile")
            .map(|p| p.as_str().ok_or("E_TYPE: profile"))
            .transpose()?
            .unwrap_or("intelligence");
        crate::Package::create_blank(Path::new(path), id, profile)?;
    }
    let s=if crate::native_session::recognizes(Path::new(path))?{
        HostSession::Native(crate::native_session::NativeSession::open(Path::new(path),options)?)
    }else{
        let dependencies = options
            .get("dependencies")
            .map(|v| serde_json::from_value::<Vec<PathBuf>>(v.clone()))
            .transpose()?
            .unwrap_or_default();
        let mut s = Session::open(Path::new(path),&dependencies,options["edit"] == true,options["wasm"] == true)?;
        s.reading = options["presentation"] != false;
        if s.reading {s.reading_home()?;}
        HostSession::Legacy(s)
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    handles().lock().map_err(|_| "E_INTERNAL")?.insert(
        id,
        Arc::new(Host {
            state: Mutex::new(State {
                session: s,
                hits: vec![],
                semantics: vec![],
                frame_id:0,
                viewport:[0,0],
            }),
            cancel: Arc::new(AtomicBool::new(false)),
        }),
    );
    Ok(id)
}
pub fn request(id: u64, q: &Value) -> Result<Value> {
    let host = get(id)?;
    let mut state = host.state.lock().map_err(|_| "E_INTERNAL")?;
    host.cancel.store(false, Ordering::Relaxed);
    if q["method"]=="accessibilityTree"{
        return Ok(json!({"frame":state.frame_id,"viewport":state.viewport,
            "nodes":state.semantics.iter().map(AccessibleNode::as_json).collect::<Vec<_>>() }));
    }
    let q = if q["method"]=="accessibilityAction" {
        if q["frame"].as_u64()!=Some(state.frame_id){return Err("E_CONFLICT: stale accessibility frame".into());}
        let at=usize::try_from(q["index"].as_u64().ok_or("E_TYPE")?)?;
        state.semantics.get(at).and_then(|n|n.action.clone()).ok_or("E_SCOPE: unavailable accessibility action")?
    } else if q["method"] == "pointer" {
        let x = q["x"].as_f64().ok_or("E_TYPE")? as f32;
        let y = q["y"].as_f64().ok_or("E_TYPE")? as f32;
        let start = [
            q["fromX"].as_f64().unwrap_or(x as f64) as f32,
            q["fromY"].as_f64().unwrap_or(y as f64) as f32,
        ];
        let Some(action) = crate::scene::gesture(&state.hits, start, [x, y]) else {
            return Ok(Value::Null);
        };
        action
    } else {
        q.clone()
    };
    let result=match &mut state.session{
        HostSession::Legacy(session)=>session.request(&q,&host.cancel)?,
        HostSession::Native(session)=>session.request(&q,host.cancel.clone())?,
    };
    if !matches!(
        q["method"].as_str(),
        Some("viewState" | "inspect" | "object" | "capabilities")
    ) {
        state.hits.clear();
        state.semantics.clear();
    }
    Ok(result)
}
pub fn frame(id: u64, w: u32, h: u32) -> Result<Vec<u8>> {
    let host = get(id)?;
    let mut state = host.state.lock().map_err(|_| "E_INTERNAL")?;
    host.cancel.store(false, Ordering::Relaxed);
    let result=match &state.session{
        HostSession::Legacy(session)=>render(session,w,h,&host.cancel)?,
        HostSession::Native(session)=>crate::neutral_view::render(session,w,h,&host.cancel)?,
    };
    state.hits = result.hits;
    state.semantics=result.semantics;
    state.frame_id=state.frame_id.wrapping_add(1);
    state.viewport=[w,h];
    Ok(result.pixels.take())
}
pub fn range(id: u64, name: &str, start: u64, end: u64) -> Result<Vec<u8>> {
    let host = get(id)?;
    let state = host.state.lock().map_err(|_| "E_INTERNAL")?;
    host.cancel.store(false, Ordering::Relaxed);
    match &state.session{
        HostSession::Legacy(session)=>session.resource(name,start,end),
        HostSession::Native(session)=>{
            let mut budget=crate::operative::Budget::new(session.host_limits.clone(),&host.cancel);
            session.resource_bounded(name,start,end,&mut budget)
        },
    }
}
pub fn object_frame(id:u64,q:&Value,w:u32,h:u32)->Result<Vec<u8>>{
    let host=get(id)?;let state=host.state.lock().map_err(|_|"E_INTERNAL")?;
    host.cancel.store(false,Ordering::Relaxed);
    match &state.session{
        HostSession::Native(session)=>Ok(session.render_object(q,w,h,&host.cancel)?.pixels.take()),
        HostSession::Legacy(_)=>Err("E_UNSUPPORTED: native object viewport requires a neutral file".into()),
    }
}
pub fn close(id: u64) {
    if let Ok(mut r) = handles().lock() {
        if let Some(h) = r.remove(&id) {
            h.cancel.store(true, Ordering::Relaxed)
        }
    }
}
pub fn cancel(id: u64) {
    if let Ok(h) = get(id) {
        h.cancel.store(true, Ordering::Relaxed)
    }
}
#[repr(C)]
pub struct AstBuffer {
    pub data: *mut u8,
    pub len: usize,
    pub status: i32,
}
fn buffer(bytes: Vec<u8>, status: i32) -> AstBuffer {
    let mut b = bytes.into_boxed_slice();
    let out = AstBuffer {
        data: b.as_mut_ptr(),
        len: b.len(),
        status,
    };
    std::mem::forget(b);
    out
}
fn guard(f: impl FnOnce() -> Result<Vec<u8>>) -> AstBuffer {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(b)) => buffer(b, 0),
        Ok(Err(e)) => buffer(e.to_string().into_bytes(), 1),
        Err(_) => buffer(b"E_INTERNAL: panic".to_vec(), 1),
    }
}
unsafe fn input<'a>(data: *const u8, len: usize) -> Result<&'a str> {
    if len > 4 << 20 || data.is_null() {
        return Err("E_LIMIT: input".into());
    }
    Ok(std::str::from_utf8(std::slice::from_raw_parts(data, len))?)
}
#[no_mangle]
pub extern "C" fn ast_abi_version() -> u32 {
    1
}
/// On success returns UTF-8 JSON with the handle. All C allocations use ast_free.
#[no_mangle]
pub unsafe extern "C" fn ast_open(data: *const u8, len: usize) -> AstBuffer {
    guard(|| {
        let q: Value = serde_json::from_str(input(data, len)?)?;
        let id = open(q["path"].as_str().ok_or("E_TYPE")?, &q)?;
        Ok(serde_json::to_vec(&json!({"handle":id}))?)
    })
}
#[no_mangle]
pub unsafe extern "C" fn ast_request(id: u64, data: *const u8, len: usize) -> AstBuffer {
    guard(|| {
        if data.is_null()||len>64<<20{return Err("E_LIMIT: host request envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        if len>4<<20&&!matches!(q["method"].as_str(),Some("nativeConstruct"|"nativeStageCandidate"|"nativePublishCandidate"|"nativeTransaction"|"nativeEvolution"|"nativeTask")){
            return Err("E_LIMIT: ordinary native request".into());
        }
        Ok(serde_json::to_vec(&request(id,&q)?)?)
    })
}
/// File construction is deliberately a host entry point, never a mechanism
/// import or an operation available through a foreign native clip.
#[no_mangle]
pub unsafe extern "C" fn ast_construct(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: construction envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_construct::construct(&q,&AtomicBool::new(false))?)?)
    })
}
#[no_mangle]
pub unsafe extern "C" fn ast_stage_candidate(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: candidate staging envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_construct::stage_candidate(&q,&AtomicBool::new(false))?)?)
    })
}
#[no_mangle]
pub unsafe extern "C" fn ast_publish_candidate(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: candidate publication envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_construct::publish_candidate(&q,&AtomicBool::new(false))?)?)
    })
}
/// A host-authorized publication journal is separate from all file mechanisms.
#[no_mangle]
pub unsafe extern "C" fn ast_transaction(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: transaction envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_transactions::request(&q,&AtomicBool::new(false))?)?)
    })
}
#[no_mangle]
pub unsafe extern "C" fn ast_object_frame(id:u64,data:*const u8,len:usize,w:u32,h:u32)->AstBuffer{
    guard(||object_frame(id,&serde_json::from_str(input(data,len)?)?,w,h))
}
#[no_mangle]
pub unsafe extern "C" fn ast_evolution(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: independent evaluation envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_evolution::request(&q,&AtomicBool::new(false))?)?)
    })
}
/// Durable task control is a host capability. A task's file-owned stages run
/// only through an explicitly authorized live session, never this entry point.
#[no_mangle]
pub unsafe extern "C" fn ast_task(data:*const u8,len:usize)->AstBuffer{
    guard(||{
        if data.is_null()||len>64<<20{return Err("E_LIMIT: durable task envelope".into());}
        let q:Value=serde_json::from_slice(std::slice::from_raw_parts(data,len))?;
        Ok(serde_json::to_vec(&crate::native_tasks::request(&q,&AtomicBool::new(false))?)?)
    })
}
#[no_mangle]
pub extern "C" fn ast_frame(id: u64, w: u32, h: u32) -> AstBuffer {
    guard(|| frame(id, w, h))
}
#[no_mangle]
pub unsafe extern "C" fn ast_range(
    id: u64,
    name: *const u8,
    len: usize,
    start: u64,
    end: u64,
) -> AstBuffer {
    guard(|| range(id, input(name, len)?, start, end))
}
#[no_mangle]
pub extern "C" fn ast_cancel(id: u64) {
    cancel(id)
}
#[no_mangle]
pub extern "C" fn ast_close(id: u64) {
    close(id)
}
#[no_mangle]
pub unsafe extern "C" fn ast_free(data: *mut c_void, len: usize) {
    if !data.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            data.cast::<u8>(),
            len,
        )))
    }
}
