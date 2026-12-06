//! Checkpoint 19 files use the existing host/C/JNI session and viewer surfaces.
//! This is an indexed package binding, not another application or service.
use crate::{neutral::{self,cbor,ChunkRead,ChunkWrite,ChunkKind,
    container::{Reader,Writer,ReadLimits,AuthorityState},identity::{Digest,SemanticId,NamespaceId,TrustedKeys,Profile,SignedManifest,AuthorityScope},
    merkle::{MerkleMap,RangeCursor},closure::ChunkRef},operative::{self,Budget,Limits,Snapshot},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},io::Read,path::{Path,PathBuf},str::FromStr,
    sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}};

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
        cbor::Value::Tag(neutral::identity::SEMANTIC_ID_TAG,_)=>json!(SemanticId::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::identity::NAMESPACE_TAG,_)=>json!(NamespaceId::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::identity::DIGEST_TAG,_)=>json!(Digest::from_value(value)?.to_string()),
        cbor::Value::Tag(neutral::closure::CHUNK_REF_TAG,_)=>{
            let r=ChunkRef::from_value(value)?;json!({"chunk":r.digest.to_string(),"kind":r.kind.0,"bytes":r.raw_bytes})
        }
        cbor::Value::Tag(tag,inner)=>json!({"nativeTag":tag,"value":projection(inner)?}),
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
            let bytes=serde_json::from_value::<Vec<u8>>(value["nativeBytes"].clone())?;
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
        let chunk=self.reader.get(hash)?;b.charge(1,chunk.bytes.len() as u64)?;
        if chunk.kind!=expected{return Err("E_INTEGRITY: semantic kind disagrees with table".into());}
        let value=projection(&cbor::decode(&chunk.bytes,Default::default())?)?;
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
        self.index(table).get(self.reader.as_ref(),&id.key())?.map(|h|self.decode_record(record_kind,&id.to_string(),h,b)).transpose()
    }
    fn scan(&self,table:&str,after:Option<&str>,limit:usize,b:&mut Budget<'_>)->Result<Vec<(String,Value)>>{
        let record_kind=kind(table)?;let map=self.index(table);
        let after=after.map(SemanticId::from_str).transpose()?;
        if after.is_some_and(|id|id.namespace.to_string()!=self.namespace){return Err("E_SCOPE: range namespace".into());}
        let cursor=after.map(|id|RangeCursor{root:map.root,after:id.key().to_vec(),end_exclusive:None});
        let cancel=b.cancellation();
        let page=map.range(self.reader.as_ref(),&[],None,cursor.as_ref(),limit.min(100_000),
            usize::try_from(b.limits.work.saturating_sub(b.work))?,cancel)?;
        b.charge(page.nodes_read as u64,0)?;
        page.entries.into_iter().map(|(key,hash)|{
            if key.len()!=32{return Err("E_INTEGRITY: semantic index key extent".into());}
            let id=SemanticId{namespace:NamespaceId(key[..16].try_into()?),local:key[16..].try_into()?};id.validate()?;
            let text=id.to_string();let value=self.decode_record(record_kind,&text,hash,b)?;Ok((text,value))
        }).collect()
    }
    fn related(&self,id:&str,role:Option<&str>,b:&mut Budget<'_>)->Result<Vec<Value>>{
        let mut result=Vec::new();let mut after=None;
        // A missing disposable adjacency index retains an exact canonical scan.
        // It must exhaust the pinned range or report the resource boundary.
        loop {
            let page=self.scan("relations",after.as_deref(),256,b)?;
            if page.is_empty(){break;}
            for (key,relation) in &page {
                after=Some(key.clone());
                let body=relation.get("payload").unwrap_or(relation);
                let applicable=body["ports"].as_object().is_some_and(|p|p.values().any(|v|v==id));
                if applicable&&role.is_none_or(|r|body["role"]==r||relation["type"]==r){
                    let mut projection=body.clone();projection["id"]=json!(key);result.push(projection);
                }
            }
            if page.len()<256{break;}
        }Ok(result)
    }
}

pub struct NativeSession {
    pub source:PackageSnapshot,pub view_state:Value,
    pub scene_cache:std::cell::RefCell<crate::scene_asset::NativeAssetCache>,
    pub media_cache:std::cell::RefCell<crate::neutral_view::NativeMediaCache>,
    path:PathBuf,trust:Arc<TrustedKeys>,edit:bool,compute:bool,caller:String,now:u64,
    dependencies:BTreeMap<String,Arc<Reader>>,signing:Option<ed25519_dalek::SigningKey>,
    staged:BTreeMap<String,Value>,resolved:BTreeMap<String,Value>,
    leases:Arc<Mutex<operative::leases::LeaseBook>>,
    generated:BTreeMap<String,Value>,artifacts:BTreeMap<String,Vec<u8>>,
    clips:Arc<Mutex<BTreeMap<(String,String,String),Value>>>,
    incoming:Vec<tempfile::TempDir>,live_clock:bool,
}
impl NativeSession {
    pub fn open(path:&Path,options:&Value)->Result<Self>{
        let mut trust=TrustedKeys::default();
        if let Some(namespaces)=options["trustedKeys"].as_object(){
            for (namespace,keys) in namespaces {
                let namespace=NamespaceId::from_str(namespace)?;
                let keys=keys.as_array().ok_or("E_TYPE: trusted keys")?.iter()
                    .map(|x|decode_hex::<32>(x.as_str().ok_or("E_TYPE: public key")?)).collect::<Result<BTreeSet<_>>>()?;
                trust.keys.insert(namespace,keys);
            }
        }
        let trust=Arc::new(trust);let limits=ReadLimits::default();
        let inspect=options["inspectUntrusted"]==true;
        let reader=if inspect{Reader::inspect(path,limits)?}else{Reader::open(path,limits,|m|trust.authorize(m))?};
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
        let mut dependencies=BTreeMap::new();
        if let Some(paths)=options["dependencies"].as_array(){
            for path in paths {
                let r=Arc::new(Reader::open(operative::field(&json!({"path":path}),"path")?,limits,|m|trust.authorize(m))?);
                let namespace=r.manifest().manifest.namespace.to_string();
                if dependencies.insert(namespace,r).is_some(){return Err("E_CONFLICT: duplicate dependency namespace".into());}
            }
        }
        let source=PackageSnapshot::new(Arc::new(reader));
        Ok(Self{source,path:path.to_owned(),trust,edit:options["edit"]==true,
            compute:options["compute"]==true&&!inspect,caller:options["caller"].as_str().unwrap_or("local-owner").into(),
            now:options["observedTime"].as_u64().unwrap_or(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()),dependencies,signing,staged:BTreeMap::new(),resolved:BTreeMap::new(),
            leases:Arc::new(Mutex::new(Default::default())),scene_cache:Default::default(),media_cache:Default::default(),
            generated:BTreeMap::new(),artifacts:BTreeMap::new(),
            clips:Arc::new(Mutex::new(BTreeMap::new())),
            incoming:Vec::new(),live_clock:options.get("observedTime").is_none(),
            view_state:json!({"section":0,"selected":null,"version":null,"yaw":0.35,"pitch":0.15,"zoom":1.0,"mode":"surface","isolation":[],"tick":0})})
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
    pub fn snapshot(&self,cancel:&AtomicBool)->Result<Value>{
        let m=&self.source.reader.manifest().manifest;
        let profile=m.profile.ok_or("E_UNSUPPORTED: neutral file has no derivative profile")?.to_string();
        let export=m.exports.get("asterion.profile").ok_or("E_INCOMPLETE: derivative profile content missing")?;
        let mut b=Budget::new(Limits::default(),cancel);
        let root=self.source.record("objects",&export.object.to_string(),&mut b)?.ok_or("E_INCOMPLETE: profile root missing")?;
        let body=root.get("payload").or_else(||root.get("value")).ok_or("E_TYPE: profile native payload")?;
        let mut snapshot=json!({"profile":profile,"namespace":self.source.namespace(),"revision":self.source.revision(),
            "content":body["content"],"data":body["data"],"operations":body["operations"],
            "objects":{},"assertions":{},"relations":[],"mechanisms":{},"resources":{},"viewState":self.view_state});
        if let Some(data)=body["data"].as_object(){for(key,value)in data{
            if snapshot.get(key).is_none(){snapshot[key]=value.clone();}
        }}
        let mut queue=BTreeSet::from([export.object.to_string()]);
        fn references(v:&Value,out:&mut BTreeSet<String>){match v{
            Value::String(s)=>{if SemanticId::from_str(s).is_ok(){out.insert(s.clone());}},
            Value::Array(a)=>for x in a{references(x,out);},Value::Object(m)=>for x in m.values(){references(x,out);},_=>{}}}
        references(body,&mut queue);let mut seen=BTreeSet::new();
        while let Some(id)=queue.pop_first(){
            if !seen.insert(id.clone()){continue;}b.charge(1,0)?;
            let Ok(semantic)=SemanticId::from_str(&id)else{continue;};
            if semantic.namespace.to_string()!=self.source.namespace(){continue;}
            for table in ["objects","assertions","relations","mechanisms"] {
                if let Some(record)=self.source.record(table,&id,&mut b)?{
                    if table=="relations"{snapshot[table].as_array_mut().ok_or("E_INTERNAL")?.push(record.clone());}
                    else{snapshot[table][&id]=record.clone();}
                    let body=record.get("payload").or_else(||record.get("value")).unwrap_or(&Value::Null);
                    if body["chunks"].is_array()&&body["size"].is_u64(){snapshot["resources"][&id]=body.clone();}
                    references(&record,&mut queue);break;
                }
            }
        }
        snapshot["authorityStatus"]=json!(if self.source.reader.authority()==AuthorityState::Authorized{"authorized"}else{"verified_origin_only"});
        snapshot["clips"]=json!(self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.iter()
            .filter(|((consumer,_,_),_)|consumer==self.source.namespace()).map(|((_,namespace,revision),clip)|json!({"namespace":namespace,"revision":revision,
                "title":clip["title"],"object":clip["object"],"purpose":clip["purpose"],"lease":clip["activeLease"]})).collect::<Vec<_>>());
        for(id,record)in &self.generated{
            snapshot["objects"][id]=record.clone();
            if self.artifacts.contains_key(id){snapshot["resources"][id]=record["payload"].clone();}
        }
        Ok(snapshot)
    }
    pub fn resource_info(&self,id:&str)->Result<Value>{
        if self.artifacts.contains_key(id){return Ok(self.generated.get(id).ok_or("E_INCOMPLETE: generated resource")?["payload"].clone());}
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits::default(),&cancel);
        let record=self.source.record("objects",id,&mut b)?.ok_or("E_UNAVAILABLE: native resource")?;
        let payload=record.get("payload").or_else(||record.get("value")).ok_or("E_TYPE: resource payload")?;
        if payload["size"].as_u64().is_none()||payload["chunks"].as_array().is_none(){return Err("E_TYPE: resource extent/chunks".into());}
        Ok(payload.clone())
    }
    pub fn resource(&self,id:&str,start:u64,end:u64)->Result<Vec<u8>>{
        if let Some(bytes)=self.artifacts.get(id){
            if start>end||end>bytes.len() as u64||end-start>64<<20{return Err("E_RANGE: staged resource".into());}
            return Ok(bytes[usize::try_from(start)?..usize::try_from(end)?].to_vec());
        }
        let resource=self.resource_info(id)?;let size=resource["size"].as_u64().ok_or("E_TYPE: resource size")?;
        if start>end||end>size||end-start>64<<20{return Err("E_RANGE: native resource request".into());}
        let mut result=Vec::with_capacity(usize::try_from(end-start)?);let mut logical=0u64;
        for item in resource["chunks"].as_array().ok_or("E_TYPE: resource chunks")?{
            let reference=if item.get("reference").is_some(){&item["reference"]}else{item};
            let hash=Digest::from_str(operative::field(reference,"chunk")?)?;let r=self.source.reader.reference(hash)?;
            if reference["kind"].as_u64()!=Some(u64::from(r.kind.0))||reference["bytes"].as_u64()!=Some(r.raw_bytes){return Err("E_INTEGRITY: resource reference".into());}
            let length=item["length"].as_u64().unwrap_or(r.raw_bytes);let offset=item["offset"].as_u64().unwrap_or(0);
            if offset.checked_add(length).is_none_or(|n|n>r.raw_bytes){return Err("E_RANGE: native chunk subrange".into());}
            let next=logical.checked_add(length).ok_or("E_LIMIT: resource extent")?;
            if next>start&&logical<end {
                result.extend(self.source.reader.slice(r,offset+start.saturating_sub(logical),offset+(end.min(next)-logical))?);
            }
            logical=next;
        }
        if logical!=size||result.len() as u64!=end-start{return Err("E_INTEGRITY: native resource coverage".into());}Ok(result)
    }
    pub fn request(&mut self,request:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        if self.live_clock{self.now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();}
        let mut q=request.clone();
        if let Some(params)=request["params"].as_object(){for(k,v)in params{if k=="method"{return Err("E_TYPE: method override".into());}q[k]=v.clone();}}
        let method=operative::field(&q,"method")?.to_owned();
        if q.get("expected").is_some_and(|v|v!=self.source.revision()){
            return Err("E_REVISION_CONFLICT: selected native revision changed".into());
        }
        let mut b=Budget::new(q.get("budget").map(|v|serde_json::from_value(v.clone())).transpose()?.unwrap_or_default(),&cancel);
        match method.as_str(){
            "capabilities"=>Ok(json!({"protocol":"asterion.native/1","profile":self.source.reader.manifest().manifest.profile.map(|p|p.to_string()),
                "namespace":self.source.namespace(),"revision":self.source.revision(),"authority":format!("{:?}",self.source.reader.authority()),
                "compute":self.compute,"edit":self.edit,"trainedOrValidated":false})),
            "inspect"|"packages"=>Ok(json!({"revision":self.source.revision(),"namespace":self.source.namespace(),
                "profile":self.source.reader.manifest().manifest.profile.map(|p|p.to_string()),
                "discovery":projection(&self.source.reader.manifest().manifest.discovery)?,"viewState":self.view_state})),
            "nativeQuery"|"query"=>{
                if q["namespace"].as_str().is_some_and(|n|n!=self.source.namespace()){
                    let mut router=self.router(cancel.clone());
                    let input=cbor::encode(&native_value(&q)?,Default::default())?;
                    let (result,_)=operative::sandbox::NativeCalls::call(&mut router,0,&input,b.limits.work,&cancel)?;
                    projection(&cbor::decode(&result,Default::default())?)
                }else{operative::query(&self.source,&q,&self.lease(),self.now,&mut b)}
            }
            "nativeResourceRead"=>{
                let mut router=self.router(cancel.clone());let mut request=q.clone();request["operation"]=json!("readResource");
                let input=cbor::encode(&native_value(&request)?,Default::default())?;
                let (result,_)=operative::sandbox::NativeCalls::call(&mut router,0,&input,b.limits.work,&cancel)?;
                projection(&cbor::decode(&result,Default::default())?)
            }
            "nativeImport"=>self.import_resource(&q,&cancel),
            "nativeVerify"=>{
                let mut results=Vec::new();for item in q["predicates"].as_array().ok_or("E_TYPE: exact predicates")?{
                    let truth=operative::contracts::predicate(&item["predicate"],&q["state"],&mut b)?;
                    results.push(json!({"id":item["id"],"verdict":match truth{operative::contracts::Truth::True=>"true",operative::contracts::Truth::False=>"false",operative::contracts::Truth::Unknown=>"unknown"}}));
                }Ok(json!({"results":results,"revision":self.source.revision(),"budget":b.receipt()}))
            }
            "clipIssue"=>self.issue_clip(&q),
            "clipAttach"=>self.attach_clip(&q,cancel),
            "clipRevoke"=>self.revoke_clip(&q),
            "clipDetach"=>{
                let namespace=operative::field(&q,"namespace")?;let revision=operative::field(&q,"revision")?;
                self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.remove(&(self.source.namespace().into(),namespace.into(),revision.into()));
                self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.invalidate_handles()?;
                Ok(json!({"detached":true,"namespace":namespace,"revision":revision,"receiverUnchanged":true}))
            }
            "resourceInfo"=>self.resource_info(operative::field(&q,"id")?),
            "viewState"=>Ok(self.view_state.clone()),
            "derivativeView"=>{
                for key in ["section","selected","version","yaw","pitch","zoom","mode","isolation","tick"] {
                    if let Some(value)=q.get(key){self.view_state[key]=value.clone();}
                }Ok(self.view_state.clone())
            }
            "derivativeSelect"=>{
                let snapshot=self.snapshot(&cancel)?;let selected=crate::derivatives::request(&snapshot,&q)?;
                self.view_state["selected"]=selected["selection"].clone();Ok(selected)
            }
            "derivativeDescribe"|"derivativeValidate"|"derivativeProfiles"=>crate::derivatives::request(&self.snapshot(&cancel)?,&q),
            "nativeInvoke"=>self.invoke(&q,cancel),
            "derivativeInvoke"=>{
                let mut invocation=q.clone();
                if q["creative"]==true&&q.get("seed").is_none(){
                    let mut seed=[0u8;32];getrandom::fill(&mut seed).map_err(|e|format!("E_ENTROPY: {e}"))?;
                    invocation["seed"]=json!(seed);
                }
                if let Some(seed)=invocation.get("seed").cloned(){invocation["inputs"]["seed"]=seed;}
                invocation["inputs"]["namespace"]=json!(self.source.namespace());
                invocation["inputs"]["revision"]=json!(self.source.revision());
                invocation["inputs"]["task"]=q["task"].clone();invocation["inputs"]["selection"]=q["selection"].clone();
                let result=self.invoke(&invocation,cancel.clone())?;self.accept_production(&result,&cancel)
            },
            "conversationResolve"|"contextCommand"=>self.resolve(&q,cancel),
            "conversationCommit"=>self.commit_conversation(&q,cancel),
            "conversationPrompt"=>Ok(json!({"commandPrompt":{"native":true,"revision":self.source.revision(),
                "hint":"Ask about the selected native knowledge or describe the precise change.","selection":self.view_state["selected"],"version":self.view_state["version"]}})),
            "viewOperation"=>{
                let operation=crate::neutral_view::request(self,&q,&cancel)?;
                let result=self.invoke(&operation["operationRequest"],cancel.clone())?;self.accept_production(&result,&cancel)
            }
            "sceneDescribe"|"scenePick"|"imagePick"|"viewSection"|"viewSelect"|"viewOrbit"|"viewMode"|"viewIsolate"|
            "viewImage"|"viewScroll"|"viewGraph"|"viewVersion"|"viewMenu"|"mediaInfo"|"mediaSelect"|"mediaSeek"|"audio"|"toggle"|"tick"|"textScale"=>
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
        let mut calls=self.router(cancel.clone());
        if q["namespace"].as_str().is_some_and(|namespace|namespace!=self.source.namespace()){
            let input=cbor::encode(&native_value(q)?,Default::default())?;
            let (result,_)=operative::sandbox::NativeCalls::call(&mut calls,1,&input,q["maximumWork"].as_u64().unwrap_or(100_000_000),&cancel)?;
            return projection(&cbor::decode(&result,Default::default())?);
        }
        if q.get("revision").is_some_and(|revision|revision!=self.source.revision()){return Err("E_STALE: invocation source pin".into());}
        calls.invoke(self.source.namespace(),operative::field(q,"operation")?,&q["inputs"],q.get("seed"),cancel,
            q["maximumWork"].as_u64().unwrap_or(100_000_000))
    }
    fn router(&self,cancel:Arc<AtomicBool>)->NativeRouter{
        let mut sources=self.dependencies.clone();sources.insert(self.source.namespace().into(),self.source.reader.clone());
        NativeRouter{sources,root:self.source.namespace().into(),path:Vec::new(),now:self.now,
            caller:self.caller.clone(),trust:self.trust.clone(),leases:self.leases.clone(),
            clips:self.clips.clone(),mechanism:None,cancel}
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
            not_before:self.now,expires:u64::MAX,cost:u64::MAX,retention:BTreeSet::from(["local".into()]),delegate:false,epoch:0,parent:None,issuer:namespace.to_string()};
        let fingerprint=operative::digest("lease-authority",&lease.body()?)?;
        let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        let proof=json!({"publicKey":hex(&signing.verifying_key().to_bytes()),"signature":hex(&signing.sign(fingerprint.as_bytes()).to_bytes())});
        let policy=json!({"title":q["filename"],"object":id.to_string(),"purpose":lease.purpose,"activeLease":lease.id,"leases":[{"lease":lease,"proof":proof}],"bindings":{}});
        self.trust=Arc::new(trust);self.dependencies.insert(namespace.to_string(),source.clone());
        self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.insert((self.source.namespace().into(),namespace.to_string(),revision.to_string()),policy);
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
    fn attach_clip(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let namespace=operative::field(q,"namespace")?.to_owned();let revision=operative::field(q,"revision")?.to_owned();
        let source=self.dependencies.get(&namespace).ok_or("E_UNAVAILABLE: host has not selected source file")?;
        if source.revision().to_string()!=revision||q["manifestChunk"]!=source.manifest().chunk_digest()?.to_string(){return Err("E_STALE: selected source manifest".into());}
        let policy=q["policy"].clone();let key=(self.source.namespace().into(),namespace.clone(),revision.clone());
        let old=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.insert(key.clone(),policy.clone());
        let admitted=self.router(cancel).foreign_lease(&namespace,"query","",0);
        if let Err(error)=admitted{
            let mut clips=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?;
            if let Some(old)=old{clips.insert(key,old);}else{clips.remove(&key);}return Err(error);
        }
        Ok(json!({"attached":true,"namespace":namespace,"revision":revision,"lease":policy["activeLease"],"receiverUnchanged":true}))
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
        let units=if q["context"]["units"].is_object(){serde_json::from_value(q["context"]["units"].clone())?}else{BTreeMap::new()};
        let mut versions=BTreeMap::new();for(name,export)in &self.source.reader.manifest().manifest.exports{versions.insert(name.clone(),export.contract.to_string());}
        operative::conversation::Context{utterance,selection,
            version:q["context"]["version"].as_str().or_else(||self.view_state["version"].as_str()).map(str::to_owned),
            playback_position:Some(operative::contracts::Rational::new(i64::try_from(self.view_state["tick"].as_u64().unwrap_or(0))?,20)?),
            referents,confirmed:Vec::new(),locale:q["context"]["locale"].as_str().unwrap_or("und").into(),units,revisions,
            lease:lease.id.clone(),lease_epoch:lease.epoch,contract_versions:versions,resolver_revision:pin.into(),
            renderer_revision:"asterion.typed-answer/1".into(),numeric_policy:"strict-reference-v1".into(),explicit_time:Some(self.now),
            creative_authorization:q.get("creativeAuthorization").filter(|v|!v.is_null()).map(|v|serde_json::from_value(v.clone())).transpose()?,
        }.capture()
    }
    fn history(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let maximum=usize::try_from(q["limit"].as_u64().unwrap_or(256).min(100_000))?;
        let mut queue=BTreeSet::from([self.source.reader.revision()]);let mut seen=BTreeSet::new();let mut result=Vec::new();
        while let Some(revision)=queue.pop_first(){
            if !seen.insert(revision){continue;}b.charge(1,0)?;
            if result.len()>=maximum{queue.insert(revision);break;}
            let reader=Reader::open_revision(&self.path,ReadLimits::default(),revision,|m|self.trust.authorize(m))?;
            let manifest=&reader.manifest().manifest;
            result.push(json!({"revision":revision.to_string(),"parents":manifest.parents.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "profile":manifest.profile.map(|p|p.to_string()),"discovery":projection(&manifest.discovery)?}));
            queue.extend(manifest.parents.iter().copied());
        }
        Ok(json!({"revisions":result,"complete":queue.is_empty(),"remaining":queue.iter().map(ToString::to_string).collect::<Vec<_>>()}))
    }
    fn compare(&self,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let before=Reader::open_revision(&self.path,ReadLimits::default(),operative::field(q,"before")?.parse()?,|m|self.trust.authorize(m))?;
        let after=Reader::open_revision(&self.path,ReadLimits::default(),operative::field(q,"after")?.parse()?,|m|self.trust.authorize(m))?;
        let mut changes=Vec::new();
        for table in ["objects","assertions","relations","mechanisms"]{
            let maps=[MerkleMap{root:before.manifest().manifest.semantic_roots.get(table).copied()},MerkleMap{root:after.manifest().manifest.semantic_roots.get(table).copied()}];
            if maps[0].root==maps[1].root{continue;}
            let mut rows=[BTreeMap::new(),BTreeMap::new()];
            for(index,reader)in [&before,&after].into_iter().enumerate(){
                let mut cursor=None;loop{
                    b.charge(1,0)?;let page=maps[index].range(reader,&[],None,cursor.as_ref(),256,usize::try_from(b.limits.work.saturating_sub(b.work))?,b.cancellation())?;
                    b.charge(page.nodes_read as u64,0)?;rows[index].extend(page.entries);cursor=page.next;if cursor.is_none(){break;}
                }
            }
            for key in rows[0].keys().chain(rows[1].keys()).collect::<BTreeSet<_>>(){
                if rows[0].get(key)!=rows[1].get(key){
                    if key.len()!=32{return Err("E_INTEGRITY: semantic difference ID".into());}
                    let id=SemanticId{namespace:NamespaceId(key[..16].try_into()?),local:key[16..].try_into()?};
                    changes.push(json!({"kind":table,"object":id.to_string(),"before":rows[0].get(key).map(ToString::to_string),"after":rows[1].get(key).map(ToString::to_string)}));
                }
            }
        }
        let result=json!({"before":before.revision().to_string(),"after":after.revision().to_string(),"changes":changes,"complete":true});b.output(&result)?;Ok(result)
    }
    fn accept_production(&mut self,invocation:&Value,cancel:&AtomicBool)->Result<Value>{
        use sha2::Digest as _;
        let result=&invocation["result"];let mut new_objects=BTreeMap::new();let mut new_artifacts=BTreeMap::new();
        let mut bytes=self.artifacts.values().try_fold(0usize,|sum,b|sum.checked_add(b.len()).ok_or("E_LIMIT: retained output memory"))?;
        let mut budget=Budget::new(Limits::default(),cancel);
        for artifact in result["artifacts"].as_array().into_iter().flatten(){
            budget.check()?;let id=operative::field(artifact,"id")?;let native_id:SemanticId=id.parse()?;
            if native_id.namespace.to_string()!=self.source.namespace(){return Err("E_AUTHORITY: output namespace".into());}
            let data=serde_json::from_value::<Vec<u8>>(artifact["bytes"].clone())?;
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
            if self.source.record("objects",id,&mut budget)?.is_some()||self.generated.get(id).is_some_and(|previous|previous!=value){return Err("E_CONFLICT: output cannot silently replace canonical/history content".into());}
        }
        self.generated.extend(new_objects);self.artifacts.extend(new_artifacts);
        let mut out=result.clone();if !out.is_object(){out=json!({"observation":out});}
        out["revision"]=json!(self.source.revision());out["invocation"]=invocation["receipt"].clone();out["published"]=json!(false);Ok(out)
    }
    fn export(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let snapshot=self.snapshot(&cancel)?;let id=operative::field(q,"object")?;
        let object=snapshot["objects"].get(id).ok_or("E_REFERENT: native output object")?;let body=&object["payload"];
        let format=operative::field(q,"format")?;
        let declared=body["exports"].as_array().and_then(|exports|exports.iter().find(|e|e["format"]==format));
        let descriptor=declared.ok_or("E_UNSUPPORTED: object has no declared export format")?;
        if let Some(resource)=descriptor["resource"].as_str(){
            let info=self.resource_info(resource)?;
            return Ok(json!({"resource":resource,"mime":info["mime"],"filename":descriptor["filename"],"package":self.source.namespace(),"revision":self.source.revision()}));
        }
        let operation=operative::field(descriptor,"operation")?;
        let invocation=self.invoke(&json!({"operation":operation,"inputs":{"object":id,"format":format,"revision":self.source.revision()}}),cancel.clone())?;
        let result=self.accept_production(&invocation,&cancel)?;
        let resource=operative::field(&result,"resource")?;let info=self.resource_info(resource)?;
        Ok(json!({"resource":resource,"mime":info["mime"],"filename":result["filename"],"package":self.source.namespace(),"revision":self.source.revision(),"construction":result["construction"]}))
    }
    fn resolve(&mut self,q:&Value,cancel:Arc<AtomicBool>)->Result<Value>{
        let resolver=self.source.reader.manifest().manifest.exports.get("asterion.request.resolve")
            .ok_or("E_UNAVAILABLE: file-owned language resolver closure")?.object.to_string();
        let resolver_hash=self.source.index("mechanisms").get(self.source.reader.as_ref(),&SemanticId::from_str(&resolver)?.key())?
            .ok_or("E_INCOMPLETE: owned resolver record")?;
        let pin=format!("{}:{}",self.source.revision(),resolver_hash);
        let lease=self.lease();let mut budget=Budget::new(Limits::default(),&cancel);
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
        let mut callback=|input:&Value,_budget:&mut Budget<'_>|{
            let result=self.invoke(&json!({"operation":resolver,"inputs":input}),cancel.clone())?;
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
                let staged=operative::conversation::stage_patch(&self.snapshot(&cancel)?,&patch,&NativeEditAuthority{session:self,cancel:cancel.clone()},&mut budget)?;
                self.staged.insert(id.clone(),staged);
                return Ok(json!({"resolution":id,"record":result,"state":"awaiting-authorization","patch":patch,
                    "answer":{"text":patch.interpreted_intent},"revision":self.source.revision()}));
            }else if let operative::conversation::Interpretation::Creative{operation,inputs,..}=operation{
                let seed=context.creative_authorization.as_ref().map(|a|json!(a.seed));
                let production=self.invoke(&json!({"operation":operation,"inputs":inputs,"seed":seed}),cancel.clone())?;
                return Ok(json!({"resolution":id,"record":result,"state":"produced","result":production["result"],"revision":self.source.revision()}));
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
        let snapshot=self.snapshot(&cancel)?;let mut budget=Budget::new(Limits::default(),&cancel);
        let authority=NativeEditAuthority{session:self,cancel:cancel.clone()};
        let staged=operative::conversation::stage_patch(&snapshot,&patch,&authority,&mut budget)?;
        let candidate=operative::field(&staged,"patchId")?.to_owned();
        self.staged.insert(candidate.clone(),staged.clone());
        // Reconciled authoritative publication uses the actual signed package
        // append, whose guard checks the expected head under the writer lock.
        self.publish(&staged["snapshot"],&patch.expected_revision,&cancel)?;
        Ok(json!({"status":"committed","revision":self.source.revision(),"operation":candidate,"contextId":id}))
    }
    fn publish(&mut self,snapshot:&Value,expected:&str,cancel:&AtomicBool)->Result<()> {
        let key=self.signing.as_ref().ok_or("E_AUTHORITY: host signing capability unavailable")?;
        let mut writer=Writer::append(&self.path,ReadLimits::default(),Digest::from_str(expected)?,|m|self.trust.authorize(m))?;
        let mut manifest=self.source.reader.manifest().manifest.clone();manifest.parents=vec![Digest::from_str(expected)?];
        for table in ["objects","assertions","relations","mechanisms"] {
            let mut map=MerkleMap{root:manifest.semantic_roots.get(table).copied()};
            let values:Vec<_>=match &snapshot[table]{Value::Object(m)=>m.values().collect(),Value::Array(a)=>a.iter().collect(),_=>Vec::new()};
            for record in values {
                if cancel.load(Ordering::Acquire){return Err("E_CANCELLED: native publication".into());}
                let id=SemanticId::from_str(operative::field(record,"id")?)?;
                if id.namespace!=manifest.namespace{return Err("E_PERMISSION: foreign canonical record".into());}
                if self.generated.contains_key(&id.to_string()){continue;}
                let native=match map.get(&writer,&id.key())?{
                    Some(hash)=>merge_native(&cbor::decode(&writer.get(hash)?.bytes,Default::default())?,record)?,
                    None=>native_value(record)?,
                };
                let bytes=cbor::encode(&native,Default::default())?;let hash=writer.put(kind(table)?,&bytes)?;
                map=map.insert(&mut writer,&id.key(),hash)?;
            }
            if let Some(root)=map.root{manifest.semantic_roots.insert(table.into(),root);}
        }
        crate::native_construct::refresh_closures(&mut writer,&mut manifest,cancel)?;
        let epoch=self.source.reader.manifest().signatures.iter().map(|p|p.scope.epoch).max().unwrap_or(0);
        let signed=SignedManifest::sign(manifest,AuthorityScope::publication(self.source.reader.manifest().manifest.namespace,epoch),key)?;
        writer.commit(signed,|m|self.trust.authorize(m),cancel)?;drop(writer);
        self.source=PackageSnapshot::new(Arc::new(Reader::open(&self.path,ReadLimits::default(),|m|self.trust.authorize(m))?));
        self.scene_cache=Default::default();self.media_cache=Default::default();self.view_state["selected"]=Value::Null;
        self.resolved.clear();self.staged.clear();self.leases.lock().map_err(|_|"E_INTERNAL: lease book")?.invalidate_handles()?;
        Ok(())
    }
}

struct NativeEditAuthority<'a>{session:&'a NativeSession,cancel:Arc<AtomicBool>}
impl operative::conversation::EditAuthority for NativeEditAuthority<'_>{
    fn authorize(&self,c:&operative::conversation::Change)->Result<()>{
        if self.session.signing.is_none()||c.authority!=self.session.source.namespace(){return Err("E_AUTHORITY: proposition edit owner".into());}Ok(())
    }
    fn reconcile(&self,before:&Value,staged:&Value,affected:&BTreeSet<String>,required:&BTreeSet<String>,budget:&mut Budget<'_>)->Result<Value>{
        let mut candidate=staged.clone();let mut witnesses=Vec::new();
        let mut required=required.clone();
        for operation in before["mandatoryReconciliation"].as_array().into_iter().flatten(){required.insert(operation.as_str().ok_or("E_TYPE: mandatory reconciliation binding")?.to_owned());}
        for operation in &required {
            budget.charge(1,0)?;
            let invocation=self.session.invoke(&json!({"operation":operation,"inputs":{"before":before,"candidate":candidate,"affected":affected}}),self.cancel.clone())?;
            budget.charge(invocation["receipt"]["hostWork"].as_u64().unwrap_or(0),0)?;
            let result=&invocation["result"];
            if result["complete"]!=true||result["valid"]!=true{return Err("E_PENDING: required native reconciliation witness".into());}
            candidate=result.get("candidate").cloned().unwrap_or(candidate);witnesses.push(result.clone());
        }
        // Relations that promise canonical coherence require an owned check.
        if required.is_empty()&&before["relations"].as_array().is_some_and(|r|r.iter().any(|r|r["mandatoryCoherence"]==true||r["payload"]["mandatoryCoherence"]==true)){
            return Err("E_PENDING: coherence mechanism required for canonical edit".into());
        }
        Ok(json!({"complete":true,"snapshot":candidate,"witnesses":witnesses}))
    }
}

struct NativeRouter {
    sources:BTreeMap<String,Arc<Reader>>,root:String,path:Vec<String>,now:u64,caller:String,
    trust:Arc<TrustedKeys>,leases:Arc<Mutex<operative::leases::LeaseBook>>,
    mechanism:Option<String>,cancel:Arc<AtomicBool>,
    clips:Arc<Mutex<BTreeMap<(String,String,String),Value>>>,
}
impl NativeRouter {
    fn invoke(&mut self,namespace:&str,operation:&str,inputs:&Value,seed:Option<&Value>,cancel:Arc<AtomicBool>,maximum_work:u64)->Result<Value>{
        let source=self.sources.get(namespace).ok_or("E_UNAVAILABLE: pinned native source")?.clone();
        let snapshot=PackageSnapshot::new(source.clone());let mut budget=Budget::new(Limits::default(),&cancel);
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
        if contract.owner_revision=="self"{contract.owner_revision=source.revision().to_string();}
        operative::contracts::require_all(&contract.preconditions,inputs,&mut budget)?;
        if !contract.effects.is_empty(){return Err("E_PERMISSION: ordinary invocation is inference-only".into());}
        let body=source.get(Digest::from_str(operative::field(&mechanism["body"],"chunk")?)?)?;
        if body.kind!=ChunkKind::NATIVE{return Err("E_INTEGRITY: portable body native chunk".into());}
        if let Some(export)=export {
            let roots=BTreeSet::from([export.closure]);
            neutral::closure::plan(source.as_ref(),&roots,Default::default(),&cancel)?;
        }
        let mut path=self.path.clone();path.push(call_id);
        let calls=NativeRouter{sources:self.sources.clone(),root:namespace.into(),path,now:self.now,caller:self.caller.clone(),
            trust:self.trust.clone(),leases:self.leases.clone(),clips:self.clips.clone(),mechanism:Some(id.clone()),cancel:cancel.clone()};
        let seed=seed.map(|s|serde_json::from_value::<[u8;32]>(s.clone())).transpose()?.unwrap_or([0;32]);
        let imports=mechanism["imports"].as_array().ok_or("E_TYPE: mechanism import list")?.iter()
            .map(|x|x.as_str().map(str::to_owned).ok_or_else(||"E_TYPE: import name".into())).collect::<Result<_>>()?;
        if maximum_work<2{return Err("E_RESOURCE_EXHAUSTED: invocation budget".into());}
        let policy=operative::sandbox::Policy{module_bytes:64<<20,wasm_memory:128<<20,handle_bytes:256<<20,handles:65536,
            output_bytes:64<<20,fuel:mechanism["fuel"].as_u64().unwrap_or(maximum_work/2).min(maximum_work/2),host_work:maximum_work/2,
            request_work:maximum_work/2,allowed_imports:imports,seed};
        use sha2::Digest as _;
        let hash=format!("{:x}",sha2::Sha256::digest(&body.bytes));
        let input=cbor::encode(&native_value(inputs)?,Default::default())?;
        let result=operative::sandbox::invoke(&body.bytes,&hash,mechanism["entry"].as_str().unwrap_or("invoke"),vec![input],policy,Box::new(calls),cancel.clone())?;
        let value=projection(&cbor::decode(&result.bytes,Default::default())?)?;
        operative::contracts::require_all(&contract.postconditions,&value,&mut budget)?;
        Ok(json!({"result":value,"receipt":result.receipt,"revision":snapshot.revision(),"mechanism":id}))
    }
    fn foreign_lease(&self,namespace:&str,operation:&str,id:&str,maximum_work:u64)->Result<operative::leases::Lease>{
        let source=self.sources.get(namespace).ok_or("E_DEPENDENCY: requested owner")?;
        let policy=self.foreign_policy(namespace)?;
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
        let lease=book.reserve(lease_id,&self.root,operation,self.now,maximum_work)?;
        if !id.is_empty(){lease.select(id,"")?;}Ok(lease)
    }
    fn foreign_policy(&self,namespace:&str)->Result<Value>{
        let source=self.sources.get(namespace).ok_or("E_DEPENDENCY: requested owner")?;
        if let Some(policy)=self.clips.lock().map_err(|_|"E_INTERNAL: clip table")?.get(&(self.root.clone(),namespace.into(),source.revision().to_string())){return Ok(policy.clone());}
        let owner=self.sources.get(&self.root).ok_or("E_DEPENDENCY: calling owner")?;
        let pin=owner.manifest().manifest.dependencies.iter().find(|p|p.namespace.to_string()==namespace&&p.revision==source.revision())
            .ok_or("E_PERMISSION: dependency clip pin unavailable")?;
        if pin.manifest_chunk!=source.manifest().chunk_digest()?{return Err("E_INTEGRITY: dependency manifest pin".into());}
        projection(&pin.policy)
    }
    fn bind_foreign(&self,namespace:&str,operation:&str,lease:&operative::leases::Lease,b:&mut Budget<'_>)->Result<Value>{
        let policy=self.foreign_policy(namespace)?;
        let declaration=policy["bindings"].get(operation).ok_or("E_INCOMPATIBLE: native semantic conformance binding missing")?;
        let source=self.sources.get(namespace).ok_or("E_DEPENDENCY: offered source")?;
        let export=source.manifest().manifest.exports.get(operation).ok_or("E_PERMISSION: clipped invocation must use a declared export")?;
        let snapshot=PackageSnapshot::new(source.clone());
        let record=snapshot.record("mechanisms",&export.object.to_string(),b)?.ok_or("E_INCOMPLETE: offered native mechanism")?;
        let mut offer:operative::contracts::Contract=serde_json::from_value(record["payload"]["contract"].clone())?;
        if offer.owner_revision=="self"{offer.owner_revision=source.revision().to_string();}
        let required:operative::contracts::Contract=serde_json::from_value(declaration["requirement"].clone())?;
        let witness:operative::contracts::BindingWitness=serde_json::from_value(declaration["witness"].clone())?;
        let fingerprint=operative::digest("native-binding-dependencies",&json!({"source":source.revision().to_string(),"consumer":self.sources[&self.root].revision().to_string(),
            "operation":operation,"requirement":required.fingerprint()?,"offer":offer.fingerprint()?,"leaseEpoch":lease.epoch}))?;
        operative::contracts::bind(&offer,&required,&lease.effects,&witness,&fingerprint,lease.epoch,|witness|{
            let evaluator=operative::field(declaration,"evaluatorNamespace")?;
            let evaluator_file=self.sources.get(evaluator).ok_or("E_UNAVAILABLE: independent conformance evaluator pin")?;
            if evaluator==namespace||witness.evaluator_revision!=evaluator_file.revision().to_string(){return Err("E_INCOMPATIBLE: evaluator independence or revision".into());}
            let mut body=serde_json::to_value(witness)?;body.as_object_mut().ok_or("E_INTERNAL")?.remove("signature");
            let proof:Value=serde_json::from_str(&witness.signature)?;
            verify_statement(&self.trust,evaluator,"conformance-witness",&body,&proof)?;Ok(())
        })
    }
}
impl operative::sandbox::NativeCalls for NativeRouter {
    fn call(&mut self,kind:u32,input:&[u8],maximum_work:u64,cancel:&AtomicBool)->Result<(Vec<u8>,u64)>{
        let mut q=projection(&cbor::decode(input,Default::default())?)?;
        let namespace=q["namespace"].as_str().unwrap_or(&self.root).to_owned();
        let source=self.sources.get(&namespace).ok_or("E_UNAVAILABLE: source namespace")?.clone();
        if namespace==self.root&&q["revision"]=="self"{q["revision"]=json!(source.revision().to_string());}
        if (kind!=2||q.get("revision").is_some())&&q["revision"]!=source.revision().to_string(){return Err("E_STALE: native call revision".into());}
        let foreign=if namespace!=self.root{
            if kind==2{return Err("E_PERMISSION: kernels execute only the caller's owned program".into());}
            let operation=if kind==0{"query"}else{"invoke"};
            let id=if kind==0{q["id"].as_str().unwrap_or("").to_owned()}else{
                source.manifest().manifest.exports.get(operative::field(&q,"operation")?).map(|e|e.object.to_string())
                    .unwrap_or_else(||q["operation"].as_str().unwrap_or("").into())
            };
            Some(self.foreign_lease(&namespace,operation,&id,maximum_work)?)
        }else{None};
        let snapshot=PackageSnapshot::new(source);let mut limits=Limits::default();limits.work=maximum_work;
        let mut b=Budget::new(limits,cancel);
        let result=match kind {
            0=>{
                let lease=foreign.clone().unwrap_or_else(||operative::leases::Lease{id:"native-call".into(),namespace:namespace.clone(),revision:snapshot.revision().into(),
                    caller:self.caller.clone(),purpose:"native typed query".into(),operations:["query"].into_iter().map(str::to_owned).collect(),
                    selectors:vec![operative::leases::Selector{object:"*".into(),path:String::new()}],effects:BTreeSet::new(),
                    not_before:self.now,expires:u64::MAX,cost:maximum_work,retention:BTreeSet::new(),delegate:false,epoch:0,parent:None,issuer:self.root.clone()});
                if matches!(q["operation"].as_str(),Some("readResource"|"resourceInfo")){
                    lease.check(snapshot.namespace(),snapshot.revision(),"query",self.now)?;
                    let id=operative::field(&q,"id")?;lease.select(id,"")?;
                    let record=snapshot.record("objects",id,&mut b)?.ok_or("E_UNAVAILABLE: clipped native resource")?;
                    let info=record.get("payload").ok_or("E_TYPE: native resource payload")?;
                    let size=info["size"].as_u64().ok_or("E_TYPE: resource size")?;
                    if q["operation"]=="resourceInfo"{json!({"info":info,"revision":snapshot.revision(),"namespace":snapshot.namespace()})}
                    else{
                        let start=q["start"].as_u64().ok_or("E_TYPE: range start")?;let end=q["end"].as_u64().ok_or("E_TYPE: range end")?;
                        if start>end||end>size||end-start>1<<20{return Err("E_RANGE: native resource slice".into());}
                        let mut output=Vec::with_capacity(usize::try_from(end-start)?);let mut logical=0u64;
                        for item in info["chunks"].as_array().ok_or("E_TYPE: resource chunks")?{
                            let reference=item.get("reference").unwrap_or(item);
                            let reference=ChunkRef::from_value(&native_value(reference)?)?;
                            let offset=item["offset"].as_u64().unwrap_or(0);let length=item["length"].as_u64().unwrap_or(reference.raw_bytes);
                            if offset.checked_add(length).is_none_or(|n|n>reference.raw_bytes){return Err("E_INTEGRITY: resource subrange".into());}
                            let next=logical.checked_add(length).ok_or("E_LIMIT: resource extent")?;
                            if next>start&&logical<end{
                                b.charge(1,reference.raw_bytes)?;
                                output.extend(snapshot.reader.slice(reference,offset+start.saturating_sub(logical),offset+end.min(next)-logical)?);
                            }logical=next;
                        }
                        if logical!=size||output.len() as u64!=end-start{return Err("E_INTEGRITY: resource slice coverage".into());}
                        json!({"bytes":output,"resource":id,"revision":snapshot.revision(),"namespace":snapshot.namespace(),"start":start,"end":end,"sha256":info["sha256"],"mime":info["mime"]})
                    }
                }else{operative::query(&snapshot,&q,&lease,self.now,&mut b)?}
            }
            1=>{
                if let Some(lease)=&foreign{self.bind_foreign(&namespace,operative::field(&q,"operation")?,lease,&mut b)?;}
                let result=self.invoke(&namespace,operative::field(&q,"operation")?,&q["inputs"],q.get("seed"),self.cancel.clone(),maximum_work)?;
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
                    let mut nested=|kind:u32,input:&Value,maximum:u64|->Result<(Value,u64)>{
                        let input=cbor::encode(&native_value(input)?,Default::default())?;
                        let(bytes,work)=self.call(kind,&input,maximum,&live_cancel)?;
                        Ok((projection(&cbor::decode(&bytes,Default::default())?)?,work))
                    };
                    crate::native_program::execute(program,&q["inputs"],&mut b,&mut nested)?
                }else{crate::native_kernels::request(&q,&snapshot,&mechanism_id,&mut b)?}
            },
            _=>return Err("E_PERMISSION: native call kind".into()),
        };
        let bytes=cbor::encode(&native_value(&result)?,Default::default())?;Ok((bytes,b.work))
    }
}
