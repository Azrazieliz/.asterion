//! Durable serializable revision-head transactions. Native content is immutable;
//! only an authorized complete head vector is published. Prepared remote work
//! stays blocked until a signed durable coordinator decision is available.
use super::{canonical,digest,Budget};
use super::contracts;
use crate::Result;
use fs2::FileExt;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use std::fs::{File,OpenOptions};
use std::io::Read;
use std::path::{Path,PathBuf};

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub struct HeadVector {pub epoch:u64,pub heads:BTreeMap<String,String>,pub transaction:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadGuard {
    pub namespace:String,pub revision:String,pub records:BTreeMap<String,String>,
    pub ranges:BTreeMap<String,String>,pub constraints:BTreeSet<String>,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub id:String,pub parent:HeadVector,pub heads:BTreeMap<String,String>,
    pub reads:Vec<ReadGuard>,pub writes:BTreeMap<String,BTreeSet<String>>,
    pub obligations:Vec<Value>,pub witnesses:BTreeSet<String>,
    pub authority:Value,pub retention_roots:BTreeSet<String>,pub coordinator:Option<String>,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum Decision {Commit,Abort}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionReceipt {
    pub transaction:String,pub proposal_digest:String,pub coordinator:String,
    pub decision:Decision,pub participants:BTreeMap<String,String>,pub signature:Value,
}
pub trait Admission {
    fn authorize(&self,proposal:&Proposal)->Result<()>;
    fn validate_read(&self,guard:&ReadGuard,current:&HeadVector)->Result<()>;
    fn verify_closure(&self,namespace:&str,revision:&str,roots:&BTreeSet<String>)->Result<()>;
    fn witness_state(&self,proposal:&Proposal)->Result<Value>;
    fn verify_decision(&self,receipt:&DecisionReceipt)->Result<()>;
}
fn identifier(id:&str)->Result<()> {
    if id.is_empty()||id.len()>160||!id.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'-'|b'_')) {
        return Err("E_TYPE: journal identifier".into());
    }Ok(())
}
fn read_json(path:&Path,cap:u64)->Result<Value> {
    let f=File::open(path)?;let mut data=Vec::new();f.take(cap+1).read_to_end(&mut data)?;
    if data.len() as u64>cap {return Err("E_LIMIT: journal size".into());}
    let v:Value=serde_json::from_slice(&data)?;
    if canonical(&v)?!=data {return Err("E_INTEGRITY: journal canonical bytes".into());}Ok(v)
}
fn durable_new(path:&Path,value:&Value)->Result<()> {
    let data=canonical(value)?;
    super::durable::create_immutable(path,&data)
}
pub struct Journal {root:PathBuf,lock:File}
impl Journal {
    pub fn open(root:impl AsRef<Path>)->Result<Self> {
        let root=root.as_ref();std::fs::create_dir_all(root)?;
        let lock=OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.join("LOCK"))?;
        Ok(Self{root:root.to_path_buf(),lock})
    }
    fn exclusive<T>(&self,f:impl FnOnce()->Result<T>)->Result<T> {
        FileExt::lock_exclusive(&self.lock)?;
        let result=f();let unlocked=FileExt::unlock(&self.lock);
        match result {Ok(v)=>{unlocked?;Ok(v)},Err(e)=>Err(e)}
    }
    fn current_unlocked(&self)->Result<HeadVector> {
        let pointer=read_json(&self.root.join("CURRENT"),4096)?;
        let hash=pointer["vector"].as_str().ok_or("E_INTEGRITY: vector pointer")?;identifier(hash)?;
        let raw=read_json(&self.root.join(format!("vector-{hash}.json")),64<<20)?;
        if digest("head-vector",&raw)?!=hash {return Err("E_INTEGRITY: head vector".into());}
        Ok(serde_json::from_value(raw)?)
    }
    fn publish_unlocked(&self,vector:&HeadVector,id:&str)->Result<()> {
        identifier(id)?;let value=serde_json::to_value(vector)?;let hash=digest("head-vector",&value)?;
        durable_new(&self.root.join(format!("vector-{hash}.json")),&value)?;
        let pending=self.root.join(format!("pointer-{id}.pending"));
        durable_new(&pending,&json!({"vector":hash}))?;
        super::durable::replace(&pending,&self.root.join("CURRENT"))
    }
    pub fn initialize(&self,heads:BTreeMap<String,String>,authorize:impl FnOnce(&HeadVector)->Result<()>)->Result<()> {
        let vector=HeadVector{epoch:0,heads,transaction:None};authorize(&vector)?;
        self.exclusive(||{
            if self.root.join("CURRENT").exists(){
                if self.current_unlocked()?!=vector {return Err("E_CONFLICT: journal already initialized".into());}
                return Ok(());
            }
            self.publish_unlocked(&vector,"genesis")
        })
    }
    pub fn current(&self)->Result<HeadVector> {self.exclusive(||self.current_unlocked())}
    fn reservations(&self,except:&str)->Result<BTreeSet<String>> {
        let mut reserved=BTreeSet::new();
        for item in std::fs::read_dir(&self.root)? {
            let item=item?;let name=item.file_name();let Some(name)=name.to_str() else{continue;};
            let Some(id)=name.strip_prefix("prepare-").and_then(|s|s.strip_suffix(".json")) else{continue;};
            if id==except||self.root.join(format!("done-{id}.json")).exists(){continue;}
            let proposal:Proposal=serde_json::from_value(read_json(&item.path(),64<<20)?)?;
            reserved.extend(proposal.heads.keys().cloned());
            reserved.extend(proposal.reads.iter().map(|r|r.namespace.clone()));
        }Ok(reserved)
    }
    fn validate(&self,p:&Proposal,a:&dyn Admission,b:&mut Budget<'_>)->Result<()> {
        identifier(&p.id)?;a.authorize(p)?;
        if p.heads.is_empty()||p.heads.iter().all(|(namespace,revision)|p.parent.heads.get(namespace)==Some(revision)){
            return Err("E_TYPE: transaction must declare an actual changed head".into());
        }
        let current=self.current_unlocked()?;
        // Full read epoch is guarded to prevent write skew, including empty
        // ranges and constraint reads. Compatible retries use the same ID.
        if current!=p.parent {return Err("E_CONFLICT: serializable head vector moved".into());}
        let reserved=self.reservations(&p.id)?;
        if p.heads.keys().chain(p.reads.iter().map(|r|&r.namespace)).any(|x|reserved.contains(x)) {
            return Err("E_PENDING: participant reserved by prepared transaction".into());
        }
        for r in &p.reads {b.charge(1,0)?;a.validate_read(r,&current)?;}
        for (namespace,revision) in &p.heads {
            b.charge(1,0)?;
            if !p.writes.contains_key(namespace){return Err("E_PERMISSION: undeclared write footprint".into());}
            a.verify_closure(namespace,revision,&p.retention_roots)?;
        }
        contracts::require_all(&p.obligations,&a.witness_state(p)?,b)?;Ok(())
    }
    pub fn prepare(&self,p:&Proposal,a:&dyn Admission,b:&mut Budget<'_>)->Result<String> {
        self.exclusive(||{
            let value=serde_json::to_value(p)?;
            identifier(&p.id)?;
            let path=self.root.join(format!("prepare-{}.json",p.id));
            if path.exists(){
                if canonical(&read_json(&path,64<<20)?)?!=canonical(&value)?{return Err("E_CONFLICT: prepared transaction identity reused".into());}
                a.authorize(p)?;
                return digest("prepared-proposal",&value);
            }
            self.validate(p,a,b)?;
            durable_new(&path,&value)?;
            // Staged closure retention is a durable participant reservation.
            durable_new(&self.root.join(format!("retain-{}.json",p.id)),&json!({"roots":p.retention_roots}))?;
            digest("prepared-proposal",&value)
        })
    }
    pub fn decide(&self,receipt:&DecisionReceipt,a:&dyn Admission)->Result<HeadVector> {
        a.verify_decision(receipt)?;identifier(&receipt.transaction)?;
        self.exclusive(||{
            let id=&receipt.transaction;
            let raw=read_json(&self.root.join(format!("prepare-{id}.json")),64<<20)?;
            if digest("prepared-proposal",&raw)?!=receipt.proposal_digest {return Err("E_INTEGRITY: decision proposal".into());}
            let p:Proposal=serde_json::from_value(raw)?;
            if p.coordinator.as_ref().is_some_and(|x|x!=&receipt.coordinator) {return Err("E_PERMISSION: coordinator mismatch".into());}
            durable_new(&self.root.join(format!("decision-{id}.json")),&serde_json::to_value(receipt)?)?;
            self.finish_unlocked(&p,receipt)
        })
    }
    fn finish_unlocked(&self,p:&Proposal,r:&DecisionReceipt)->Result<HeadVector> {
        let current=self.current_unlocked()?;
        let done=self.root.join(format!("done-{}.json",p.id));
        if done.exists(){
            let receipt=read_json(&done,4096)?;
            if receipt["proposal"]!=r.proposal_digest||receipt["decision"]!=serde_json::to_value(&r.decision)?{return Err("E_INTEGRITY: conflicting finished transaction".into());}
            return Ok(current);
        }
        let already_applied=p.heads.iter().all(|(namespace,revision)|current.heads.get(namespace)==Some(revision));
        let mut next=current.clone();
        next.epoch=next.epoch.checked_add(1).ok_or("E_LIMIT: commit epoch")?;
        next.heads.extend(p.heads.clone());next.transaction=Some(p.id.clone());
        if r.decision==Decision::Commit {
            // Prepared reservations cover every declared read/write namespace.
            // Unrelated committed heads can advance while a remote participant
            // waits; merging only this footprint preserves those independent
            // changes and prevents a durable COMMIT from becoming unapplyable.
            for namespace in p.heads.keys().chain(p.reads.iter().map(|read|&read.namespace)){
                if already_applied&&p.heads.contains_key(namespace){continue;}
                if current.heads.get(namespace)!=p.parent.heads.get(namespace){return Err("E_CONFLICT: reserved transaction dependency diverged".into());}
            }
            if !already_applied{self.publish_unlocked(&next,&p.id)?;}
        }
        durable_new(&done,&json!({"decision":r.decision,"proposal":r.proposal_digest}))?;
        Ok(if r.decision==Decision::Commit&&!already_applied{next}else{current})
    }
    pub fn recover(&self,a:&dyn Admission)->Result<Vec<Value>> {
        self.exclusive(||{
            let mut paths:Vec<_>=std::fs::read_dir(&self.root)?.map(|e|e.map(|e|e.path())).collect::<std::io::Result<_>>()?;paths.sort();
            let mut result=Vec::new();
            for path in paths {
                let Some(id)=path.file_name().and_then(|x|x.to_str()).and_then(|x|x.strip_prefix("prepare-")).and_then(|x|x.strip_suffix(".json")) else{continue;};
                if self.root.join(format!("done-{id}.json")).exists(){continue;}
                let p:Proposal=serde_json::from_value(read_json(&path,64<<20)?)?;
                let decision=self.root.join(format!("decision-{id}.json"));
                if !decision.exists(){result.push(json!({"transaction":id,"status":"prepared_pending_decision","historical":p.parent}));continue;}
                let r:DecisionReceipt=serde_json::from_value(read_json(&decision,64<<20)?)?;a.verify_decision(&r)?;
                if r.proposal_digest!=digest("prepared-proposal",&serde_json::to_value(&p)?)? {return Err("E_INTEGRITY: recovery decision".into());}
                let vector=self.finish_unlocked(&p,&r)?;result.push(json!({"transaction":id,"decision":r.decision,"vector":vector}));
            }Ok(result)
        })
    }
    /// The coordinator's signed common decision precedes every delivery. A
    /// retry may replay these exact bytes but cannot change a COMMIT to ABORT.
    pub fn record_coordinator(&self,id:&str,decision:&Value)->Result<()> {
        identifier(id)?;
        self.exclusive(||durable_new(&self.root.join(format!("coordinator-{id}.json")),decision))
    }
    pub fn coordinator_decision(&self,id:&str)->Result<Value> {
        identifier(id)?;
        self.exclusive(||read_json(&self.root.join(format!("coordinator-{id}.json")),64<<20))
    }
    pub fn prepared(&self,id:&str)->Result<Option<Value>>{
        identifier(id)?;
        self.exclusive(||{
            let path=self.root.join(format!("prepare-{id}.json"));
            match std::fs::metadata(&path){
                Ok(_)=>Ok(Some(read_json(&path,64<<20)?)),
                Err(error)if error.kind()==std::io::ErrorKind::NotFound=>Ok(None),
                Err(error)=>Err(error.into()),
            }
        })
    }
    pub fn has_coordinator_decision(&self,id:&str)->Result<bool>{
        identifier(id)?;
        self.exclusive(||match std::fs::metadata(self.root.join(format!("coordinator-{id}.json"))){
            Ok(_)=>Ok(true),Err(error)if error.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(error)=>Err(error.into()),
        })
    }
}

pub trait Participant {
    fn identity(&self)->&str;
    fn prepare(&mut self,proposal:&Proposal)->Result<String>;
    fn apply_decision(&mut self,receipt:&DecisionReceipt)->Result<()>;
}
/// Decision persistence is supplied by the existing host's authorized journal,
/// not an ambient service. A failed delivery is pending roll-forward, never a
/// reason to reverse a durable COMMIT or claim all stores are current.
pub fn coordinate(proposals:&BTreeMap<String,Proposal>,participants:&mut [&mut dyn Participant],
                  persist:impl FnOnce(Decision,&BTreeMap<String,String>)->Result<BTreeMap<String,DecisionReceipt>>)->Result<Value> {
    participants.sort_by(|a,b|a.identity().cmp(b.identity()));
    let mut votes=BTreeMap::new();let mut decision=Decision::Commit;let mut failures=Vec::new();
    for participant in participants.iter_mut() {
        let id=participant.identity().to_owned();
        let p=proposals.get(&id).ok_or("E_DEPENDENCY: participant proposal")?;
        match participant.prepare(p){Ok(v)=>{votes.insert(id,v);},Err(e)=>{decision=Decision::Abort;failures.push(json!({"participant":id,"reason":e.to_string()}));break;}}
    }
    let receipts=persist(decision.clone(),&votes)?;
    for participant in participants.iter_mut() {
        if !votes.contains_key(participant.identity()){continue;}
        let r=receipts.get(participant.identity()).ok_or("E_INTEGRITY: missing durable participant decision")?;
        if r.decision!=decision{return Err("E_INTEGRITY: conflicting coordinator decisions".into());}
        if let Err(e)=participant.apply_decision(r){failures.push(json!({"participant":participant.identity(),"reason":e.to_string(),"status":"decision_delivery_pending"}));}
    }
    Ok(json!({"decision":decision,"votes":votes,"pending":failures,"complete":failures.is_empty()}))
}
