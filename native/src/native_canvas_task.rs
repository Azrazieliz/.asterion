//! Exact task data from a retained, authorized Knowledge package. An edit
//! can read only its embedded image and optional exact binary mask; no caller-provided chunk locator,
//! grant, URI, account, task body or instruction enters this route.
use super::*;

pub(super) const ORIGINAL:&str="@canvas/signed-edit-original";
pub(super) const MASK:&str="@canvas/signed-edit-mask";
const MASK_POLICY:&str="replace-mask-keep-outside-rgba/1";
const MASK_ENCODING:&str="gray8-binary-rows/1";
const SCHEMA:&str="asterion.knowledge-run/1";
const POLICY:&str="replace-rect-keep-outside-rgba/1";
const FIELDS:&[&str]=&["schema","tool","title","text","instruction","width","height","seed",
    "learnedDefaults","originals","sourceSha256","edit"];

fn check_digest(value:&str)->Result<()> {
    if Digest::from_str(value)?.to_string()!=value{return Err("E_TYPE: canonical signed original digest".into())}
    Ok(())
}

fn positive(v:&Value,key:&str)->Result<u64>{
    v[key].as_u64().filter(|n|*n>0).ok_or_else(||format!("E_TYPE: positive signed {key}").into())
}

fn task<'a>(data:&'a Value,q_tool:Option<&str>,b:&mut Budget<'_>)->Result<(Value,&'a Value,Option<&'a Value>)>{
    let f=&data["knowledgeRun"];
    let tool=f["tool"].as_str().filter(|t|matches!(*t,"E01"|"E02"))
        .ok_or("E_TYPE: no signed Canvas edit task")?;
    if q_tool.is_some_and(|want|want!=tool)||f["schema"]!=SCHEMA||
        !f.as_object().is_some_and(|row|row.keys().all(|key|FIELDS.contains(&key.as_str())))||
        data.get("originals").is_some_and(|outer|outer!=&f["originals"]){
        return Err("E_SCOPE: exact signed Canvas edit with supported inputs required".into())
    }
    let instruction=f.get("instruction").or(f.get("text")).and_then(Value::as_str)
        .filter(|s|!s.trim().is_empty()&&!s.contains('\0')).ok_or("E_INCOMPLETE: signed edit instruction")?;
    if ["instruction","text"].iter().any(|key|f.get(*key).is_some_and(|v|v.as_str()!=Some(instruction))){
        return Err("E_CONFLICT: signed edit directions differ".into())
    }
    let width=positive(f,"width")?;let height=positive(f,"height")?;
    if width>i32::MAX as u64||height>i32::MAX as u64{return Err("E_LIMIT: signed Canvas dimensions".into())}
    let seed=f.get("seed").ok_or("E_INCOMPLETE: signed edit seed required")?;
    if !seed.as_str().is_some_and(|s|!s.trim().is_empty()&&!s.contains('\0'))&&seed.as_i64().is_none(){
        return Err("E_TYPE: signed edit seed".into())
    }
    if f.get("learnedDefaults").is_some_and(|v|!v.as_object().is_some_and(|m|
            m.iter().all(|(k,x)|matches!(k.as_str(),"width"|"height"|"seed")&&f.get(k)==Some(x)))){
        return Err("E_CONFLICT: learned defaults differ from the selected signed edit".into())
    }
    let edit=&f["edit"];
    let binary_mask=edit["policy"]==MASK_POLICY;
    let resources=f["originals"].as_array().filter(|a|a.len()==if binary_mask{2}else{1})
        .ok_or("E_SCOPE: exact embedded Canvas resource count")?;
    let original=&resources[0];
    let (source_sha,_)=original_extent(original,b)?;
    if f.get("sourceSha256").is_some_and(|v|v.as_str()!=Some(source_sha)){
        return Err("E_INTEGRITY: signed edit original binding differs".into())
    }
    let mask=if binary_mask{
        let mask=&resources[1];
        let (sha,bytes)=original_extent(mask,b)?;
        if edit.as_object().map(|m|m.len())!=Some(3)||edit["encoding"]!=MASK_ENCODING||
            edit["maskSha256"].as_str()!=Some(sha)||sha==source_sha||
            width.checked_mul(height)!=Some(bytes)||bytes>i32::MAX as u64/4{
            return Err("E_INTEGRITY: exact signed row-major binary Canvas mask required".into())
        }
        Some(mask)
    }else{
        let c=|key:&str|edit[key].as_u64().ok_or("E_TYPE: whole-pixel signed Canvas edge");
        let (l,t,r,d)=(c("left")?,c("top")?,c("right")?,c("bottom")?);
        if edit["policy"]!=POLICY||edit.as_object().map(|m|m.len())!=Some(5)||
            !(l<r&&t<d&&r<=width&&d<=height&&(l!=0||t!=0||r!=width||d!=height)){
            return Err("E_SCOPE: signed Canvas edit must preserve defined outside pixels".into())
        }
        None
    };
    Ok((json!({"tool":tool,"instruction":instruction,"width":width,"height":height,"seed":seed,
        "edit":edit}),original,mask))
}

fn original_extent<'a>(original:&'a Value,b:&mut Budget<'_>)->Result<(&'a str,u64)>{
    let sha=operative::field(original,"sha256")?;
    check_digest(sha)?;
    if original.as_object().map(|m|m.len())!=Some(3){return Err("E_TYPE: signed embedded resource fields".into())}
    let bytes=positive(original,"bytes")?;
    let chunks=original["chunks"].as_array().filter(|a|!a.is_empty()).ok_or("E_INCOMPLETE: embedded original chunks")?;
    let mut total=0u64;
    for chunk in chunks{
        b.charge(1,0)?;
        if chunk.as_object().map(|m|m.len())!=Some(3)||chunk["kind"]!=6{
            return Err("E_TYPE: embedded original must refer to whole native chunks".into())
        }
        check_digest(operative::field(chunk,"chunk")?)?;
        total=total.checked_add(positive(chunk,"bytes")?).ok_or("E_LIMIT: embedded original extent")?;
    }
    if total!=bytes{return Err("E_INTEGRITY: incomplete embedded original".into())}
    Ok((sha,bytes))
}

impl NativeSession{
    fn with_canvas_task<T>(&self,q_tool:Option<&str>,b:&mut Budget<'_>,consume:impl FnOnce(Value,&Value,Option<&Value>)->T)->Result<T>{
        let manifest=&self.source.reader.manifest().manifest;
        if self.edit||self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            self.source.reader.preserved_sha256().is_none()||!manifest.dependencies.is_empty()||
            !matches!(manifest.profile,Some(Profile::Knowledge(1..=4))){
            return Err("E_PERMISSION: independently admitted read-only Canvas Knowledge required".into())
        }
        let profile=manifest.exports.get("asterion.profile").ok_or("E_INCOMPLETE: signed profile")?;
        let row=self.source.record("objects",&profile.object.to_string(),b)?.ok_or("E_INCOMPLETE: signed profile record")?;
        if row["type"]!="asterion:profile"{return Err("E_TYPE: signed Knowledge profile".into())}
        let extent=crate::native_program::value_bytes(&row,b.limits.memory_bytes,0)?;
        if extent.checked_mul(3).is_none_or(|n|n>b.limits.memory_bytes){
            return Err("E_RESOURCE_EXHAUSTED: signed Canvas task descriptor".into())
        }
        b.charge(extent.div_ceil(8)+1,0)?;
        let (descriptor,origin,mask)=task(&row["payload"]["data"],q_tool,b)?;
        Ok(consume(descriptor,origin,mask))
    }

    pub(super) fn canvas_task(&self,tool:&str,b:&mut Budget<'_>)->Result<Value>{
        self.with_canvas_task(Some(tool),b,|mut descriptor,origin,mask|{
            descriptor["schema"]=json!("asterion.signed-canvas-edit/1");
            descriptor["resource"]=json!(ORIGINAL);
            descriptor["namespace"]=json!(self.source.namespace());
            descriptor["revision"]=json!(self.source.revision());
            descriptor["original"]=json!({"sha256":origin["sha256"],"bytes":origin["bytes"]});
            if let Some(mask)=mask{
                descriptor["mask"]=json!({"resource":MASK,"sha256":mask["sha256"],"bytes":mask["bytes"]});
            }
            descriptor
        })
    }

    pub(super) fn canvas_task_original(&self,b:&mut Budget<'_>)->Result<Value>{
        self.with_canvas_task(None,b,|_,origin,_|resource(origin))
    }

    pub(super) fn canvas_task_mask(&self,b:&mut Budget<'_>)->Result<Value>{
        self.with_canvas_task(None,b,|_,_,mask|mask.map(resource).ok_or("E_SCOPE: no signed raster mask".into()))?
    }
}

fn resource(origin:&Value)->Value{
    json!({"sha256":origin["sha256"],"size":origin["bytes"],"chunks":origin["chunks"]})
}

#[cfg(test)]
mod tests{
    use super::*;
    fn row()->Value{
        let hash="a".repeat(64);
        json!({"knowledgeRun":{"schema":SCHEMA,"tool":"E02","text":"Repair the wall.","seed":0,
            "width":90,"height":70,"edit":{"policy":POLICY,"left":1,"top":2,"right":40,"bottom":43},
            "sourceSha256":hash,
            "originals":[{"sha256":hash,"bytes":7,"chunks":[{"chunk":hash,"kind":6,"bytes":3},
                {"chunk":hash,"kind":6,"bytes":4}]}]}})
    }
    fn check(row:&Value,active:&str)->Result<Value>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(Limits::default(),&cancel);
        task(row,Some(active),&mut b).map(|(plan,o,mask)|json!({"plan":plan,"bytes":o["bytes"],
            "mask":mask.map(|m|m["sha256"].clone())}))
    }
    #[test] fn exact_range_plan_is_not_cross_tool(){
        let accepted=check(&row(),"E02").unwrap();
        assert_eq!(accepted["plan"]["instruction"],"Repair the wall.");
        assert_eq!(accepted["bytes"],7);
        assert!(check(&row(),"E01").is_err());
    }
    #[test] fn exact_row_major_mask_is_not_an_original_or_unbound_caller_resource(){
        let mut r=row();let mask="b".repeat(64);let m=&mut r["knowledgeRun"];
        m["edit"]=json!({"policy":MASK_POLICY,"encoding":MASK_ENCODING,"maskSha256":mask});
        m["originals"].as_array_mut().unwrap().push(json!({
            "sha256":mask,"bytes":6300,"chunks":[{"chunk":mask,"kind":6,"bytes":6300}]
        }));
        assert_eq!(check(&r,"E02").unwrap()["mask"],mask);
        for (path,value) in [
            ("/knowledgeRun/originals/1/bytes",json!(6299)),
            ("/knowledgeRun/edit/maskSha256",json!("c".repeat(64))),
            ("/knowledgeRun/edit/encoding",json!("threshold-png")),
        ]{
            let mut bad=r.clone();*bad.pointer_mut(path).unwrap()=value;assert!(check(&bad,"E02").is_err());
        }
        r["knowledgeRun"]["originals"].as_array_mut().unwrap().swap(0,1);
        assert!(check(&r,"E02").is_err());
    }
    #[test] fn cannot_substitute_missing_original_or_other_crop(){
        for (path,value) in [
            ("/knowledgeRun/originals/0/chunks/0/kind",json!(1)),
            ("/knowledgeRun/originals/0/bytes",json!(6)),
            ("/knowledgeRun/sourceSha256",json!("b".repeat(64))),
            ("/knowledgeRun/edit/top",json!(2.5)),
            ("/knowledgeRun/edit/right",json!(100)),
        ]{
            let mut r=row();*r.pointer_mut(path).unwrap()=value;assert!(check(&r,"E02").is_err());
        }
        let mut r=row();r["knowledgeRun"]["originals"]=json!([]);assert!(check(&r,"E02").is_err());
        let mut r=row();r["knowledgeRun"]["mask"]=json!([1,0]);assert!(check(&r,"E02").is_err());
        let mut r=row();r["knowledgeRun"]["edit"]=json!({"policy":POLICY,"left":0,"top":0,"right":90,"bottom":70});
        assert!(check(&r,"E02").is_err());
    }
}
