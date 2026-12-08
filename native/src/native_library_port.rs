//! Host-only read capability for embedded Nexus. File mechanisms can invoke
//! the typed boundary, but cannot obtain Android Context, descriptors,
//! arbitrary provider calls, canonical writers or external effects.
use super::*;

pub(crate) type EmbeddedLibrary = Arc<dyn Fn(&str,u32)->Result<String> + Send + Sync>;

impl NativeSession {
    pub(crate) fn bind_embedded_library(&mut self, port:EmbeddedLibrary)->Result<()> {
        if self.output_only||!self.compute{
            return Err("E_PERMISSION: embedded Library binding requires a trusted compute session".into());
        }
        if self.task_runtime.as_ref().and_then(|runtime|runtime.get("canonicalAuthority")).is_some_and(|value|!value.is_null()){
            return Err("E_PERMISSION: embedded Library session cannot retain an external canonical writer grant".into());
        }
        if self.embedded_library.is_some(){
            return Err("E_CONFLICT: existing embedded Library binding cannot be retargeted".into());
        }
        self.embedded_library=Some(port);Ok(())
    }
}

pub(super) fn query(port:&EmbeddedLibrary,q:&Value,b:&mut Budget<'_>)->Result<Value>{
    b.check()?;
    let request=&q["library"];
    let operation=operative::field(request,"operation")?;
    let fields:&[&str]=match operation {
        "collections"=>&["operation"],
        "children"=>&["operation","collectionId","folderToken","cursor","limit"],
        "metadata"=>&["operation","assetToken","assetId","contentPin"],
        "originalRange"=>&["operation","assetToken","assetId","contentPin","offset","length"],
        "originalStreamOpen"=>&["operation","assetToken","assetId","contentPin","maximumBytes"],
        "originalStreamNext"=>&["operation","stream","assetId","contentPin","offset","length"],
        "originalStreamClose"=>&["operation","stream","assetId","contentPin"],
        _=>return Err("E_PERMISSION: only embedded Library read operations are admitted".into()),
    };
    let object=request.as_object().ok_or("E_SCHEMA: typed embedded Library request")?;
    if object.keys().any(|key|!fields.contains(&key.as_str())){
        return Err("E_PERMISSION: unsupported field in embedded Library read".into());
    }
    let pinned_metadata=operation=="metadata"&&(object.contains_key("assetId")||object.contains_key("contentPin"));
    if pinned_metadata&&["assetId","contentPin"].iter().any(|key|
        request[*key].as_str().is_none_or(|value|value.is_empty()||value.len()>8192)){
        return Err("E_SCHEMA: pinned Library metadata needs both exact asset identity and content pin".into());
    }
    if operation=="originalStreamOpen"&&request["maximumBytes"].as_u64().is_none_or(|n|n==0||n>b.limits.read_bytes){
        return Err("E_RESOURCE: finite Library stream extent within the admitted read profile".into());
    }
    let raw_limit=if matches!(operation,"originalRange"|"originalStreamNext"){
        request["length"].as_u64().filter(|n|*n>0&&*n<=32<<10).ok_or("E_RESOURCE: bounded Library original range")?
    }else{0};
    let size=crate::native_program::value_bytes(request,b.limits.memory_bytes,0)?;
    if size>65536{return Err("E_RESOURCE_EXHAUSTED: embedded Library request extent".into());}
    let (normalized,encoded_bytes)=crate::native_program::canonical_extent(request,b.limits.memory_bytes,0)?;
    let live_request=size.checked_add(normalized.checked_mul(2).ok_or("E_LIMIT: embedded request projection")?)
        .and_then(|bytes|bytes.checked_add(encoded_bytes)).and_then(|bytes|bytes.checked_add(8192))
        .ok_or("E_LIMIT: embedded request working set")?;
    let reply_memory=b.limits.memory_bytes.checked_sub(live_request).ok_or("E_RESOURCE_EXHAUSTED: embedded request and response overlap")?;
    b.charge(size.checked_mul(8).and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: embedded request work")?,0)?;
    let read_remaining=b.limits.read_bytes.saturating_sub(b.read_bytes);
    let response_max=(256u64<<10).min(reply_memory/32).min(b.limits.output_bytes.saturating_sub(b.output_bytes)/2)
        .min(b.limits.work.saturating_sub(b.work)/40).min(read_remaining.saturating_sub(raw_limit));
    if response_max<4096||raw_limit.saturating_mul(2)>response_max/2{
        return Err("E_RESOURCE_EXHAUSTED: embedded Library response workspace".into());
    }
    let encoded=operative::canonical(request)?;
    let encoded_request=std::str::from_utf8(&encoded)?;
    b.charge(0,raw_limit)?;
    let returned=port(encoded_request,u32::try_from(response_max)?)?;
    drop(encoded);
    let transferred=(returned.len()as u64).min(response_max);
    // Binder transfer already happened. Record it before checking cancellation
    // and before any response is promotable; failed parsing cannot refund it.
    b.record_observed(transferred.div_ceil(16)+1,transferred,false)?;
    b.check()?;
    if returned.len() as u64>response_max{return Err("E_RESOURCE_EXHAUSTED: embedded Library reply extent".into());}
    b.with_memory_cap(reply_memory,|b|{
    b.charge(transferred.checked_mul(24).ok_or("E_LIMIT: embedded reply decode work")?,0)?;
    operative::transactions::json_extent(returned.as_bytes(),b)?;
    let mut observed:Value=serde_json::from_str(&returned)?;
    if observed["operation"]!=operation||observed["claimsCanonicalTruth"]!=false||
        observed["authorityWrite"]!=false||!observed["data"].is_object(){
        return Err("E_INTEGRITY: embedded Library observation changed scope".into());
    }
    if pinned_metadata{
        let data=&observed["data"];
        let source_pin=if data["sourceRevision"].is_null(){&data["originalSha256"]}else{&data["sourceRevision"]};
        if data["assetId"]!=request["assetId"]||source_pin!=&request["contentPin"]||
            data["metadataRevision"].as_str().is_none_or(|revision|revision.len()!=64||
                !revision.bytes().all(|n|n.is_ascii_digit()||matches!(n,b'a'..=b'f'))){
            return Err("E_STALE: Library metadata is not bound to the exact original and observed metadata revision".into());
        }
    }
    let retained=crate::native_program::value_bytes(&observed,b.limits.memory_bytes,0)?;
    let scratch=b.limits.memory_bytes.checked_sub(retained).and_then(|n|n.checked_sub(transferred))
        .ok_or("E_RESOURCE_EXHAUSTED: encoded Library reply and decoded observation")?;
    drop(returned);
    let digest=b.with_memory_cap(scratch,|b|{
        let (normalized,encoded)=crate::native_program::canonical_extent(&observed,b.limits.memory_bytes,0)?;
        if normalized.checked_mul(2).and_then(|n|n.checked_add(8192)).is_none_or(|n|n>b.limits.memory_bytes){
            return Err("E_RESOURCE_EXHAUSTED: Library observation hash workspace".into());
        }
        b.charge(encoded.checked_mul(2).ok_or("E_LIMIT: embedded observation digest work")?,0)?;
        operative::digest("embedded-nexus-library-observation/v1",&observed)
    })?;
    observed["observationDigest"]=json!(digest);
    b.output(&observed)?;Ok(observed)
    })
}

#[cfg(test)]
mod future_library_port_fixtures{
    use super::*;
    #[test]fn cancelled_library_reply_retains_transport_cost_and_no_observation(){
        let cancel=Arc::new(AtomicBool::new(false));let cancelled=cancel.clone();
        let reply=r#"{"operation":"metadata","claimsCanonicalTruth":false,"authorityWrite":false,"data":{"effectiveOwnerRating":0}}"#;
        let port:EmbeddedLibrary=Arc::new(move|_,_|{cancelled.store(true,Ordering::Release);Ok(reply.into())});
        let mut b=Budget::new(Limits::default(),cancel.as_ref());
        let read=json!({"library":{"operation":"metadata","assetToken":"actual-owner-source"}});
        assert!(query(&port,&read,&mut b).is_err());
        assert_eq!(b.read_bytes,reply.len()as u64);
        assert_eq!(b.output_bytes,0);
    }
    #[test]fn a_file_cannot_route_library_mutations_or_change_their_scope(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits::default(),&cancel);
        let port:EmbeddedLibrary=Arc::new(|_,_|Ok(r#"{"operation":"metadata","claimsCanonicalTruth":false,"authorityWrite":false,"data":{"effectiveOwnerRating":0}}"#.into()));
        let read=json!({"library":{"operation":"metadata","assetToken":"actual-owner-source"}});
        assert_eq!(query(&port,&read,&mut b).unwrap()["data"]["effectiveOwnerRating"],0);
        let mut bad=read.clone();bad["library"]["operation"]=json!("canonical");
        assert!(query(&port,&bad,&mut b).is_err());
        let mut bad=read;bad["library"]["uri"]=json!("content://arbitrary");
        assert!(query(&port,&bad,&mut b).is_err());
    }
    #[test]fn exact_source_metadata_preserves_ratings_and_rejects_retargeting(){
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits::default(),&cancel);
        let port:EmbeddedLibrary=Arc::new(|_,_|Ok(json!({
            "operation":"metadata","claimsCanonicalTruth":false,"authorityWrite":false,
            "data":{"assetId":"asset","sourceRevision":"original-rev","metadataRevision":"a".repeat(64),
                "effectiveOwnerRating":0,"ratings":[{"score":0}],"observations":[{"tag":"observed"}]}
        }).to_string()));
        let mut read=json!({"library":{"operation":"metadata","assetToken":"locator","assetId":"asset","contentPin":"original-rev"}});
        assert_eq!(query(&port,&read,&mut b).unwrap()["data"]["effectiveOwnerRating"],0);
        read["library"]["assetId"]=json!("another-asset");
        assert!(query(&port,&read,&mut b).is_err());
        read["library"].as_object_mut().unwrap().remove("assetId");
        assert!(query(&port,&read,&mut b).is_err());
    }
}
