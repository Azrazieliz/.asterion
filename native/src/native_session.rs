//! Checkpoint 19 files use the existing host/C/JNI session and viewer surfaces.
//! This is an indexed package binding, not another application or service.
use crate::{neutral::{self,cbor,ChunkRead,ChunkWrite,ChunkKind,
    container::{Reader,Writer,ReadLimits,AuthorityState},identity::{Digest,SemanticId,NamespaceId,TrustedKeys,Profile,SignedManifest,AuthorityScope},
    merkle::{MerkleMap,RangeCursor},closure::ChunkRef},operative::{self,Budget,Limits,Snapshot},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},io::Read,path::{Path,PathBuf},str::FromStr,
    sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}};
#[path="native_edit.rs"]mod edit;
#[path="native_task_stage.rs"]mod task_stage;
#[path="native_task_cache.rs"]mod task_cache;
#[path="native_memory.rs"]mod memory;
#[path="native_callbacks.rs"]mod callbacks;

pub(crate) fn decode_hex<const N:usize>(text:&str)->Result<[u8;N]> {
    if text.len()!=N*2{return Err("E_TYPE: key/digest extent".into());}
    let mut result=[0;N];
    for (i,pair) in text.as_bytes().chunks_exact(2).enumerate(){
        result[i]=u8::from_str_radix(std::str::from_utf8(pair)?,16)?;
    }Ok(result)
}
pub fn recognizes(path:&Path)->Result<bool>{
    let mut f=std::fs::File::open(path)?;let mut head=[0;32];
    let n=f.read(&mut head)?;Ok(neutral::container::is_neutral_header(&head[..n]))
}
pub fn projection(value:&cbor::Value)->Result<Value>{
    Ok(match value {
        cbor::Value::Tag(neutral::identity::SEMANTIC_ID_TAG,_)=>Value::String(SemanticId::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::identity::NAMESPACE_TAG,_)=>Value::String(NamespaceId::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::identity::DIGEST_TAG,_)=>Value::String(Digest::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::closure::CHUNK_REF_TAG,_)=>{
            let r=ChunkRef::from_value(value)?;let mut fields=serde_json::Map::new();fields.insert("chunk".into(),Value::String(r.digest.to_string()));fields.insert("kind".into(),json!(r.kind.0));fields.insert("bytes".into(),json!(r.raw_bytes));Value::Object(fields)
        }
        cbor::Value::Tag(tag,inner)=>{let mut fields=serde_json::Map::new();fields.insert("nativeTag".into(),json!(tag));fields.insert("value".into(),projection(inner)?);Value::Object(fields)},
        cbor::Value::Bytes(bytes)=>json!({"nativeBytes":bytes}),
        cbor::Value::Array(a)=>Value::Array(a.iter().map(projection).collect::<Result<_>>()?),
        cbor::Value::Map(m)=>{
            let mut out=serde_json::Map::new();
            for (k,v) in m {
                let k=k.string()?.to_owned();if out.insert(k,projection(v)?).is_some(){return Err("E_ENCODING: duplicate map key".into());}
            }Value::Object(out)
        }
        _=>value.to_json()?,
    })
}
fn projected_bytes(value:&cbor::Value,maximum:u64,depth:u32)->Result<u64>{
    if depth>128{return Err("E_RESOURCE_EXHAUSTED: native projection depth".into());}
    let unit=std::mem::size_of::<Value>()as u64;
    let sum=|a:u64,b:u64|a.checked_add(b).filter(|n|*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: native projection memory");
    let size=match value{
        cbor::Value::Tag(neutral::identity::SEMANTIC_ID_TAG,_)=>sum(unit,73)?,
        cbor::Value::Tag(neutral::identity::NAMESPACE_TAG,_)=>sum(unit,36)?,
        cbor::Value::Tag(neutral::identity::DIGEST_TAG,_)=>sum(unit,64)?,
        cbor::Value::Tag(neutral::closure::CHUNK_REF_TAG,_)=>sum(unit,1024+3*256+14+64)?,
        cbor::Value::Tag(_,inner)=>sum(unit+1024+2*256+14,projected_bytes(inner,maximum,depth+1)?.saturating_sub(unit))?,
        cbor::Value::Bytes(bytes)=>sum(unit+1024+256+11,(bytes.len()as u64).checked_mul(unit).ok_or("E_LIMIT: native byte projection")?)?,
        cbor::Value::Text(text)=>sum(unit,text.len()as u64)?,
        cbor::Value::Array(values)=>{let mut total=sum(unit,(values.len()as u64).checked_mul(unit).ok_or("E_LIMIT: native projected array")?)?;for value in values{total=sum(total,projected_bytes(value,maximum,depth+1)?.saturating_sub(unit))?;}total},
        cbor::Value::Map(values)=>{let mut total=sum(unit+if values.is_empty(){0}else{1024},(values.len()as u64).checked_mul(256).ok_or("E_LIMIT: native projected map")?)?;for(key,value)in values{total=sum(total,key.string()?.len()as u64)?;total=sum(total,projected_bytes(value,maximum,depth+1)?.saturating_sub(unit))?;}total},
        _=>unit,
    };if size>maximum{return Err("E_RESOURCE_EXHAUSTED: native projection memory".into());}Ok(size)
}
pub(crate) fn projection_bounded(value:&cbor::Value,maximum:u64)->Result<Value>{projected_bytes(value,maximum,0)?;projection(value)}
/// Input, decoded native tree and host projection share this one live-memory
/// grant. In particular a byte string cannot expand to millions of JSON number
/// slots before the host notices its decoded size.
pub(crate) fn decode_projection(bytes:&[u8],maximum:u64)->Result<Value>{
    let available=maximum.checked_sub(bytes.len()as u64).ok_or("E_RESOURCE_EXHAUSTED: native decode input memory")?;
    let native=cbor::decode_bounded(bytes,cbor::Limits::default(),usize::try_from(available)?)?;
    let remaining=available.checked_sub(cbor::value_bytes(&native,available)?).ok_or("E_RESOURCE_EXHAUSTED: native decode/projection memory")?;
    projection_bounded(&native,remaining)
}
/// Reverse the explicit host projection without turning arbitrary digest text
/// into dependencies. Only the typed chunk wrapper becomes a closure reference.
pub fn native_value(value:&Value)->Result<cbor::Value>{
    if let Some(o)=value.as_object(){
        if o.len()==3 && o.contains_key("chunk")&&o.contains_key("kind")&&o.contains_key("bytes") {
            return Ok(ChunkRef{digest:Digest::from_str(operative::field(value,"chunk")?)?,
                kind:ChunkKind(u16::try_from(value["kind"].as_u64().ok_or("E_TYPE: chunk kind")?)?),
                raw_bytes:value["bytes"].as_u64().ok_or("E_TYPE: chunk bytes")?}.value());
        }
        if o.len()==1&&o.contains_key("nativeBytes") {
            let bytes=value["nativeBytes"].as_array().ok_or("E_TYPE: native byte projection")?.iter()
                .map(|value|Ok(u8::try_from(value.as_u64().ok_or("E_TYPE: native octet")?)?)).collect::<Result<Vec<_>>>()?;
            return Ok(cbor::Value::Bytes(bytes));
        }
        if o.len()==2&&o.contains_key("nativeTag")&&o.contains_key("value") {
            return Ok(cbor::Value::Tag(value["nativeTag"].as_u64().ok_or("E_TYPE: native tag")?,Box::new(native_value(&value["value"])?)));
        }
        return Ok(cbor::Value::Map(o.iter().map(|(k,v)|{
            // These are semantic positions in the host projection, rather
            // than an inference that every digest-looking string is a link.
            let value=if k=="id"&&v.as_str().is_some_and(|s|SemanticId::from_str(s).is_ok()) {
                SemanticId::from_str(v.as_str().ok_or("E_TYPE: semantic ID")?)?.value()
            }else{native_value(v)?};Ok((cbor::Value::text(k),value))
        }).collect::<Result<_>>()?));
    }
    if let Some(a)=value.as_array(){return Ok(cbor::Value::Array(a.iter().map(native_value).collect::<Result<_>>()?));}
    cbor::Value::from_json(value)
}
/// Preserve native tag and byte distinctions on unchanged portions of an edit.
/// Human projections cannot silently erase a type just by round-tripping JSON.
fn merge_native(before:&cbor::Value,after:&Value)->Result<cbor::Value>{
    if projection(before)?==*after{return Ok(before.clone());}
    match (before,after) {
        (cbor::Value::Map(old),Value::Object(new))=>Ok(cbor::Value::Map(new.iter().map(|(key,value)|{
            let old=old.iter().find(|(k,_)|matches!(k,cbor::Value::Text(s) if s==key));
            Ok((cbor::Value::text(key),match old{Some((_,v))=>merge_native(v,value)?,None=>native_value(value)?}))
        }).collect::<Result<_>>()?)),
        (cbor::Value::Array(old),Value::Array(new))=>Ok(cbor::Value::Array(new.iter().enumerate().map(|(i,v)|{
            match old.get(i){Some(b)=>merge_native(b,v),None=>native_value(v)}
        }).collect::<Result<_>>()?)),
        _=>native_value(after),
    }
}
pub(crate) fn verify_statement(trust:&TrustedKeys,issuer:&str,domain:&str,body:&Value,proof:&Value)->Result<String>{
    use ed25519_dalek::Verifier;
    let namespace=NamespaceId::from_str(issuer)?;
    let key=decode_hex::<32>(operative::field(proof,"publicKey")?)?;
    if trust.revoked.contains(&key)||!trust.keys.get(&namespace).is_some_and(|keys|keys.contains(&key)){
        return Err("E_AUTHORITY: signed statement issuer is not trusted".into());
    }
    let fingerprint=operative::digest(domain,body)?;
    let signature=ed25519_dalek::Signature::from_bytes(&decode_hex::<64>(operative::field(proof,"signature")?)?);
    ed25519_dalek::VerifyingKey::from_bytes(&key)?.verify(fingerprint.as_bytes(),&signature)?;
    Ok(fingerprint)
}
fn kind(name:&str)->Result<ChunkKind>{
    match name{"objects"=>Ok(ChunkKind::OBJECT),"assertions"=>Ok(ChunkKind::ASSERTION),
        "relations"=>Ok(ChunkKind::RELATION),"mechanisms"=>Ok(ChunkKind::MECHANISM),_=>Err("E_TYPE: semantic kind".into())}
}
pub struct PackageSnapshot {pub reader:Arc<Reader>,namespace:String,revision:String}
impl PackageSnapshot {
    pub fn new(reader:Arc<Reader>)->Self{
        Self{namespace:reader.manifest().manifest.namespace.to_string(),revision:reader.revision().to_string(),reader}
    }
    fn index(&self,kind:&str)->MerkleMap{MerkleMap{root:self.reader.manifest().manifest.semantic_roots.get(kind).copied()}}
    fn decode_record(&self,expected:ChunkKind,id:&str,hash:Digest,b:&mut Budget<'_>)->Result<Value>{
        let reference=self.reader.reference(hash)?;b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;
        let chunk=self.reader.get_bounded(hash,b.limits.memory_bytes,b.cancellation())?;
        if chunk.kind!=expected{return Err("E_INTEGRITY: semantic kind disagrees with table".into());}
        let value=decode_projection(&chunk.bytes,b.limits.memory_bytes)?;
        if value["id"]!=id{return Err("E_INTEGRITY: stable record ID".into());}Ok(value)
    }
}
impl Snapshot for PackageSnapshot {
    fn namespace(&self)->&str{&self.namespace}
    fn revision(&self)->&str{&self.revision}
    fn record(&self,table:&str,id:&str,b:&mut Budget<'_>)->Result<Option<Value>>{
        let record_kind=kind(table)?;let id=SemanticId::from_str(id)?;
        if id.namespace.to_string()!=self.namespace{return Err("E_SCOPE: foreign namespace record".into());}
        b.charge(1,0)?;
        let memory=b.limits.memory_bytes;let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;let cancel=b.cancellation();
        let store=self.reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;Ok(memory)},cancel);
        self.reader.verify_semantic_index(table,&store,maximum,usize::try_from(memory)?,cancel)?;
        let hash=self.index(table).get(&store,&id.key())?;drop(store);
        hash.map(|h|self.decode_record(record_kind,&id.to_string(),h,b)).transpose()
    }
    fn scan(&self,table:&str,after:Option<&str>,limit:usize,b:&mut Budget<'_>)->Result<Vec<(String,Value)>>{
        let record_kind=kind(table)?;let map=self.index(table);
        let after=after.map(SemanticId::from_str).transpose()?;
        if after.is_some_and(|id|id.namespace.to_string()!=self.namespace){return Err("E_SCOPE: range namespace".into());}
        let cursor=after.map(|id|RangeCursor{root:map.root,after:id.key().to_vec(),end_exclusive:None});
        let cancel=b.cancellation();let memory=b.limits.memory_bytes;let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;
        let store=self.reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;Ok(memory)},cancel);
        self.reader.verify_semantic_index(table,&store,maximum,usize::try_from(memory)?,cancel)?;
        let page=map.range(&store,&[],None,cursor.as_ref(),limit.min(100_000),maximum,cancel)?;drop(store);
        let mut live=(page.entries.capacity()as u64).checked_mul(96).filter(|n|*n<=memory).ok_or("E_RESOURCE_EXHAUSTED: semantic page storage")?;page.entries.into_iter().map(|(key,hash)|{
            if key.len()!=32{return Err("E_INTEGRITY: semantic index key extent".into());}
            let id=SemanticId{namespace:NamespaceId(key[..16].try_into()?),local:key[16..].try_into()?};id.validate()?;
            let text=id.to_string();let available=b.limits.memory_bytes.checked_sub(live).ok_or("E_RESOURCE_EXHAUSTED: retained scan page")?;
            let saved=b.limits.memory_bytes;b.limits.memory_bytes=available;let decoded=self.decode_record(record_kind,&text,hash,b);b.limits.memory_bytes=saved;let value=decoded?;
            live=live.checked_add(crate::native_program::value_bytes(&value,memory,0)?+text.capacity()as u64+64).filter(|n|*n<=memory).ok_or("E_RESOURCE_EXHAUSTED: scan page memory")?;Ok((text,value))
        }).collect()
    }
    fn related(&self,id:&str,role:Option<&str>,b:&mut Budget<'_>)->Result<Vec<Value>>{
        let mut result=Vec::new();let mut after=None;let memory=b.limits.memory_bytes;let mut retained=0u64;
        // A missing disposable adjacency index retains an exact canonical scan.
        // It must exhaust the pinned range or report the resource boundary.
        loop {
            b.limits.memory_bytes=memory.checked_sub(retained).ok_or("E_RESOURCE_EXHAUSTED: retained relation selection")?;
            let scanned=self.scan("relations",after.as_deref(),256,b);b.limits.memory_bytes=memory;let page=scanned?;
            if page.is_empty(){break;}
            let page_bytes=page.iter().try_fold((page.capacity()as u64)*64,|sum,(key,value)|->Result<u64>{sum.checked_add(crate::native_program::value_bytes(value,memory,0)?).and_then(|n|n.checked_add(key.capacity()as u64)).filter(|n|*n<=memory).ok_or_else(||"E_RESOURCE_EXHAUSTED: relation page memory".into())})?;
            for (key,relation) in &page {
                after=Some(key.clone());
                let body=relation.get("payload").unwrap_or(relation);
                let applicable=body["ports"].as_object().is_some_and(|p|p.values().any(|v|v==id||v["object"]==id||v.as_array().is_some_and(|a|a.iter().any(|v|v==id||v["object"]==id))));
                if applicable&&role.is_none_or(|r|body["role"]==r||relation["type"]==r){
                    let extent=crate::native_program::value_bytes(body,memory,0)?.checked_add(key.len()as u64+256).ok_or("E_LIMIT: relation projection extent")?;
                    if retained.checked_add(page_bytes).and_then(|n|n.checked_add(extent)).is_none_or(|n|n>memory){return Err("E_RESOURCE_EXHAUSTED: selected relations memory".into());}
                    b.charge(extent.div_ceil(64),0)?;retained=retained.checked_add(extent).ok_or("E_LIMIT: retained relation extent")?;
                    let mut projection=body.clone();projection["id"]=json!(key);result.push(projection);
                }
            }
            if page.len()<256{break;}
        }Ok(result)
    }
}

/// Verify each contributing chunk under the caller's live resource grant.
/// A range read may select a few bytes, but hashing/decompression still charges
/// the complete native chunk that was actually needed to authenticate them.
pub(crate) fn read_resource(source:&PackageSnapshot,resource:&Value,start:u64,end:u64,b:&mut Budget<'_>)->Result<Vec<u8>>{
    let size=resource["size"].as_u64().ok_or("E_TYPE: resource size")?;
    let length=end.checked_sub(start).filter(|length|end<=size&&*length<=b.limits.output_bytes).ok_or("E_RANGE: native resource range")?;
    let descriptor_bytes=crate::native_program::value_bytes(resource,b.limits.memory_bytes,0)?;
    let available=b.limits.memory_bytes.checked_sub(descriptor_bytes).and_then(|bytes|bytes.checked_sub(length))
        .filter(|bytes|*bytes>0).ok_or("E_RESOURCE_EXHAUSTED: resource descriptor and result memory")?;
    let mut result=Vec::new();result.try_reserve_exact(usize::try_from(length)?)?;let mut logical=0u64;
    for item in resource["chunks"].as_array().ok_or("E_TYPE: resource chunks")?{
        b.charge(1,0)?;
        let declared=item.get("reference").unwrap_or(item);
        let reference=source.reader.reference(Digest::from_str(operative::field(declared,"chunk")?)?)?;
        if declared["kind"].as_u64()!=Some(u64::from(reference.kind.0))||declared["bytes"].as_u64()!=Some(reference.raw_bytes){return Err("E_INTEGRITY: resource reference".into());}
        let count=item["length"].as_u64().unwrap_or(reference.raw_bytes);let offset=item["offset"].as_u64().unwrap_or(0);
        if offset.checked_add(count).is_none_or(|value|value>reference.raw_bytes){return Err("E_RANGE: native chunk subrange".into());}
        let next=logical.checked_add(count).filter(|value|*value<=size).ok_or("E_INTEGRITY: resource declared extent")?;
        if next>start&&logical<end{
            b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;
            let chunk=source.reader.get_bounded(reference.digest,available,b.cancellation())?;reference.verify(&chunk)?;
            let from=usize::try_from(offset+start.saturating_sub(logical))?;let until=usize::try_from(offset+end.min(next)-logical)?;
            for block in chunk.bytes[from..until].chunks(65536){b.check()?;result.extend_from_slice(block);}
        }
        logical=next;
    }
    if logical!=size||result.len()as u64!=length{return Err("E_INTEGRITY: resource slice coverage".into());}Ok(result)
}

struct PublicationSnapshot{journal:PathBuf,participant:String,vector:operative::transactions::HeadVector,coherence:Option<Value>}
impl PublicationSnapshot{
    fn published(&self,namespace:&str)->Option<&str>{self.coherence.as_ref().filter(|state|state["status"]=="coherent_current").and_then(|state|state["heads"][namespace].as_str()).or_else(||self.vector.heads.get(namespace).map(String::as_str))}
}
pub struct NativeSession {
    pub source:PackageSnapshot,pub view_state:Value,
    pub host_limits:Limits,
    pub scene_cache:std::cell::RefCell<crate::scene_asset::NativeAssetCache>,
    pub media_cache:std::cell::RefCell<crate::neutral_view::NativeMediaCache>,
    path:PathBuf,trust:Arc<TrustedKeys>,edit:bool,compute:bool,caller:String,now:u64,
    dependencies:BTreeMap<String,Arc<Reader>>,signing:Option<ed25519_dalek::SigningKey>,
    pinned_sources:BTreeMap<(String,String),Arc<Reader>>,
    staged:BTreeMap<String,Value>,resolved:BTreeMap<String,Value>,
    leases:Arc<Mutex<operative::leases::LeaseBook>>,
    generated:Arc<BTreeMap<String,Value>>,artifacts:Arc<BTreeMap<String,Vec<u8>>>,
    clips:Arc<Mutex<BTreeMap<(String,String,String,String),Value>>>,
    incoming:Vec<tempfile::TempDir>,live_clock:bool,
    registered_views:BTreeMap<String,Box<NativeSession>>,
    output_views:BTreeMap<(String,String),Box<NativeSession>>,output_only:bool,
    publication:Option<PublicationSnapshot>,dependency_paths:BTreeMap<String,PathBuf>,
    continuations:Arc<Mutex<BTreeMap<String,Value>>>,
    external_memory:Arc<std::sync::atomic::AtomicU64>,
}
impl NativeSession {
    pub fn open(path:&Path,options:&Value)->Result<Self>{
        let host_limits=options.get("budget").map(|value|serde_json::from_value::<Limits>(value.clone())).transpose()?.unwrap_or_else(||{
            let mut limits=Limits::default();limits.work=100_000_000;limits
        });
        let cancelled=AtomicBool::new(false);let mut opening=Budget::new(host_limits.clone(),&cancelled);
        let mut retained=crate::native_program::value_bytes(options,host_limits.memory_bytes,0)?.checked_mul(3).and_then(|bytes|bytes.checked_add(65536))
            .filter(|bytes|*bytes<=host_limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: native opening options and trust retention")?;
        let trust=if options["trustedKeys"].is_object(){crate::native_construct::trust(options)?}else{TrustedKeys::default()};
        let trust=Arc::new(trust);
        let inspect=options["inspectUntrusted"]==true;
        let mut reader=memory::open_reader(path,options["revision"].as_str(),inspect,&trust,retained,&mut opening)?;
        let publication=if options["publication"].is_object(){
            if inspect{return Err("E_AUTHORITY: untrusted inspection cannot claim a coherent published vector".into());}
            let journal=PathBuf::from(operative::field(&options["publication"],"journal")?);
            let mut vector=operative::transactions::Journal::open_readonly(&journal)?.current()?;
            let participant=operative::field(&options["publication"],"participant")?.to_owned();
            let coherence=if let Some(configuration)=options["publication"].get("coherence"){
                let mut request=options.clone();
                for(key,value)in configuration.as_object().ok_or("E_TYPE: cross-store coherence configuration")?{request[key]=value.clone();}
                request["operation"]=json!("coherentState");request["journal"]=json!(journal);request["participant"]=json!(participant);
                request["budget"]=serde_json::to_value(&host_limits)?;
                let state=crate::native_transactions::request(&request,&AtomicBool::new(false))?;
                if state["status"]!="coherent_current"{return Err("E_PENDING: unresolved joint current publication".into());}
                vector=serde_json::from_value(state["participants"][&participant]["vector"].clone())?;
                Some(state)
            }else{None};
            let namespace=reader.manifest().manifest.namespace.to_string();
            let revision=vector.heads.get(&namespace).ok_or("E_UNAVAILABLE: file has no published head in this commit domain")?;
            if options["revision"].as_str().is_some_and(|pin|pin!=revision){return Err("E_STALE: historical pin differs from the requested current commit epoch".into());}
            if reader.revision().to_string()!=*revision{
                let occupied=retained.checked_add(reader.resident_bytes()?).ok_or("E_LIMIT: opening pinned metadata")?;
                reader=memory::open_reader(path,Some(revision),false,&trust,occupied,&mut opening)?;
            }
            Some(PublicationSnapshot{journal,participant,vector,coherence})
        }else{None};
        retained=retained.checked_add(reader.resident_bytes()?).ok_or("E_LIMIT: opened source metadata")?;
        let signing=if options["edit"]==true {
            if let Some(path)=options["signingKeyFile"].as_str(){
                let mut raw=Vec::new();std::fs::File::open(path)?.take(65).read_to_end(&mut raw)?;
                if raw.len()!=32{return Err("E_AUTHORITY: signing key must be 32 raw bytes".into());}
                let key=ed25519_dalek::SigningKey::from_bytes(raw.as_slice().try_into()?);raw.fill(0);
                if !trust.keys.get(&reader.manifest().manifest.namespace).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes())) {
                    return Err("E_AUTHORITY: signing key not authorized for namespace".into());
                }Some(key)
            }else{None}
        }else{None};
        let mut dependencies=BTreeMap::new();let mut dependency_paths=BTreeMap::new();let mut pinned_sources=BTreeMap::new();
        if let Some(paths)=options["dependencies"].as_array(){
            for entry in paths {
                let path=entry.as_str().or_else(||entry["path"].as_str()).ok_or("E_TYPE: dependency file path")?;
                let mut r=memory::open_reader(Path::new(path),entry["revision"].as_str(),false,&trust,retained,&mut opening)?;
                let namespace=r.manifest().manifest.namespace.to_string();
                let published=publication.as_ref().and_then(|state|state.published(&namespace));
                let exact=entry["revision"].as_str().or(published);
                if let Some(exact)=exact{if r.revision().to_string()!=exact{
                    let occupied=retained.checked_add(r.resident_bytes()?).ok_or("E_LIMIT: opening dependency metadata")?;
                    r=memory::open_reader(Path::new(path),Some(exact),false,&trust,occupied,&mut opening)?;
                }}
                if published.is_some_and(|pin|pin!=r.revision().to_string()){return Err("E_STALE: dependency pin differs from common commit epoch".into());}
                dependency_paths.insert(namespace.clone(),PathBuf::from(path));
                retained=retained.checked_add(r.resident_bytes()?).and_then(|bytes|bytes.checked_add(path.len()as u64+namespace.len()as u64+1024))
                    .filter(|bytes|*bytes<=host_limits.memory_bytes).ok_or("E_RESOURCE_EXHAUSTED: aggregate pinned source registry")?;
                let revision=r.revision().to_string();let r=Arc::new(r);
                if pinned_sources.insert((namespace.clone(),revision),r.clone()).is_some(){return Err("E_CONFLICT: duplicate exact dependency pin".into());}
                dependencies.entry(namespace).or_insert(r);
            }
        }
        let source=PackageSnapshot::new(Arc::new(reader));
        let session=Self{source,host_limits,path:path.to_owned(),trust,edit:options["edit"]==true,
            compute:options["compute"]==true&&!inspect,caller:options["caller"].as_str().unwrap_or("local-owner").into(),
            now:options["observedTime"].as_u64().unwrap_or(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()),dependencies,pinned_sources,signing,staged:BTreeMap::new(),resolved:BTreeMap::new(),
            leases:Arc::new(Mutex::new(Default::default())),scene_cache:Default::default(),media_cache:Default::default(),
            generated:Arc::new(BTreeMap::new()),artifacts:Arc::new(BTreeMap::new()),
            clips:Arc::new(Mutex::new(BTreeMap::new())),
            incoming:Vec::new(),live_clock:options.get("observedTime").is_none(),
            registered_views:BTreeMap::new(),
            output_views:BTreeMap::new(),output_only:false,
            publication,dependency_paths,
            continuations:Arc::new(Mutex::new(BTreeMap::new())),external_memory:Arc::new(std::sync::atomic::AtomicU64::new(0)),
            view_state:json!({"section":0,"selected":null,"version":null,"yaw":0.35,"pitch":0.15,"zoom":1.0,"mode":"surface","isolation":[],"tick":0})};
        session.resident_bytes()?;Ok(session)
    }
    fn lease(&self)->operative::leases::Lease{
        operative::leases::Lease{id:format!("local:{}",self.source.revision()),namespace:self.source.namespace().into(),
            revision:self.source.revision().into(),caller:self.caller.clone(),purpose:"host-authorized file inspection".into(),
            operations:["query","invoke"].into_iter().map(str::to_owned).collect(),
            selectors:vec![operative::leases::Selector{object:"*".into(),path:String::new()}],
            effects:if self.edit{["candidate.write"].into_iter().map(str::to_owned).collect()}else{BTreeSet::new()},
            not_before:self.now,expires:u64::MAX,cost:u64::MAX,retention:["local"].into_iter().map(str::to_owned).collect(),
            delegate:false,epoch:0,parent:None,issuer:"host".into()}
    }
    fn source_at(&self,namespace:&str,revision:&str)->Result<Arc<Reader>>{
        if namespace==self.source.namespace()&&revision==self.source.revision(){return Ok(self.source.reader.clone());}
        self.pinned_sources.get(&(namespace.into(),revision.into())).cloned().ok_or_else(||"E_UNAVAILABLE: exact source revision was not selected by the host".into())
    }
    fn foreign_request(&self,q:&Value)->bool{
        q["namespace"].as_str().is_some_and(|namespace|namespace!=self.source.namespace())||
            q["revision"].as_str().is_some_and(|revision|revision!=self.source.revision())
    }
    fn limits_for(&self,q:&Value)->Result<Limits>{
        let mut limits=q.get("budget").map(|value|serde_json::from_value::<Limits>(value.clone())).transpose()?.unwrap_or_else(||self.host_limits.clone());
        if limits.work>self.host_limits.work||limits.read_bytes>self.host_limits.read_bytes||limits.output_bytes>self.host_limits.output_bytes||
            limits.memory_bytes>self.host_limits.memory_bytes||limits.depth>self.host_limits.depth||limits.branches>self.host_limits.branches{
            return Err("E_PERMISSION: requested resource profile exceeds the host grant".into());
        }
        limits.memory_bytes=limits.memory_bytes.min(self.available_memory()?);
        if limits.memory_bytes<65536{return Err("E_RESOURCE_EXHAUSTED: no working memory after native session retention".into());}
        Ok(limits)
    }
    pub fn snapshot(&self,cancel:&AtomicBool)->Result<Value>{
        if self.output_only{
            if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: retained production view".into());}
            let resources=self.artifacts.keys().map(|id|(id.clone(),self.generated[id]["payload"].clone())).collect::<BTreeMap<_,_>>();
            let outputs=self.generated.iter().filter(|(_,record)|record["payload"]["role"]=="executable.results").map(|(id,_)|id.clone()).collect::<Vec<_>>();
            return Ok(json!({"profile":self.source.reader.manifest().manifest.profile.map(|profile|profile.to_string()),"namespace":self.source.namespace(),
                "revision":self.source.revision(),"objects":self.generated.as_ref(),"assertions":{},"relations":[],"mechanisms":{},"resources":resources,"data":{},
                "content":{"executable.results":outputs},"operations":{},"viewState":self.view_state,"outputView":true,"canonicalPublication":false}));
        }
        let mut snapshot=self.snapshot_source(&self.source,None,cancel)?;
        let clips=self.contextual_clips(cancel)?;
        snapshot["contextualOffers"]=json!(clips.iter().flat_map(|clip|clip["offers"].as_array().into_iter().flatten().cloned()).collect::<Vec<_>>());
        snapshot["clips"]=json!(clips);
        for(id,record)in self.generated.iter(){
            snapshot["objects"][id]=record.clone();
            if self.artifacts.contains_key(id){snapshot["resources"][id]=record["payload"].clone();}
        }
        if let Some(publication)=&self.publication{
            snapshot["publicationEpoch"]=json!(publication.vector.epoch);
            snapshot["publicationHeads"]=json!(publication.vector.heads);
            if let Some(coherence)=&publication.coherence{snapshot["jointPublication"]=coherence.clone();}
        }
        Ok(snapshot)
    }
    fn contextual_clips(&self,cancel:&AtomicBool)->Result<Vec<Value>>{
        let selected=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.iter()
            .filter(|((consumer,consumer_revision,_,_),_)|consumer==self.source.namespace()&&consumer_revision==self.source.revision())
            .map(|((_,_,namespace,revision),policy)|(namespace.clone(),revision.clone(),policy.clone())).collect::<Vec<_>>();
        let router=self.router(Arc::new(AtomicBool::new(false)));let mut budget=Budget::new(self.limits_for(&json!({}))?,cancel);let mut clips=Vec::new();
        for(namespace,revision,policy)in selected{
            budget.check()?;
            let mut clip=json!({"namespace":namespace,"revision":revision,"title":policy["title"],"object":policy["object"],
                "purpose":policy["purpose"],"lease":policy["activeLease"],"offers":[]});
            let source=match self.source_at(&namespace,&revision){Ok(source)=>source,Err(_)=>{clip["state"]=json!("source_unavailable");clips.push(clip);continue;}};
            if source.revision().to_string()!=revision{clip["state"]=json!("source_revision_unavailable");clips.push(clip);continue;}
            clip["profile"]=json!(source.manifest().manifest.profile.map(|profile|profile.to_string()));
            let lease=match router.foreign_lease(&namespace,&revision,"invoke","",0){Ok(lease)=>lease,Err(error)=>{
                clip["state"]=json!("no_active_invocation_grant");clip["reason"]=json!(error.to_string());clips.push(clip);continue;
            }};
            clip["lease_epoch"]=json!(lease.epoch);clip["generation"]=json!(self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation());
            let before_work=budget.work;
            let reservation=self.leases.lock().map_err(|_|"E_INTERNAL: lease accounting")?.reserve_cost(&lease.id,&router.root,"invoke",router.observed_authority_time()?,budget.limits.work.saturating_sub(budget.work))?;
            let mut charge=LeaseCharge{book:self.leases.clone(),reservation:Some(reservation)};
            let mut offers=Vec::new();let pinned=PackageSnapshot::new(source.clone());
            for(operation,export)in &source.manifest().manifest.exports{
                if lease.select(&export.object.to_string(),"").is_err(){continue;}
                let Some(record)=pinned.record("mechanisms",&export.object.to_string(),&mut budget)?else{continue;};
                let mut contract:operative::contracts::Contract=serde_json::from_value(record["payload"]["contract"].clone())?;
                if contract.owner_revision=="self"{contract.owner_revision=revision.clone();}
                let roles=contract.inputs.iter().filter(|(_,role)|matches!(role.semantic_id.as_str(),"asterion:native/construction"|"asterion:sound/score"))
                    .map(|(name,role)|(name.clone(),role.semantic_id.clone())).collect::<Vec<_>>();
                if roles.is_empty(){continue;}
                let binding=router.bind_foreign(&namespace,&revision,operation,&lease,&mut budget);
                for(construction_role,semantic_role)in roles{
                let mut offer=json!({"namespace":namespace,"revision":revision,"operation":operation,"mechanism":export.object.to_string(),
                    "constructionRole":construction_role,"semanticRole":semantic_role,"contract":contract,"contractFingerprint":contract.fingerprint()?,"lease":lease.id,
                    "lease_epoch":lease.epoch,"generation":clip["generation"],"profile":clip["profile"],"inputs":record["payload"]["inputDefaults"]});
                match &binding{
                    Ok(binding)=>{offer["bindingStatus"]=json!("bound");offer["binding"]=binding.clone();},
                    Err(error)=>{offer["bindingStatus"]=json!("unavailable");offer["reason"]=json!(error.to_string());},
                }
                budget.output(&offer)?;offers.push(offer);
                }
            }
            self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.authorize(&lease.id,&router.root,"invoke",router.observed_authority_time()?)?;
            charge.finish(budget.work.checked_sub(before_work).ok_or("E_INTERNAL: contextual offer cost")?)?;
            clip["state"]=json!("pinned");clip["offers"]=json!(offers);clips.push(clip);
        }Ok(clips)
    }
    fn snapshot_source(&self,source:&PackageSnapshot,lease:Option<&operative::leases::Lease>,cancel:&AtomicBool)->Result<Value>{
        let mut budget=Budget::new(self.limits_for(&json!({}))?,cancel);self.snapshot_source_bounded(source,lease,&mut budget)
    }
    fn snapshot_source_bounded(&self,source:&PackageSnapshot,lease:Option<&operative::leases::Lease>,b:&mut Budget<'_>)->Result<Value>{
        let memory=b.limits.memory_bytes;
        let m=&source.reader.manifest().manifest;
        let profile=m.profile.ok_or("E_UNSUPPORTED: neutral file has no derivative profile")?.to_string();
        let export=m.exports.get("asterion.profile").ok_or("E_INCOMPLETE: derivative profile content missing")?;
        let root_id=export.object.to_string();if let Some(lease)=lease{lease.select(&root_id,"")?;}
        let root=source.record("objects",&root_id,b)?.ok_or("E_INCOMPLETE: profile root missing")?;
        let extent=crate::native_program::value_bytes(&root,memory,0)?;
        if extent.checked_mul(5).and_then(|bytes|bytes.checked_add(65536)).is_none_or(|bytes|bytes>memory){return Err("E_RESOURCE_EXHAUSTED: derivative profile projection memory".into());}
        let body=root.get("payload").or_else(||root.get("value")).ok_or("E_TYPE: profile native payload")?;
        let mut snapshot=json!({"profile":profile,"namespace":source.namespace(),"revision":source.revision(),
            "content":body["content"],"data":body["data"],"operations":body["operations"],
            "objects":{},"assertions":{},"relations":[],"mechanisms":{},"resources":{},"viewState":self.view_state});
        if let Some(data)=body["data"].as_object(){for(key,value)in data{if snapshot.get(key).is_none(){snapshot[key]=value.clone();}}}
        fn references(value:&Value,out:&mut BTreeSet<String>,b:&mut Budget<'_>,depth:u32)->Result<()>{
            b.charge(1,0)?;if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: profile semantic reference depth".into());}
            match value{
                Value::String(text)=>{if SemanticId::from_str(text).is_ok()&&!out.contains(text){
                    if (out.len()as u64+1).checked_mul(384).is_none_or(|bytes|bytes>b.limits.memory_bytes/8){return Err("E_RESOURCE_EXHAUSTED: profile semantic reference frontier".into());}
                    out.insert(text.clone());
                }},
                Value::Array(values)=>for value in values{references(value,out,b,depth+1)?;},
                Value::Object(values)=>for value in values.values(){references(value,out,b,depth+1)?;},_=>{},
            }Ok(())
        }
        let mut queue=BTreeSet::new();references(body,&mut queue,b,0)?;
        snapshot["objects"][&root_id]=root;
        let mut seen=BTreeSet::from([root_id]);let mut retained=crate::native_program::value_bytes(&snapshot,memory,0)?;
        while let Some(id)=queue.pop_first(){
            b.charge(1,0)?;if !seen.insert(id.clone()){continue;}
            let index_bytes=(queue.len()as u64+seen.len()as u64).checked_mul(384).ok_or("E_RESOURCE_EXHAUSTED: profile semantic index extent")?;
            let available=memory.checked_sub(retained).and_then(|bytes|bytes.checked_sub(index_bytes)).filter(|bytes|*bytes>=4096).ok_or("E_RESOURCE_EXHAUSTED: retained native profile and index memory")?;
            let Ok(semantic)=SemanticId::from_str(&id)else{continue;};
            if semantic.namespace.to_string()!=source.namespace(){continue;}
            if let Some(lease)=lease{lease.select(&id,"")?;}
            for table in ["objects","assertions","relations","mechanisms"]{
                b.limits.memory_bytes=available/3;let read=source.record(table,&id,b);b.limits.memory_bytes=memory;
                if let Some(record)=read?{
                    let extent=crate::native_program::value_bytes(&record,available/3,0)?;
                    let body=record.get("payload").or_else(||record.get("value")).unwrap_or(&Value::Null);
                    let resource=body["chunks"].is_array()&&body["size"].is_u64();
                    references(&record,&mut queue,b,0)?;
                    let additional=extent.checked_mul(if resource{2}else{1}).and_then(|bytes|bytes.checked_add(id.len()as u64+1024)).ok_or("E_RESOURCE_EXHAUSTED: profile record projection extent")?;
                    retained=retained.checked_add(additional).filter(|bytes|bytes.checked_add(index_bytes).is_some_and(|sum|sum<=memory)).ok_or("E_RESOURCE_EXHAUSTED: aggregate native profile memory")?;
                    if resource{snapshot["resources"][&id]=body.clone();}
                    if table=="relations"{snapshot[table].as_array_mut().ok_or("E_INTERNAL: relation profile projection")?.push(record);}
                    else{snapshot[table][&id]=record;}
                    break;
                }
            }
        }
        snapshot["authorityStatus"]=json!(if source.reader.authority()==AuthorityState::Authorized{"authorized"}else{"verified_origin_only"});
        snapshot["accessReceipt"]=b.receipt();Ok(snapshot)
    }
    fn foreign_snapshot(&self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let namespace=q["namespace"].as_str().unwrap_or(self.source.namespace());let revision=operative::field(q,"revision")?;
        let source=self.source_at(namespace,revision)?;
        if source.revision().to_string()!=revision{return Err("E_STALE: target file revision".into());}
        let router=self.router(cancel.clone());
        let root=source.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: target profile")?.object.to_string();
        let lease=router.foreign_lease(namespace,revision,"query",&root,0)?;
        if q.get("lease").is_some_and(|id|id!=&lease.id)||q.get("lease_epoch").is_some_and(|epoch|epoch.as_u64()!=Some(lease.epoch))||
            q.get("generation").is_some_and(|generation|generation.as_u64()!=self.leases.lock().ok().map(|book|book.generation())){
            return Err("E_PERMISSION: stale target native handle".into());
        }
        let reservation=self.leases.lock().map_err(|_|"E_INTERNAL: lease accounting")?.reserve_cost(&lease.id,&router.root,"query",router.observed_authority_time()?,self.host_limits.work)?;
        let mut charge=LeaseCharge{book:self.leases.clone(),reservation:Some(reservation)};
        let mut snapshot=self.snapshot_source(&PackageSnapshot::new(source.clone()),Some(&lease),&cancel)?;
        self.leases.lock().map_err(|_|"E_INTERNAL: lease accounting")?.authorize(&lease.id,&router.root,"query",router.observed_authority_time()?)?;
        charge.finish(snapshot["accessReceipt"]["work"].as_u64().ok_or("E_INTERNAL: missing native read receipt")?)?;
        snapshot["viewState"]=q.get("viewState").cloned().unwrap_or_else(||json!({"section":0,"selected":null,"version":null,"tick":0}));
        snapshot["readLease"]=json!({"lease":lease.id,"lease_epoch":lease.epoch,"generation":self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation()});
        Ok(snapshot)
    }
    pub fn resource_info(&self,id:&str)->Result<Value>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(self.host_limits.clone(),&cancel);self.resource_info_bounded(id,&mut b)
    }
    pub fn resource_info_bounded(&self,id:&str,b:&mut Budget<'_>)->Result<Value>{
        if self.artifacts.contains_key(id){let info=&self.generated.get(id).ok_or("E_INCOMPLETE: generated resource")?["payload"];
            let extent=crate::native_program::value_bytes(info,b.limits.memory_bytes,0)?;b.charge(extent.div_ceil(64)+1,0)?;return Ok(info.clone());}
        if self.output_only{return Err("E_PERMISSION: retained output view does not grant source-file reads".into());}
        let record=self.source.record("objects",id,b)?.ok_or("E_UNAVAILABLE: native resource")?;
        let payload=record.get("payload").or_else(||record.get("value")).ok_or("E_TYPE: resource payload")?;
        if payload["size"].as_u64().is_none()||payload["chunks"].as_array().is_none(){return Err("E_TYPE: resource extent/chunks".into());}
        let extent=crate::native_program::value_bytes(&record,b.limits.memory_bytes,0)?;
        if extent.checked_mul(2).is_none_or(|bytes|bytes>b.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: resource descriptor copy".into());}
        b.charge(extent.div_ceil(64)+1,0)?;
        Ok(payload.clone())
    }
    pub fn resource(&self,id:&str,start:u64,end:u64)->Result<Vec<u8>>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(self.host_limits.clone(),&cancel);self.resource_bounded(id,start,end,&mut b)
    }
    pub fn resource_bounded(&self,id:&str,start:u64,end:u64,b:&mut Budget<'_>)->Result<Vec<u8>>{
        b.check()?;
        let length=end.checked_sub(start).filter(|length|*length<=b.limits.output_bytes&&*length<=b.limits.memory_bytes/4).ok_or("E_RESOURCE_EXHAUSTED: native resource range output")?;
        if let Some(bytes)=self.artifacts.get(id){
            if end>bytes.len()as u64{return Err("E_RANGE: retained resource".into());}b.charge(length.div_ceil(64)+1,0)?;
            return Ok(bytes[usize::try_from(start)?..usize::try_from(end)?].to_vec());
        }
        if self.output_only{return Err("E_PERMISSION: retained output view does not grant source-file reads".into());}
        let resource=self.resource_info_bounded(id,b)?;read_resource(&self.source,&resource,start,end,b)
    }
    pub fn request(&mut self,request:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        request.as_object().ok_or("E_TYPE: native request envelope")?;
        if request.get("params").is_some_and(|value|!value.is_null()&&!value.is_object()){return Err("E_TYPE: native request parameters".into());}
        let request_bytes=crate::native_program::value_bytes(request,self.available_memory()?,0)?;
        let peak=request_bytes.checked_mul(3).and_then(|bytes|bytes.checked_add(4096)).ok_or("E_LIMIT: flattened request memory")?;
        let mut request_memory=self.reserve_external(peak)?;
        if self.live_clock{self.now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();}
        let mut q=request.clone();
        if let Some(params)=request["params"].as_object(){for(k,v)in params{if k=="method"{return Err("E_TYPE: method override".into());}q[k]=v.clone();}}
        // The envelope is flattened once. Retaining it would let a forwarded
        // child request restore an obsolete revision or a broader old budget.
        if let Some(fields)=q.as_object_mut(){fields.remove("params");}
        let live=request_bytes.checked_add(crate::native_program::value_bytes(&q,peak,0)?).and_then(|bytes|bytes.checked_add(4096)).ok_or("E_LIMIT: live native request memory")?;
        request_memory.shrink(live)?;
        if q["outputView"]==true&&!self.output_only{
            let _forward=self.reserve_external(crate::native_program::value_bytes(&q,self.available_memory()?,0)?.checked_add(4096).ok_or("E_LIMIT: forwarded request")?)?;
            let forwarded=self.limits_for(&q)?;
            let key=(operative::field(&q,"namespace")?.to_owned(),operative::field(&q,"revision")?.to_owned());
            let target=self.output_views.get_mut(&key).ok_or("E_UNAVAILABLE: actual retained production view")?;
            let forwarded=forwarded.intersection(&target.host_limits);
            let _scope=target.restrict_external_to(forwarded.memory_bytes)?;
            q["budget"]=serde_json::to_value(forwarded)?;
            let mut selected=q.clone();let fields=selected.as_object_mut().ok_or("E_TYPE: output view request")?;
            fields.remove("consumerRevision");fields.remove("outputView");fields.remove("hostView");
            let mut result=target.request(&selected,cancel)?;
            if matches!(q["method"].as_str(),Some("derivativeDescribe"|"derivativeSelect"|"derivativeValidate")){result["readLease"]=json!({"outputView":true});}
            return Ok(result);
        }
        // A newly constructed target is an independently authorized native
        // session in the same existing host. Only human/host requests enter
        // this boundary; file-originated calls still use scoped NativeRouter.
        if q["hostView"]==true{
          if let Some(namespace)=q["namespace"].as_str().filter(|n|*n!=self.source.namespace()).map(str::to_owned){
            let _forward=self.reserve_external(crate::native_program::value_bytes(&q,self.available_memory()?,0)?.checked_add(4096).ok_or("E_LIMIT: forwarded request")?)?;
            let forwarded=self.limits_for(&q)?;
            if let Some(target)=self.registered_views.get_mut(&namespace){
                let forwarded=forwarded.intersection(&target.host_limits);
                let _scope=target.restrict_external_to(forwarded.memory_bytes)?;
                q["budget"]=serde_json::to_value(forwarded)?;
                let mut selected=q.clone();selected.as_object_mut().ok_or("E_TYPE: host target request")?.remove("consumerRevision");
                let mut result=target.request(&selected,cancel)?;
                if matches!(q["method"].as_str(),Some("derivativeDescribe"|"derivativeSelect"|"derivativeValidate")){
                    result["readLease"]=json!({"hostView":true});
                }
                return Ok(result);
            }
          }
        }
        let method=operative::field(&q,"method")?.to_owned();
        if self.output_only&&!matches!(method.as_str(),"capabilities"|"inspect"|"packages"|"nativeQuery"|"query"|"nativeResourceRead"|"resourceInfo"|"nativeExport"|
            "derivativeSelect"|"derivativeDescribe"|"derivativeView"|"viewState"|"sceneDescribe"|"scenePick"|"imagePick"|"viewSelect"|"viewOrbit"|"viewMode"|
            "viewIsolate"|"viewImage"|"viewScroll"|"viewGraph"|"mediaInfo"|"mediaWaveform"|"mediaSelect"|"mediaSeek"|"audio"|"toggle"|"tick"|"textScale"){
            return Err("E_PERMISSION: retained production view conveys inspection/export rights, not source owner authority".into());
        }
        if q.get("consumerRevision").is_some_and(|revision|revision!=self.source.revision()){return Err("E_STALE: receiver revision changed".into());}
        let receiver_operation=matches!(method.as_str(),"clipIssue"|"clipAttach"|"clipDetach"|"clipRevoke"|"nativeRegisterConstructed"|"nativeImport");
        let selected_revision=if !receiver_operation&&self.foreign_request(&q){
            q["revision"].as_str().ok_or("E_STALE: foreign request needs an exact revision")?
        }else{self.source.revision()};
        if q.get("expected").is_some_and(|v|v!=selected_revision){
            return Err("E_REVISION_CONFLICT: selected native revision changed".into());
        }
        let mut b=Budget::new(self.limits_for(&q)?,&cancel);
        match method.as_str(){
            "nativeTask"=>{
                let mut host=q.clone();host["budget"]=serde_json::to_value(self.limits_for(&q)?)?;
                if host["operation"]=="run"{
                    if !self.compute{return Err("E_PERMISSION: trusted native execution capability required for a task stage".into());}
                    let mut execute=|call:&operative::tasks::StageCall,live:Arc<AtomicBool>|self.task_stage(&host,call,live);
                    crate::native_tasks::run_next(&host,cancel,&mut execute)
                }else{crate::native_tasks::request(&host,&cancel)}
            }
            "nativeConstruct"|"nativeStageCandidate"|"nativePublishCandidate"|"nativeTransaction"|"nativeEvolution"=>{
                if !self.edit{return Err("E_PERMISSION: host session has no construction/publication authority".into());}
                let mut host=q.clone();host["budget"]=serde_json::to_value(self.limits_for(&q)?)?;
                match method.as_str(){
                    "nativeConstruct"=>crate::native_construct::construct(&host,&cancel),
                    "nativeStageCandidate"=>crate::native_construct::stage_candidate(&host,&cancel),
                    "nativePublishCandidate"=>crate::native_construct::publish_candidate(&host,&cancel),
                    "nativeTransaction"=>crate::native_transactions::request(&host,&cancel),
                    _=>crate::native_evolution::request(&host,&cancel),
                }
            }
            "capabilities"=>Ok(json!({"protocol":"asterion.native/1","profile":self.source.reader.manifest().manifest.profile.map(|p|p.to_string()),
                "namespace":self.source.namespace(),"revision":self.source.revision(),"authority":format!("{:?}",self.source.reader.authority()),
                "compute":self.compute,"edit":self.edit,"trainedOrValidated":false})),
            "inspect"|"packages"=>Ok(json!({"revision":self.source.revision(),"namespace":self.source.namespace(),
                "profile":self.source.reader.manifest().manifest.profile.map(|p|p.to_string()),
                "discovery":projection(&self.source.reader.manifest().manifest.discovery)?,"viewState":self.view_state})),
            "nativeQuery"|"query"=>{
                let foreign=self.foreign_request(&q);
                if !foreign&&q["operation"]=="resourceInfo"{
                    if q.get("revision").is_some_and(|pin|pin!=self.source.revision()){return Err("E_STALE: native resource pin".into());}
                    Ok(json!({"info":self.resource_info_bounded(operative::field(&q,"id")?,&mut b)?,"namespace":self.source.namespace(),"revision":self.source.revision()}))
                }else if foreign||matches!(q["operation"].as_str(),Some("characterGraphMatch"|"callbackOffers")){
                    let mut router=self.router(cancel.clone());
                    router.restrict(b.limits.clone());
                    let input=cbor::encode(&native_value(&q)?,Default::default())?;
                    let (result,_)=operative::sandbox::NativeCalls::call_bounded(&mut router,0,&input,b.limits.work,b.limits.memory_bytes,&cancel)?;
                    projection(&cbor::decode(&result,Default::default())?)
                }else if self.output_only{
                    let projection=operative::Projection::new(&self.snapshot(&cancel)?)?;operative::query(&projection,&q,&self.lease(),self.now,&mut b)
                }else{
                    let transient=TaskObjects{records:self.generated.clone(),buffers:self.artifacts.clone()};
                    operative::query(&RuntimeSnapshot{source:&self.source,transient:Some(&transient)},&q,&self.lease(),self.now,&mut b)
                }
            }
            "nativeResourceRead"=>{
                if !self.foreign_request(&q){
                    if q.get("revision").is_some_and(|pin|pin!=self.source.revision()){return Err("E_STALE: native resource pin".into());}
                    let id=operative::field(&q,"id")?;let start=q["start"].as_u64().ok_or("E_TYPE: range start")?;let end=q["end"].as_u64().ok_or("E_TYPE: range end")?;
                    if start>end||end-start>1<<20{return Err("E_RANGE: native resource request extent".into());}
                    if (end-start).checked_mul(96).is_none_or(|extent|extent>b.limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: resource JSON projection".into());}
                    let info=self.resource_info_bounded(id,&mut b)?;let bytes=self.resource_bounded(id,start,end,&mut b)?;
                    return Ok(json!({"bytes":bytes,"namespace":self.source.namespace(),"revision":self.source.revision(),"resource":id,"start":start,"end":end,"sha256":info["sha256"],"mime":info["mime"],"budget":b.receipt()}));
                }
                let mut router=self.router(cancel.clone());router.restrict(b.limits.clone());let mut request=q.clone();request["operation"]=json!("readResource");
                let input=cbor::encode(&native_value(&request)?,Default::default())?;
                let (result,_)=operative::sandbox::NativeCalls::call_bounded(&mut router,0,&input,b.limits.work,b.limits.memory_bytes,&cancel)?;
                projection(&cbor::decode(&result,Default::default())?)
            }
            "nativeImport"=>self.import_resource(&q,&cancel),
            "nativeRegisterConstructed"=>self.register_constructed(&q,cancel),
            "nativeVerify"=>{
                let mut results=Vec::new();for item in q["predicates"].as_array().ok_or("E_TYPE: exact predicates")?{
                    let truth=operative::contracts::predicate(&item["predicate"],&q["state"],&mut b)?;
                    results.push(json!({"id":item["id"],"verdict":match truth{operative::contracts::Truth::True=>"true",operative::contracts::Truth::False=>"false",operative::contracts::Truth::Unknown=>"unknown"}}));
                }Ok(json!({"results":results,"revision":self.source.revision(),"budget":b.receipt()}))
            }
            "characterGraphMatch"=>self.graph_match(&q,&cancel),
            "clipIssue"=>self.issue_clip(&q),
            "clipAttach"=>self.attach_clip(&q,cancel),
            "clipRevoke"=>self.revoke_clip(&q),
            "clipDetach"=>{
                let namespace=operative::field(&q,"namespace")?;let revision=operative::field(&q,"revision")?;
                let (recipient,recipient_revision)=self.clip_recipient(&q)?;
                self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.remove(&(recipient.clone(),recipient_revision.clone(),namespace.into(),revision.into()));
                self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.invalidate_handles()?;
                Ok(json!({"detached":true,"namespace":namespace,"revision":revision,"recipient":{"namespace":recipient,"revision":recipient_revision},"receiverUnchanged":true}))
            }
            "resourceInfo"=>self.resource_info_bounded(operative::field(&q,"id")?,&mut b),
            "viewState"=>Ok(self.view_state.clone()),
            "derivativeView"=>{
                for key in ["section","selected","version","yaw","pitch","zoom","mode","isolation","tick"] {
                    if let Some(value)=q.get(key){self.view_state[key]=value.clone();}
                }Ok(self.view_state.clone())
            }
            "derivativeSelect"=>{
                let foreign=self.foreign_request(&q);
                let snapshot=if foreign{self.foreign_snapshot(&q,cancel.clone())?}else{self.snapshot(&cancel)?};
                let selected=crate::derivatives::request(&snapshot,&q)?;
                if !foreign{self.view_state["selected"]=selected["selection"].clone();}Ok(selected)
            }
            "derivativeDescribe"|"derivativeValidate"|"derivativeProfiles"=>{
                let snapshot=if self.foreign_request(&q){
                    self.foreign_snapshot(&q,cancel.clone())?
                }else{self.snapshot(&cancel)?};
                let mut result=crate::derivatives::request(&snapshot,&q)?;
                if let Some(grant)=snapshot.get("readLease"){result["readLease"]=grant.clone();}
                if let Some(offers)=snapshot.get("contextualOffers"){result["contextualOffers"]=offers.clone();}
                Ok(result)
            }
            "nativeInvoke"=>self.invoke(&q,cancel),
            "derivativeInvoke"=>{
                let mut invocation=q.clone();
                if invocation.get("seed").is_none_or(Value::is_null){
                    if let Some(seed)=q["inputs"].get("seed").filter(|value|!value.is_null()){invocation["seed"]=seed.clone();}
                }
                if q["creative"]==true&&invocation.get("seed").is_none_or(Value::is_null){
                    let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|e|format!("E_ENTROPY: {e}"))?;
                    invocation["seed"]=json!(seed);
                }
                // The human surface carries selections and controls alongside
                // inputs. Only the actual file's declared roles cross its
                // native call boundary; host UI state is not an extra role.
                let namespace=q["namespace"].as_str().unwrap_or(self.source.namespace());
                let revision=q["revision"].as_str().unwrap_or(self.source.revision());
                let source=self.source_at(namespace,revision)?;
                let operation=operative::field(&q,"operation")?;
                let export=source.manifest().manifest.exports.get(operation);
                let id=export.map(|value|value.object.to_string()).unwrap_or_else(||operation.to_owned());
                let snapshot=PackageSnapshot::new(source.clone());
                let record=snapshot.record("mechanisms",&id,&mut b)?.ok_or("E_UNAVAILABLE: derivative operation")?;
                let contract:operative::contracts::Contract=serde_json::from_value(record["payload"]["contract"].clone())?;
                let mut supplied=invocation.get("inputs").and_then(Value::as_object).cloned().ok_or("E_TYPE: derivative named inputs")?;
                for(name,value)in [("namespace",json!(namespace)),("revision",json!(revision)),("seed",invocation["seed"].clone()),
                    ("task",q["task"].clone()),("selection",q["selection"].clone())]{
                    if contract.inputs.contains_key(name)&&supplied.get(name).is_none_or(Value::is_null){supplied.insert(name.into(),value);}
                }
                let roles=contract.inputs.keys().map(|name|(name.clone(),supplied.remove(name).unwrap_or(Value::Null))).collect::<serde_json::Map<_,_>>();
                invocation["inputs"]=Value::Object(roles);
                operative::contracts::require_all(&contract.preconditions,&invocation["inputs"],&mut b)?;
                let mut remaining=b.limits.clone();remaining.work=remaining.work.checked_sub(b.work).ok_or("E_RESOURCE_EXHAUSTED: derivative input binding work")?;
                remaining.read_bytes=remaining.read_bytes.checked_sub(b.read_bytes).ok_or("E_RESOURCE_EXHAUSTED: derivative input binding reads")?;
                invocation["budget"]=serde_json::to_value(remaining)?;
                let mut result=self.invoke(&invocation,cancel.clone())?;
                result["hostInputBinding"]=json!({"contract":contract.id,"roles":contract.inputs.keys().collect::<Vec<_>>(),"namespace":namespace,"revision":revision,
                    "seed":invocation["seed"],"inputsDigest":operative::digest("derivative-bound-native-input",&invocation["inputs"])? ,"accounting":b.receipt()});
                let mut retained=self.accept_production(&result,&cancel)?;retained["inputBinding"]=result["hostInputBinding"].clone();Ok(retained)
            },
            "conversationResolve"|"contextCommand"=>self.resolve(&q,cancel),
            "conversationCommit"=>self.commit_conversation(&q,cancel),
            "nativeStagePatch"=>{
                if !self.edit{return Err("E_PERMISSION: host candidate write grant".into());}
                let patch:operative::conversation::Patch=serde_json::from_value(q["patch"].clone())?;
                let snapshot=self.patch_snapshot(&patch,&cancel)?;
                let staged=operative::conversation::stage_patch(&snapshot,&patch,&NativeEditAuthority{session:self,cancel:cancel.clone()},&mut b)?;
                let id=operative::field(&staged,"patchId")?.to_owned();self.staged.insert(id,staged.clone());Ok(staged)
            }
            "nativeCommitPatch"=>{
                if !self.edit||q["publicationGrant"]!=true{return Err("E_PERMISSION: host canonical publication grant".into());}
                let id=operative::field(&q,"patchId")?;
                let recorded=self.staged.get(id).ok_or("E_CONTEXT: staged native patch unavailable")?;
                let patch:operative::conversation::Patch=serde_json::from_value(recorded["patch"].clone())?;
                let snapshot=self.patch_snapshot(&patch,&cancel)?;
                let staged=operative::conversation::stage_patch(&snapshot,&patch,&NativeEditAuthority{session:self,cancel:cancel.clone()},&mut b)?;
                self.publish(&staged["snapshot"],&patch.expected_revision,&cancel)?;
                Ok(json!({"status":"committed","namespace":self.source.namespace(),"revision":self.source.revision(),"patchId":id}))
            }
            "conversationPrompt"=>Ok(json!({"commandPrompt":{"native":true,"revision":self.source.revision(),
                "hint":"Ask about the selected native knowledge or describe the precise change.","selection":self.view_state["selected"],"version":self.view_state["version"]}})),
            "viewOperation"=>{
                let operation=crate::neutral_view::request(self,&q,&cancel)?;
                let result=self.invoke(&operation["operationRequest"],cancel.clone())?;self.accept_production(&result,&cancel)
            }
            "sceneDescribe"|"scenePick"|"imagePick"|"viewSection"|"viewSelect"|"viewOrbit"|"viewMode"|"viewIsolate"|
            "viewImage"|"viewScroll"|"viewGraph"|"viewVersion"|"viewMenu"|"mediaInfo"|"mediaWaveform"|"mediaSelect"|"mediaSeek"|"audio"|"toggle"|"tick"|"textScale"=>
                crate::neutral_view::request(self,&q,&cancel),
            "history"=>self.history(&q,&mut b),
            "compare"=>self.compare(&q,&mut b),
            "nativeExport"=>self.export(&q,cancel),
            "verifyClosure"=>{
                let plan=self.source.reader.verify_closure(q["history"]==true,&cancel)?;
                Ok(json!({"complete":true,"revision":self.source.revision(),"materializedChunks":plan.chunks.len(),"materializedBytes":plan.total_bytes}))
            }
            _=>crate::knowledge_native::request(&self.snapshot(&cancel)?,&q),
        }
    }
    fn invoke(&self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        if !self.compute||self.source.reader.authority()!=AuthorityState::Authorized{return Err("E_PERMISSION: trusted native execution grant required".into());}
        let limits=self.limits_for(q)?;let work=q["maximumWork"].as_u64().unwrap_or(limits.work).min(limits.work);
        let mut calls=self.router(cancel.clone());
        calls.restrict(limits.clone());
        if self.foreign_request(q){
            let input=cbor::encode(&native_value(q)?,Default::default())?;
            let (result,_)=operative::sandbox::NativeCalls::call_bounded(&mut calls,1,&input,work,limits.memory_bytes,&cancel)?;
            return projection(&cbor::decode(&result,Default::default())?);
        }
        if q.get("revision").is_some_and(|revision|revision!=self.source.revision()){return Err("E_STALE: invocation source pin".into());}
        calls.invoke(self.source.namespace(),self.source.revision(),operative::field(q,"operation")?,&q["inputs"],q.get("seed"),cancel,
            work,limits.memory_bytes)
    }
    fn invoke_metered(&self,q:&Value,budget:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let mut limits=budget.limits.clone();
        limits.work=limits.work.checked_sub(budget.work).ok_or("E_RESOURCE_EXHAUSTED: nested host invocation work")?;
        limits.read_bytes=limits.read_bytes.checked_sub(budget.read_bytes).ok_or("E_RESOURCE_EXHAUSTED: nested host invocation reads")?;
        limits.output_bytes=limits.output_bytes.saturating_sub(budget.output_bytes);
        let mut request=q.clone();request["budget"]=serde_json::to_value(limits)?;
        let result=self.invoke(&request,cancel)?;
        let work=result["receipt"]["fuel"].as_u64().ok_or("E_EVIDENCE: nested actual execution fuel")?
            .checked_add(result["receipt"]["hostWork"].as_u64().ok_or("E_EVIDENCE: nested actual host work")?).ok_or("E_LIMIT: nested invocation work")?;
        let reads=result["receipt"]["readBytes"].as_u64().ok_or("E_EVIDENCE: nested actual source reads")?;
        budget.charge(work,reads)?;Ok(result)
    }
    fn graph_match(&mut self,q:&Value,cancel:&AtomicBool)->Result<Value>{
        let mut request=q.clone();let mut authenticated=false;
        if let Some(token)=q["continuation"].as_str(){
            let stored=self.continuations.lock().map_err(|_|"E_INTERNAL: continuation storage")?.get(token).cloned().ok_or("E_CONTEXT: graph continuation is unavailable in this session")?;
            if stored["namespace"]!=self.source.namespace()||stored["revision"]!=self.source.revision(){return Err("E_STALE: graph continuation revision".into());}
            let mut original=stored["request"].clone();
            // The caller may change only the next work slice. The canonical
            // observations, identity graph, costs and retained frontier stay
            // exactly those from the prior actual computation.
            if let Some(work)=q.get("maximumSearchWork"){original["maximumSearchWork"]=work.clone();}
            original["resume"]=stored["resume"].clone();request=original;authenticated=true;
        }
        let snapshot=self.snapshot(cancel)?;
        let mut result=if authenticated{crate::knowledge_native::character_graph_match_authenticated(&snapshot,&request)?}
            else{crate::knowledge_native::character_graph_match(&snapshot,&request)?};
        if let Some(resume)=result.get("resume").filter(|resume|!resume.is_null()).cloned(){
            // An untrusted caller's arbitrary frontier can never be upgraded
            // to a complete search merely by passing through the host once.
            let covered=authenticated||request.get("resume").is_none_or(|value|value.is_null());
            if covered{
                let mut original=request.clone();original.as_object_mut().ok_or("E_TYPE: graph request")?.remove("resume");
                original.as_object_mut().ok_or("E_TYPE: graph request")?.remove("continuation");
                let state=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"request":original,"resume":resume});
                // The digest names a host-retained computed frontier. It is
                // never a certificate supplied by the caller: lookup and all
                // scope checks still require the actual registered state.
                let token=operative::digest("host-retained-graph-frontier",&state)?;
                let mut continuations=self.continuations.lock().map_err(|_|"E_INTERNAL: continuation storage")?;
                let held=continuations.values().try_fold(operative::canonical(&state)?.len() as u64,|sum,value|->Result<u64>{
                    sum.checked_add(operative::canonical(value)?.len() as u64).ok_or_else(||"E_RESOURCE_EXHAUSTED: continuation memory".into())
                })?;
                if held>self.host_limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: retained continuation memory".into());}
                continuations.insert(token.clone(),state);result["continuation"]=json!(token);
                result["continuationRetention"]=json!("this session at the exact pinned revision");
            }
        }
        Ok(result)
    }
    fn router(&self,cancel:Arc<AtomicBool>)->NativeRouter{
        let mut sources=self.pinned_sources.clone();sources.insert((self.source.namespace().into(),self.source.revision().into()),self.source.reader.clone());
        let mut transients=BTreeMap::new();transients.insert((self.source.namespace().into(),self.source.revision().into()),TaskObjects{records:self.generated.clone(),buffers:self.artifacts.clone()});
        for(pin,view)in &self.output_views{transients.insert(pin.clone(),TaskObjects{records:view.generated.clone(),buffers:view.artifacts.clone()});}
        NativeRouter{sources,root:self.source.namespace().into(),root_revision:self.source.revision().into(),path:Vec::new(),now:self.now,
            caller:self.caller.clone(),trust:self.trust.clone(),leases:self.leases.clone(),
            clips:self.clips.clone(),mechanism:None,cancel,continuations:self.continuations.clone(),live_clock:self.live_clock,
            consumption:Arc::new(Mutex::new(ConsumptionLog::default())),transients,resources:self.host_limits.clone(),reads:Arc::new(operative::ReadMeter::new(self.host_limits.read_bytes)),task_read:None}
    }
    fn import_resource(&mut self,q:&Value,cancel:&AtomicBool)->Result<Value>{
        use std::io::Read;use sha2::Digest as _;use ed25519_dalek::Signer;
        use neutral::identity::{Genesis,RevisionManifest};
        // This is a host request, with no corresponding file-owned import.
        // Incoming conventional media becomes real immutable native bytes in
        // a temporary neutral file and is granted only to this receiver/task.
        let path=Path::new(operative::field(q,"path")?);let mime=operative::field(q,"mime")?;
        let admitted=["image/png","image/apng","image/jpeg","image/webp","image/gif","image/tiff","model/gltf-binary",
            "audio/wav","audio/flac","audio/ogg","audio/mpeg","video/mp4","video/webm","application/zip","text/plain",
            "application/pdf","application/octet-stream","application/vnd.openxmlformats-officedocument.wordprocessingml.document"];
        if !admitted.contains(&mime){return Err("E_TYPE: conventional input media type".into());}
        let mut input=std::fs::File::open(path)?;let expected=input.metadata()?.len();
        let maximum=q["maximumBytes"].as_u64().unwrap_or(8u64<<30);if expected>maximum{return Err("E_RESOURCE_EXHAUSTED: incoming media grant".into());}
        let directory=tempfile::tempdir()?;let file=directory.path().join("input.asterion");
        let namespace=NamespaceId::mint()?;let id=SemanticId::mint(namespace)?;
        let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|e|format!("E_ENTROPY: {e}"))?;
        let signing=ed25519_dalek::SigningKey::from_bytes(&seed);seed.fill(0);
        let mut trust=self.trust.as_ref().clone();trust.keys.entry(namespace).or_default().insert(signing.verifying_key().to_bytes());
        let mut writer=Writer::create(&file,ReadLimits::default())?;
        let genesis=Genesis::bind(namespace,"host-selected input evidence",&signing)?;
        let genesis=writer.put(ChunkKind::AUTHORITY,&genesis.bytes()?)?;
        let mut manifest=RevisionManifest::new(namespace,genesis,None)?;
        let mut chunks=Vec::new();let mut hash=sha2::Sha256::new();let mut size=0u64;let mut block=vec![0u8;4<<20];
        loop{
            if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native input materialization".into());}
            let count=input.read(&mut block)?;if count==0{break;}size=size.checked_add(count as u64).filter(|n|*n<=maximum).ok_or("E_RESOURCE_EXHAUSTED: source grew beyond input grant")?;
            hash.update(&block[..count]);let digest=writer.put(ChunkKind::NATIVE,&block[..count])?;
            chunks.push(json!({"chunk":digest.to_string(),"kind":ChunkKind::NATIVE.0,"bytes":count}));
        }
        if size!=expected{return Err("E_CONFLICT: incoming source changed extent while captured".into());}
        let sha256=format!("{:x}",hash.finalize());
        if q.get("expectedSha256").is_some_and(|expected|expected!=&sha256){return Err("E_INTEGRITY: incoming evidence digest changed".into());}
        let record=json!({"id":id.to_string(),"kind":"Object","type":"native:resource","payload":{"mime":mime,"size":size,"sha256":sha256,"chunks":chunks,
            "filename":q["filename"],"epistemic":"observed","provenance":{"kind":"host_selected_input","sourceDigest":sha256,"claimsCanonicalTruth":false}}});
        let digest=writer.put(ChunkKind::OBJECT,&cbor::encode(&native_value(&record)?,Default::default())?)?;
        let index=MerkleMap{root:None}.insert(&mut writer,&id.key(),digest)?;
        manifest.semantic_roots.insert("objects".into(),index.root.ok_or("E_INTERNAL: input index")?);
        let signed=SignedManifest::sign(manifest,AuthorityScope::publication(namespace,0),&signing)?;
        let revision=signed.manifest.digest()?;writer.commit(signed,|m|trust.authorize(m),cancel)?;drop(writer);
        let source=Arc::new(Reader::open(&file,ReadLimits::default(),|m|trust.authorize(m))?);
        let lease=operative::leases::Lease{id:format!("input:{}",id.local.iter().map(|b|format!("{b:02x}")).collect::<String>()),namespace:namespace.to_string(),
            revision:revision.to_string(),caller:self.source.namespace().into(),purpose:q["purpose"].as_str().unwrap_or("host-selected production input").into(),
            operations:BTreeSet::from(["query".into()]),selectors:vec![operative::leases::Selector{object:id.to_string(),path:String::new()}],effects:BTreeSet::new(),
            not_before:self.now,expires:u64::MAX,cost:u64::MAX,retention:BTreeSet::from(["local".into(),"export".into()]),delegate:false,epoch:0,parent:None,issuer:namespace.to_string()};
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        let proof=json!({"publicKey":hex(&signing.verifying_key().to_bytes()),"signature":hex(&signing.sign(fingerprint.as_bytes()).to_bytes())});
        let policy=json!({"title":q["filename"],"object":id.to_string(),"purpose":lease.purpose,"activeLease":lease.id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}});
        self.trust=Arc::new(trust);self.dependencies.insert(namespace.to_string(),source.clone());self.pinned_sources.insert((namespace.to_string(),source.revision().to_string()),source.clone());
        self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.insert((self.source.namespace().into(),self.source.revision().into(),namespace.to_string(),revision.to_string()),policy);
        self.incoming.push(directory);
        Ok(json!({"namespace":namespace.to_string(),"revision":revision.to_string(),"object":id.to_string(),"resource":id.to_string(),"mime":mime,"size":size,"sha256":sha256,
            "native_type":"native:resource","lease":lease.id,"lease_epoch":lease.epoch,
            "generation":self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation(),"selector":"",
            "filename":q["filename"],"manifestChunk":source.manifest().chunk_digest()?.to_string(),"state":"observed_input","receiverUnchanged":true}))
    }
    fn issue_clip(&self,q:&Value)->Result<Value>{
        use ed25519_dalek::Signer;
        let key=self.signing.as_ref().filter(|_|self.edit).ok_or("E_AUTHORITY: source owner capability required to issue a clip")?;
        let caller=operative::field(q,"caller")?;NamespaceId::from_str(caller)?;
        let mut lease:operative::leases::Lease=serde_json::from_value(q["lease"].clone())?;
        if lease.namespace!=self.source.namespace()||lease.revision!=self.source.revision()||lease.caller!=caller||lease.parent.is_some(){return Err("E_PERMISSION: owner clip pin or consumer".into());}
        lease.issuer=self.source.namespace().into();
        if lease.not_before<self.now||lease.expires<=lease.not_before||lease.operations.is_empty()||lease.selectors.is_empty(){return Err("E_PERMISSION: clip lifetime/scope".into());}
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        Ok(json!({"lease":lease,"proof":{"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(fingerprint.as_bytes()).to_bytes())},
            "manifestChunk":self.source.reader.manifest().chunk_digest()?.to_string(),"receiverUnchanged":true}))
    }
    fn register_constructed(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        use ed25519_dalek::Signer;
        if q["registrationGrant"]!=true||q["construct"]!=true||q["edit"]!=true{return Err("E_PERMISSION: host construction registration grant".into());}
        let namespace=operative::field(q,"namespace")?.to_owned();let revision=operative::field(q,"revision")?.to_owned();
        let owner=NamespaceId::from_str(&namespace)?;let mut trust=self.trust.as_ref().clone();
        let supplied=crate::native_construct::trust(q)?;
        for(namespace,keys)in supplied.keys{trust.keys.entry(namespace).or_default().extend(keys);}
        trust.revoked.extend(supplied.revoked);
        for(namespace,epoch)in supplied.minimum_epoch{let minimum=trust.minimum_epoch.entry(namespace).or_default();*minimum=(*minimum).max(epoch);}
        let reader=Arc::new(Reader::open_revision(operative::field(q,"path")?,ReadLimits::default(),Digest::from_str(&revision)?,|m|trust.authorize(m))?);
        if reader.manifest().manifest.namespace!=owner||q["manifestChunk"]!=reader.manifest().chunk_digest()?.to_string(){return Err("E_STALE: constructed file identity or manifest changed".into());}
        let object=reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: target profile export")?.object.to_string();
        reader.verify_closure(false,&cancel)?;
        let mut secret=Vec::new();std::fs::File::open(operative::field(q,"signingKeyFile")?)?.take(33).read_to_end(&mut secret)?;
        if secret.len()!=32{return Err("E_AUTHORITY: registration signing key extent".into());}
        let key=ed25519_dalek::SigningKey::from_bytes(secret.as_slice().try_into()?);secret.fill(0);
        if !trust.keys.get(&owner).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes()))||trust.revoked.contains(&key.verifying_key().to_bytes()){
            return Err("E_AUTHORITY: constructed file owner grant".into());
        }
        let lease_id=format!("constructed-{}-{}",namespace,revision);
        let lease=operative::leases::Lease{id:lease_id.clone(),namespace:namespace.clone(),revision:revision.clone(),caller:self.source.namespace().into(),
            purpose:"inspect the independently constructed file".into(),operations:BTreeSet::from(["query".into()]),
            selectors:vec![operative::leases::Selector{object:"*".into(),path:String::new()}],effects:BTreeSet::new(),
            not_before:self.now,expires:q["registrationExpires"].as_u64().unwrap_or(u64::MAX),cost:q["registrationCost"].as_u64().unwrap_or(u64::MAX),
            retention:BTreeSet::from(["local".into()]),delegate:false,epoch:trust.minimum_epoch.get(&owner).copied().unwrap_or(0),parent:None,issuer:namespace.clone()};
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        let proof=json!({"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(fingerprint.as_bytes()).to_bytes())});
        self.trust=Arc::new(trust);self.dependencies.insert(namespace.clone(),reader.clone());self.pinned_sources.insert((namespace.clone(),revision.clone()),reader.clone());
        let attached=self.attach_clip(&json!({"namespace":namespace,"revision":revision,"manifestChunk":reader.manifest().chunk_digest()?.to_string(),
            "policy":{"title":q["title"],"object":object,"purpose":lease.purpose,"activeLease":lease_id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}}}),cancel)?;
        let mut options=q.clone();options["compute"]=json!(self.compute);options["revision"]=json!(revision);
        options["observedTime"]=json!(self.now);
        let target=Self::open(Path::new(operative::field(q,"path")?),&options)?;
        self.registered_views.insert(namespace.clone(),Box::new(target));
        Ok(json!({"namespace":namespace,"revision":revision,"object":object,"native_type":"asterion.profile","selector":"",
            "lease":lease.id,"lease_epoch":lease.epoch,"generation":self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation(),
            "manifestChunk":reader.manifest().chunk_digest()?.to_string(),"receiverUnchanged":true,"registration":attached,"hostView":true}))
    }
    pub fn render_object(&self,q:&Value,width:u32,height:u32,cancel:&AtomicBool)->Result<crate::scene::Frame>{
        if q["outputView"]==true&&!self.output_only{
            let key=(operative::field(q,"namespace")?.to_owned(),operative::field(q,"revision")?.to_owned());
            let target=self.output_views.get(&key).ok_or("E_UNAVAILABLE: retained output viewport")?;
            let mut selected=q.clone();selected.as_object_mut().ok_or("E_TYPE: retained viewport")?.remove("outputView");
            return target.render_object(&selected,width,height,cancel);
        }
        if let Some(namespace)=q["namespace"].as_str().filter(|n|*n!=self.source.namespace()){
            if let Some(target)=self.registered_views.get(namespace){return target.render_object(q,width,height,cancel);}
            return Err("E_PERMISSION: a scoped foreign viewport must be explicitly opened by its host grant".into());
        }
        if q.get("revision").is_some_and(|revision|revision!=self.source.revision()){return Err("E_STALE: native viewport revision".into());}
        crate::neutral_view::render_object(self,q,width,height,cancel)
    }
    fn attach_clip(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let namespace=operative::field(q,"namespace")?.to_owned();let revision=operative::field(q,"revision")?.to_owned();
        let (recipient,recipient_revision)=self.clip_recipient(q)?;
        let source=self.source_at(&namespace,&revision)?;
        if source.revision().to_string()!=revision||q["manifestChunk"]!=source.manifest().chunk_digest()?.to_string(){return Err("E_STALE: selected source manifest".into());}
        let policy_extent=crate::native_program::value_bytes(&q["policy"],self.host_limits.memory_bytes,0)?;
        let available=self.available_memory()?;
        if policy_extent.checked_mul(8).and_then(|bytes|bytes.checked_add(65536)).is_none_or(|bytes|bytes>available){return Err("E_RESOURCE_EXHAUSTED: clip policy and lease admission memory".into());}
        let policy=q["policy"].clone();let key=(recipient.clone(),recipient_revision.clone(),namespace.clone(),revision.clone());
        let operation=policy["leases"].as_array().and_then(|chain|chain.iter().find(|signed|signed["lease"]["id"]==policy["activeLease"]))
            .and_then(|signed|signed["lease"]["operations"].as_array()).and_then(|operations|operations.first()).and_then(Value::as_str)
            .ok_or("E_PERMISSION: active clip has no declared operation")?.to_owned();
        let old=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.insert(key.clone(),policy.clone());
        let admitted=self.router(cancel).foreign_lease_for(&recipient,&recipient_revision,&namespace,&revision,&operation,"");
        if let Err(error)=admitted{
            let mut clips=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?;
            if let Some(old)=old{clips.insert(key,old);}else{clips.remove(&key);}return Err(error);
        }
        Ok(json!({"attached":true,"namespace":namespace,"revision":revision,"lease":policy["activeLease"],
            "recipient":{"namespace":recipient,"revision":recipient_revision},"receiverUnchanged":true}))
    }
    fn revoke_clip(&mut self,q:&Value)->Result<Value>{
        let statement=&q["statement"];let issuer=operative::field(statement,"issuer")?;
        verify_statement(&self.trust,issuer,"lease-revocation",statement,&q["proof"])?;
        let id=operative::field(statement,"lease")?;
        self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.revoke(id,issuer)?;
        Ok(json!({"revoked":id,"issuer":issuer}))
    }
    fn capture_context(&self,q:&Value,pin:&str,lease:&operative::leases::Lease,b:&mut Budget<'_>)->Result<operative::conversation::Context>{
        let utterance=q["utterance"].as_str().or_else(||q["text"].as_str()).ok_or("E_CONTEXT: request text")?.to_owned();
        let selected=q.get("selection").filter(|v|!v.is_null()).unwrap_or(&self.view_state["selected"]);
        let selected_id=selected.as_str().or_else(||selected["object"].as_str());
        let mut referents=BTreeMap::new();
        let selection=if let Some(id)=selected_id{
            let record=self.source.record("objects",id,b)?.or_else(||self.generated.get(id).cloned()).ok_or("E_REFERENT: selected native object")?;
            referents.insert("selection".into(),vec![id.to_owned()]);
            if let Some(feature)=selected["feature"].as_str(){referents.insert("feature".into(),vec![feature.to_owned()]);}
            Some(operative::NativeHandle{namespace:self.source.namespace().into(),revision:self.source.revision().into(),object:id.into(),
                native_type:operative::field(&record,"type")?.into(),lease:lease.id.clone(),lease_epoch:lease.epoch,
                generation:self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation(),selector:String::new()})
        }else{None};
        let mut revisions=BTreeMap::from([(self.source.namespace().to_owned(),self.source.revision().to_owned())]);
        for(namespace,source)in &self.dependencies{revisions.insert(namespace.clone(),source.revision().to_string());}
        let mut revision_pins:BTreeMap<String,BTreeSet<String>>=revisions.iter().map(|(namespace,revision)|(namespace.clone(),BTreeSet::from([revision.clone()]))).collect();
        for(namespace,revision)in self.pinned_sources.keys(){revision_pins.entry(namespace.clone()).or_default().insert(revision.clone());}
        let units=if q["context"]["units"].is_object(){serde_json::from_value(q["context"]["units"].clone())?}else{BTreeMap::new()};
        let mut versions=BTreeMap::new();for(name,export)in &self.source.reader.manifest().manifest.exports{versions.insert(name.clone(),export.contract.to_string());}
        operative::conversation::Context{utterance,selection,
            version:q["context"]["version"].as_str().or_else(||self.view_state["version"].as_str()).map(str::to_owned),
            playback_position:Some(operative::contracts::Rational::new(i64::try_from(self.view_state["tick"].as_u64().unwrap_or(0))?,20)?),
            referents,confirmed:Vec::new(),locale:q["context"]["locale"].as_str().unwrap_or("und").into(),units,revisions,
            lease:lease.id.clone(),lease_epoch:lease.epoch,revision_pins,contract_versions:versions,resolver_revision:pin.into(),
            renderer_revision:"asterion.typed-answer/1".into(),numeric_policy:"strict-reference-v1".into(),explicit_time:Some(self.now),
            creative_authorization:q.get("creativeAuthorization").filter(|v|!v.is_null()).map(|v|serde_json::from_value(v.clone())).transpose()?,
        }.capture()
    }
    fn history(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let maximum=usize::try_from(q["limit"].as_u64().unwrap_or(256).min(100_000))?;
        if maximum==0{return Err("E_RANGE: history page must contain at least one revision".into());}
        let mut queue=BTreeSet::from([self.source.reader.revision()]);let mut seen=BTreeSet::new();let mut result=Vec::new();let mut retained=0u64;
        while let Some(revision)=queue.pop_first(){
            if !seen.insert(revision){continue;}b.charge(1,0)?;
            if result.len()>=maximum{queue.insert(revision);break;}
            let mut limits=ReadLimits::default();limits.live_decode_bytes=limits.live_decode_bytes.min(b.limits.memory_bytes/4);limits.directory_entries=limits.directory_entries.min(usize::try_from(b.limits.memory_bytes/2048)?);
            let reader=Reader::open_revision_bounded(&self.path,limits,revision,|m|self.trust.authorize(m),b.limits.read_bytes.saturating_sub(b.read_bytes),b.cancellation())?;
            b.charge(reader.recovery().metadata_read_bytes.div_ceil(64)+1,reader.recovery().metadata_read_bytes)?;
            let manifest=&reader.manifest().manifest;
            let available=(b.limits.memory_bytes/2).checked_sub(retained).ok_or("E_RESOURCE_EXHAUSTED: history projection memory")?;
            let discovery=projection_bounded(&manifest.discovery,available/2)?;
            let entry=json!({"revision":revision.to_string(),"parents":manifest.parents.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "profile":manifest.profile.map(|p|p.to_string()),"discovery":discovery});
            retained=retained.checked_add(crate::native_program::value_bytes(&entry,b.limits.memory_bytes,0)?).filter(|n|*n<=b.limits.memory_bytes/2).ok_or("E_RESOURCE_EXHAUSTED: retained history result")?;
            result.push(entry);
            queue.extend(manifest.parents.iter().copied());
            if (queue.len()+seen.len())as u64*256>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: revision traversal memory".into());}
        }
        let mut response=serde_json::Map::new();response.insert("revisions".into(),Value::Array(result));response.insert("complete".into(),json!(queue.is_empty()));
        response.insert("remaining".into(),Value::Array(queue.iter().map(|revision|Value::String(revision.to_string())).collect()));let response=Value::Object(response);b.output(&response)?;Ok(response)
    }
    fn compare(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        struct Rows<'a>{reader:&'a Reader,map:MerkleMap,cursor:Option<RangeCursor>,rows:std::collections::VecDeque<(Vec<u8>,Digest)>,done:bool}
        impl Rows<'_>{fn next(&mut self,b:&mut Budget<'_>)->Result<Option<(Vec<u8>,Digest)>>{
            if self.rows.is_empty()&&!self.done{
                let memory=b.limits.memory_bytes/4;let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;let cancel=b.cancellation();
                let store=self.reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;Ok(memory)},cancel);
                let page=self.map.range(&store,&[],None,self.cursor.as_ref(),256,maximum,cancel)?;
                if page.entries.iter().any(|(key,_)|key.len()!=32){return Err("E_INTEGRITY: semantic difference ID extent".into());}
                self.cursor=page.next;self.done=self.cursor.is_none();self.rows=page.entries.into();
            }Ok(self.rows.pop_front())
        }}
        let mut limits=ReadLimits::default();limits.live_decode_bytes=limits.live_decode_bytes.min(b.limits.memory_bytes/4);limits.directory_entries=limits.directory_entries.min(usize::try_from(b.limits.memory_bytes/2048)?);
        let before=Reader::open_revision_bounded(&self.path,limits,operative::field(q,"before")?.parse()?,|m|self.trust.authorize(m),b.limits.read_bytes.saturating_sub(b.read_bytes),b.cancellation())?;
        b.charge(before.recovery().metadata_read_bytes.div_ceil(64)+1,before.recovery().metadata_read_bytes)?;
        let after=Reader::open_revision_bounded(&self.path,limits,operative::field(q,"after")?.parse()?,|m|self.trust.authorize(m),b.limits.read_bytes.saturating_sub(b.read_bytes),b.cancellation())?;
        b.charge(after.recovery().metadata_read_bytes.div_ceil(64)+1,after.recovery().metadata_read_bytes)?;
        let mut changes=Vec::new();let mut retained=0u64;
        for table in ["objects","assertions","relations","mechanisms"]{
            let maps=[MerkleMap{root:before.manifest().manifest.semantic_roots.get(table).copied()},MerkleMap{root:after.manifest().manifest.semantic_roots.get(table).copied()}];
            for reader in [&before,&after]{
                let memory=b.limits.memory_bytes/4;let maximum=usize::try_from(b.limits.work.saturating_sub(b.work))?;let cancel=b.cancellation();
                let store=reader.checked(|reference|{b.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;Ok(memory)},cancel);
                reader.verify_semantic_index(table,&store,maximum,usize::try_from(memory)?,cancel)?;
            }
            if maps[0].root==maps[1].root{continue;}
            let mut left=Rows{reader:&before,map:maps[0],cursor:None,rows:Default::default(),done:false};let mut right=Rows{reader:&after,map:maps[1],cursor:None,rows:Default::default(),done:false};
            let mut a=left.next(b)?;let mut z=right.next(b)?;
            while a.is_some()||z.is_some(){
                b.charge(1,0)?;
                let order=match (&a,&z){(Some((key,_)),Some((other,_)))=>key.cmp(other),(Some(_),None)=>std::cmp::Ordering::Less,(None,Some(_))=>std::cmp::Ordering::Greater,_=>break};
                let(key,old,new)=match order{
                    std::cmp::Ordering::Less=>{let(key,hash)=a.take().ok_or("E_INTERNAL: left difference row")?;a=left.next(b)?;(key,Some(hash),None)},
                    std::cmp::Ordering::Greater=>{let(key,hash)=z.take().ok_or("E_INTERNAL: right difference row")?;z=right.next(b)?;(key,None,Some(hash))},
                    std::cmp::Ordering::Equal=>{let(key,old)=a.take().ok_or("E_INTERNAL: paired difference row")?;let(_,new)=z.take().ok_or("E_INTERNAL: paired difference row")?;a=left.next(b)?;z=right.next(b)?;(key,Some(old),Some(new))},
                };
                if old==new{continue;}
                let id=SemanticId{namespace:NamespaceId(key[..16].try_into()?),local:key[16..].try_into()?};id.validate()?;
                if id.namespace.to_string()!=self.source.namespace(){return Err("E_SCOPE: foreign semantic difference row".into());}
                if retained.checked_add(4096).is_none_or(|n|n>b.limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: retained differences memory".into());}
                let change=json!({"kind":table,"object":id.to_string(),"before":old.map(|h|h.to_string()),"after":new.map(|h|h.to_string())});retained+=crate::native_program::value_bytes(&change,b.limits.memory_bytes,0)?;changes.push(change);
            }
        }
        let mut result=serde_json::Map::new();result.insert("before".into(),Value::String(before.revision().to_string()));result.insert("after".into(),Value::String(after.revision().to_string()));
        result.insert("changes".into(),Value::Array(changes));result.insert("complete".into(),json!(true));drop(before);drop(after);let result=Value::Object(result);b.output(&result)?;Ok(result)
    }
    fn accept_production(&mut self,invocation:&Value,cancel:&AtomicBool)->Result<Value>{
        use sha2::Digest as _;
        self.check_output_retention(&invocation["dependencies"],"local",cancel)?;
        let result=&invocation["result"];let mut new_objects=BTreeMap::new();let mut new_artifacts=BTreeMap::new();
        let nested=result["outputs"].as_array().into_iter().flatten().filter(|row|row["production"]["result"].is_object()).collect::<Vec<_>>();
        let mut nested_views=Vec::new();
        for row in nested{
            if self.output_only{return Err("E_PERMISSION: retained view cannot delegate new production".into());}
            let production=&row["production"];let fingerprint=operative::digest("native-produced-state",&production["result"])?;
            let observed=invocation["productions"].as_array().into_iter().flatten().find(|receipt|receipt["resultDigest"]==fingerprint&&
                receipt["namespace"]==production["namespace"]&&receipt["revision"]==production["revision"]&&receipt["mechanism"]==production["mechanism"])
                .ok_or("E_INTEGRITY: nested production was not observed by the native runtime")?;
            if observed["receiptDigest"]!=operative::digest("native-production-receipt",&production["receipt"])?{return Err("E_INTEGRITY: nested production execution receipt".into());}
            let namespace=operative::field(production,"namespace")?.to_owned();let revision=operative::field(production,"revision")?.to_owned();let key=(namespace.clone(),revision.clone());
            if !self.output_views.contains_key(&key){let reader=self.source_at(&namespace,&revision)?;let target=self.retained_output_session(reader);self.output_views.insert(key.clone(),Box::new(target));}
            let mut actual=production.clone();actual["dependencies"]=invocation["dependencies"].clone();
            let target=self.output_views.get_mut(&key).ok_or("E_INTERNAL: retained production session")?;
            let mut retained=target.accept_production(&actual,cancel)?;
            retained["outputs"]=json!(production["result"]["outputs"].as_array().into_iter().flatten().map(|object|json!({"namespace":namespace,"revision":revision,
                "object":object,"outputView":true,"state":"retained-native-production"})).collect::<Vec<_>>());
            nested_views.push(json!({"index":row["index"],"production":retained}));
        }
        let mut bytes=self.artifacts.values().try_fold(0usize,|sum,b|sum.checked_add(b.len()).ok_or("E_LIMIT: retained output memory"))?;
        let mut budget=Budget::new(self.host_limits.clone(),cancel);
        for artifact in result["artifacts"].as_array().into_iter().flatten(){
            budget.check()?;let id=operative::field(artifact,"id")?;let native_id:SemanticId=id.parse()?;
            if native_id.namespace.to_string()!=self.source.namespace(){return Err("E_AUTHORITY: output namespace".into());}
            let projected=artifact["bytes"].get("nativeBytes").unwrap_or(&artifact["bytes"]);
            let data=projected.as_array().ok_or("E_TYPE: produced native byte payload")?.iter()
                .map(|value|Ok(u8::try_from(value.as_u64().ok_or("E_TYPE: produced octet")?)?)).collect::<Result<Vec<_>>>()?;
            bytes=bytes.checked_add(data.len()).filter(|n|*n<=budget.limits.memory_bytes as usize).ok_or("E_RESOURCE_EXHAUSTED: retained output memory")?;
            let digest=format!("{:x}",sha2::Sha256::digest(&data));
            if artifact.get("sha256").is_some_and(|v|v!=&digest){return Err("E_INTEGRITY: production export bytes".into());}
            let mime=operative::field(artifact,"mime")?;
            new_objects.insert(id.to_owned(),json!({"id":id,"kind":"Object","type":"native:resource","payload":{"mime":mime,"size":data.len(),"sha256":digest,
                "filename":artifact["filename"],"state":"candidate","construction":artifact["construction"],"originRevision":self.source.revision()}}));
            new_artifacts.insert(id.to_owned(),data);
        }
        for object in result["objects"].as_array().into_iter().flatten(){
            let id=operative::field(object,"id")?;let native_id:SemanticId=id.parse()?;
            if native_id.namespace.to_string()!=self.source.namespace()||object["kind"]!="Object"||object.get("payload").is_none(){return Err("E_TYPE: actual produced native object".into());}
            if new_objects.insert(id.to_owned(),object.clone()).is_some(){return Err("E_ID: duplicate output identity".into());}
        }
        for(id,value)in &new_objects{
            if self.source.record("objects",id,&mut budget)?.is_some(){return Err("E_CONFLICT: output cannot replace a canonical identity".into());}
            if let Some(previous)=self.generated.get(id){let mut semantic=previous.clone();if let Some(payload)=semantic["payload"].as_object_mut(){payload.remove("consumption");payload.remove("outputRights");}
                if &semantic!=value{return Err("E_CONFLICT: output cannot silently replace retained construction state".into());}
            }
        }
        let mut modes:BTreeSet<String>=["local","export","share"].into_iter().map(str::to_owned).collect();
        for dependency in invocation["dependencies"].as_array().into_iter().flatten(){let permitted=dependency["retention"].as_array().ok_or("E_TYPE: observed output retention")?
            .iter().map(|value|value.as_str().map(str::to_owned).ok_or_else(||"E_TYPE: output retention mode".into())).collect::<Result<BTreeSet<String>>>()?;
            modes=modes.intersection(&permitted).cloned().collect();}
        for(id,value)in &mut new_objects{if let Some(previous)=self.generated.get(id){*value=previous.clone();}else{
            value["payload"]["consumption"]=invocation["dependencies"].clone();
            value["payload"]["outputRights"]=json!({"modes":modes,"capturedAt":self.now,"originRevision":self.source.revision(),"effect":"retain-already-computed-output"});
        }}
        let artifact_handles=new_artifacts.keys().map(|id|json!({"id":id,"resource":id,"namespace":self.source.namespace(),"revision":self.source.revision(),
            "mime":new_objects[id]["payload"]["mime"],"size":new_artifacts[id].len(),"sha256":new_objects[id]["payload"]["sha256"],
            "filename":new_objects[id]["payload"]["filename"],"outputView":self.output_only})).collect::<Vec<_>>();
        let object_handles=new_objects.iter().map(|(id,record)|json!({"id":id,"object":id,"namespace":self.source.namespace(),"revision":self.source.revision(),
            "type":record["type"],"outputView":self.output_only,"state":"retained-native-production"})).collect::<Vec<_>>();
        Arc::make_mut(&mut self.generated).extend(new_objects);Arc::make_mut(&mut self.artifacts).extend(new_artifacts);
        let mut out=if let Some(fields)=result.as_object(){Value::Object(fields.iter().filter(|(key,_)|!matches!(key.as_str(),"artifacts"|"objects")&&!(key.as_str()=="outputs"&&!nested_views.is_empty()))
            .map(|(key,value)|(key.clone(),value.clone())).collect())}else{json!({"observation":result})};
        out["artifacts"]=json!(artifact_handles);out["objects"]=json!(object_handles);
        if !nested_views.is_empty(){out["outputs"]=json!(nested_views);}
        out["revision"]=json!(self.source.revision());out["invocation"]=invocation["receipt"].clone();out["published"]=json!(false);Ok(out)
    }
    fn retained_output_session(&self,reader:Arc<Reader>)->Self{
        let namespace=reader.manifest().manifest.namespace.to_string();let path=self.dependency_paths.get(&namespace).cloned().unwrap_or_else(||self.path.clone());
        Self{source:PackageSnapshot::new(reader),host_limits:self.host_limits.clone(),view_state:json!({"section":0,"selected":null,"version":null,"tick":0}),
            scene_cache:Default::default(),media_cache:Default::default(),path,trust:self.trust.clone(),edit:false,compute:false,caller:self.caller.clone(),now:self.now,
            dependencies:BTreeMap::new(),pinned_sources:BTreeMap::new(),signing:None,staged:BTreeMap::new(),resolved:BTreeMap::new(),leases:self.leases.clone(),
            generated:Arc::new(BTreeMap::new()),artifacts:Arc::new(BTreeMap::new()),clips:Arc::new(Mutex::new(BTreeMap::new())),incoming:Vec::new(),live_clock:self.live_clock,
            registered_views:BTreeMap::new(),output_views:BTreeMap::new(),output_only:true,publication:None,dependency_paths:BTreeMap::new(),continuations:Arc::new(Mutex::new(BTreeMap::new())),
            external_memory:Arc::new(std::sync::atomic::AtomicU64::new(0))}
    }
    fn retained_output_right(&self,id:&str,body:&Value,retention:&str)->Result<()>{
        if self.generated.contains_key(id)&&!body["outputRights"]["modes"].as_array().is_some_and(|modes|modes.iter().any(|mode|mode==retention)){
            return Err("E_PERMISSION: requested use was not granted when this output was retained".into());
        }Ok(())
    }
    fn export(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let snapshot=self.snapshot(&cancel)?;let id=operative::field(q,"object")?;
        let object=snapshot["objects"].get(id).ok_or("E_REFERENT: native output object")?;let body=&object["payload"];
        self.retained_output_right(id,body,"export")?;
        let format=operative::field(q,"format")?;
        let declared=body["exports"].as_array().and_then(|exports|exports.iter().find(|e|e["format"]==format));
        let descriptor=declared.ok_or("E_UNSUPPORTED: object has no declared export format")?;
        if let Some(resource)=descriptor["resource"].as_str(){
            let info=self.resource_info(resource)?;
            self.retained_output_right(resource,&info,"export")?;
            return Ok(json!({"resource":resource,"mime":info["mime"],"size":info["size"],"previewObject":descriptor["previewObject"],"filename":descriptor["filename"],"package":self.source.namespace(),"revision":self.source.revision()}));
        }
        let operation=operative::field(descriptor,"operation")?;
        let invocation=self.invoke(&json!({"operation":operation,"inputs":{"object":id,"format":format,"revision":self.source.revision()}}),cancel.clone())?;
        self.check_output_retention(&invocation["dependencies"],"export",&cancel)?;
        let result=self.accept_production(&invocation,&cancel)?;
        let resource=operative::field(&result,"resource")?;let info=self.resource_info(resource)?;
        Ok(json!({"resource":resource,"mime":info["mime"],"size":info["size"],"previewObject":result["previewObject"],"filename":result["filename"],"package":self.source.namespace(),"revision":self.source.revision(),"construction":result["construction"]}))
    }
    fn check_output_retention(&self,dependencies:&Value,retention:&str,cancel:&AtomicBool)->Result<()>{
        if cancel.load(std::sync::atomic::Ordering::Acquire){return Err("E_CANCELLED: output retention".into());}
        if dependencies.is_null(){return Ok(());}
        let dependencies=dependencies.as_array().ok_or("E_TYPE: captured output dependency receipts")?;
        let now=if self.live_clock{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()}else{self.now};
        let book=self.leases.lock().map_err(|_|"E_INTERNAL: output lease accounting")?;
        for dependency in dependencies{
            let lease=book.authorize(operative::field(dependency,"lease")?,operative::field(dependency,"caller")?,operative::field(dependency,"leaseOperation")?,now)?;
            if dependency["namespace"]!=lease.namespace||dependency["revision"]!=lease.revision||dependency["lease_epoch"].as_u64()!=Some(lease.epoch)||
                dependency["generation"].as_u64()!=Some(book.generation())||!lease.retention.contains(retention){
                return Err("E_PERMISSION: output retention, revision or revoked handle scope".into());
            }
        }Ok(())
    }
    fn resolve(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let resolver=self.source.reader.manifest().manifest.exports.get("asterion.request.resolve")
            .ok_or("E_UNAVAILABLE: file-owned language resolver closure")?.object.to_string();
        let resolver_hash=self.source.index("mechanisms").get(self.source.reader.as_ref(),&SemanticId::from_str(&resolver)?.key())?
            .ok_or("E_INCOMPLETE: owned resolver record")?;
        let pin=format!("{}:{}",self.source.revision(),resolver_hash);
        let lease=self.lease();let mut budget=Budget::new(self.limits_for(q)?,&cancel);
        let mut context=if q["context"]["revisions"].is_object(){serde_json::from_value::<operative::conversation::Context>(q["context"].clone())?}
            else{self.capture_context(q,&pin,&lease,&mut budget)?};
        if context.resolver_revision!=pin{return Err("E_STALE: exact owned resolver revision".into());}
        let mut confirmed=None;
        if let Some(choice)=q["clarification"]["choice"].as_str(){
            let previous=q["clarification"]["resolution"].as_str().or_else(||q["previous"].as_str()).ok_or("E_CONTEXT: clarification identity")?;
            let original=self.resolved.get(previous).ok_or("E_CONTEXT: clarification receipt unavailable")?;
            let before:operative::conversation::Context=serde_json::from_value(original["context"].clone())?;
            if before.revisions!=context.revisions||before.utterance!=context.utterance||before.resolver_revision!=pin||before.selection!=context.selection{
                return Err("E_CONTEXT: clarification scope changed".into());
            }
            let selected=original["alternatives"].as_array().ok_or("E_CONTEXT: no recorded alternatives")?.iter()
                .find(|candidate|operative::digest("resolved-operation",candidate).is_ok_and(|hash|hash==choice))
                .ok_or("E_CONTEXT: choice is not a recorded interpretation")?.clone();
            context.confirmed=before.confirmed;context.confirmed.push(json!({"resolution":previous,"operation":choice}));
            let typed:operative::conversation::Interpretation=serde_json::from_value(selected.clone())?;
            operative::conversation::ground(&typed,&context,&self.source,&lease,&mut budget)?;
            confirmed=Some(json!({"status":"resolved","context":context,"contextId":context.fingerprint()?,"operationId":choice,"operation":selected}));
        }
        let mut callback=|input:&Value,call_budget:&mut Budget<'_>|{
            let result=self.invoke_metered(&json!({"operation":resolver,"inputs":input}),call_budget,cancel.clone())?;
            Ok(result["result"].clone())
        };
        let mut language=operative::conversation::NativeResolver{pin,invoke:&mut callback};
        let result=match confirmed{Some(result)=>result,None=>operative::conversation::resolve(context.clone(),&mut language,&self.source,&lease,&mut budget)?};
        drop(language);drop(callback);
        let id=operative::field(&result,"contextId")?.to_owned();self.resolved.insert(id.clone(),result.clone());
        if result["status"]=="resolved" {
            let operation:operative::conversation::Interpretation=serde_json::from_value(result["operation"].clone())?;
            if let operative::conversation::Interpretation::Query{query,..}=operation {
                let typed=operative::query(&self.source,&query,&lease,self.now,&mut budget)?;
                let answer=operative::conversation::render_answer(&context,&typed)?;
                return Ok(json!({"resolution":id,"record":result,"state":"answered","answer":answer,"revision":self.source.revision()}));
            }else if let operative::conversation::Interpretation::Edit{patch}=operation{
                let selected=self.patch_snapshot(&patch,&cancel)?;
                let staged=operative::conversation::stage_patch(&selected,&patch,&NativeEditAuthority{session:self,cancel:cancel.clone()},&mut budget)?;
                self.staged.insert(id.clone(),staged);
                return Ok(json!({"resolution":id,"record":result,"state":"awaiting-authorization","patch":patch,
                    "answer":{"text":patch.interpreted_intent},"revision":self.source.revision()}));
            }else if let operative::conversation::Interpretation::Creative{operation,inputs,..}=operation{
                let seed=context.creative_authorization.as_ref().map(|a|json!(a.seed));
                let production=self.invoke_metered(&json!({"operation":operation,"inputs":inputs,"seed":seed}),&mut budget,cancel.clone())?;
                let produced=self.accept_production(&production,&cancel)?;
                return Ok(json!({"resolution":id,"record":result,"state":"produced","result":produced,"revision":self.source.revision()}));
            }
        }
        let alternatives=result["alternatives"].as_array().map(|a|a.iter().map(|v|Ok(json!({"id":operative::digest("resolved-operation",v)?,"intent":v}))).collect::<Result<Vec<_>>>()).transpose()?.unwrap_or_default();
        Ok(json!({"resolution":id,"record":result,"state":if result["status"]=="clarification_required"{"ambiguous"}else{"unresolved"},
            "alternatives":alternatives,"question":result["question"],"reason":result["reasons"],"revision":self.source.revision()}))
    }
    fn commit_conversation(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        if !self.edit{return Err("E_PERMISSION: host edit grant".into());}
        let id=q["contextId"].as_str().or_else(||q["resolution"].as_str()).ok_or("E_CONTEXT: resolution identity")?.to_owned();
        let resolved=self.resolved.get(&id).ok_or("E_CONTEXT: recorded resolution missing")?;
        let operation:operative::conversation::Interpretation=serde_json::from_value(resolved["operation"].clone())?;
        let operative::conversation::Interpretation::Edit{patch}=operation else{return Err("E_CONTEXT: not a resolved edit".into());};
        if q.get("patch").is_some_and(|submitted|serde_json::to_value(&patch).is_ok_and(|recorded|*submitted!=recorded)){return Err("E_CONTEXT: submitted patch differs from recorded interpretation".into());}
        let snapshot=self.patch_snapshot(&patch,&cancel)?;let mut budget=Budget::new(self.limits_for(q)?,&cancel);
        let authority=NativeEditAuthority{session:self,cancel:cancel.clone()};
        let staged=operative::conversation::stage_patch(&snapshot,&patch,&authority,&mut budget)?;
        let candidate=operative::field(&staged,"patchId")?.to_owned();
        self.staged.insert(candidate.clone(),staged.clone());
        // Reconciled authoritative publication uses the actual signed package
        // append, whose guard checks the expected head under the writer lock.
        self.publish(&staged["snapshot"],&patch.expected_revision,&cancel)?;
        Ok(json!({"status":"committed","revision":self.source.revision(),"operation":candidate,"contextId":id}))
    }
    fn patch_snapshot(&self,patch:&operative::conversation::Patch,cancel:&AtomicBool)->Result<Value>{
        let mut snapshot=self.snapshot(cancel)?;let mut budget=Budget::new(self.limits_for(&json!({}))?,cancel);
        for change in &patch.targets{
            let present=match &snapshot[&change.kind]{Value::Object(records)=>records.contains_key(&change.id),
                Value::Array(records)=>records.iter().any(|record|record["id"]==change.id),_=>false};
            if present{continue;}
            let record=self.source.record(&change.kind,&change.id,&mut budget)?.ok_or("E_REFERENT: selected patch record")?;
            if change.kind=="relations"{snapshot[&change.kind].as_array_mut().ok_or("E_TYPE: relation snapshot")?.push(record);}
            else{snapshot[&change.kind][&change.id]=record;}
        }
        Ok(snapshot)
    }
    fn publish(&mut self,snapshot:&Value,expected:&str,cancel:&AtomicBool)->Result<()> {
        let mut budget=Budget::new(self.host_limits.clone(),cancel);
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: host signing capability unavailable")?;
        if let Some(publication)=&self.publication{
            if operative::transactions::Journal::open(&publication.journal)?.current()?!=publication.vector{
                return Err("E_CONFLICT: common publication vector moved; reconcile the pinned edit".into());
            }
        }
        let mut writer=if self.publication.is_some(){
            let storage=Reader::open(&self.path,ReadLimits::default(),|m|self.trust.authorize(m))?;
            Writer::append_branch(&self.path,ReadLimits::default(),storage.revision(),Digest::from_str(expected)?,|m|self.trust.authorize(m))?
        }else{Writer::append(&self.path,ReadLimits::default(),Digest::from_str(expected)?,|m|self.trust.authorize(m))?};
        let(signed,writes)=self.write_snapshot(&mut writer,snapshot,expected,&mut budget)?;
        let revision=signed.manifest.digest()?;
        let admission=&snapshot["stagedBehaviorAdmission"];
        if admission["protocol"]!="asterion.staged-coherence/1"||admission["baseline"]!=expected||admission["candidate"]!=revision.to_string()||admission["localCoherence"]!=true{
            return Err("E_PENDING: exact staged native behavior admission is required before publication".into());
        }
        writer.commit(signed,|m|self.trust.authorize(m),cancel)?;drop(writer);
        if let Some(publication)=&mut self.publication{
            let mut files=self.dependency_paths.clone();files.insert(self.source.namespace().into(),self.path.clone());
            publication.vector=crate::native_transactions::publish_local(&operative::transactions::Journal::open(&publication.journal)?,
                &publication.participant,publication.vector.clone(),self.source.namespace(),&revision.to_string(),files,self.trust.as_ref().clone(),key,writes,self.host_limits.clone(),cancel)?;
            if let Some(coherence)=&mut publication.coherence{coherence["status"]=json!("reconciliation_pending");coherence["historical"]=json!(true);}
        }
        self.pinned_sources.insert((self.source.namespace().into(),self.source.revision().into()),self.source.reader.clone());
        self.source=PackageSnapshot::new(Arc::new(Reader::open_revision(&self.path,ReadLimits::default(),revision,|m|self.trust.authorize(m))?));
        self.scene_cache=Default::default();self.media_cache=Default::default();self.view_state["selected"]=Value::Null;
        self.resolved.clear();self.staged.clear();self.continuations.lock().map_err(|_|"E_INTERNAL: continuation storage")?.clear();self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.invalidate_handles()?;
        Ok(())
    }
}

struct NativeEditAuthority<'a>{session:&'a NativeSession,cancel:Arc<AtomicBool>}
impl operative::conversation::EditAuthority for NativeEditAuthority<'_>{
    fn authorize(&self,c:&operative::conversation::Change)->Result<()>{
        if self.session.signing.is_none()||c.authority!=self.session.source.namespace(){return Err("E_AUTHORITY: proposition edit owner".into());}Ok(())
    }
    fn reconcile(&self,before:&Value,staged:&Value,affected:&BTreeSet<String>,required:&BTreeSet<String>,budget:&mut Budget<'_>)->Result<Value>{
        let input_memory=crate::native_program::value_bytes(before,budget.limits.memory_bytes,0)?.checked_add(crate::native_program::value_bytes(staged,budget.limits.memory_bytes,0)?)
            .filter(|bytes|*bytes<=budget.limits.memory_bytes/3).ok_or("E_RESOURCE_EXHAUSTED: before and staged native edit state")?;
        let mut candidate=staged.clone();let mut witnesses=Vec::new();
        let mut required=required.clone();
        for operation in before["mandatoryReconciliation"].as_array().into_iter().flatten(){required.insert(operation.as_str().ok_or("E_TYPE: mandatory reconciliation binding")?.to_owned());}
        for operation in &required {
            budget.charge(1,0)?;
            let mut limits=budget.limits.clone();limits.work=limits.work.saturating_sub(budget.work);limits.read_bytes=limits.read_bytes.saturating_sub(budget.read_bytes);
            limits.memory_bytes=limits.memory_bytes.checked_sub(input_memory).filter(|bytes|*bytes>0).ok_or("E_RESOURCE_EXHAUSTED: native reconciliation retained state")?;
            let invocation=self.session.invoke(&json!({"operation":operation,"budget":limits,"inputs":{"before":before,"candidate":candidate,"affected":affected}}),self.cancel.clone())?;
            let work=invocation["receipt"]["fuel"].as_u64().ok_or("E_INTEGRITY: reconciliation fuel")?.checked_add(invocation["receipt"]["hostWork"].as_u64().ok_or("E_INTEGRITY: reconciliation work")?).ok_or("E_LIMIT: reconciliation work")?;
            budget.charge(work,invocation["receipt"]["readBytes"].as_u64().ok_or("E_INTEGRITY: reconciliation read receipt")?)?;
            let result=&invocation["result"];
            if result["complete"]!=true||result["valid"]!=true{return Err("E_PENDING: required native reconciliation witness".into());}
            candidate=result.get("candidate").cloned().unwrap_or(candidate);witnesses.push(result.clone());
        }
        // Relations that promise canonical coherence require an owned check.
        if required.is_empty()&&before["relations"].as_array().is_some_and(|r|r.iter().any(|r|r["mandatoryCoherence"]==true||r["payload"]["mandatoryCoherence"]==true)){
            return Err("E_PENDING: coherence mechanism required for canonical edit".into());
        }
        for operation in candidate["mandatoryReconciliation"].as_array().into_iter().flatten(){required.insert(operation.as_str().ok_or("E_TYPE: staged mandatory coherence operation")?.to_owned());}
        let admission=self.session.validate_staged_behavior(before,&candidate,affected,&required,budget,self.cancel.clone())?;
        candidate["stagedBehaviorAdmission"]=admission.clone();witnesses.push(admission);
        Ok(json!({"complete":true,"snapshot":candidate,"witnesses":witnesses}))
    }
}

struct NativeRouter {
    sources:BTreeMap<(String,String),Arc<Reader>>,root:String,root_revision:String,path:Vec<String>,now:u64,caller:String,
    trust:Arc<TrustedKeys>,leases:Arc<Mutex<operative::leases::LeaseBook>>,
    mechanism:Option<String>,cancel:Arc<AtomicBool>,
    clips:Arc<Mutex<BTreeMap<(String,String,String,String),Value>>>,
    continuations:Arc<Mutex<BTreeMap<String,Value>>>,
    live_clock:bool,
    consumption:Arc<Mutex<ConsumptionLog>>,
    transients:BTreeMap<(String,String),TaskObjects>,
    resources:Limits,reads:Arc<operative::ReadMeter>,
    task_read:Option<Arc<operative::tasks::TaskReadBinding>>,
}
#[derive(Clone)]
struct TaskObjects{records:Arc<BTreeMap<String,Value>>,buffers:Arc<BTreeMap<String,Vec<u8>>>}
struct RuntimeSnapshot<'a>{source:&'a PackageSnapshot,transient:Option<&'a TaskObjects>}
impl Snapshot for RuntimeSnapshot<'_>{
    fn namespace(&self)->&str{self.source.namespace()}fn revision(&self)->&str{self.source.revision()}
    fn record(&self,kind:&str,id:&str,budget:&mut Budget<'_>)->Result<Option<Value>>{
        if kind=="objects"{if let Some(record)=self.transient.and_then(|objects|objects.records.get(id)){
            let bytes=crate::native_program::value_bytes(record,budget.limits.memory_bytes,0)?;budget.charge(bytes.div_ceil(64)+1,0)?;
            return Ok(Some(record.clone()));
        }}self.source.record(kind,id,budget)
    }
    fn scan(&self,kind:&str,after:Option<&str>,limit:usize,budget:&mut Budget<'_>)->Result<Vec<(String,Value)>>{self.source.scan(kind,after,limit,budget)}
    fn related(&self,id:&str,role:Option<&str>,budget:&mut Budget<'_>)->Result<Vec<Value>>{self.source.related(id,role,budget)}
}
#[derive(Default)]
struct ConsumptionLog{entries:BTreeMap<String,Value>,productions:BTreeMap<String,Value>,bytes:u64}
/// A failed foreign call consumes its admitted ceiling when no complete work
/// receipt is available. Successful calls settle observed work and release the
/// unused reservation. Failure never grants an unmetered retry.
struct LeaseCharge {book:Arc<Mutex<operative::leases::LeaseBook>>,reservation:Option<operative::leases::Reservation>}
impl LeaseCharge {
    fn finish(&mut self,actual:u64)->Result<()>{
        if let Some(reservation)=self.reservation.as_ref(){self.book.lock().map_err(|_|"E_INTERNAL: lease accounting")?.settle(reservation.token,actual)?;}
        self.reservation=None;Ok(())
    }
}
impl Drop for LeaseCharge{
    fn drop(&mut self){if let Some(reservation)=self.reservation.take(){if let Ok(mut book)=self.book.lock(){let _=book.settle(reservation.token,reservation.maximum);}}}
}
impl NativeRouter {
    fn restrict(&mut self,limits:Limits){self.reads=Arc::new(operative::ReadMeter::new(limits.read_bytes));self.resources=limits;}
    fn source(&self,namespace:&str,revision:&str)->Result<&Arc<Reader>>{
        self.sources.get(&(namespace.into(),revision.into())).ok_or_else(||"E_UNAVAILABLE: exact pinned native source".into())
    }
    fn observed_authority_time(&self)->Result<u64>{
        if self.live_clock{Ok(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs())}else{Ok(self.now)}
    }
    fn graph_query(&self,snapshot:&PackageSnapshot,q:&Value,lease:&operative::leases::Lease,b:&mut Budget<'_>)->Result<Value>{
        lease.check(snapshot.namespace(),snapshot.revision(),"query",self.now)?;
        if snapshot.reader.manifest().manifest.profile!=Some(Profile::Knowledge(1)){return Err("E_TYPE: Character graph query requires actual K01 knowledge".into());}
        let export=snapshot.reader.manifest().manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: Character native profile")?;
        lease.select(&export.object.to_string(),"")?;
        let profile=snapshot.record("objects",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: Character graph profile")?;
        let data=&profile["payload"]["data"];
        let graph=&data["character"]["graph"];
        if !graph.is_object(){return Err("E_INCOMPLETE: actual Character graph missing".into());}
        for field in ["nodes","relations"]{
            if let Some(records)=graph[field].as_object(){for id in records.keys(){
                if SemanticId::from_str(id).is_ok(){lease.select(id,"")?;}
            }}
        }
        let state=json!({"namespace":snapshot.namespace(),"revision":snapshot.revision(),"data":data});
        let scope=json!({"caller":self.root,"consumerRevision":self.root_revision,"namespace":snapshot.namespace(),"revision":snapshot.revision(),
            "lease":lease.id,"epoch":lease.epoch,"generation":self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.generation()});
        let mut request=q.clone();let mut authenticated=false;
        if let Some(token)=q["continuation"].as_str(){
            let stored=self.continuations.lock().map_err(|_|"E_INTERNAL: continuation storage")?.get(token).cloned().ok_or("E_CONTEXT: graph continuation unavailable")?;
            if stored["scope"]!=scope{return Err("E_PERMISSION: graph continuation scope changed".into());}
            request=stored["request"].clone();request["resume"]=stored["resume"].clone();
            if let Some(work)=q.get("maximumSearchWork"){request["maximumSearchWork"]=work.clone();}
            authenticated=true;
        }else if q.get("canonical").is_some(){return Err("E_PERMISSION: canonical Character graph must come from the pinned file".into());}
        request["canonical"]=graph.clone();
        let count=|value:&Value|value.as_object().map_or_else(||value.as_array().map_or(0,Vec::len),serde_json::Map::len) as u64;
        let observed=count(&request["observed"]["nodes"]);let candidate=count(&graph["nodes"]);
        let base=observed.checked_mul(observed).and_then(|n|n.checked_mul(candidate.saturating_add(observed))).ok_or("E_RESOURCE_EXHAUSTED: graph assignment work")?;
        b.charge(base,0)?;
        let unit=observed.saturating_add(count(&request["observed"]["relations"]).saturating_mul(candidate.saturating_add(count(&graph["relations"]))).saturating_add(1)).max(1);
        let limit=(b.limits.work.saturating_sub(b.work)/unit).min(request["maximumSearchWork"].as_u64().unwrap_or(u64::MAX));
        if limit==0{return Err("E_RESOURCE_EXHAUSTED: graph search work reservation".into());}
        request["maximumSearchWork"]=json!(limit);
        let mut result=if authenticated{crate::knowledge_native::character_graph_match_authenticated(&state,&request)?}
            else{crate::knowledge_native::character_graph_match(&state,&request)?};
        b.charge(result["searchWork"].as_u64().unwrap_or(0).min(limit).saturating_mul(unit),0)?;
        if let Some(resume)=result.get("resume").filter(|value|!value.is_null()).cloned(){
            if authenticated||request.get("resume").is_none_or(|value|value.is_null()){
                request.as_object_mut().ok_or("E_TYPE: graph request")?.remove("resume");
                request.as_object_mut().ok_or("E_TYPE: graph request")?.remove("continuation");
                let retained=json!({"scope":scope,"namespace":snapshot.namespace(),"revision":snapshot.revision(),"request":request,"resume":resume});
                let token=operative::digest("host-retained-graph-frontier",&retained)?;
                let mut continuations=self.continuations.lock().map_err(|_|"E_INTERNAL: continuation storage")?;
                let mut memory=operative::canonical(&retained)?.len() as u64;
                for value in continuations.values(){memory=memory.checked_add(operative::canonical(value)?.len() as u64).ok_or("E_RESOURCE_EXHAUSTED: graph continuation memory")?;}
                if memory>b.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: graph continuation memory".into());}
                continuations.insert(token.clone(),retained);result["continuation"]=json!(token);
                result["continuationRetention"]=json!("this session under the exact source lease and revision");
            }
        }
        b.output(&result)?;Ok(result)
    }
    fn invoke(&mut self,namespace:&str,revision:&str,operation:&str,inputs:&Value,seed:Option<&Value>,cancel:Arc<AtomicBool>,maximum_work:u64,maximum_memory:u64)->Result<Value>{
        let source=self.source(namespace,revision)?.clone();
        let snapshot=PackageSnapshot::new(source.clone());let mut limits=self.resources.clone();limits.work=maximum_work;limits.memory_bytes=maximum_memory;
        limits.output_bytes=limits.output_bytes.min(maximum_memory/4);
        let read_start=self.reads.used();let mut budget=Budget::with_reads(limits,&cancel,self.reads.clone());
        let export=source.manifest().manifest.exports.get(operation);
        let id=export.map(|e|e.object.to_string()).unwrap_or_else(||operation.to_owned());
        let call_id=format!("{namespace}@{}:{id}",source.revision());
        if self.path.contains(&call_id)||self.path.len()>=64{return Err("E_INCOMPATIBLE: native invocation cycle or depth".into());}
        let record=snapshot.record("mechanisms",&id,&mut budget)?.ok_or("E_UNAVAILABLE: owned mechanism")?;
        let mechanism=record.get("payload").or_else(||record.get("value")).ok_or("E_TYPE: mechanism body")?;
        if mechanism["abi"]!=operative::sandbox::ABI{return Err("E_UNSUPPORTED: portable mechanism ABI".into());}
        if let Some(state)=mechanism["acquisitionState"].as_str(){
            if matches!(state,"initialized"|"untrained"|"unacquired"){return Err("E_UNAVAILABLE: trained owned parameters not acquired".into());}
        }
        let mut contract:operative::contracts::Contract=serde_json::from_value(mechanism["contract"].clone())?;
        if let Some(export)=export{
            let reference=source.reference(export.contract)?;budget.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;
            let actual=source.get_bounded(reference.digest,maximum_memory/8,&cancel)?;
            if actual.kind!=ChunkKind::NATIVE||decode_projection(&actual.bytes,maximum_memory/4)?!=mechanism["contract"]{
                return Err("E_INTEGRITY: signed export contract differs from its owned mechanism".into());
            }
        }
        if contract.owner_revision=="self"{contract.owner_revision=source.revision().to_string();}
        operative::contracts::require_all(&contract.preconditions,inputs,&mut budget)?;
        if !contract.effects.is_empty(){return Err("E_PERMISSION: ordinary invocation is inference-only".into());}
        let reference=source.reference(Digest::from_str(operative::field(&mechanism["body"],"chunk")?)?)?;
        budget.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;
        let body=source.get_bounded(reference.digest,maximum_memory/4,&cancel)?;
        if body.kind!=ChunkKind::NATIVE{return Err("E_INTEGRITY: portable body native chunk".into());}
        if let Some(export)=export {
            let roots=BTreeSet::from([export.closure]);
            let maximum_read=budget.limits.read_bytes.saturating_sub(budget.read_bytes);let memory=maximum_memory/4;
            let checked=source.checked(|reference|{budget.charge(reference.raw_bytes.div_ceil(64)+1,reference.raw_bytes)?;Ok(memory)},&cancel);
            neutral::closure::plan(&checked,&roots,neutral::closure::Limits{bytes:maximum_read,memory_bytes:memory,..Default::default()},&cancel)?;
        }
        let mut path=self.path.clone();path.push(call_id);
        let calls=NativeRouter{sources:self.sources.clone(),root:namespace.into(),root_revision:revision.into(),path,now:self.now,caller:self.caller.clone(),
            trust:self.trust.clone(),leases:self.leases.clone(),clips:self.clips.clone(),mechanism:Some(id.clone()),cancel:cancel.clone(),continuations:self.continuations.clone(),live_clock:self.live_clock,
            consumption:self.consumption.clone(),transients:self.transients.clone(),resources:self.resources.clone(),reads:self.reads.clone(),task_read:self.task_read.clone()};
        let seed=seed.map(|s|serde_json::from_value::<[u8;32]>(s.clone())).transpose()?.unwrap_or([0;32]);
        let imports=mechanism["imports"].as_array().ok_or("E_TYPE: mechanism import list")?.iter()
            .map(|x|x.as_str().map(str::to_owned).ok_or_else(||"E_TYPE: import name".into())).collect::<Result<_>>()?;
        let remaining_work=maximum_work.saturating_sub(budget.work);
        if remaining_work<2{return Err("E_RESOURCE_EXHAUSTED: invocation budget".into());}
        let total_memory=usize::try_from(maximum_memory)?;
        let runtime_reservation=body.bytes.len().checked_mul(8).and_then(|n|n.checked_add(128<<10)).ok_or("E_RESOURCE_EXHAUSTED: portable runtime reservation")?;
        if runtime_reservation>total_memory/4{return Err("E_RESOURCE_EXHAUSTED: portable program exceeds runtime memory reservation".into());}
        let policy=operative::sandbox::Policy{module_bytes:(64<<20).min(total_memory/8),wasm_memory:(128<<20).min(total_memory/4),handle_bytes:total_memory/2,handles:65536,
            output_bytes:usize::try_from(self.resources.output_bytes)?.min(total_memory/4),fuel:mechanism["fuel"].as_u64().unwrap_or(remaining_work/2).min(remaining_work/2),host_work:remaining_work/2,
            request_work:remaining_work/2,allowed_imports:imports,seed,total_memory,runtime_reservation};
        use sha2::Digest as _;
        let hash=format!("{:x}",sha2::Sha256::digest(&body.bytes));
        let input=cbor::encode(&native_value(inputs)?,Default::default())?;
        let mut result=operative::sandbox::invoke(&body.bytes,&hash,mechanism["entry"].as_str().unwrap_or("invoke"),vec![input],policy,Box::new(calls),cancel.clone())?;
        let value=decode_projection(&result.bytes,maximum_memory)?;
        operative::contracts::require_all(&contract.postconditions,&value,&mut budget)?;
        let fuel=result.receipt["fuel"].as_u64().ok_or("E_INTERNAL: actual portable fuel receipt")?;
        let host=result.receipt["hostWork"].as_u64().ok_or("E_INTERNAL: actual native work receipt")?.checked_add(budget.work).ok_or("E_LIMIT: complete invocation work")?;
        if fuel.checked_add(host).is_none_or(|work|work>maximum_work){return Err("E_RESOURCE_EXHAUSTED: actual invocation work including contract and closure checks".into());}
        result.receipt["hostWork"]=json!(host);result.receipt["readBytes"]=json!(self.reads.used().saturating_sub(read_start));
        result.receipt["readByteScope"]=json!("verified raw native content including semantic/index/parameter reads");
        let mut log=self.consumption.lock().map_err(|_|"E_INTERNAL: native consumption receipt")?;
        if value["artifacts"].is_array()||value["objects"].is_array(){
            let fingerprint=operative::digest("native-produced-state",&value)?;
            if !log.productions.contains_key(&fingerprint){
                let receipt=json!({"namespace":namespace,"revision":revision,"mechanism":id,"resultDigest":fingerprint,
                    "receiptDigest":operative::digest("native-production-receipt",&result.receipt)?});
                log.bytes=log.bytes.checked_add(crate::native_program::value_bytes(&receipt,maximum_memory,0)?.saturating_add(512))
                    .filter(|n|*n<=maximum_memory/8).ok_or("E_RESOURCE_EXHAUSTED: native production lineage memory")?;
                log.productions.insert(fingerprint,receipt);
            }
        }
        let dependencies=log.entries.values().cloned().collect::<Vec<_>>();let productions=log.productions.values().cloned().collect::<Vec<_>>();
        Ok(json!({"result":value,"receipt":result.receipt,"namespace":snapshot.namespace(),"revision":snapshot.revision(),"mechanism":id,"dependencies":dependencies,"productions":productions,
            "validatedPure":true}))
    }
    fn foreign_lease(&self,namespace:&str,revision:&str,operation:&str,id:&str,_maximum_work:u64)->Result<operative::leases::Lease>{
        self.foreign_lease_for(&self.root,&self.root_revision,namespace,revision,operation,id)
    }
    fn foreign_lease_for(&self,recipient:&str,recipient_revision:&str,namespace:&str,revision:&str,operation:&str,id:&str)->Result<operative::leases::Lease>{
        self.source(recipient,recipient_revision)?;
        let source=self.source(namespace,revision)?;
        let policy=self.foreign_policy_for(recipient,recipient_revision,namespace,revision)?;
        let chain=policy["leases"].as_array().ok_or("E_PERMISSION: authenticated lease chain missing")?;
        let mut book=self.leases.lock().map_err(|_|"E_INTERNAL: lease lock")?;
        for signed in chain {
            let lease:operative::leases::Lease=serde_json::from_value(signed["lease"].clone())?;
            if lease.namespace!=namespace||lease.revision!=source.revision().to_string()||
                lease.epoch<self.trust.minimum_epoch.get(&source.manifest().manifest.namespace).copied().unwrap_or(0){
                return Err("E_PERMISSION: lease epoch or namespace pin".into());
            }
            if lease.parent.is_none()&&lease.issuer!=namespace{return Err("E_AUTHORITY: source owner must issue root lease".into());}
            let issuer=lease.issuer.clone();
            book.admit(lease,&signed["proof"],|body,proof|verify_statement(&self.trust,&issuer,"lease-authority",body,proof))?;
        }
        let lease_id=operative::field(&policy,"activeLease")?;
        let lease=book.authorize(lease_id,recipient,operation,self.observed_authority_time()?)?;
        if !id.is_empty(){lease.select(id,"")?;}Ok(lease)
    }
    fn foreign_policy(&self,namespace:&str,revision:&str)->Result<Value>{
        self.foreign_policy_for(&self.root,&self.root_revision,namespace,revision)
    }
    fn foreign_policy_for(&self,recipient:&str,recipient_revision:&str,namespace:&str,revision:&str)->Result<Value>{
        let source=self.source(namespace,revision)?;
        let owner=self.source(recipient,recipient_revision)?;
        if let Some(policy)=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.get(&(recipient.into(),recipient_revision.into(),namespace.into(),source.revision().to_string())){return Ok(policy.clone());}
        let pin=owner.manifest().manifest.dependencies.iter().find(|p|p.namespace.to_string()==namespace&&p.revision==source.revision())
            .ok_or("E_PERMISSION: dependency clip pin unavailable")?;
        if pin.manifest_chunk!=source.manifest().chunk_digest()?{return Err("E_INTEGRITY: dependency manifest pin".into());}
        projection(&pin.policy)
    }
    fn bind_foreign(&self,namespace:&str,revision:&str,operation:&str,lease:&operative::leases::Lease,b:&mut Budget<'_>)->Result<Value>{
        self.bind_foreign_for(&self.root,&self.root_revision,namespace,revision,operation,lease,b)
    }
    fn bind_foreign_for(&self,recipient:&str,recipient_revision:&str,namespace:&str,revision:&str,operation:&str,lease:&operative::leases::Lease,b:&mut Budget<'_>)->Result<Value>{
        let policy=self.foreign_policy_for(recipient,recipient_revision,namespace,revision)?;
        let declaration=policy["bindings"].get(operation).ok_or("E_INCOMPATIBLE: native semantic conformance binding missing")?;
        let source=self.source(namespace,revision)?;
        let export=source.manifest().manifest.exports.get(operation).ok_or("E_PERMISSION: clipped invocation must use a declared export")?;
        let snapshot=PackageSnapshot::new(source.clone());
        let record=snapshot.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: offered native mechanism")?;
        let reference=source.reference(export.contract)?;b.charge(reference.raw_bytes.div_ceil(32)+1,reference.raw_bytes)?;
        let actual=source.get_bounded(reference.digest,b.limits.memory_bytes/8,b.cancellation())?;
        if actual.kind!=ChunkKind::NATIVE||decode_projection(&actual.bytes,b.limits.memory_bytes/4)?!=record["payload"]["contract"]{
            return Err("E_INTEGRITY: bound export contract differs from its owned mechanism".into());
        }
        let mut offer:operative::contracts::Contract=serde_json::from_value(record["payload"]["contract"].clone())?;
        if offer.owner_revision=="self"{offer.owner_revision=source.revision().to_string();}
        let required:operative::contracts::Contract=serde_json::from_value(declaration["requirement"].clone())?;
        let witness:operative::contracts::BindingWitness=serde_json::from_value(declaration["witness"].clone())?;
        let fingerprint=operative::digest("native-binding-dependencies",&json!({"source":source.revision().to_string(),"consumer":recipient_revision,
            "operation":operation,"requirement":required.fingerprint()?,"offer":offer.fingerprint()?,"leaseEpoch":lease.epoch}))?;
        operative::contracts::bind(&offer,&required,&lease.effects,&witness,&fingerprint,lease.epoch,|witness|{
            let evaluator=operative::field(declaration,"evaluatorNamespace")?;
            let evaluator_file=self.source(evaluator,&witness.evaluator_revision)?;
            if evaluator==namespace||witness.evaluator_revision!=evaluator_file.revision().to_string(){return Err("E_INCOMPATIBLE: evaluator independence or revision".into());}
            let mut body=serde_json::to_value(witness)?;body.as_object_mut().ok_or("E_INTERNAL")?.remove("signature");
            let proof:Value=serde_json::from_str(&witness.signature)?;
            verify_statement(&self.trust,evaluator,"conformance-witness",&body,&proof)?;Ok(())
        })
    }
}
impl operative::sandbox::NativeCalls for NativeRouter {
    fn call(&mut self,kind:u32,input:&[u8],maximum_work:u64,cancel:&AtomicBool)->Result<(Vec<u8>,u64)>{
        self.call_bounded(kind,input,maximum_work,Limits::default().memory_bytes,cancel)
    }
    fn call_bounded(&mut self,kind:u32,input:&[u8],maximum_work:u64,maximum_memory:u64,cancel:&AtomicBool)->Result<(Vec<u8>,u64)>{
        let size=usize::try_from(maximum_memory)?;
        if input.len()>size/8{return Err("E_RESOURCE_EXHAUSTED: nested request decoding reservation".into());}
        let codec=cbor::Limits{bytes:(32<<20).min(size/8),items:1_000_000.min(size/1024),depth:128};
        let mut q=decode_projection(input,maximum_memory)?;
        let decoded=crate::native_program::value_bytes(&q,maximum_memory,0)?.checked_add(input.len() as u64).ok_or("E_RESOURCE_EXHAUSTED: nested projection extent")?;
        let available=maximum_memory.checked_sub(decoded).filter(|n|*n>0).ok_or("E_RESOURCE_EXHAUSTED: nested projection memory")?;
        let namespace=q["namespace"].as_str().unwrap_or(&self.root).to_owned();
        if namespace==self.root&&(q["revision"]=="self"||q.get("revision").is_none()){q["revision"]=json!(self.root_revision);}
        let revision=operative::field(&q,"revision")?.to_owned();let source=self.source(&namespace,&revision)?.clone();
        if (kind!=2||q.get("revision").is_some())&&q["revision"]!=source.revision().to_string(){return Err("E_STALE: native call revision".into());}
        let foreign=if namespace!=self.root||revision!=self.root_revision{
            if kind==2{return Err("E_PERMISSION: kernels execute only the caller's owned program".into());}
            let operation=if kind==0{"query"}else{"invoke"};
            let id=if kind==0{String::new()}else{
                source.manifest().manifest.exports.get(operative::field(&q,"operation")?).map(|e|e.object.to_string())
                    .unwrap_or_else(||q["operation"].as_str().unwrap_or("").into())
            };
            Some(self.foreign_lease(&namespace,&revision,operation,&id,maximum_work)?)
        }else{None};
        let mut charge=LeaseCharge{book:self.leases.clone(),reservation:None};
        let mut observed_generation=None;
        if let Some(lease)=&foreign{
            let operation=if kind==0{"query"}else{"invoke"};
            let mut book=self.leases.lock().map_err(|_|"E_INTERNAL: lease accounting")?;
            if q.get("lease").is_some_and(|id|id!=&lease.id)||q.get("lease_epoch").is_some_and(|epoch|epoch.as_u64()!=Some(lease.epoch))||
                q.get("generation").is_some_and(|generation|generation.as_u64()!=Some(book.generation())){return Err("E_PERMISSION: stale native handle lease or generation".into());}
            if let Some(id)=q["id"].as_str(){
                let path=if kind==0&&q["operation"]=="get"{q["pointer"].as_str().unwrap_or("")}else{q["selector"].as_str().unwrap_or("")};
                lease.select(id,path)?;
            }
            charge.reservation=Some(book.reserve_cost(&lease.id,&self.root,operation,self.observed_authority_time()?,maximum_work)?);
            observed_generation=Some(book.generation());
        }
        let snapshot=PackageSnapshot::new(source);let mut limits=self.resources.clone();limits.work=maximum_work;limits.memory_bytes=available;
        limits.output_bytes=limits.output_bytes.min(available/4);
        let mut b=Budget::with_reads(limits,cancel,self.reads.clone());
        let mut result=match kind {
            0=>{
                let lease=foreign.clone().unwrap_or_else(||operative::leases::Lease{id:"native-call".into(),namespace:namespace.clone(),revision:snapshot.revision().into(),
                    caller:self.caller.clone(),purpose:"native typed query".into(),operations:["query"].into_iter().map(str::to_owned).collect(),
                    selectors:vec![operative::leases::Selector{object:"*".into(),path:String::new()}],effects:BTreeSet::new(),
                    not_before:self.now,expires:u64::MAX,cost:maximum_work,retention:BTreeSet::new(),delegate:false,epoch:0,parent:None,issuer:self.root.clone()});
                if matches!(q["operation"].as_str(),Some("taskReadArtifact"|"taskContext")){
                    if foreign.is_some(){return Err("E_PERMISSION: task-local artifact access is a separately bound input capability".into());}
                    let binding=self.task_read.as_ref().ok_or("E_PERMISSION: no task-local capability")?;
                    if q["operation"]=="taskContext"{binding.context(&mut b)?}else{binding.request(&q,&mut b)?}
                }else if q["operation"]=="callbackOffers"{
                    if foreign.is_some(){return Err("E_PERMISSION: callback discovery is restricted to the caller's own exports".into());}
                    self.callback_offers(&q,&mut b)?
                }else if q["operation"]=="characterGraphMatch"{self.graph_query(&snapshot,&q,&lease,&mut b)?}
                else if matches!(q["operation"].as_str(),Some("readResource"|"resourceInfo")){
                    lease.check(snapshot.namespace(),snapshot.revision(),"query",self.now)?;
                    let id=operative::field(&q,"id")?;lease.select(id,"")?;
                    let transient=self.transients.get(&(namespace.clone(),revision.clone()));
                    let runtime=RuntimeSnapshot{source:&snapshot,transient};
                    let record=runtime.record("objects",id,&mut b)?.ok_or("E_UNAVAILABLE: clipped native resource")?;
                    let info=record.get("payload").ok_or("E_TYPE: native resource payload")?;
                    let size=info["size"].as_u64().ok_or("E_TYPE: resource size")?;
                    if q["operation"]=="resourceInfo"{json!({"info":info,"revision":snapshot.revision(),"namespace":snapshot.namespace()})}
                    else{
                        let start=q["start"].as_u64().ok_or("E_TYPE: range start")?;let end=q["end"].as_u64().ok_or("E_TYPE: range end")?;
                        if start>end||end>size||end-start>1<<20{return Err("E_RANGE: native resource slice".into());}
                        if (end-start).checked_mul(96).is_none_or(|extent|extent>b.limits.memory_bytes/2){return Err("E_RESOURCE_EXHAUSTED: native resource JSON projection".into());}
                        if let Some(bytes)=transient.and_then(|objects|objects.buffers.get(id)){
                            if bytes.len()as u64!=size{return Err("E_INTEGRITY: retained native resource extent".into());}
                            b.charge(end-start,0)?;let bytes=&bytes[usize::try_from(start)?..usize::try_from(end)?];
                            json!({"bytes":bytes,"resource":id,"revision":snapshot.revision(),"namespace":snapshot.namespace(),"start":start,"end":end,"sha256":info["sha256"],"mime":info["mime"],"state":"retained-native-production"})
                        }else{
                        let output=read_resource(&snapshot,info,start,end,&mut b)?;
                        json!({"bytes":output,"resource":id,"revision":snapshot.revision(),"namespace":snapshot.namespace(),"start":start,"end":end,"sha256":info["sha256"],"mime":info["mime"]})
                        }
                    }
                }else{operative::query(&RuntimeSnapshot{source:&snapshot,transient:self.transients.get(&(namespace.clone(),revision.clone()))},&q,&lease,self.now,&mut b)?}
            }
            1=>{
                if let Some(lease)=&foreign{self.bind_foreign(&namespace,&revision,operative::field(&q,"operation")?,lease,&mut b)?;}
                let result=self.invoke(&namespace,&revision,operative::field(&q,"operation")?,&q["inputs"],q.get("seed"),self.cancel.clone(),maximum_work.saturating_sub(b.work),available)?;
                let work=result["receipt"]["fuel"].as_u64().unwrap_or(0).checked_add(result["receipt"]["hostWork"].as_u64().unwrap_or(0)).ok_or("E_LIMIT: invocation work")?;
                b.charge(work,0)?;result
            },
            2=>{
                let mechanism_id=self.mechanism.clone().ok_or("E_CONTEXT: invoking mechanism")?;
                if q["kernel"]=="native.program"{
                    let mechanism=snapshot.record("mechanisms",&mechanism_id,&mut b)?.ok_or("E_INCOMPLETE: invoking mechanism")?;
                    let program_id=operative::field(&mechanism["payload"],"program")?;
                    if q["program"]!=program_id{return Err("E_PERMISSION: substitution of owned symbolic program".into());}
                    let record=snapshot.record("objects",program_id,&mut b)?.ok_or("E_INCOMPLETE: owned symbolic program")?;
                    let program=record.get("payload").ok_or("E_TYPE: symbolic program body")?;
                    let live_cancel=self.cancel.clone();
                    let mut nested=|kind:u32,input:&Value,maximum:u64,memory:u64|->Result<(Value,u64)>{
                        let input_size=crate::native_program::value_bytes(input,memory,0)?;
                        let (_,encoded)=crate::native_program::canonical_extent(input,memory,0)?;
                        let scratch=input_size.checked_mul(2).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).ok_or("E_RESOURCE_EXHAUSTED: nested native encoding scratch")?;
                        if scratch>=memory{return Err("E_RESOURCE_EXHAUSTED: nested native argument reservation".into());}
                        let codec=cbor::Limits{bytes:usize::try_from((memory-scratch)/4)?.min(32<<20),items:usize::try_from((memory-scratch)/256)?.min(1_000_000),depth:128};
                        let input=cbor::encode(&native_value(input)?,codec)?;
                        let(bytes,work)=self.call_bounded(kind,&input,maximum,memory-scratch,&live_cancel)?;
                        let result=decode_projection(&bytes,memory.saturating_sub(input.len() as u64))?;
                        if crate::native_program::value_bytes(&result,memory,0)?.checked_mul(2).and_then(|n|n.checked_add(bytes.len() as u64)).and_then(|n|n.checked_add(input.len() as u64)).is_none_or(|n|n>memory){
                            return Err("E_RESOURCE_EXHAUSTED: nested native response reservation".into());
                        }
                        Ok((result,work))
                    };
                    crate::native_program::execute(program,&q["inputs"],&mut b,&mut nested)?
                }else{crate::native_kernels::request(&q,&snapshot,&mechanism_id,&mut b)?}
            },
            _=>return Err("E_PERMISSION: native call kind".into()),
        };
        if let Some(lease)=&foreign{
            let operation=if kind==0{"query"}else{"invoke"};
            let book=self.leases.lock().map_err(|_|"E_INTERNAL: lease accounting")?;
            book.authorize(&lease.id,&self.root,operation,self.observed_authority_time()?)?;
            if observed_generation!=Some(book.generation()){return Err("E_PERMISSION: native task handle generation changed before result promotion".into());}
            let receipt=json!({"namespace":lease.namespace,"revision":lease.revision,"caller":self.root,"consumerRevision":self.root_revision,"lease":lease.id,"lease_epoch":lease.epoch,
                "generation":book.generation(),"leaseOperation":operation,"operation":q["operation"],"object":q["id"],"selector":q["pointer"],
                "retention":lease.retention,"consistency":"historically_verified"});
            drop(book);
            let key=operative::digest("native-consumption",&receipt)?;
            let mut log=self.consumption.lock().map_err(|_|"E_INTERNAL: native consumption receipt")?;
            if !log.entries.contains_key(&key){
                let bytes=crate::native_program::value_bytes(&receipt,available,0)?.checked_add(512).ok_or("E_LIMIT: dependency receipt memory")?;
                log.bytes=log.bytes.checked_add(bytes).filter(|n|*n<=available/8).ok_or("E_RESOURCE_EXHAUSTED: dependency receipt retention")?;
                log.entries.insert(key,receipt);
            }
            if kind==1{result["dependencies"]=json!(log.entries.values().collect::<Vec<_>>());}
        }
        // Metering observations belong to the host execution receipt. A
        // file-owned query receives the same native facts on cold/warm reads;
        // it cannot branch on disposable index-cache accounting counters.
        if kind==0{if let Some(object)=result.as_object_mut(){object.remove("budget");}}
        let output=crate::native_program::value_bytes(&result,available,0)?;let(_,encoded)=crate::native_program::canonical_extent(&result,available,0)?;
        if output.checked_mul(2).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).is_none_or(|n|n>available){return Err("E_RESOURCE_EXHAUSTED: native return encoding scratch".into());}
        let bytes=cbor::encode(&native_value(&result)?,codec)?;
        b.check()?;charge.finish(b.work)?;Ok((bytes,b.work))
    }
}
