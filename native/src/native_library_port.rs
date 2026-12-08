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
        "metadata"=>&["operation","assetToken"],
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
    if operation=="originalStreamOpen"&&request["maximumBytes"].as_u64().is_none_or(|n|n==0||n>b.limits.read_bytes){
        return Err("E_RESOURCE: finite Library stream extent within the admitted read profile".into());
    }
    let raw_limit=if matches!(operation,"originalRange"|"originalStreamNext"){
        request["length"].as_u64().filter(|n|*n>0&&*n<=32<<10).ok_or("E_RESOURCE: bounded Library original range")?
    }else{0};
    let size=crate::native_program::value_bytes(request,b.limits.memory_bytes,0)?;
    if size>65536{return Err("E_RESOURCE_EXHAUSTED: embedded Library request extent".into());}
    let read_remaining=b.limits.read_bytes.saturating_sub(b.read_bytes);
    let response_max=(256u64<<10).min(b.limits.memory_bytes/32).min(b.limits.output_bytes/2)
        .min(b.limits.work.saturating_sub(b.work)/40).min(read_remaining.saturating_sub(raw_limit));
    if response_max<4096||raw_limit.saturating_mul(2)>response_max/2{
        return Err("E_RESOURCE_EXHAUSTED: embedded Library response workspace".into());
    }
    b.charge(size.checked_mul(8).and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: embedded request work")?,raw_limit)?;
    let encoded=operative::canonical(request)?;
    let returned=port(std::str::from_utf8(&encoded)?,u32::try_from(response_max)?)?;
    b.check()?;
    if returned.len() as u64>response_max{return Err("E_RESOURCE_EXHAUSTED: embedded Library reply extent".into());}
    b.charge((returned.len() as u64).checked_mul(24).ok_or("E_LIMIT: embedded reply decode work")?,returned.len() as u64)?;
    operative::transactions::json_extent(returned.as_bytes(),b)?;
    let mut observed:Value=serde_json::from_str(&returned)?;
    if observed["operation"]!=operation||observed["claimsCanonicalTruth"]!=false||
        observed["authorityWrite"]!=false||!observed["data"].is_object(){
        return Err("E_INTEGRITY: embedded Library observation changed scope".into());
    }
    let digest=operative::digest("embedded-nexus-library-observation/v1",&observed)?;
    observed["observationDigest"]=json!(digest);
    let extent=crate::native_program::value_bytes(&observed,b.limits.memory_bytes,0)?;
    if extent>b.limits.memory_bytes/2{return Err("E_RESOURCE_EXHAUSTED: embedded Library reply projection".into());}
    b.output(&observed)?;Ok(observed)
}

#[cfg(test)]
mod future_library_port_fixtures{
    use super::*;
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
}
