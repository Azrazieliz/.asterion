//! One caller-owned meter through native staged reads, writes and publication.
//! All cryptography, dependency traversal and output reservations precede the
//! work they admit. Retained prefixes are not charged as newly written bytes.
use crate::{neutral::{self,Chunk,ChunkKind,ChunkRead,ChunkWrite,container::{Reader,Writer,ReadLimits,Commit},
    identity::{Digest,SignedManifest,TrustedKeys}},operative::Budget,Result};
use std::{cell::RefCell,sync::atomic::{AtomicBool,Ordering}};

pub(crate) fn limits(memory:u64)->Result<ReadLimits>{
    if memory<1<<20{return Err("E_RESOURCE_EXHAUSTED: bounded native source memory".into());}
    let mut limits=ReadLimits::default();limits.live_decode_bytes=limits.live_decode_bytes.min(memory/2);
    limits.raw_record_bytes=limits.raw_record_bytes.min(memory/8);limits.stored_record_bytes=limits.stored_record_bytes.min(memory/8);
    limits.directory_bytes=limits.directory_bytes.min(memory/8);limits.directory_entries=limits.directory_entries.min(usize::try_from(memory/1024)?);Ok(limits)
}
pub(crate) fn retain(budget:&mut Budget<'_>,bytes:u64)->Result<()>{
    let used=budget.output_bytes.checked_add(bytes).filter(|n|*n<=budget.limits.output_bytes)
        .ok_or("E_RESOURCE_EXHAUSTED: retained native storage bytes")?;
    budget.charge(bytes.div_ceil(16)+1,0)?;budget.output_bytes=used;Ok(())
}
pub(crate) fn put(writer:&mut Writer,kind:ChunkKind,bytes:&[u8],budget:&mut Budget<'_>)->Result<Digest>{
    let length=bytes.len()as u64;
    if length>budget.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: native record encoding workspace".into());}
    budget.charge(length.div_ceil(16)+1,0)?;let digest=Digest::chunk(kind,bytes);
    if let Ok(reference)=writer.reference(digest){
        budget.charge(reference.raw_bytes.div_ceil(16)+1,writer.read_reservation(digest)?)?;
    }else{
        if writer.directory_resident_bytes()?.checked_add(256).is_none_or(|n|n>budget.limits.memory_bytes/4){
            return Err("E_RESOURCE_EXHAUSTED: native writer locator retention".into());}
        retain(budget,length.checked_add(neutral::container::RECORD_BYTES).ok_or("E_LIMIT: native record extent")?)?;
    }
    writer.put(kind,bytes)
}
pub(crate) struct Store<'a,'b,'c>{pub writer:&'a mut Writer,pub budget:RefCell<&'b mut Budget<'c>>}
impl ChunkRead for Store<'_,'_,'_>{
    fn get(&self,digest:Digest)->Result<Chunk>{
        let cancel=self.budget.borrow().cancellation();self.get_bounded(digest,u64::MAX,cancel)
    }
    fn get_bounded(&self,digest:Digest,memory:u64,cancel:&AtomicBool)->Result<Chunk>{
        if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native staged read".into());}
        let reference=self.writer.reference(digest)?;let mut budget=self.budget.borrow_mut();
        budget.charge(reference.raw_bytes.div_ceil(16)+1,self.writer.read_reservation(digest)?)?;
        self.writer.get_bounded(digest,memory.min(budget.limits.memory_bytes/8),budget.cancellation())
    }
}
impl ChunkWrite for Store<'_,'_,'_>{
    fn put(&mut self,kind:ChunkKind,bytes:&[u8])->Result<Digest>{put(self.writer,kind,bytes,self.budget.get_mut())}
}
pub(crate) fn plan(reader:&Reader,roots:&std::collections::BTreeSet<Digest>,policy:neutral::closure::Limits,budget:&mut Budget<'_>)->Result<neutral::closure::Materialization>{
    let cancel=budget.cancellation();let cell=RefCell::new(budget);
    let checked=reader.checked(|reference|{
        let physical=reader.inventory().get(&reference.digest).ok_or("E_UNAVAILABLE: checked closure member")?.length;
        cell.borrow_mut().charge(reference.raw_bytes.div_ceil(16)+1,reference.raw_bytes.max(physical))?;Ok(policy.memory_bytes)
    },cancel);
    neutral::closure::plan_metered(&checked,roots,policy,cancel,&|work|cell.borrow_mut().charge(work,0))
}
pub(crate) fn commit(writer:&mut Writer,manifest:SignedManifest,trust:&TrustedKeys,budget:&mut Budget<'_>,memory:u64,maximum:u64)->Result<Commit>{
    let memory=memory.min(budget.limits.memory_bytes);let cancel=budget.cancellation();let cell=RefCell::new(budget);
    let work=|units|cell.borrow_mut().charge(units,0);
    let manifest_memory=manifest.workspace_bytes(memory/16,&work)?;
    if manifest_memory.checked_mul(8).is_none_or(|n|n>memory/2){return Err("E_RESOURCE_EXHAUSTED: publication canonical working set".into());}
    let encoded=manifest.bytes_metered(&work)?;let encoded_length=encoded.len()as u64;drop(encoded);
    let entries=writer.directory_resident_bytes()?.checked_sub(4096).ok_or("E_INVARIANT: native locator extent")?/256;
    let reserved=entries.checked_add(1).and_then(|n|n.checked_mul(192)).and_then(|n|n.checked_add(encoded_length))
        .and_then(|n|n.checked_add(2*neutral::container::RECORD_BYTES+neutral::container::TRAILER_BYTES+4096))
        .ok_or("E_LIMIT: native publication envelope")?;
    if reserved>memory/2{return Err("E_RESOURCE_EXHAUSTED: native publication locator workspace".into());}
    let before=writer.physical_bytes();
    if before.checked_add(reserved).is_none_or(|n|n>maximum){return Err("E_RESOURCE_EXHAUSTED: native publication file extent".into());}
    retain(&mut cell.borrow_mut(),reserved)?;
    let result=writer.commit_metered(manifest,|signed|trust.authorize_metered(signed,&work),cancel,|reference,physical|{
        cell.borrow_mut().charge(reference.raw_bytes.div_ceil(16)+1,physical)?;Ok(memory/2)
    },&work)?;
    let actual=result.committed_end.checked_sub(before).filter(|n|*n<=reserved).ok_or("E_INVARIANT: native publication exceeded reservation")?;
    cell.borrow_mut().output_bytes-=reserved-actual;Ok(result)
}
pub(crate) fn sign(manifest:neutral::identity::RevisionManifest,scope:neutral::identity::AuthorityScope,key:&ed25519_dalek::SigningKey,budget:&mut Budget<'_>)->Result<SignedManifest>{
    let cell=RefCell::new(budget);SignedManifest::sign_metered(manifest,scope,key,&|work|cell.borrow_mut().charge(work,0))
}
pub(crate) fn authorize(manifest:&SignedManifest,trust:&TrustedKeys,budget:&mut Budget<'_>)->Result<()>{
    let cell=RefCell::new(budget);trust.authorize_metered(manifest,&|work|cell.borrow_mut().charge(work,0))
}
pub(crate) fn revision(manifest:&neutral::identity::RevisionManifest,budget:&mut Budget<'_>)->Result<Digest>{
    let cell=RefCell::new(budget);manifest.digest_metered(&|work|cell.borrow_mut().charge(work,0))
}
pub(crate) fn manifest_chunk(manifest:&SignedManifest,budget:&mut Budget<'_>)->Result<Digest>{
    let memory=budget.limits.memory_bytes;let cell=RefCell::new(budget);let work=|units|cell.borrow_mut().charge(units,0);
    manifest.workspace_bytes(memory/16,&work)?;manifest.chunk_digest_metered(&work)
}
pub(crate) fn genesis(namespace:neutral::identity::NamespaceId,owner:&str,key:&ed25519_dalek::SigningKey,budget:&mut Budget<'_>)->Result<Vec<u8>>{
    let cell=RefCell::new(budget);let work=|units|cell.borrow_mut().charge(units,0);
    neutral::identity::Genesis::bind_metered(namespace,owner,key,&work)?.bytes_metered(&work)
}
/// Copy the actual declared replay/operative closure into a portable file.
/// Discovery, payload copies, the new physical locator and re-verification all
/// spend the same grant. A denied operation cannot expose a partial target.
pub(crate) fn materialize(source:&Reader,path:&std::path::Path,trust:&TrustedKeys,budget:&mut Budget<'_>,maximum:u64)->Result<Commit>{
    let saved=budget.limits.memory_bytes;
    let result=(||{
        budget.limits.memory_bytes=saved.checked_sub(source.resident_bytes()?).filter(|n|*n>=1<<20)
            .ok_or("E_RESOURCE_EXHAUSTED: materialization source retention")?;
        if path.exists(){return Err("E_CONFLICT: materialization target exists".into());}
        let memory=budget.limits.memory_bytes;let limits=limits(memory)?;
        authorize(source.manifest(),trust,budget)?;
        let policy=neutral::closure::Limits{chunks:limits.directory_entries,bytes:maximum,include_replay:true,memory_bytes:memory/2,..Default::default()};
        let plan=plan(source,&source.manifest().manifest.required_roots(true),policy,budget)?;
        let retained=(plan.chunks.len()as u64).checked_add(plan.roots.len()as u64).and_then(|n|n.checked_mul(384))
            .and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: retained materialization plan")?;
        budget.limits.memory_bytes=memory.checked_sub(retained).filter(|n|*n>=1<<20).ok_or("E_RESOURCE_EXHAUSTED: materialization plan and copy")?;
        let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
        let temporary=tempfile::tempdir_in(parent)?;let actual=temporary.path().join("portable.asterion");
        retain(budget,neutral::container::HEADER_BYTES)?;let mut writer=Writer::create(&actual,limits)?;
        for(digest,reference)in &plan.chunks{
            budget.branch()?;
            let physical=source.inventory().get(digest).ok_or("E_UNAVAILABLE: materialization source record")?.length;
            budget.charge(reference.raw_bytes.div_ceil(16)+1,reference.raw_bytes.max(physical))?;
            let chunk=source.get_bounded(*digest,budget.limits.memory_bytes/4,budget.cancellation())?;reference.verify(&chunk)?;
            if writer.physical_bytes().checked_add(reference.raw_bytes).and_then(|n|n.checked_add(neutral::container::RECORD_BYTES)).is_none_or(|n|n>maximum){
                return Err("E_RESOURCE_EXHAUSTED: portable file extent".into());}
            if put(&mut writer,chunk.kind,&chunk.bytes,budget)?!=*digest{return Err("E_INTEGRITY: portable materialization digest".into());}
        }
        drop(plan);budget.limits.memory_bytes=memory;
        let committed=commit(&mut writer,source.manifest().clone(),trust,budget,memory,maximum)?;drop(writer);
        budget.check()?;std::fs::hard_link(&actual,path)?;crate::operative::durable::sync_directory(parent)?;Ok(committed)
    })();
    budget.limits.memory_bytes=saved;result
}
