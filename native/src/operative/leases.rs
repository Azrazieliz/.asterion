use super::{digest, NativeHandle};
use crate::Result;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub struct Selector { pub object:String, pub path:String }
fn within(path:&str,parent:&str)->bool {
    parent.is_empty() || path==parent || path.strip_prefix(parent).is_some_and(|r|r.starts_with('/'))
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    pub id:String,pub namespace:String,pub revision:String,pub caller:String,
    pub purpose:String,pub operations:BTreeSet<String>,pub selectors:Vec<Selector>,
    pub effects:BTreeSet<String>,pub not_before:u64,pub expires:u64,
    pub cost:u64,pub retention:BTreeSet<String>,pub delegate:bool,
    pub epoch:u64,pub parent:Option<String>,pub issuer:String,
}
impl Lease {
    pub fn check(&self,namespace:&str,revision:&str,operation:&str,now:u64)->Result<()> {
        if self.namespace!=namespace || self.revision!=revision { return Err("E_PERMISSION: unpinned lease".into()); }
        if now<self.not_before || now>=self.expires { return Err("E_PERMISSION: expired or inactive lease".into()); }
        if !self.operations.contains(operation) { return Err("E_PERMISSION: operation outside lease".into()); }
        Ok(())
    }
    pub fn select(&self,object:&str,path:&str)->Result<()> {
        if self.selectors.iter().any(|s|(s.object==object || s.object=="*")&&within(path,&s.path)) { Ok(()) }
        else { Err("E_PERMISSION: native selector outside lease".into()) }
    }
    pub fn attenuate(&self,mut child:Lease)->Result<Lease> {
        if !self.delegate || child.namespace!=self.namespace || child.revision!=self.revision ||
            child.not_before<self.not_before || child.expires>self.expires || child.expires<=child.not_before ||
            child.cost>self.cost || !child.operations.is_subset(&self.operations) ||
            !child.effects.is_subset(&self.effects) || !child.retention.is_subset(&self.retention) ||
            child.issuer!=self.caller {
            return Err("E_PERMISSION: lease escalation".into());
        }
        for s in &child.selectors { self.select(&s.object,&s.path)?; }
        child.parent=Some(self.id.clone());
        child.epoch=self.epoch;
        Ok(child)
    }
    pub fn body(&self)->Result<Value> { Ok(serde_json::to_value(self)?) }
    pub fn fingerprint(&self)->Result<String>{digest("lease",&self.body()?)}
}

struct Entry { lease:Lease,spent:u64,revoked:bool,signature_digest:String }
#[derive(Default)]
pub struct LeaseBook { entries:BTreeMap<String,Entry>,generation:u64 }
impl LeaseBook {
    /// Signature verification is performed by the host trust authority against
    /// this exact canonical body. A signature is never accepted as self-trust.
    pub fn admit(&mut self,lease:Lease,proof:&Value,
                 verify:impl FnOnce(&Value,&Value)->Result<String>)->Result<()> {
        if lease.expires<=lease.not_before || lease.id.is_empty() || lease.caller.is_empty() ||
            lease.operations.is_empty() || lease.selectors.is_empty() {return Err("E_PERMISSION: invalid lease".into());}
        let signature_digest=verify(&lease.body()?,proof)?;
        if let Some(old)=self.entries.get(&lease.id) {
            if old.lease.fingerprint()?!=lease.fingerprint()? || old.signature_digest!=signature_digest {
                return Err("E_CONFLICT: lease identity reused".into());
            }
            return Ok(());
        }
        if let Some(parent)=&lease.parent {
            let entry=self.entries.get(parent).ok_or("E_PERMISSION: missing parent lease")?;
            if entry.revoked {return Err("E_PERMISSION: revoked parent".into());}
            if entry.lease.attenuate(lease.clone())?.fingerprint()?!=lease.fingerprint()?{
                return Err("E_PERMISSION: child lease does not preserve parent epoch".into());
            }
        }
        self.entries.insert(lease.id.clone(),Entry{lease,spent:0,revoked:false,signature_digest});Ok(())
    }
    fn lineage(&self,id:&str)->Result<Vec<String>> {
        let mut result=Vec::new();let mut at=Some(id.to_owned());let mut seen=BTreeSet::new();
        while let Some(id)=at {
            if !seen.insert(id.clone()) || seen.len()>128 {return Err("E_PERMISSION: lease cycle or depth".into());}
            let e=self.entries.get(&id).ok_or("E_PERMISSION: lease unavailable")?;
            if e.revoked {return Err("E_PERMISSION: lease revoked".into());}
            result.push(id);at=e.lease.parent.clone();
        }
        Ok(result)
    }
    pub fn reserve(&mut self,id:&str,caller:&str,operation:&str,now:u64,cost:u64)->Result<Lease> {
        let line=self.lineage(id)?;
        let current=&self.entries.get(id).ok_or("E_PERMISSION: lease unavailable")?.lease;
        if current.caller!=caller {return Err("E_PERMISSION: lease caller".into());}
        for key in &line {
            let e=&self.entries[key];e.lease.check(&current.namespace,&current.revision,operation,now)?;
            if e.spent.checked_add(cost).is_none_or(|x|x>e.lease.cost) {return Err("E_RESOURCE_EXHAUSTED: lease cost".into());}
        }
        for key in &line {self.entries.get_mut(key).ok_or("E_INTERNAL: lease disappeared")?.spent+=cost;}
        Ok(self.entries[id].lease.clone())
    }
    pub fn validate_handle(&self,h:&NativeHandle,caller:&str,now:u64)->Result<()> {
        let _=self.lineage(&h.lease)?;
        let lease=&self.entries[&h.lease].lease;
        if h.lease_epoch!=lease.epoch || h.generation!=self.generation || lease.caller!=caller {
            return Err("E_PERMISSION: stale handle generation".into());
        }
        lease.check(&h.namespace,&h.revision,"query",now)?;lease.select(&h.object,&h.selector)
    }
    pub fn promote(&self,id:&str,caller:&str,now:u64,retention:&str)->Result<Value> {
        let _=self.lineage(id)?;let lease=&self.entries[id].lease;
        lease.check(&lease.namespace,&lease.revision,"invoke",now)?;
        if lease.caller!=caller || !lease.retention.contains(retention) {return Err("E_PERMISSION: output retention".into());}
        Ok(json!({"lease":id,"epoch":lease.epoch,"retention":retention,"source":lease.revision}))
    }
    pub fn revoke(&mut self,id:&str,issuer:&str)->Result<()> {
        let e=self.entries.get_mut(id).ok_or("E_PERMISSION: unknown lease")?;
        if e.lease.issuer!=issuer {return Err("E_PERMISSION: revocation authority".into());}
        e.revoked=true;e.lease.epoch=e.lease.epoch.checked_add(1).ok_or("E_LIMIT: lease epoch")?;Ok(())
    }
    pub fn generation(&self)->u64{self.generation}
    pub fn invalidate_handles(&mut self)->Result<()> {
        self.generation=self.generation.checked_add(1).ok_or("E_LIMIT: handle generation")?;Ok(())
    }
}
