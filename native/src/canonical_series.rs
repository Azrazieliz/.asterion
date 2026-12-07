//! K07's native canonical series/franchise index. The Merkle roots belong to
//! the existing K07 revision; they are not a second taxonomy database.
//! Canonical SE codes and internal qualified UUIDs are distinct. All changes
//! are staged by the same locked native constructor that publishes the K07
//! manifest, so counters and records advance atomically under its parent CAS.
use crate::{neutral::{cbor,Chunk,ChunkKind,ChunkRead,ChunkWrite,container::Writer,
    closure::ChunkRef,identity::{Digest,NamespaceId,SemanticId},merkle::MerkleMap},
    native_session::{native_value,projection},operative::{self,Budget},Result};
use serde_json::{json,Value};
use sha2::{Digest as HashDigest,Sha256};
use std::{cell::RefCell,collections::{BTreeMap,BTreeSet},io::Read,
    str::FromStr,sync::atomic::{AtomicBool,Ordering}};
use unicode_normalization::UnicodeNormalization;

const MAX_SOURCE:u64=64<<20;
const MAX_SERIES:usize=200_000;
const MAX_ALIASES:usize=4096;

struct Store<'a,'b,'c>{writer:&'a mut Writer,budget:RefCell<&'b mut Budget<'c>>}
impl ChunkRead for Store<'_,'_,'_>{
    fn get(&self,hash:Digest)->Result<Chunk>{
        let reference=self.writer.reference(hash)?;let mut budget=self.budget.borrow_mut();
        budget.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;
        self.writer.get_bounded(hash,budget.limits.memory_bytes/8,budget.cancellation())
    }
    fn get_bounded(&self,hash:Digest,memory:u64,cancel:&AtomicBool)->Result<Chunk>{
        if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: canonical series read".into());}
        let reference=self.writer.reference(hash)?;let mut budget=self.budget.borrow_mut();
        budget.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;
        self.writer.get_bounded(hash,memory.min(budget.limits.memory_bytes/8),budget.cancellation())
    }
}
impl ChunkWrite for Store<'_,'_,'_>{
    fn put(&mut self,kind:ChunkKind,bytes:&[u8])->Result<Digest>{
        let mut budget=self.budget.borrow_mut();
        if bytes.len()as u64>budget.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: canonical series index chunk".into());}
        budget.charge((bytes.len()as u64).div_ceil(64)+1,0)?;self.writer.put(kind,bytes)
    }
}
#[derive(Default)]
struct Index{ids:MerkleMap,names:MerkleMap,branches:MerkleMap,base:u64,count:u64,source:Value}
fn normalize(text:&str)->Result<String>{
    if text.is_empty()||text.len()>2048{return Err("E_TYPE: canonical series name extent".into());}
    let normalized=text.nfc().collect::<String>().to_lowercase();
    let result=normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    if result.is_empty()||result.len()>4096{return Err("E_TYPE: canonical series name".into());}Ok(result)
}
fn parse(code:&str)->Result<(u64,Option<u64>)>{
    let tail=code.strip_prefix("SE").ok_or("E_ID: canonical SE namespace")?;
    let (base,child)=tail.split_once('-').map_or((tail,None),|(a,b)|(a,Some(b)));
    if base.len()<4||!base.bytes().all(|b|b.is_ascii_digit()){return Err("E_ID: canonical SE base".into());}
    let ordinal=base.parse::<u64>()?;
    if ordinal==0||format!("{ordinal:04}")!=base{return Err("E_ID: noncanonical SE ordinal".into());}
    let child=child.map(|s|->Result<u64>{let n=s.parse::<u64>()?;
        if n==0||n.to_string()!=s{return Err("E_ID: canonical franchise suffix".into());}Ok(n)}).transpose()?;
    Ok((ordinal,child))
}
fn base_code(base:u64)->String{format!("SE{base:04}")}
fn string_list(v:&Value)->Result<Vec<String>>{
    let values=v.as_array().filter(|v|v.len()<=MAX_ALIASES).ok_or("E_TYPE: canonical series alias array")?;
    values.iter().map(|v|{let s=v.as_str().ok_or("E_TYPE: canonical series alias")?;normalize(s)?;Ok(s.to_owned())}).collect()
}
fn names(payload:&Value)->Result<BTreeSet<String>>{
    let mut result=BTreeSet::from([normalize(operative::field(payload,"canonical_name")?)?]);
    for alias in string_list(&payload["aliases"])?{result.insert(normalize(&alias)?);}Ok(result)
}
fn validate(payload:&Value)->Result<(String,String,u64,Option<u64>)>{
    let code=operative::field(payload,"series_code")?.to_owned();let (base,child)=parse(&code)?;
    let franchise=operative::field(payload,"franchise")?.to_owned();
    let (_,franchise_child)=parse(&franchise)?;
    // Existing unsuffixed series can belong to a different franchise root.
    // Only the suffixed namespace fixes its franchise from the code itself.
    if franchise_child.is_some()||(child.is_some()&&franchise!=base_code(base)){
        return Err("E_RELATION: series franchise contradicts canonical SE identifier".into());
    }
    if payload["verified"].as_bool().is_none(){return Err("E_TYPE: canonical verification state".into());}
    names(payload)?;Ok((code,franchise,base,child))
}
fn map_ref(store:&impl ChunkRead,map:MerkleMap)->Result<Value>{
    let Some(hash)=map.root else{return Ok(Value::Null);};let chunk=store.get(hash)?;
    if chunk.kind!=ChunkKind::MERKLE{return Err("E_INTEGRITY: canonical series index root".into());}
    Ok(json!({"chunk":hash.to_string(),"kind":chunk.kind.0,"bytes":chunk.bytes.len()}))
}
fn read_map(store:&impl ChunkRead,v:&Value)->Result<MerkleMap>{
    if v.is_null(){return Ok(MerkleMap::default());}
    let reference=ChunkRef::from_value(&native_value(v)?)?;
    if reference.kind!=ChunkKind::MERKLE{return Err("E_INTEGRITY: canonical series index kind".into());}
    reference.verify(&store.get(reference.digest)?)?;Ok(MerkleMap{root:Some(reference.digest)})
}
fn raw_json(store:&impl ChunkRead,hash:Digest)->Result<Value>{
    let chunk=store.get(hash)?;if chunk.kind!=ChunkKind::NATIVE{return Err("E_INTEGRITY: canonical series native index value".into());}
    Ok(serde_json::from_slice(&chunk.bytes)?)
}
fn raw_put(store:&mut impl ChunkWrite,v:&Value)->Result<Digest>{store.put(ChunkKind::NATIVE,&serde_json::to_vec(v)?)}
impl Index{
    fn load(store:&impl ChunkRead,v:&Value)->Result<Self>{
        if v["schema"]!="asterion.k07.series-index/1"||v["source"]["admission"]!="owner-authorized-namespace-snapshot"{
            return Err("E_AUTHORITY: no admitted canonical series namespace".into());
        }
        Ok(Self{ids:read_map(store,&v["ids"])?,names:read_map(store,&v["names"])?,branches:read_map(store,&v["branches"])?,
            base:v["baseHighWater"].as_u64().ok_or("E_TYPE: series base high water")?,
            count:v["count"].as_u64().ok_or("E_TYPE: series index count")?,source:v["source"].clone()})
    }
    fn value(&self,store:&impl ChunkRead)->Result<Value>{Ok(json!({"schema":"asterion.k07.series-index/1",
        "ids":map_ref(store,self.ids)?,"names":map_ref(store,self.names)?,"branches":map_ref(store,self.branches)?,
        "baseHighWater":self.base,"count":self.count,"source":self.source}))}
    fn lookup(&self,store:&impl ChunkRead,code:&str)->Result<Option<(Digest,Value)>>{
        let Some(hash)=self.ids.get(store,code.as_bytes())? else{return Ok(None);};
        let chunk=store.get(hash)?;if chunk.kind!=ChunkKind::OBJECT{return Err("E_INTEGRITY: canonical series object index".into());}
        let record=projection(&cbor::decode(&chunk.bytes,Default::default())?)?;
        if record["type"]!="taxonomy:series"||record["payload"]["series_code"]!=code{return Err("E_INTEGRITY: series ID index mismatch".into());}
        Ok(Some((hash,record)))
    }
    fn owners(&self,store:&impl ChunkRead,name:&str)->Result<BTreeSet<String>>{
        let Some(hash)=self.names.get(store,name.as_bytes())? else{return Ok(BTreeSet::new());};
        Ok(string_list(&raw_json(store,hash)?)?.into_iter().collect())
    }
    fn set_name(&mut self,store:&mut impl ChunkWrite,name:&str,code:&str,add:bool)->Result<()>{
        let mut owners=self.owners(store,name)?;
        if add{owners.insert(code.to_owned());}else if !owners.remove(code){return Err("E_INTEGRITY: missing existing canonical name binding".into());}
        if owners.is_empty(){self.names=self.names.remove(store,name.as_bytes())?;}else{
            if owners.len()>MAX_ALIASES{return Err("E_LIMIT: ambiguous canonical series name owners".into());}
            let hash=raw_put(store,&json!(owners))?;self.names=self.names.insert(store,name.as_bytes(),hash)?;
        }Ok(())
    }
    fn branch_high(&self,store:&impl ChunkRead,franchise:&str)->Result<u64>{
        self.branches.get(store,franchise.as_bytes())?.map(|hash|raw_json(store,hash)?
            .as_u64().ok_or_else(||"E_INTEGRITY: franchise high water".into())).transpose().map(|n|n.unwrap_or(0))
    }
    fn set_high(&mut self,store:&mut impl ChunkWrite,base:u64,child:Option<u64>)->Result<()>{
        self.base=self.base.max(base);
        if let Some(child)=child{let root=base_code(base);let high=self.branch_high(store,&root)?.max(child);
            let hash=raw_put(store,&json!(high))?;self.branches=self.branches.insert(store,root.as_bytes(),hash)?;}
        Ok(())
    }
    fn add(&mut self,store:&mut impl ChunkWrite,record:&Value)->Result<()>{
        let payload=&record["payload"];let(code,_,base,child)=validate(payload)?;
        if self.lookup(store,&code)?.is_some(){return Err("E_IDENTITY: duplicate canonical series ID".into());}
        let hash=store.put(ChunkKind::OBJECT,&cbor::encode(&native_value(record)?,Default::default())?)?;
        self.ids=self.ids.insert(store,code.as_bytes(),hash)?;
        for name in names(payload)?{self.set_name(store,&name,&code,true)?;}
        self.set_high(store,base,child)?;
        self.count=self.count.checked_add(1).ok_or("E_LIMIT: canonical series population")?;Ok(())
    }
    fn replace(&mut self,store:&mut impl ChunkWrite,old:&Value,next:&Value)->Result<()>{
        let (code,franchise,_,_)=validate(&old["payload"])?;
        let(next_code,next_franchise,_,_)=validate(&next["payload"])?;
        if next_code!=code||next_franchise!=franchise||next["id"]!=old["id"]{return Err("E_IDENTITY: series canonical identity/franchise changed".into());}
        let previous_names=names(&old["payload"])?;let next_names=names(&next["payload"])?;
        for name in previous_names.difference(&next_names){self.set_name(store,name,&code,false)?;}
        for name in next_names.difference(&previous_names){self.set_name(store,name,&code,true)?;}
        let hash=store.put(ChunkKind::OBJECT,&cbor::encode(&native_value(next)?,Default::default())?)?;
        self.ids=self.ids.insert(store,code.as_bytes(),hash)?;Ok(())
    }
}
fn record(namespace:NamespaceId,payload:Value)->Result<Value>{
    let id=SemanticId::mint(namespace)?.to_string();
    Ok(json!({"id":id,"kind":"Object","type":"taxonomy:series","authority":namespace.to_string(),"payload":payload}))
}
fn insert_record(records:&mut BTreeMap<String,Value>,record:Value)->Result<()>{
    let id=operative::field(&record,"id")?.to_owned();
    if records.insert(id,record).is_some(){return Err("E_IDENTITY: native series object collision".into());}Ok(())
}
fn owner_provenance(action:&Value)->Result<Value>{
    let intent=operative::field(action,"intent")?;
    let evidence=action["evidence"].as_array().filter(|a|!a.is_empty()).ok_or("E_EVIDENCE: series owner correction evidence")?;
    if evidence.iter().any(|e|e.as_str().is_none_or(str::is_empty)){return Err("E_EVIDENCE: canonical series evidence references".into());}
    Ok(json!({"authority":"file-owner","intent":intent,"evidence":evidence,"admission":"owner-authorized"}))
}

pub(crate) enum Maintenance{Unchanged(Value),Changed{root:Value,records:BTreeMap<String,Value>,evidence:BTreeSet<Digest>,receipt:Value}}
pub(crate) fn maintain(writer:&mut Writer,root:&Value,action:&Value,namespace:NamespaceId,budget:&mut Budget<'_>)->Result<Maintenance>{
    let mut store=Store{writer,budget:RefCell::new(budget)};
    let taxonomy=&root["payload"]["data"]["taxonomy"];
    if !taxonomy.is_object(){return Err("E_TYPE: actual K07 taxonomy profile required".into());}
    let mut records=BTreeMap::new();let mut evidence=BTreeSet::new();let mut next_root=root.clone();
    let operation=operative::field(action,"operation")?;
    let(mut index,receipt)=if operation=="import"{
        if !taxonomy["seriesIndex"].is_null()||!taxonomy["series"].is_null(){return Err("E_CONFLICT: existing canonical series authority requires reconciliation, not replacement".into());}
        if action["ownerAdmitsCompleteNamespace"]!=true{return Err("E_AUTHORITY: complete canonical namespace admission required before sequential allocation".into());}
        let declared=action["count"].as_u64().filter(|n|*n>0&&*n<=MAX_SERIES as u64).ok_or("E_LIMIT: canonical series source count")?;
        let source_revision=operative::field(action,"sourceRevision")?;
        let expected=operative::field(action,"sha256")?;
        if source_revision.is_empty()||expected.len()!=64{return Err("E_EVIDENCE: pinned series source".into());}
        let mut input=std::fs::File::open(operative::field(action,"sourcePath")?)?;
        let size=input.metadata()?.len();
        {let mut budget=store.budget.borrow_mut();
            if size==0||size>MAX_SOURCE||size.checked_mul(10).is_none_or(|n|n>budget.limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: actual canonical series source".into());}
            budget.charge(size.div_ceil(32)+1,size)?;}
        let mut bytes=Vec::new();input.by_ref().take(size+1).read_to_end(&mut bytes)?;
        if bytes.len()as u64!=size||format!("{:x}",Sha256::digest(&bytes))!=expected{return Err("E_INTEGRITY: pinned canonical series source changed".into());}
        let rows:Vec<Value>=serde_json::from_slice(&bytes)?;
        if rows.len()as u64!=declared{return Err("E_INTEGRITY: canonical series source count".into());}
        let mut codes=BTreeMap::new();
        for row in &rows{let(code,franchise,_,_)=validate(row)?;
            if codes.insert(code,franchise).is_some(){return Err("E_IDENTITY: source repeats a canonical series code".into());}}
        for franchise in codes.values(){
            if codes.get(franchise)!=Some(franchise){
                return Err("E_RELATION: missing or non-root franchise in authoritative source".into());
            }
        }
        let source_hash=store.put(ChunkKind::NATIVE,&bytes)?;evidence.insert(source_hash);
        let source=json!({"admission":"owner-authorized-namespace-snapshot","sourceRevision":source_revision,"sha256":expected,
            "count":declared,"bytes":{"chunk":source_hash.to_string(),"kind":ChunkKind::NATIVE.0,"bytes":size}});
        let mut index=Index{source,..Index::default()};
        for (ordinal,row) in rows.into_iter().enumerate(){
            store.budget.borrow().check()?;
            let mut payload=row.clone();payload["sourceRecord"]=row;
            payload["provenance"]=json!({"sourceRevision":source_revision,"sha256":expected,"ordinal":ordinal,"authority":"admitted-canonical-source"});
            let entry=record(namespace,payload)?;index.add(&mut store,&entry)?;insert_record(&mut records,entry)?;
        }
        (index,json!({"state":"source-imported","count":declared,"sourceRevision":source_revision}))
    }else{
        let mut index=Index::load(&store,&taxonomy["seriesIndex"])?;
        let provenance=owner_provenance(action)?;
        if operation=="add"{
            let name=operative::field(action,"canonical_name")?;
            let aliases=string_list(&action["aliases"])?;
            let requested=json!({"canonical_name":name,"aliases":aliases});
            let mut matches=BTreeSet::new();
            for name in names(&requested)?{matches.extend(index.owners(&store,&name)?);}
            let franchise=action["franchise"].as_str();
            if !matches.is_empty(){
                let mut candidates=Vec::new();
                for code in matches{let(hash,entry)=index.lookup(&store,&code)?.ok_or("E_INTEGRITY: canonical alias points outside index")?;
                    candidates.push(json!({"canonicalId":code,"object":entry["id"],"canonical_name":entry["payload"]["canonical_name"],"franchise":entry["payload"]["franchise"],"entryDigest":hash.to_string()}));}
                let existing=candidates.len()==1&&franchise.is_none_or(|f|candidates[0]["franchise"]==f);
                return Ok(Maintenance::Unchanged(json!({"state":if existing{"existing"}else{"clarification-required"},"candidates":candidates,"published":false})));
            }
            let(code,franchise)=if let Some(franchise)=franchise{
                let(base,child)=parse(franchise)?;
                if child.is_some()||index.lookup(&store,franchise)?.is_none_or(|(_,entry)|entry["payload"]["franchise"]!=franchise){
                    return Err("E_RELATION: existing canonical franchise root required".into());
                }
                let next=index.branch_high(&store,franchise)?.checked_add(1).ok_or("E_LIMIT: franchise ordinal")?;
                (format!("{}-{next}",base_code(base)),franchise.to_owned())
            }else{
                let next=index.base.checked_add(1).ok_or("E_LIMIT: canonical series ordinal")?;let code=base_code(next);(code.clone(),code)
            };
            let entry=record(namespace,json!({"series_code":code,"canonical_name":name,"aliases":aliases,"franchise":franchise,
                "verified":false,"provenance":provenance}))?;
            index.add(&mut store,&entry)?;
            let code=operative::field(&entry["payload"],"series_code")?;
            let(hash,_)=index.lookup(&store,code)?.ok_or("E_INTEGRITY: canonical series insertion missing")?;
            let receipt=json!({"state":"added","canonicalId":code,"object":entry["id"],"entryDigest":hash.to_string()});
            insert_record(&mut records,entry)?;(index,receipt)
        }else if operation=="update"{
            let code=operative::field(action,"series_code")?;
            let(hash,old)=index.lookup(&store,code)?.ok_or("E_UNAVAILABLE: canonical series ID")?;
            if action["expectedEntryDigest"]!=hash.to_string(){return Err("E_CONFLICT: canonical series entry revision changed".into());}
            let changes=action["changes"].as_object().filter(|o|!o.is_empty()&&o.keys().all(|k|matches!(k.as_str(),"canonical_name"|"aliases"|"verified")))
                .ok_or("E_PERMISSION: explicit series metadata changes only; IDs/franchise remain immutable")?;
            let mut next=old.clone();
            for (key,value) in changes{next["payload"][key]=value.clone();}
            if next["payload"]["verified"].as_bool().is_none(){return Err("E_TYPE: canonical verification state".into());}
            let old_names=names(&old["payload"])?;let new_names=names(&next["payload"])?;
            for name in new_names.difference(&old_names){let mut owners=index.owners(&store,name)?;owners.remove(code);
                if !owners.is_empty()&&action["allowAmbiguousAliases"]!=true{return Err("E_CONFLICT: canonical alias already identifies another series".into());}}
            next["payload"]["maintenance"]=json!({"previousEntryDigest":hash.to_string(),"provenance":provenance});
            index.replace(&mut store,&old,&next)?;
            let(new_hash,_)=index.lookup(&store,code)?.ok_or("E_INTEGRITY: canonical series update missing")?;
            let receipt=json!({"state":"updated","canonicalId":code,"object":next["id"],"previousEntryDigest":hash.to_string(),"entryDigest":new_hash.to_string()});
            insert_record(&mut records,next)?;(index,receipt)
        }else{return Err("E_UNSUPPORTED: canonical series maintenance operation".into());}
    };
    next_root["payload"]["data"]["taxonomy"]["seriesIndex"]=index.value(&store)?;
    Ok(Maintenance::Changed{root:next_root,records,evidence,receipt})
}

#[cfg(test)]
mod tests{
    use super::*;
    fn row(code:&str,franchise:&str)->Value{
        json!({"series_code":code,"franchise":franchise,"canonical_name":"Fixture","aliases":[],"verified":true})
    }
    #[test]
    fn preserves_legacy_unsuffixed_franchise_links(){
        let(code,franchise,base,child)=validate(&row("SE0889","SE0888")).unwrap();
        assert_eq!((code.as_str(),franchise.as_str(),base,child),("SE0889","SE0888",889,None));
        assert!(validate(&row("SE0888-2","SE0888")).is_ok());
        assert!(validate(&row("SE0888-2","SE0889")).is_err());
        assert!(validate(&row("SE0889","SE0888-1")).is_err());
    }
}
