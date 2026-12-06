//! Portable Wasm Core mechanism execution with a finite native handle ABI.
//! Generic imports expose bytes, scoped calls, bounded math and named seeded
//! randomness. Filesystem, network, process, clock and WASI imports are absent.
use crate::Result;
use sha2::{Digest,Sha256};
use std::collections::{BTreeMap,BTreeSet};
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
use wasmi::{Caller,Config,Engine,EnforcedLimits,Linker,Module,ResumableCall,
    Store,StoreLimits,StoreLimitsBuilder,Val};

pub const ABI:&str="asterion.native/1";
pub const IMPORTS:[&str;7]=["length","read","allocate","write","request","random","yield"];
#[derive(Clone,Debug)]
pub struct Policy {
    pub module_bytes:usize,pub wasm_memory:usize,pub handle_bytes:usize,
    pub handles:usize,pub output_bytes:usize,pub fuel:u64,pub host_work:u64,
    pub request_work:u64,pub allowed_imports:BTreeSet<String>,pub seed:[u8;32],
    pub total_memory:usize,pub runtime_reservation:usize,
}
pub trait NativeCalls:Send {
    /// kind 0=query, 1=invoke, 2=generic numeric/geometry/DSP/codec operation.
    /// The caller validates typed contracts, lease scope and native postconditions.
    /// The implementation must interrupt before exceeding `maximum_work`.
    fn call(&mut self,kind:u32,input:&[u8],maximum_work:u64,cancel:&AtomicBool)->Result<(Vec<u8>,u64)>;
    fn call_bounded(&mut self,kind:u32,input:&[u8],maximum_work:u64,maximum_memory:u64,cancel:&AtomicBool)->Result<(Vec<u8>,u64)>;
}
struct Buffer {bytes:Vec<u8>,writable:bool}
struct State {
    limits:StoreLimits,policy:Policy,buffers:BTreeMap<i32,Buffer>,next:i32,
    bytes:usize,work:u64,random:BTreeMap<u32,u64>,calls:Box<dyn NativeCalls>,
    cancel:Arc<AtomicBool>,fault:Option<String>,receipts:Vec<serde_json::Value>,
}
impl State {
    fn valid(&self)->Result<()> {
        if self.cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native mechanism".into());}
        if self.fault.is_some(){return Err("E_COMPONENT: earlier ABI fault".into());}Ok(())
    }
    fn charge(&mut self,cost:u64)->Result<()> {
        self.valid()?;
        self.work=self.work.checked_add(cost).filter(|x|*x<=self.policy.host_work).ok_or("E_RESOURCE_EXHAUSTED: host work")?;
        Ok(())
    }
    fn scratch(&self,length:usize)->Result<()> {
        self.bytes.checked_add(self.policy.wasm_memory).and_then(|n|n.checked_add(self.policy.runtime_reservation))
            .and_then(|n|n.checked_add(length)).filter(|n|*n<=self.policy.total_memory).ok_or("E_RESOURCE_EXHAUSTED: aggregate native invocation memory")?;Ok(())
    }
    fn admit_buffer(&mut self,length:usize)->Result<i32> {
        self.valid()?;
        if self.buffers.len()>=self.policy.handles {return Err("E_RESOURCE_EXHAUSTED: handle count".into());}
        self.scratch(length)?;
        let total=self.bytes.checked_add(length).filter(|n|*n<=self.policy.handle_bytes).ok_or("E_RESOURCE_EXHAUSTED: handle bytes")?;
        let id=self.next;self.next=self.next.checked_add(1).ok_or("E_RESOURCE_EXHAUSTED: handle IDs")?;
        self.bytes=total;Ok(id)
    }
    fn reserve(&mut self,length:usize,writable:bool)->Result<i32> {
        let id=self.admit_buffer(length)?;self.buffers.insert(id,Buffer{bytes:vec![0;length],writable});Ok(id)
    }
    fn insert(&mut self,bytes:Vec<u8>,writable:bool)->Result<i32> {
        let id=self.admit_buffer(bytes.len())?;self.buffers.insert(id,Buffer{bytes,writable});Ok(id)
    }
    fn fail(&mut self,error:impl ToString)->i32 {if self.fault.is_none(){self.fault=Some(error.to_string());}-1}
}
fn bounds(offset:i64,length:i32)->Result<(usize,usize)> {
    let start=usize::try_from(offset)?;let length=usize::try_from(length)?;
    let end=start.checked_add(length).ok_or("E_LIMIT: handle extent")?;Ok((start,end))
}
fn memory(caller:&Caller<'_,State>)->Result<wasmi::Memory> {
    caller.get_export("memory").and_then(|e|e.into_memory()).ok_or_else(||"E_COMPONENT: exported memory required".into())
}
fn length(mut caller:Caller<'_,State>,id:i32)->i64 {
    let result=(||{caller.data_mut().charge(1)?;
        Ok::<i64,Box<dyn std::error::Error>>(i64::try_from(caller.data().buffers.get(&id).ok_or("E_HANDLE: unknown buffer")?.bytes.len())?)})();
    match result{Ok(n)=>n,Err(e)=>{caller.data_mut().fail(e);-1}}
}
fn read(mut caller:Caller<'_,State>,id:i32,offset:i64,destination:i32,length:i32)->i32 {
    let result=(||{
        let (start,end)=bounds(offset,length)?;let destination=usize::try_from(destination)?;
        caller.data_mut().charge((end-start) as u64+1)?;
        caller.data().scratch(end-start)?;
        let bytes=caller.data().buffers.get(&id).ok_or("E_HANDLE: unknown read")?.bytes.get(start..end)
            .ok_or("E_RANGE: buffer read")?.to_vec();
        let memory=memory(&caller)?;memory.write(&mut caller,destination,&bytes)?;
        Ok::<_,Box<dyn std::error::Error>>(length)
    })();match result{Ok(n)=>n,Err(e)=>caller.data_mut().fail(e)}
}
fn allocate(mut caller:Caller<'_,State>,length:i64)->i32 {
    let result=(||{let length=usize::try_from(length)?;caller.data_mut().charge(length as u64+1)?;
        caller.data_mut().reserve(length,true)})();
    match result{Ok(n)=>n,Err(e)=>caller.data_mut().fail(e)}
}
fn write(mut caller:Caller<'_,State>,id:i32,offset:i64,source:i32,length:i32)->i32 {
    let result=(||{
        let (start,end)=bounds(offset,length)?;let source=usize::try_from(source)?;
        caller.data_mut().charge((end-start) as u64+1)?;
        caller.data().scratch(end-start)?;
        let buffer=caller.data().buffers.get(&id).ok_or("E_HANDLE: unknown write")?;
        if !buffer.writable||end>buffer.bytes.len(){return Err("E_PERMISSION: immutable or out-of-range buffer".into());}
        let mut bytes=vec![0;end-start];memory(&caller)?.read(&caller,source,&mut bytes)?;
        caller.data_mut().buffers.get_mut(&id).ok_or("E_HANDLE: write buffer")?.bytes[start..end].copy_from_slice(&bytes);
        Ok::<_,Box<dyn std::error::Error>>(length)
    })();match result{Ok(n)=>n,Err(e)=>caller.data_mut().fail(e)}
}
fn request(mut caller:Caller<'_,State>,kind:i32,input:i32)->i32 {
    let result=(||{
        if !(0..=2).contains(&kind){return Err("E_PERMISSION: unknown native effect".into());}
        let state=caller.data_mut();state.valid()?;
        let input_length=state.buffers.get(&input).ok_or("E_HANDLE: request")?.bytes.len();state.scratch(input_length)?;
        let input=state.buffers.get(&input).ok_or("E_HANDLE: request")?.bytes.clone();
        let cap=state.policy.request_work.min(state.policy.host_work.saturating_sub(state.work));
        if cap==0{return Err("E_RESOURCE_EXHAUSTED: foreign call".into());}
        // Reserve the entire admitted slice before invoking foreign work.
        state.charge(cap)?;
        let held=state.bytes.checked_add(state.policy.wasm_memory).and_then(|n|n.checked_add(state.policy.runtime_reservation))
            .and_then(|n|n.checked_add(input.len())).ok_or("E_RESOURCE_EXHAUSTED: native call reservation")?;
        let available=state.policy.total_memory.checked_sub(held).filter(|n|*n>0).ok_or("E_RESOURCE_EXHAUSTED: nested native memory grant")?;
        let (output,spent)=state.calls.call_bounded(kind as u32,&input,cap,available as u64,&state.cancel)?;
        if spent>cap{return Err("E_RESOURCE_EXHAUSTED: foreign work exceeded reservation".into());}
        state.valid()?;state.work-=cap-spent;
        if output.len()>state.policy.output_bytes{return Err("E_RESOURCE_EXHAUSTED: native return bytes".into());}
        state.scratch(input.len().checked_add(output.len()).ok_or("E_RESOURCE_EXHAUSTED: call result extent")?)?;
        state.receipts.push(serde_json::json!({"kind":kind,"inputSha256":format!("{:x}",Sha256::digest(&input)),
            "outputSha256":format!("{:x}",Sha256::digest(&output)),"work":spent}));
        state.insert(output,false)
    })();match result{Ok(n)=>n,Err(e)=>caller.data_mut().fail(e)}
}
fn random(mut caller:Caller<'_,State>,stream:i32,destination:i32,length:i32)->i32 {
    let result=(||{
        let length=usize::try_from(length)?;let destination=usize::try_from(destination)?;
        if length>caller.data().policy.output_bytes{return Err("E_RESOURCE_EXHAUSTED: random output".into());}
        caller.data_mut().charge(length as u64+1)?;
        caller.data().scratch(length)?;
        let mut bytes=Vec::with_capacity(length);
        while bytes.len()<length {
            let state=caller.data_mut();let counter=state.random.entry(stream as u32).or_default();
            let mut h=Sha256::new();h.update(b"ASTERION/named-random/1\0");h.update(state.policy.seed);
            h.update(stream.to_le_bytes());h.update(counter.to_le_bytes());
            *counter=counter.checked_add(1).ok_or("E_LIMIT: random counter")?;
            let block=h.finalize();let n=(length-bytes.len()).min(32);bytes.extend_from_slice(&block[..n]);
        }
        memory(&caller)?.write(&mut caller,destination,&bytes)?;Ok::<_,Box<dyn std::error::Error>>(length as i32)
    })();match result{Ok(n)=>n,Err(e)=>caller.data_mut().fail(e)}
}
fn cooperative_yield(mut caller:Caller<'_,State>)->i32 {
    match caller.data_mut().charge(1){Ok(())=>0,Err(e)=>caller.data_mut().fail(e)}
}
pub struct Outcome {pub bytes:Vec<u8>,pub receipt:serde_json::Value}
pub fn invoke(body:&[u8],body_sha256:&str,entry:&str,inputs:Vec<Vec<u8>>,policy:Policy,
              calls:Box<dyn NativeCalls>,cancel:Arc<AtomicBool>)->Result<Outcome> {
    if body.len()>policy.module_bytes || policy.fuel==0 || policy.handles==0 ||
        format!("{:x}",Sha256::digest(body))!=body_sha256 {return Err("E_INTEGRITY: portable body or budget".into());}
    if inputs.len()>policy.handles {return Err("E_RESOURCE_EXHAUSTED: native inputs".into());}
    if policy.wasm_memory.checked_add(policy.runtime_reservation).and_then(|n|n.checked_add(policy.handle_bytes)).is_none_or(|n|n>policy.total_memory)||
        body.len()>policy.runtime_reservation{return Err("E_RESOURCE_EXHAUSTED: invalid aggregate sandbox reservation".into());}
    if policy.allowed_imports.iter().any(|x|!IMPORTS.contains(&x.as_str())) {return Err("E_PERMISSION: undeclared ABI import".into());}
    let mut config=Config::default();config.consume_fuel(true).enforced_limits(EnforcedLimits::strict());
    let engine=Engine::new(&config);let module=Module::new(&engine,body)?;
    for import in module.imports() {
        if import.module()!=ABI || !policy.allowed_imports.contains(import.name()) {
            return Err("E_PERMISSION: portable mechanism import".into());
        }
    }
    let limits=StoreLimitsBuilder::new().memory_size(policy.wasm_memory).table_elements(4096)
        .instances(1).memories(1).tables(1).build();
    let mut state=State{limits,policy,buffers:BTreeMap::new(),next:1,bytes:0,work:0,
        random:BTreeMap::new(),calls,cancel,fault:None,receipts:Vec::new()};
    let mut ids=Vec::new();for input in inputs{ids.push(state.insert(input,false)?);}
    // Handle zero is deliberately never valid. The invocation receives a CBOR
    // vector of input handle IDs through another immutable native handle.
    let args=crate::neutral::cbor::Value::Array(ids.iter().map(|x|crate::neutral::cbor::Value::Unsigned(*x as u64)).collect());
    let args=crate::neutral::cbor::encode(&args,Default::default())?;let argument=state.insert(args,false)?;
    let mut granted=state.policy.fuel.min(16384);let total=state.policy.fuel;
    let mut store=Store::new(&engine,state);store.limiter(|s|&mut s.limits);store.set_fuel(granted)?;
    let mut linker=Linker::new(&engine);
    linker.func_wrap(ABI,"length",length)?;linker.func_wrap(ABI,"read",read)?;
    linker.func_wrap(ABI,"allocate",allocate)?;linker.func_wrap(ABI,"write",write)?;
    linker.func_wrap(ABI,"request",request)?;linker.func_wrap(ABI,"random",random)?;
    linker.func_wrap(ABI,"yield",cooperative_yield)?;
    let instance=linker.instantiate(&mut store,&module)?.ensure_no_start(&mut store)?;
    let function=instance.get_func(&store,entry).ok_or("E_COMPONENT: missing mechanism export")?;
    let mut result=[Val::I32(0)];let mut status=function.call_resumable(&mut store,&[Val::I32(argument)],&mut result)?;
    loop {
        store.data().valid()?;
        match status {
            ResumableCall::Finished=>break,
            ResumableCall::HostTrap(_)=>return Err("E_COMPONENT: native host trap".into()),
            ResumableCall::OutOfFuel(call)=>{
                let remaining=store.get_fuel()?;
                let amount=16384.max(call.required_fuel().saturating_sub(remaining)).min(total-granted);
                if amount==0{return Err("E_RESOURCE_EXHAUSTED: portable fuel".into());}
                granted+=amount;store.set_fuel(remaining+amount)?;status=call.resume(&mut store,&mut result)?;
            }
        }
    }
    let result=result[0].i32().ok_or("E_COMPONENT: native result handle")?;
    let length=store.data().buffers.get(&result).ok_or("E_HANDLE: returned native object")?.bytes.len();store.data().scratch(length)?;
    let bytes=store.data().buffers.get(&result).ok_or("E_HANDLE: returned native object")?.bytes.clone();
    if bytes.len()>store.data().policy.output_bytes{return Err("E_RESOURCE_EXHAUSTED: result bytes".into());}
    store.data().valid()?;
    Ok(Outcome{bytes,receipt:serde_json::json!({"abi":ABI,"body":body_sha256,"entry":entry,
        "fuel":granted-store.get_fuel()?,"hostWork":store.data().work,
        "seedCounters":store.data().random,"calls":store.data().receipts,
        "immutableInputHandles":ids,"outputPromotionAuthorized":false})})
}
