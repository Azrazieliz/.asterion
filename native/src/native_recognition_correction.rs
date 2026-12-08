//! Protected selection of *actual retained* Identification alternatives.
//! This is an independent semantic comparison, never a new inference,
//! fabricated merged result, canonical promotion or mutation of evidence.
use super::*;

fn reading<'a>(native:&'a Value,index:usize)->Result<&'a Value>{
    native["interpretations"].as_array().and_then(|rows|rows.get(index)).ok_or_else(||"E_REFERENT: exact retained interpretation".into())
}
fn subject_index(reading:&Value,identity:&str)->Result<usize>{
    let rows=reading["subjects"].as_array().ok_or("E_INTEGRITY: actual region observations")?;
    let mut matched=rows.iter().enumerate().filter(|(_,row)|row["identity"]==identity);
    let index=matched.next().ok_or("E_REFERENT: actual observed subject")?.0;
    if matched.next().is_some(){return Err("E_INTEGRITY: ambiguous subject identity".into());}Ok(index)
}
fn decision_index(reading:&Value,identity:&str)->Result<usize>{
    let rows=reading["identifications"].as_array().ok_or("E_INTEGRITY: actual region decisions")?;
    let mut matched=rows.iter().enumerate().filter(|(_,row)|row["subject"]==identity);
    let index=matched.next().ok_or("E_REFERENT: actual observed-subject decision")?.0;
    if matched.next().is_some(){return Err("E_INTEGRITY: ambiguous identity decision".into());}Ok(index)
}
fn eq(a:&Value,z:&Value,b:&mut Budget<'_>)->Result<bool>{
    let bytes=crate::native_program::value_bytes(a,b.limits.memory_bytes,0)?
        .checked_add(crate::native_program::value_bytes(z,b.limits.memory_bytes,0)?).ok_or("E_LIMIT: exact recognition evidence comparison")?;
    b.charge(bytes.div_ceil(16)+1,0)?;b.check()?;Ok(a==z)
}
struct Scope<'a>{kind:&'a str,subject:&'a str,family:Option<&'a str>}
struct Witness{changed:u64,protected:u64,mirrors:u64}
fn unchanged(a:&Value,z:&Value,b:&mut Budget<'_>,w:&mut Witness)->Result<()>{
    if !eq(a,z,b)?{return Err("E_SCOPE: a protected native field differs; the retained alternative cannot be admitted as a scoped correction".into());}
    w.protected=w.protected.checked_add(1).ok_or("E_LIMIT: protected comparison count")?;Ok(())
}
fn selected_value(a:&Value,z:&Value,b:&mut Budget<'_>,w:&mut Witness)->Result<()>{
    if !eq(a,z,b)?{w.changed=w.changed.checked_add(1).ok_or("E_LIMIT: changed native field count")?;}Ok(())
}
fn compare_subject(a:&Value,z:&Value,scope:&Scope<'_>,b:&mut Budget<'_>,w:&mut Witness)->Result<()>{
    let old=a.as_object().ok_or("E_INTEGRITY: observed subject record")?;
    let new=z.as_object().ok_or("E_INTEGRITY: retained alternative subject record")?;
    if old.len()!=new.len()||old.keys().any(|key|!new.contains_key(key))||a["identity"]!=scope.subject||z["identity"]!=scope.subject||
        a["canonical_write"]!=false||z["canonical_write"]!=false||!a["region"].is_u64()||a["region"]!=z["region"]||!a["source"].is_object(){
        return Err("E_SCOPE: selected observation must retain the exact region and source identity".into());
    }
    for (key,value) in old{
        b.charge(1,0)?;
        if scope.kind=="region"&&matches!(key.as_str(),"nodes"|"relations"|"observations"|"knownness"){
            selected_value(value,&new[key],b,w)?;
        }else if scope.kind=="attribute"&&key=="observations"{
            let family=scope.family.ok_or("E_TYPE: actual observation family")?;
            let old=value.as_object().ok_or("E_INTEGRITY: native observations")?;
            let new=new[key].as_object().ok_or("E_INTEGRITY: actual alternative observations")?;
            if old.len()!=new.len()||old.keys().any(|name|!new.contains_key(name))||!old.contains_key(family){return Err("E_SCOPE: exact retained observation families".into());}
            for(name,value)in old{
                if name==family{
                    let other=&new[name];
                    if value["family"]!=family||other["family"]!=family{return Err("E_INTEGRITY: selected observation family".into());}
                    for field in ["family","subject","source","calibration"]{unchanged(&value[field],&other[field],b,w)?;}
                    unchanged(&value["support"]["mask"],&other["support"]["mask"],b,w)?;
                    for field in ["values","status","visibility","applicability"]{selected_value(&value[field],&other[field],b,w)?;}
                }else{unchanged(value,&new[name],b,w)?;}
            }
        }else{unchanged(value,&new[key],b,w)?;}
    }
    w.mirrors+=1;Ok(())
}
fn compare_decision(a:&Value,z:&Value,b:&mut Budget<'_>,w:&mut Witness)->Result<()>{
    if a["subject"]!=z["subject"]||a["canonical_write"]!=false||z["canonical_write"]!=false{return Err("E_SCOPE: exact noncanonical observed-subject decision".into());}
    for key in ["subject","taxonomy","calibration","knownness"]{unchanged(&a[key],&z[key],b,w)?;}
    for key in ["identity","status"]{selected_value(&a[key],&z[key],b,w)?;}
    w.mirrors+=1;Ok(())
}
// Traverse only the actual semantic subject/decision projections. The
// paged partition indices and all other fields remain exact. If a changed
// partition descriptor requires a producer-level page comparison, fail
// closed instead of treating changed resource identities as equal.
fn compare_projection(a:&Value,z:&Value,scope:&Scope<'_>,kind:&str,b:&mut Budget<'_>,w:&mut Witness,depth:u8)->Result<()>{
    if depth>16{return Err("E_LIMIT: recognition projection nesting".into());}b.charge(1,0)?;
    if kind=="subjects"&&a["identity"]==scope.subject&&z["identity"]==scope.subject&&matches!(scope.kind,"attribute"|"region"){
        return compare_subject(a,z,scope,b,w);
    }
    if kind=="identifications"&&a["subject"]==scope.subject&&z["subject"]==scope.subject&&scope.kind=="hypothesis"{
        return compare_decision(a,z,b,w);
    }
    match (a,z){
        (Value::Array(old),Value::Array(new))=>{
            if old.len()!=new.len(){return Err("E_SCOPE: retained semantic projection cardinality changed".into());}
            for(left,right)in old.iter().zip(new){compare_projection(left,right,scope,kind,b,w,depth+1)?;}Ok(())
        }
        (Value::Object(old),Value::Object(new))=>{
            if old.len()!=new.len()||old.keys().any(|key|!new.contains_key(key)){return Err("E_SCOPE: protected native projection fields changed".into());}
            for(key,value)in old{
                if key=="members"&&matches!(kind,"subjects"|"identifications"){compare_projection(value,&new[key],scope,kind,b,w,depth+1)?;}
                else if key=="subjects"||key=="identifications"||key=="partitions"||key=="alternatives"{
                    compare_projection(value,&new[key],scope,key,b,w,depth+1)?;
                }else{unchanged(value,&new[key],b,w)?;}
            }Ok(())
        }
        _=>unchanged(a,z,b,w)
    }
}
fn compare_reading(a:&Value,z:&Value,scope:&Scope<'_>,b:&mut Budget<'_>)->Result<Witness>{
    // The raw proposal is separately retained, not changed or spliced by
    // this selector. It is not a semantic field of the chosen reading.
    let old=a.as_object().ok_or("E_TYPE: actual reading")?;
    let new=z.as_object().ok_or("E_TYPE: actual alternative reading")?;
    if old.len()!=new.len()||old.keys().any(|key|!new.contains_key(key)){return Err("E_SCOPE: actual reading field set changed".into());}
    let mut w=Witness{changed:0,protected:0,mirrors:0};
    let i=subject_index(a,scope.subject)?;let j=subject_index(z,scope.subject)?;
    if i!=j{return Err("E_SCOPE: selected subject correspondence changed".into());}
    if scope.kind=="hypothesis"{decision_index(a,scope.subject)?;decision_index(z,scope.subject)?;}
    for(key,value)in old{
        b.charge(1,0)?;
        if key=="proposal"{continue;}
        if matches!(key.as_str(),"subjects"|"identifications"|"partitions"){
            compare_projection(value,&new[key],scope,key,b,&mut w,0)?;
        }else{unchanged(value,&new[key],b,&mut w)?;}
    }
    if w.changed==0||w.mirrors==0{return Err("E_SCOPE: no actual selected semantic correction; metadata-only differences do not qualify".into());}Ok(w)
}
fn selected_summary(reading:&Value,scope:&Scope<'_>)->Result<Value>{
    let i=subject_index(reading,scope.subject)?;
    let subject=&reading["subjects"][i];
    Ok(match scope.kind{
        "hypothesis"=>{let decision=&reading["identifications"][decision_index(reading,scope.subject)?];json!({"subject":decision["subject"],"identity":decision["identity"],"status":decision["status"],"complete":decision["complete"]})},
        "attribute"=>{let family=scope.family.ok_or("E_TYPE: observation family")?;let value=subject["observations"].get(family).ok_or("E_REFERENT: actual observation family")?;
            json!({"family":family,"values":value["values"],"status":value["status"],"visibility":value["visibility"],"applicability":value["applicability"]})},
        "region"=>json!({"subject":subject["identity"],"region":subject["region"],"observationFamilies":subject["observations"].as_object().map(|map|map.keys().collect::<Vec<_>>()),"nodes":subject["nodes"].as_object().map(|map|map.len()),"relations":subject["relations"].as_object().map(|map|map.len())}),
        _=>return Err("E_TYPE: exact recognition correction scope".into())
    })
}
impl NativeSession{
    fn recognition_scope<'a>(&'a self,id:&str,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<&'a Value>{
        let row=self.generated.get(id).ok_or("E_REFERENT: actual retained Identification output")?;
        let native=&row["payload"];
        if native["role"]!="executable.results"||native["canonical_write"]!=false||!native["interpretations"].is_array()||
            !native["source"].is_object()||!native["pixels"].is_object()||!native["masks"].is_array()||!native["measurements"].is_object()||
            native["traversalComplete"]==false{
            return Err("E_SCOPE: complete retained noncanonical Identification evidence required".into());
        }
        let construction=operative::field(native,"construction")?;
        let original=self.generated.get(construction).ok_or("E_INTEGRITY: actual owned Identification construction")?;
        if original["type"]!="owned:E08-construction"{return Err("E_TYPE: retained Identification construction".into());}
        for (identity,record) in [(id,native),(construction,&original["payload"])]{
            self.retained_output_right(identity,record,"local")?;self.check_output_retention(&record["consumption"],"local",cancel)?;
        }
        // Verify the exact producer-retained semantic copies, not a UI-supplied result.
        for key in ["source","pixels","masks","measurements","observations","interpretations","calibrations","ownedOperations","taxonomy"]{
            if !eq(&native[key],&original["payload"][key],b)?{return Err("E_INTEGRITY: actual recognition output differs from owned construction".into());}
        }
        Ok(native)
    }
    pub(super) fn recognition_correction(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if self.output_only||self.foreign_request(q)||q["hostView"]==true||q["outputView"]==true||
            self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(8))||
            q["namespace"]!=self.source.namespace()||q["revision"]!=self.source.revision(){
            return Err("E_PERMISSION: open exact local Identification producer".into());
        }
        let id=operative::field(q,"object")?;let index=usize::try_from(q["reading"].as_u64().unwrap_or(0))?;
        let source=self.recognition_scope(id,b,&cancel)?;
        let current=reading(source,index)?;
        if q["operation"]=="prepare"{
            let rows=current["subjects"].as_array().ok_or("E_INTEGRITY: actual observed subjects")?;
            let after=usize::try_from(q["after"].as_u64().unwrap_or(0))?;
            let limit=usize::try_from(q["limit"].as_u64().unwrap_or(24))?;
            if after>rows.len()||!(1..=64).contains(&limit){return Err("E_RANGE: bounded retained subject page".into());}
            let mut list=Vec::new();
            for row in rows.iter().skip(after).take(limit){
                b.charge(1,0)?;let subject=operative::field(row,"identity")?;
                let fields=row["observations"].as_object().ok_or("E_INTEGRITY: actual observation families")?;
                let families=fields.keys().collect::<Vec<_>>();
                let offer=json!({"subject":subject,"region":row["region"],"families":families,"hasDecision":decision_index(current,subject).is_ok()});
                b.output(&offer)?;list.push(offer);
            }
            let end=after.saturating_add(limit).min(rows.len());
            let response=json!({"namespace":self.source.namespace(),"revision":self.source.revision(),"object":id,"reading":index,
                "readingCount":source["interpretations"].as_array().ok_or("E_INTEGRITY: actual retained readings")?.len(),
                "subjects":list,"next":if end<rows.len(){Some(end)}else{None},"scope":"actual-retained-alternative-selection"});
            b.output(&response)?;return Ok(response);
        }
        if q["operation"]!="compare"{return Err("E_OPERATION: protected retained recognition selection".into());}
        let other_id=operative::field(q,"alternativeObject")?;
        let other_index=usize::try_from(q["alternativeReading"].as_u64().ok_or("E_TYPE: exact alternative reading")?)?;
        if id==other_id&&index==other_index{return Err("E_SCOPE: choose a different actual retained alternative".into());}
        let alternate=self.recognition_scope(other_id,b,&cancel)?;
        let selected=reading(alternate,other_index)?;
        for key in ["source","pixels","masks","measurements","observations","taxonomy","ownedDefault","calibrations","ownedOperations","consumption"]{
            if !eq(&source[key],&alternate[key],b)?{return Err("E_SCOPE: original evidence, acquisition, calibration or producer authority changed".into());}
        }
        let kind=operative::field(q,"kind")?;
        if !matches!(kind,"attribute"|"hypothesis"|"region"){return Err("E_TYPE: actual scoped observation, hypothesis or region".into());}
        let family=if kind=="attribute"{Some(operative::field(q,"family")?)}else{None};
        let scope=Scope{kind,subject:operative::field(q,"subject")?,family};
        let proof=compare_reading(current,selected,&scope,b)?;
        let subject=subject_index(selected,scope.subject)?;
        let path=match kind{
            "hypothesis"=>format!("/interpretations/{other_index}/identifications/{}",decision_index(selected,scope.subject)?),
            "attribute"=>format!("/interpretations/{other_index}/subjects/{subject}/observations/{}",family.unwrap_or("").replace('~',"~0").replace('/',"~1")),
            _=>format!("/interpretations/{other_index}/subjects/{subject}")
        };
        let response=json!({"schema":"asterion.retained-recognition-correction/1","namespace":self.source.namespace(),"revision":self.source.revision(),
            "object":id,"reading":index,"alternativeObject":other_id,"alternativeReading":other_index,
            "subject":scope.subject,"kind":kind,"family":family,"before":selected_summary(current,&scope)?,"after":selected_summary(selected,&scope)?,
            "selection":{"namespace":self.source.namespace(),"revision":self.source.revision(),"object":other_id,"nativePath":path},
            "verification":{"actualSemanticChanges":proof.changed,"protectedFieldsCompared":proof.protected,"selectedProjectionsCompared":proof.mirrors,
                "sourceEvidence":"exact","unselectedSemanticFields":"exact","rawProposals":"separately-retained","canonicalPublication":false,
                "newInference":false,"independentAcceptance":"pending"}});
        b.output(&response)?;Ok(response)
    }
}
