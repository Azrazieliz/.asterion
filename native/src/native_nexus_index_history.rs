//! Physical storage of Nexus index envelopes only. The pages array is
//! reconstructed before checking the unchanged logical envelope and owner
//! signature. Roster blocks are immutable copy-on-write storage, not evidence.
use super::*;
use sha2::{Digest as HashDigest,Sha256};

const BODY_SCHEMA:&str="asterion.nexus-acquisition-index-state/1";
const STORE_SCHEMA:&str="asterion.nexus-index-envelope-storage/1";
const NODE_SCHEMA:&str="asterion.nexus-index-page-roster-block/1";
const NODE_DOMAIN:&str="native-nexus-index-roster-block";
const PAGE_BLOCK:usize=128;
const NODE_BYTES:u64=16<<10;

pub(in crate::native_session) struct Roster{work:String,head:Option<String>,count:usize,commitment:[u8;32]}
struct Node{first:usize,previous:Option<String>,pins:Vec<Value>}

fn pin(value:&Value)->Result<&str>{
    let value=value.as_str().ok_or("E_INTEGRITY: exact Nexus roster digest")?;
    if Digest::from_str(value)?.to_string()!=value{return Err("E_INTEGRITY: exact Nexus roster digest spelling".into());}
    Ok(value)
}
fn optional_pin(value:&Value)->Result<Option<&str>>{
    if value.is_null(){Ok(None)}else{Ok(Some(pin(value)?))}
}
fn batch_digest(pages:&[Value],b:&mut Budget<'_>)->Result<[u8;32]>{
    let mut hash=Sha256::new();hash.update(b"ASTERION/nexus-index-roster-prefix/1\0");
    hash.update(u64::try_from(pages.len())?.to_le_bytes());
    for page in pages{b.charge(4,0)?;hash.update(pin(page)?.as_bytes());}
    Ok(hash.finalize().into())
}

pub(super) fn work_id(work:&Work)->Option<&str>{
    let id=work.root.file_name()?.to_str()?;
    let suffix=id.strip_prefix("nexus-")?;
    (suffix.len()==64&&suffix.bytes().all(|v|matches!(v,b'0'..=b'9'|b'a'..=b'f'))).then_some(id)
}
fn roster_count(work:&Work,body:&Value)->Result<usize>{
    if body["schema"]!=BODY_SCHEMA||body["id"].as_str()!=work_id(work){
        return Err("E_PERMISSION: compact frontier must belong to this exact Nexus index".into());
    }
    let count=body["count"].as_u64().ok_or("E_INTEGRITY: signed Nexus corpus extent")?;
    let size=body["pageSize"].as_u64().filter(|n|*n>0).ok_or("E_INTEGRITY: signed Nexus page extent")?;
    let next=body["nextOrdinal"].as_u64().filter(|n|*n<=count).ok_or("E_INTEGRITY: signed Nexus committed ordinal")?;
    if (next!=count&&next%size!=0)||(body["complete"]==true&&next!=count){
        return Err("E_INTEGRITY: exact signed Nexus page frontier".into());
    }
    Ok(usize::try_from(next.div_ceil(size))?)
}
fn node_path(work:&Work,pin:&str)->PathBuf{work.root.join(format!("index-roster-{pin}.json"))}
fn checkpoint_path(work:&Work,pin:&str)->PathBuf{work.root.join(format!("index-state-{pin}.json"))}
fn require_regular(path:&Path,cap:u64)->Result<()>{
    let metadata=std::fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file(){return Err("E_PERMISSION: Nexus roster storage requires its regular immutable file".into());}
    if metadata.len()==0||metadata.len()>cap{return Err("E_RESOURCE_EXHAUSTED: exact Nexus roster storage extent".into());}
    Ok(())
}

fn read_node(work:&Work,head:&str,end:usize,b:&mut Budget<'_>)->Result<Node>{
    let path=node_path(work,head);require_regular(&path,NODE_BYTES)?;
    let mut value=operative::transactions::read_pinned_json_bounded(&path,NODE_BYTES,NODE_DOMAIN,head,b)?;
    if value.as_object().is_none_or(|fields|fields.len()!=4||fields.keys().any(|key|!matches!(key.as_str(),"schema"|"first"|"previous"|"pins")))||value["schema"]!=NODE_SCHEMA{
        return Err("E_INTEGRITY: exact Nexus roster block schema".into());
    }
    let first=usize::try_from(value["first"].as_u64().ok_or("E_INTEGRITY: Nexus roster block ordinal")?)?;
    let previous=optional_pin(&value["previous"])?.map(str::to_owned);
    let Value::Array(pins)=value["pins"].take()else{return Err("E_INTEGRITY: exact Nexus roster block page pins".into());};
    if pins.is_empty()||pins.len()>PAGE_BLOCK||first%PAGE_BLOCK!=0||first.checked_add(pins.len())!=Some(end)||
        previous.is_some()!=(first!=0){
        return Err("E_INTEGRITY: exact Nexus roster block coverage".into());
    }
    for value in &pins{b.charge(1,0)?;pin(value)?;}
    Ok(Node{first,previous,pins})
}
fn write_node(work:&Work,first:usize,pages:&[Value],previous:Option<&str>,growth:&mut WorkGrowth<'_>,b:&mut Budget<'_>)->Result<String>{
    if pages.is_empty()||pages.len()>PAGE_BLOCK||first%PAGE_BLOCK!=0||previous.is_some()!=(first!=0){
        return Err("E_INVARIANT: bounded Nexus roster block".into());
    }
    let root=json!({"schema":NODE_SCHEMA,"first":first,"previous":previous,"pins":pages});
    let extent=operative::canonical_count_metered(&root,&mut |work|b.charge(work,0))?;
    if extent==0||extent>NODE_BYTES{return Err("E_LIMIT: exact Nexus roster block size".into());}
    growth.admit_stage(extent,2)?;input_store::retain_output(b,extent)?;
    let mut staged=tempfile::NamedTempFile::new_in(&work.root)?;
    let digest={
        let mut writer=BufWriter::with_capacity(8192,staged.as_file_mut());
        let hash=operative::digest_write_metered(NODE_DOMAIN,&root,extent,&mut writer,&mut |work|b.charge(work,0))?;
        writer.flush()?;hash
    };
    let created=persist_work_envelope(staged,&node_path(work,&digest),extent,b)?;
    growth.installed_page(extent,created)?;
    Ok(digest)
}

fn extend_roster(work:&Work,pages:&[Value],previous:Option<&Roster>,growth:&mut WorkGrowth<'_>,b:&mut Budget<'_>)->Result<Option<String>>{
    let Some(prior)=previous else{
        let mut head=None;
        for (index,block) in pages.chunks(PAGE_BLOCK).enumerate(){
            let first=index.checked_mul(PAGE_BLOCK).ok_or("E_LIMIT: legacy Nexus roster block ordinal")?;
            head=Some(write_node(work,first,block,head.as_deref(),growth,b)?);
        }
        return Ok(head);
    };
    if work_id(work)!=Some(prior.work.as_str())||pages.len()<prior.count||pages.len().saturating_sub(prior.count)>1||
        batch_digest(&pages[..prior.count],b)?!=prior.commitment{
        return Err("E_CONFLICT: signed Nexus roster must preserve the exact historical prefix".into());
    }
    if pages.len()==prior.count{return Ok(prior.head.clone());}
    let first=prior.count/PAGE_BLOCK*PAGE_BLOCK;
    let previous=if first==prior.count{prior.head.clone()}else{
        let previous=prior.head.as_deref().ok_or("E_INTEGRITY: incomplete Nexus roster root")?;
        let node=b.with_memory_cap(512<<10,|b|read_node(work,previous,prior.count,b))?;
        if node.first!=first||node.pins.as_slice()!=&pages[first..prior.count]{
            return Err("E_INTEGRITY: compact Nexus tail differs from the reopened prefix".into());
        }
        node.previous
    };
    Ok(Some(write_node(work,first,&pages[first..],previous.as_deref(),growth,b)?))
}

pub(super) fn read(work:&Work,logical_pin:&str,b:&mut Budget<'_>)->Result<(Value,Roster)>{
    let physical_cap=work.maximum.checked_add(8192).ok_or("E_LIMIT: compact Nexus checkpoint extent")?;
    let path=checkpoint_path(work,logical_pin);require_regular(&path,physical_cap)?;
    let mut stored=operative::transactions::read_json_bounded(&path,physical_cap,b)?;
    if stored.as_object().is_none_or(|fields|fields.len()!=5||fields.keys().any(|key|!matches!(key.as_str(),"schema"|"logicalDigest"|"logicalBytes"|"rosterHead"|"envelope")))||stored["schema"]!=STORE_SCHEMA||stored["logicalDigest"]!=logical_pin{
        return Err("E_INTEGRITY: compact Nexus checkpoint locator".into());
    }
    let logical_extent=stored["logicalBytes"].as_u64().filter(|n|*n>0&&*n<=work.maximum)
        .ok_or("E_RESOURCE_EXHAUSTED: exact logical Nexus checkpoint size")?;
    let head=optional_pin(&stored["rosterHead"])?.map(str::to_owned);
    let mut envelope=stored["envelope"].take();drop(stored);
    if envelope.as_object().is_none_or(|fields|fields.len()!=2)||!envelope["proof"].is_object()||envelope["body"].get("pages")!=Some(&Value::Null){
        return Err("E_INTEGRITY: compact Nexus checkpoint body placeholder".into());
    }
    let count=roster_count(work,&envelope["body"])?;
    if head.is_some()!=(count!=0)||
        u64::try_from(count)?.checked_mul(66).is_none_or(|minimum|minimum>logical_extent){
        return Err("E_INTEGRITY: compact Nexus roster and signed logical extent".into());
    }
    let held=crate::native_program::value_bytes(&envelope,b.limits.memory_bytes,0)?;
    let roster_room=u64::try_from(count)?.checked_mul(160).ok_or("E_LIMIT: compact Nexus roster reconstruction")?;
    let workspace=b.limits.memory_bytes.checked_sub(held).and_then(|n|n.checked_sub(roster_room))
        .ok_or("E_RESOURCE_EXHAUSTED: compact Nexus logical checkpoint workspace")?;
    let mut pages=Vec::new();pages.try_reserve_exact(count)?;
    let mut end=count;let mut next=head.clone();
    while let Some(pin)=next{
        b.branch()?;
        let node=b.with_memory_cap(workspace,|b|read_node(work,&pin,end,b))?;
        next=node.previous;end=node.first;
        pages.extend(node.pins.into_iter().rev());
    }
    if end!=0||pages.len()!=count{return Err("E_INTEGRITY: complete compact Nexus roster ancestry".into());}
    pages.reverse();
    let commitment=batch_digest(&pages,b)?;
    envelope["body"]["pages"]=Value::Array(pages);
    let resident=crate::native_program::value_bytes(&envelope,b.limits.memory_bytes,0)?;
    let scratch=operative::canonical_scratch(&envelope,&mut |work|b.charge(work,0))?;
    if resident.checked_add(scratch).and_then(|n|n.checked_add(8192)).is_none_or(|n|n>b.limits.memory_bytes){
        return Err("E_RESOURCE_EXHAUSTED: canonical restored Nexus checkpoint workspace".into());
    }
    let observed=operative::digest_write_metered("learning-cycle-envelope",&envelope,logical_extent,std::io::sink(),&mut |work|b.charge(work,0))?;
    if observed!=logical_pin{return Err("E_INTEGRITY: compact Nexus checkpoint cannot reconstruct its exact signed envelope".into());}
    Ok((envelope,Roster{work:work_id(work).ok_or("E_PERMISSION: compact Nexus work identity")?.to_owned(),head,count,commitment}))
}

pub(super) fn publish(work:&Work,envelope:&mut Value,logical_extent:u64,sequence:u64,previous:Option<&Roster>,
    growth:Option<WorkGrowth<'_>>,b:&mut Budget<'_>)->Result<()>{
    let expected=roster_count(work,&envelope["body"])?;
    let pages=envelope["body"]["pages"].as_array().filter(|pages|pages.len()==expected)
        .ok_or("E_INTEGRITY: exact signed Nexus roster population")?;
    let mut growth=if let Some(current)=growth{current}else{work.observe_growth(b)?};
    // Validate all admitted page pins once; preserve the pre-existing body.
    batch_digest(pages,b)?;
    let logical=operative::digest_write_metered("learning-cycle-envelope",envelope,logical_extent,std::io::sink(),&mut |work|b.charge(work,0))?;
    let head=extend_roster(work,pages,previous,&mut growth,b)?;
    let mut stored=json!({"schema":STORE_SCHEMA,"logicalDigest":logical,"logicalBytes":logical_extent,"rosterHead":head});
    let pages=envelope["body"]["pages"].take();
    stored["envelope"]=envelope.take();
    let result=(||->Result<()>{
        let physical=operative::canonical_count_metered(&stored,&mut |work|b.charge(work,0))?;
        let cap=work.maximum.checked_add(8192).ok_or("E_LIMIT: compact Nexus checkpoint size")?;
        if physical==0||physical>cap{return Err("E_RESOURCE_EXHAUSTED: exact compact Nexus checkpoint bytes".into());}
        let pointer=operative::canonical(&json!({"state":logical}))?;
        let output=physical.checked_add(u64::try_from(pointer.len())?).ok_or("E_LIMIT: compact Nexus cursor staging")?;
        growth.admit_stage(output,3)?;
        input_store::retain_output(b,output)?;
        let mut staged=tempfile::NamedTempFile::new_in(&work.root)?;
        {
            let mut writer=BufWriter::with_capacity(8192,staged.as_file_mut());
            // The physical locator has no authority of its own. Its expanded
            // historic body and signature must match the logical name exactly.
            operative::canonical_write_metered(&stored,&mut writer,&mut |work|b.charge(work,0))?;
            writer.flush()?;
        }
        if staged.as_file().metadata()?.len()!=physical{return Err("E_INTEGRITY: exact compact Nexus checkpoint output extent".into());}
        persist_work_envelope(staged,&checkpoint_path(work,&logical),physical,b)?;
        b.check()?;
        let temporary=work.root.join(format!("pointer-{sequence}-{logical}.pending"));
        operative::durable::create_immutable(&temporary,&pointer)?;
        operative::durable::replace(&temporary,&work.root.join("CURRENT"))?;
        Ok(())
    })();
    *envelope=stored["envelope"].take();envelope["body"]["pages"]=pages;
    result
}
