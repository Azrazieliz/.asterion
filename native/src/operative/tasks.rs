//! Durable host task scheduling. The journal stores work, never domain meaning.
//! An execution lease covers one bounded file-owned stage. Only its immutable
//! checkpoint can survive a process restart; no Wasm stack serialization is
//! claimed. Canonical files are changed only by the publication machinery.
use super::{canonical,digest,Budget,Limits};
use crate::{neutral::{ChunkKind,identity::Digest},Result};
use fs2::FileExt;
use rusqlite::{params,Connection,OptionalExtension,OpenFlags,Transaction,TransactionBehavior};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use sha2::{Digest as HashDigest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs::{File,OpenOptions},path::{Path,PathBuf},str::FromStr,
    sync::{Arc,atomic::{AtomicBool,Ordering}},time::Instant};

const FORMAT:&str="asterion.task/1";
const CHECKPOINT:&str="asterion.task-checkpoint/1";
const BLOB_BYTES:usize=256<<10;
const DB_RESERVATION:u64=8<<20;

#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resources{pub work:u64,pub memory_bytes:u64,pub read_bytes:u64,pub output_bytes:u64,pub wall_nanos:u64,pub cpu_nanos:u64}
impl Resources{
    fn values(&self)->[u64;6]{[self.work,self.memory_bytes,self.read_bytes,self.output_bytes,self.wall_nanos,self.cpu_nanos]}
    fn validate(&self)->Result<()>{if self.values().iter().any(|v|*v==0||*v>i64::MAX as u64){return Err("E_RESOURCE: each task resource reservation must be positive and representable".into());}Ok(())}
    pub fn within(&self,maximum:&Self)->bool{self.values().iter().zip(maximum.values()).all(|(value,max)|*value<=max)}
    fn plus(&self,other:&Self)->Result<Self>{let mut out=[0;6];for(index,(a,b))in self.values().iter().zip(other.values()).enumerate(){out[index]=a.checked_add(b).ok_or("E_RESOURCE: task reservation overflow")?;}
        Ok(Self{work:out[0],memory_bytes:out[1],read_bytes:out[2],output_bytes:out[3],wall_nanos:out[4],cpu_nanos:out[5]})}
    pub fn limits(&self)->Limits{Limits{work:self.work,memory_bytes:self.memory_bytes,read_bytes:self.read_bytes,output_bytes:self.output_bytes,depth:128,branches:self.work}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy{
    pub max_tasks:u64,pub max_running:u64,pub queue_scan:u32,pub max_dependencies:u32,pub max_record_bytes:u64,
    pub max_store_bytes:u64,pub capacity:Resources,
}
impl Default for Policy{fn default()->Self{Self{max_tasks:100_000,max_running:16,queue_scan:128,max_dependencies:4096,max_record_bytes:16<<20,max_store_bytes:16<<30,
    capacity:Resources{work:1_000_000_000,memory_bytes:256<<20,read_bytes:1<<30,output_bytes:256<<20,wall_nanos:3_600_000_000_000,cpu_nanos:3_600_000_000_000}}}}
impl Policy{fn validate(&self)->Result<()>{self.capacity.validate()?;
    if self.max_tasks==0||self.max_tasks>10_000_000||self.max_running==0||self.max_running>self.max_tasks||self.queue_scan==0||self.queue_scan>100_000||
        self.max_dependencies==0||self.max_dependencies>100_000||self.max_record_bytes==0||self.max_record_bytes>self.max_store_bytes||
        self.max_record_bytes>i32::MAX as u64-65536||self.max_store_bytes>i64::MAX as u64{return Err("E_RESOURCE: scheduler policy extent".into());}Ok(())}}

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin{pub namespace:String,pub revision:String,pub manifest:String,pub roots:BTreeSet<String>}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry{pub namespace:String,pub revision:String,pub operation:String,pub mechanism:String,pub body:String,pub contract:String,pub closure:String}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedStream{pub seed:String,pub counter:u64}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency{pub task:String,pub spec:String,pub stage:Option<u64>,pub checkpoint:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rebase{pub task:String,pub spec:String,pub checkpoint:String,pub reason:String,pub authorization:Value}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec{
    pub protocol:String,pub id:String,pub entry:Entry,pub request:Value,pub context:Value,pub pins:Vec<Pin>,
    pub streams:BTreeMap<String,SeedStream>,pub numeric_policy:Value,pub dependencies:Vec<Dependency>,
    pub priority:i32,pub resources:Resources,pub continuation_protocol:Option<String>,pub rebase:Option<Rebase>,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlobRef{pub digest:String,pub bytes:u64,pub kind:u16}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact{pub name:String,pub role:String,pub media_type:String,pub bytes:u64,pub sha256:String,pub chunks:Vec<BlobRef>,pub receipt:String}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint{
    pub protocol:String,pub task_spec:String,pub stage:u64,pub previous:Option<String>,pub phase:String,
    pub native_state:Value,pub continuation:Value,pub streams:BTreeMap<String,SeedStream>,
    pub dependency_fingerprints:BTreeMap<String,String>,pub artifacts:Vec<String>,pub receipt:String,
    pub numeric_policy:String,pub execution_status:String,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskState{
    pub id:String,pub spec:String,pub ordinal:u64,pub priority:i32,pub status:String,pub checkpoint:String,
    pub stage:u64,pub fence:u64,pub worker:Option<String>,pub claim:Option<String>,pub reason:Option<String>,
}
#[derive(Clone,Debug)]
pub struct StageCall{
    pub spec:TaskSpec,pub spec_digest:String,pub prior:Checkpoint,pub checkpoint_digest:String,
    pub stage:u64,pub fence:u64,pub idempotence_key:String,pub dependency_fingerprints:BTreeMap<String,String>,
    pub artifacts:BTreeMap<String,Artifact>,pub resources:Resources,
}
pub struct OwnedBytes{pub name:String,pub role:String,pub media_type:String,pub bytes:Vec<u8>,pub receipt:Value}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum StageStatus{Yielded,Paused,Completed,Failed}
impl StageStatus{fn name(self)->&'static str{match self{Self::Yielded=>"yielded",Self::Paused=>"paused",Self::Completed=>"completed",Self::Failed=>"failed"}}}
pub struct StageOutcome{
    pub status:StageStatus,pub phase:String,pub native_state:Value,pub continuation:Value,
    pub streams:BTreeMap<String,SeedStream>,pub outputs:Vec<OwnedBytes>,pub receipt:Value,
    /// Only the trusted execution adapter can attest this. The owning
    /// mechanism's effect contract and all actual imports must permit replay.
    pub pure:bool,pub work:u64,pub read_bytes:u64,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Timing{pub wall_nanos:u64,pub thread_cpu_nanos:u64,pub process_cpu_nanos:u64,pub process_cpu_is_shared:bool}

/// Admission is supplied by the actual native host. The scheduler cannot
/// interpret a model, verify a domain proposition or invent a source pin.
pub trait Admission{
    fn validate(&self,spec:&TaskSpec,prior:Option<&Checkpoint>,budget:&mut Budget<'_>)->Result<()>;
    fn rebase(&self,previous:&TaskSpec,checkpoint:&Checkpoint,next:&TaskSpec,budget:&mut Budget<'_>)->Result<()>;
    fn outcome(&self,call:&StageCall,outcome:&StageOutcome,budget:&mut Budget<'_>)->Result<()>;
}

fn identifier(value:&str)->Result<()>{if value.is_empty()||value.len()>160||!value.bytes().all(|v|v.is_ascii_alphanumeric()||matches!(v,b'-'|b'_')){return Err("E_IDENTITY: task journal identifier".into());}Ok(())}
fn hash(value:&str)->Result<()>{Digest::from_str(value)?;Ok(())}
fn active(status:&str)->bool{matches!(status,"running"|"pause_requested"|"cancel_requested"|"invalidate_requested")}
fn terminal(status:&str)->bool{matches!(status,"completed"|"failed"|"cancelled"|"invalidated")}
fn record_size(value:&Value,b:&mut Budget<'_>,maximum:u64)->Result<Vec<u8>>{
    let owned=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;let(native,encoded)=crate::native_program::canonical_extent(value,b.limits.memory_bytes,0)?;
    if encoded>maximum||owned.checked_add(native.checked_mul(2).ok_or("E_LIMIT: task metadata")?).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).is_none_or(|n|n>b.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: durable task metadata memory".into());}
    b.charge(encoded.div_ceil(32)+1,0)?;canonical(value)
}
fn state(db:&Connection,id:&str)->Result<Option<TaskState>>{
    identifier(id)?;Ok(db.query_row("SELECT id,spec,ordinal,priority,status,checkpoint,stage,fence,worker,claim,reason FROM tasks WHERE id=?1",[id],|row|Ok(TaskState{
        id:row.get(0)?,spec:row.get(1)?,ordinal:row.get(2)?,priority:row.get(3)?,status:row.get(4)?,checkpoint:row.get(5)?,stage:row.get(6)?,fence:row.get(7)?,worker:row.get(8)?,claim:row.get(9)?,reason:row.get(10)?,
    })).optional()?)
}
fn required_state(db:&Connection,id:&str)->Result<TaskState>{state(db,id)?.ok_or_else(||"E_UNAVAILABLE: task identity".into())}
fn read_blob(db:&Connection,reference:&BlobRef,start:u64,end:u64,b:&mut Budget<'_>)->Result<Vec<u8>>{
    hash(&reference.digest)?;if start>end||end>reference.bytes||end-start>b.limits.memory_bytes/4{return Err("E_RESOURCE_EXHAUSTED: task blob range".into());}
    let(kind,size):(u16,u64)=db.query_row("SELECT kind,bytes FROM blobs WHERE digest=?1",[&reference.digest],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if kind!=reference.kind||size!=reference.bytes||size>BLOB_BYTES as u64{return Err("E_INTEGRITY: task blob descriptor".into());}
    b.charge(size.div_ceil(32)+1,size)?;
    if size.checked_add(end-start).is_none_or(|n|n>b.limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: verified task blob memory".into());}
    let bytes:Vec<u8>=db.query_row("SELECT payload FROM blobs WHERE digest=?1",[&reference.digest],|r|r.get(0))?;
    if bytes.len()as u64!=size||Digest::chunk(ChunkKind(kind),&bytes).to_string()!=reference.digest{return Err("E_INTEGRITY: immutable task blob digest".into());}
    Ok(bytes[usize::try_from(start)?..usize::try_from(end)?].to_vec())
}
fn put_blob(db:&Connection,kind:u16,bytes:&[u8],b:&mut Budget<'_>)->Result<BlobRef>{
    if bytes.len()>BLOB_BYTES{return Err("E_LIMIT: task blob chunk extent".into());}b.charge((bytes.len()as u64).div_ceil(32)+1,0)?;
    let digest=Digest::chunk(ChunkKind(kind),bytes).to_string();let found:Option<(u16,u64)>=db.query_row("SELECT kind,bytes FROM blobs WHERE digest=?1",[&digest],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    if let Some((old_kind,old_size))=found{if old_kind!=kind||old_size!=bytes.len()as u64{return Err("E_INTEGRITY: task blob identity".into());}}
    else{db.execute("INSERT INTO blobs(digest,kind,bytes,payload) VALUES(?1,?2,?3,?4)",params![digest,kind,bytes.len()as u64,bytes])?;}
    Ok(BlobRef{digest,bytes:bytes.len()as u64,kind})
}
fn put_record(db:&Connection,value:&Value,policy:&Policy,b:&mut Budget<'_>)->Result<String>{
    let bytes=record_size(value,b,policy.max_record_bytes)?;let digest=Digest::chunk(ChunkKind::NATIVE,&bytes).to_string();
    let prior:Option<u64>=db.query_row("SELECT bytes FROM records WHERE digest=?1",[&digest],|r|r.get(0)).optional()?;
    if let Some(size)=prior{if size!=bytes.len()as u64{return Err("E_INTEGRITY: task record extent".into());}}
    else{db.execute("INSERT INTO records(digest,bytes,payload) VALUES(?1,?2,?3)",params![digest,bytes.len()as u64,bytes])?;}Ok(digest)
}
fn read_record(db:&Connection,id:&str,policy:&Policy,b:&mut Budget<'_>)->Result<Value>{
    hash(id)?;let size:u64=db.query_row("SELECT bytes FROM records WHERE digest=?1",[id],|r|r.get(0))?;
    if size>policy.max_record_bytes||size>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: retained task record memory".into());}b.charge(size.div_ceil(32)+1,size)?;
    let bytes:Vec<u8>=db.query_row("SELECT payload FROM records WHERE digest=?1",[id],|r|r.get(0))?;
    if bytes.len()as u64!=size||Digest::chunk(ChunkKind::NATIVE,&bytes).to_string()!=id{return Err("E_INTEGRITY: task record digest".into());}
    super::transactions::decode_json_bounded(&bytes,b)
}
fn spec(db:&Connection,record:&TaskState,p:&Policy,b:&mut Budget<'_>)->Result<TaskSpec>{let v:TaskSpec=serde_json::from_value(read_record(db,&record.spec,p,b)?)?;if v.id!=record.id{return Err("E_INTEGRITY: task specification identity".into());}Ok(v)}
fn checkpoint(db:&Connection,record:&TaskState,p:&Policy,b:&mut Budget<'_>)->Result<Checkpoint>{let v:Checkpoint=serde_json::from_value(read_record(db,&record.checkpoint,p,b)?)?;
    if v.protocol!=CHECKPOINT||v.task_spec!=record.spec||v.stage!=record.stage{return Err("E_INTEGRITY: task checkpoint scope".into());}Ok(v)}

fn validate_spec(spec:&TaskSpec,policy:&Policy,b:&mut Budget<'_>)->Result<()>{
    identifier(&spec.id)?;if spec.protocol!=FORMAT{return Err("E_PROTOCOL: durable task specification".into());}spec.resources.validate()?;
    if !spec.resources.within(&policy.capacity)||spec.resources.memory_bytes<=DB_RESERVATION{return Err("E_RESOURCE_EXHAUSTED: task reservation exceeds host capacity".into());}
    if spec.pins.is_empty()||spec.pins.len()>policy.max_dependencies as usize||spec.dependencies.len()>policy.max_dependencies as usize||spec.streams.is_empty()||spec.streams.len()>4096{return Err("E_RESOURCE_EXHAUSTED: task dependency/seed extent".into());}
    let mut pins=BTreeSet::new();for pin in &spec.pins{b.charge(1,0)?;crate::neutral::NamespaceId::from_str(&pin.namespace)?;hash(&pin.revision)?;hash(&pin.manifest)?;
        if pin.roots.is_empty()||!pins.insert((&pin.namespace,&pin.revision)){return Err("E_DEPENDENCY: exact unique task revision pins and closure roots".into());}for root in &pin.roots{hash(root)?;}}
    if !spec.pins.iter().any(|pin|pin.namespace==spec.entry.namespace&&pin.revision==spec.entry.revision&&pin.roots.contains(&spec.entry.closure)){return Err("E_DEPENDENCY: task entry is not in its owned pinned closure".into());}
    crate::neutral::SemanticId::from_str(&spec.entry.mechanism)?;for value in [&spec.entry.body,&spec.entry.contract,&spec.entry.closure]{hash(value)?;}
    if spec.entry.operation.is_empty()||spec.entry.operation.len()>4096{return Err("E_TYPE: task exported operation".into());}
    let mut dependencies=BTreeSet::new();for dependency in &spec.dependencies{identifier(&dependency.task)?;hash(&dependency.spec)?;
        if dependency.task==spec.id||!dependencies.insert(&dependency.task){return Err("E_DEPENDENCY: repeated or reflexive task dependency".into());}if let Some(hash_value)=&dependency.checkpoint{hash(hash_value)?;}}
    for(name,stream)in &spec.streams{identifier(name)?;crate::native_session::decode_hex::<32>(&stream.seed)?;}
    if spec.numeric_policy.is_null(){return Err("E_TYPE: explicit task numerical policy".into());}
    if spec.continuation_protocol.as_deref().is_some_and(|s|s!="asterion.continuation/1"){return Err("E_CAPABILITY: file-owned continuation protocol".into());}
    if let Some(rebase)=&spec.rebase{identifier(&rebase.task)?;hash(&rebase.spec)?;hash(&rebase.checkpoint)?;if rebase.reason.is_empty(){return Err("E_REBASE: explicit rebase reason".into());}}
    Ok(())
}

fn resolved_dependencies(db:&Connection,spec:&TaskSpec,previous:&Checkpoint,policy:&Policy,b:&mut Budget<'_>)->Result<Option<BTreeMap<String,String>>>{
    let mut result=BTreeMap::new();for dependency in &spec.dependencies{b.charge(1,0)?;let Some(record)=state(db,&dependency.task)? else{return Ok(None)};
        if record.spec!=dependency.spec{return Err("E_STALE: task dependency specification changed".into());}
        if matches!(record.status.as_str(),"cancelled"|"invalidated"|"cancel_requested"|"invalidate_requested"|"failed"){return Err("E_DEPENDENCY_INVALIDATED: upstream task cannot authorize promotion".into());}
        let pin=if let Some(stage)=dependency.stage{
            db.query_row("SELECT checkpoint FROM checkpoints WHERE task=?1 AND stage=?2",params![dependency.task,stage],|r|r.get::<_,String>(0)).optional()?
        }else if record.status=="completed"{Some(record.checkpoint.clone())}else{None};
        let Some(pin)=pin else{return Ok(None)};if dependency.checkpoint.as_ref().is_some_and(|expected|*expected!=pin){return Err("E_STALE: required dependency checkpoint differs".into());}
        if previous.dependency_fingerprints.get(&dependency.task).is_some_and(|old|*old!=pin){return Err("E_REBASE_REQUIRED: resumed dependency checkpoint changed".into());}
        // Verify bytes and scope, not merely a database key that names them.
        let checkpoint:Checkpoint=serde_json::from_value(read_record(db,&pin,policy,b)?)?;
        if checkpoint.task_spec!=dependency.spec||dependency.stage.is_some_and(|stage|checkpoint.stage!=stage){return Err("E_INTEGRITY: dependency checkpoint scope".into());}
        result.insert(dependency.task.clone(),pin);
    }Ok(Some(result))
}

pub struct Journal{root:PathBuf,db:Connection,policy:Policy,writable:bool}
pub struct RunLease{lock:File,root:PathBuf,pub call:StageCall,worker:String}
impl Drop for RunLease{fn drop(&mut self){let _=FileExt::unlock(&self.lock);}}
impl Journal{
    pub fn open(root:impl AsRef<Path>,policy:Policy,writable:bool,b:&mut Budget<'_>)->Result<Self>{
        policy.validate()?;b.check()?;if b.limits.memory_bytes<=DB_RESERVATION{return Err("E_RESOURCE_EXHAUSTED: native scheduler connection reservation".into());}
        let root=root.as_ref();if writable{std::fs::create_dir_all(root)?;std::fs::create_dir_all(root.join("leases"))?;}
        let flags=if writable{OpenFlags::SQLITE_OPEN_READ_WRITE|OpenFlags::SQLITE_OPEN_CREATE}else{OpenFlags::SQLITE_OPEN_READ_ONLY};
        let db=Connection::open_with_flags(root.join("tasks.sqlite3"),flags)?;db.busy_timeout(std::time::Duration::from_millis(0))?;
        db.pragma_update(None,"foreign_keys",true)?;db.pragma_update(None,"trusted_schema",false)?;db.pragma_update(None,"cache_size",-2048i64)?;db.pragma_update(None,"temp_store","FILE")?;
        db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH,i32::try_from(policy.max_record_bytes+65536)?);
        db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_SQL_LENGTH,65536);db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_EXPR_DEPTH,64);
        if writable{
            db.pragma_update(None,"journal_mode","WAL")?;db.pragma_update(None,"synchronous","FULL")?;
            let page:u64=db.pragma_query_value(None,"page_size",|r|r.get(0))?;db.pragma_update(None,"max_page_count",policy.max_store_bytes/page)?;
            db.execute_batch("CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY,value TEXT NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS records(digest TEXT PRIMARY KEY,bytes INTEGER NOT NULL CHECK(bytes>=0),payload BLOB NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS blobs(digest TEXT PRIMARY KEY,kind INTEGER NOT NULL,bytes INTEGER NOT NULL CHECK(bytes>=0),payload BLOB NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY,spec TEXT NOT NULL,ordinal INTEGER UNIQUE NOT NULL,priority INTEGER NOT NULL,status TEXT NOT NULL,checkpoint TEXT NOT NULL,
                    stage INTEGER NOT NULL,fence INTEGER NOT NULL,worker TEXT,claim TEXT,reason TEXT,work INTEGER NOT NULL DEFAULT 0,memory INTEGER NOT NULL DEFAULT 0,read_bytes INTEGER NOT NULL DEFAULT 0,output_bytes INTEGER NOT NULL DEFAULT 0,wall INTEGER NOT NULL DEFAULT 0,cpu INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS queue ON tasks(status,priority DESC,ordinal,id);
                CREATE TABLE IF NOT EXISTS dependencies(task TEXT NOT NULL,dependency TEXT NOT NULL,spec TEXT NOT NULL,stage INTEGER,checkpoint TEXT,PRIMARY KEY(task,dependency)) WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS dependents ON dependencies(dependency,task);
                CREATE TABLE IF NOT EXISTS pins(task TEXT NOT NULL,namespace TEXT NOT NULL,revision TEXT NOT NULL,manifest TEXT NOT NULL,PRIMARY KEY(task,namespace,revision)) WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS pin_users ON pins(namespace,revision,task);
                CREATE TABLE IF NOT EXISTS checkpoints(task TEXT NOT NULL,stage INTEGER NOT NULL,checkpoint TEXT NOT NULL,claim TEXT,PRIMARY KEY(task,stage)) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS calls(key TEXT PRIMARY KEY,scope TEXT NOT NULL,record TEXT NOT NULL) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS events(sequence INTEGER PRIMARY KEY,task TEXT NOT NULL,record TEXT NOT NULL);
                INSERT OR IGNORE INTO meta(key,value) VALUES('schema','asterion.task-journal/1');")?;
        }
        let version:String=db.query_row("SELECT value FROM meta WHERE key='schema'",[],|r|r.get(0))?;if version!="asterion.task-journal/1"{return Err("E_PROTOCOL: durable scheduler journal".into());}
        b.charge(64,0)?;Ok(Self{root:root.to_path_buf(),db,policy,writable})
    }
    fn write<T>(&mut self,b:&mut Budget<'_>,action:impl FnOnce(&Transaction<'_>,&Policy,&Path,&mut Budget<'_>)->Result<T>)->Result<T>{
        if !self.writable{return Err("E_PERMISSION: scheduler journal write capability".into());}b.check()?;
        let transaction=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result=action(&transaction,&self.policy,&self.root,b)?;b.check()?;
        let used:u64=transaction.query_row("SELECT COALESCE((SELECT SUM(bytes) FROM records),0)+COALESCE((SELECT SUM(bytes) FROM blobs),0)",[],|r|r.get(0))?;
        if used>self.policy.max_store_bytes{return Err("E_RESOURCE_EXHAUSTED: retained task bytes".into());}transaction.commit()?;Ok(result)
    }
    pub fn submit(&mut self,specification:TaskSpec,a:&dyn Admission,b:&mut Budget<'_>)->Result<TaskState>{
        validate_spec(&specification,&self.policy,b)?;a.validate(&specification,None,b)?;
        self.write(b,|db,policy,_,b|{
            let value=serde_json::to_value(&specification)?;let spec_hash=put_record(db,&value,policy,b)?;
            if let Some(old)=state(db,&specification.id)?{if old.spec!=spec_hash{return Err("E_CONFLICT: task idempotence key reused for different work".into());}return Ok(old);}
            let(count,ordinal):(u64,u64)=db.query_row("SELECT COUNT(*),COALESCE(MAX(ordinal)+1,0) FROM tasks",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
            b.charge(count+1,0)?;if count>=policy.max_tasks||ordinal>=i64::MAX as u64{return Err("E_RESOURCE_EXHAUSTED: task queue capacity".into());}
            // Dependencies must already exist. That gives every edge a smaller
            // immutable submission ordinal and makes cycles impossible.
            for dependency in &specification.dependencies{let prior=required_state(db,&dependency.task)?;if prior.spec!=dependency.spec{return Err("E_STALE: submitted dependency specification".into());}}
            if let Some(rebase)=&specification.rebase{let previous=required_state(db,&rebase.task)?;if previous.spec!=rebase.spec||previous.checkpoint!=rebase.checkpoint{return Err("E_REBASE: exact prior checkpoint required".into());}
                let old_spec=spec(db,&previous,policy,b)?;let old_checkpoint=checkpoint(db,&previous,policy,b)?;a.rebase(&old_spec,&old_checkpoint,&specification,b)?;}
            let receipt=put_record(db,&json!({"kind":"submitted","task":specification.id,"spec":spec_hash,"productAcceptance":false}),policy,b)?;
            let cp=Checkpoint{protocol:CHECKPOINT.into(),task_spec:spec_hash.clone(),stage:0,previous:None,phase:if specification.rebase.is_some(){"revalidate"}else{"start"}.into(),
                native_state:Value::Null,continuation:Value::Null,streams:specification.streams.clone(),dependency_fingerprints:BTreeMap::new(),artifacts:Vec::new(),receipt:receipt.clone(),
                numeric_policy:digest("task-numeric-policy",&specification.numeric_policy)?,execution_status:"pending".into()};
            let cp_hash=put_record(db,&serde_json::to_value(cp)?,policy,b)?;
            db.execute("INSERT INTO tasks(id,spec,ordinal,priority,status,checkpoint,stage,fence) VALUES(?1,?2,?3,?4,'queued',?5,0,0)",params![specification.id,spec_hash,ordinal,specification.priority,cp_hash])?;
            db.execute("INSERT INTO checkpoints(task,stage,checkpoint) VALUES(?1,0,?2)",params![specification.id,cp_hash])?;
            for dependency in &specification.dependencies{db.execute("INSERT INTO dependencies(task,dependency,spec,stage,checkpoint) VALUES(?1,?2,?3,?4,?5)",params![specification.id,dependency.task,dependency.spec,dependency.stage,dependency.checkpoint])?;}
            for pin in &specification.pins{db.execute("INSERT INTO pins(task,namespace,revision,manifest) VALUES(?1,?2,?3,?4)",params![specification.id,pin.namespace,pin.revision,pin.manifest])?;}
            db.execute("INSERT INTO events(task,record) VALUES(?1,?2)",params![specification.id,receipt])?;required_state(db,&specification.id)
        })
    }
    pub fn state(&self,id:&str,b:&mut Budget<'_>)->Result<Value>{b.charge(1,0)?;let record=required_state(&self.db,id)?;let specification=spec(&self.db,&record,&self.policy,b)?;let cp=checkpoint(&self.db,&record,&self.policy,b)?;
        let dependencies=resolved_dependencies(&self.db,&specification,&cp,&self.policy,b);
        let dependency_state=match dependencies{Ok(Some(pins))=>json!({"status":"available","fingerprints":pins}),Ok(None)=>json!({"status":"pending"}),Err(error)=>json!({"status":"invalidated","error":error.to_string()})};
        let value=json!({"task":record,"checkpoint":cp,"dependencies":dependency_state,"productAcceptance":"not established by the scheduler","continuationSemantics":"explicit file-owned stage boundary; no serialized VM stack"});b.output(&value)?;Ok(value)
    }
    pub fn specification(&self,id:&str,b:&mut Budget<'_>)->Result<TaskSpec>{b.charge(1,0)?;spec(&self.db,&required_state(&self.db,id)?,&self.policy,b)}
    pub fn list(&self,after:Option<u64>,limit:u32,b:&mut Budget<'_>)->Result<Value>{
        if limit==0||limit>self.policy.queue_scan{return Err("E_RESOURCE_EXHAUSTED: scheduler page size".into());}b.charge(u64::from(limit)+1,0)?;
        let mut query=self.db.prepare("SELECT id,ordinal FROM tasks WHERE ordinal>?1 ORDER BY ordinal LIMIT ?2")?;
        let rows=query.query_map(params![after.map(i64::try_from).transpose()?.unwrap_or(-1),u64::from(limit)+1],|row|Ok((row.get::<_,String>(0)?,row.get::<_,u64>(1)?)))?;
        let mut values=Vec::new();let mut next=None;let mut held=0u64;for row in rows{let(id,ordinal)=row?;if values.len()==limit as usize{break;}
            let value=serde_json::to_value(required_state(&self.db,&id)?)?;held=held.checked_add(crate::native_program::value_bytes(&value,b.limits.memory_bytes,0)?).filter(|n|*n<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: task page memory")?;
            next=Some(ordinal);values.push(value);
        }let result=json!({"tasks":values,"after":next,"order":"immutable submission ordinal"});b.output(&result)?;Ok(result)
    }
