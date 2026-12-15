//! Controlled multi-section reporting. Independent, externally authored event
//! order is never a producer input. Read every literal, including the closing
//! transitive inference, rather than trusting the producer's semantic parser.
//! This does not grant unrestricted prose, historical or literary correctness.
use super::*;
use crate::native_evolution::consequences;
use sha2::{Digest as _,Sha256};
use std::{fs::File,io::{Read,Seek,SeekFrom,Write}};
use unicode_normalization::UnicodeNormalization;

fn canonical(text:&str)->String{
    text.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
fn literal(text:&str)->String{format!("{:x}",Sha256::digest(text.as_bytes()))}

struct Reading{
    missing:usize,violations:usize,prose:usize,closing_miss:usize,fragments:usize,duplicates:usize
}
// Standalone "event < event" lines are explicit assertions. Reject reversed,
// unknown and self relations; a list of event names alone proves nothing.
fn read_report(text:&str,order:&BTreeMap<String,usize>,expected:&[(usize,usize)],closing:bool,
               distinct:&mut BTreeSet<[u8;32]>,carried:bool,b:&mut Budget<'_>)->Result<Reading>{
    let mut witnessed=BTreeSet::new();let mut prose=0usize;let mut violations=0usize;
    let mut fragments=0usize;let prior=distinct.len();
    for line in text.lines(){
        b.charge((line.len()as u64+1)*96,0)?;
        if let Some((l,r))=line.split_once('<'){
            let a=order.get(&canonical(l));let z=order.get(&canonical(r));
            match (a,z){
                (Some(&from),Some(&to)) if from<to=>{witnessed.insert((from,to));}
                _=>violations+=1,
            }
        }else if line.contains('>'){violations+=1;}
        else if carried&&line.contains(['=','|']){
            // A control assertion is separately observed, and cannot
            // inflate independent prose length or hide repeated prose.
            continue
        }else{
            let normalized=canonical(line);
            for fragment in normalized.split_terminator(['.','!','?','。','！','？']){
                let fragment=fragment.trim();
                if !fragment.is_empty(){
                    fragments+=1;
                    if distinct.insert(Sha256::digest(fragment.as_bytes()).into()){
                        // Keep a bounded digest, never the body of prior paragraphs.
                        if distinct.len()>observation_capacity(b,2048)?{return Err("E_RESOURCE_EXHAUSTED: report repetition index".into())}
                        prose+=fragment.chars().count();
                    }
                }
            }
        }
    }
    let missing=expected.iter().filter(|pair|!witnessed.contains(*pair)).count();
    Ok(Reading{missing,violations,prose,closing_miss:if closing{missing}else{0},
        fragments,duplicates:fragments-(distinct.len()-prior)})
}

struct Record{position:u64,bytes:usize,sha:String}
struct Report{
    missing:usize,violations:usize,closure:usize,prose:usize,count:usize,
    fragments:usize,duplicates:usize,short:usize,seen:BTreeSet<String>
}
impl Report{
    fn new()->Self{Self{missing:0,violations:0,closure:0,prose:0,count:0,fragments:0,duplicates:0,short:0,seen:BTreeSet::new()}}
    fn add(&mut self,read:&Reading,sha:&str){
        self.missing+=read.missing;self.violations+=read.violations;self.closure+=read.closing_miss;
        if read.prose<32||!self.seen.insert(sha.to_owned()){self.short+=1;}
        self.prose+=read.prose;self.count+=1;self.fragments+=read.fragments;self.duplicates+=read.duplicates;
    }
    fn repetition(&self)->f64{self.duplicates as f64/self.fragments.max(1)as f64}
}

pub(super) fn observe(session:&NativeSession,q:&Value,mut draft:File,b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
    let plan=&q["writing"];let truth=&q["writingTruth"];
    let max=q["textBytes"].as_u64().filter(|n|*n>0).ok_or("E_LIMIT: sectioned Writing output allowance")?;
    let count=observation_capacity(b,2048)?;
    let directions=array(&plan["directions"],count)?;
    let events=array(&truth["events"],count)?;
    if events.len()<3||events.len()!=directions.len()+1{return Err("E_SCOPE: ordered report and closure".into())}
    let mut order=BTreeMap::new();
    for (i,event) in events.iter().enumerate(){
        let subject=canonical(event.as_str().ok_or("E_TYPE: order witness")?);
        if subject.is_empty()||order.insert(subject,2*i).is_some(){return Err("E_EVIDENCE: distinct event order".into())}
    }
    let revision=plan.get("edit").map(|edit|->Result<usize>{
        let index=edit["index"].as_u64().filter(|v|*v<(events.len()-1)as u64).ok_or("E_SCOPE: revise a non-closing section")?;
        Ok(usize::try_from(index)?)
    }).transpose()?;
    let carried=plan.get("carryDigests").is_some();
    let changed_at=if carried{
        let start=revision.ok_or("E_SCOPE: no source revision for dependency propagation")?;
        let n=events.len()-start-1;
        if n<2||truth["consequences"].as_array().is_none_or(|v|v.len()!=n)||
            plan["carryDigests"].as_array().is_none_or(|v|v.len()!=n){
            return Err("E_SCOPE: missing independent downstream consequence".into())
        }
        Some(start)
    }else{None};
    let mut failed_consequences=0usize;
    let mut final_order=order.clone();
    if let Some(i)=revision{
        let additional=canonical(operative::field(truth,"added")?);
        if additional.is_empty()||final_order.insert(additional,2*i+1).is_some(){return Err("E_EVIDENCE: independent inserted event".into())}
    }
    let mut seen=BTreeSet::new();let mut original=Report::new();let mut selected=Report::new();
    let mut before=Sha256::new();let mut records=Vec::with_capacity(events.len());
    let mut opening=String::new();let mut previous=String::new();
    let mut unfinished=0usize;let mut operations=Sha256::new();
    let knowledge=q.get("visualKnowledge").cloned().unwrap_or_else(||json!([]));
    let render=|mut request:Value,b:&mut Budget<'_>|->Result<Value>{
        request["expected"]=q["expected"].clone();
        request["brief"]=q["case"]["brief"].clone();
        request["knowledge"]=knowledge.clone();
        session.writing_section(&request,b,cancel.clone())
    };
    let allowance=b.limits.memory_bytes/24;
    for i in 0..events.len(){
        let request=if i==0{json!({"mode":"open"})}else{
            json!({"mode":"continue","direction":directions[i-1],"opening":opening,"previous":previous})
        };
        let result=render(request,b)?;
        operations.update(operative::field(&result,"operationDigest")?.as_bytes());
        if result["complete"]!=true{unfinished+=1;}
        let text=operative::field(&result,"text")?;
        if text.len()as u64>allowance{return Err("E_RESOURCE_EXHAUSTED: complete section and continuity workspace".into())}
        if i>0{before.update(b"\n\n");draft.write_all(b"\n\n")?;}
        let position=draft.stream_position()?;
        if position.checked_add(text.len()as u64).is_none_or(|size|size>max){return Err("E_LIMIT: actual Writing document".into())}
        b.charge(text.len()as u64*16,0)?;
        before.update(text.as_bytes());draft.write_all(text.as_bytes())?;
        let sha=literal(text);
        if result["literalSha256"]!=sha{return Err("E_INTEGRITY: Writing section changed".into())}
        let closing=i+1==events.len();
        let edge=if closing{(0,2*i)}else{(2*i,2*i+2)};
        if let Some(start)=changed_at{
            failed_consequences+=usize::from(!consequences::correct(truth,text,start,i,false,b)?);
        }
        original.add(&read_report(text,&order,&[edge],closing,&mut seen,carried,b)?,&sha);
        if i==0{opening=text.to_owned();}
        previous=text.to_owned();
        records.push(Record{position,bytes:text.len(),sha});
    }
    if !carried{opening=String::new();}
    previous=String::new();
    let mut changed=String::new();
    seen.clear();
    let mut after=Sha256::new();let mut emitted=0u64;let mut failures=0usize;
    for (i,record) in records.iter().enumerate(){
        b.charge(record.bytes as u64*24,record.bytes as u64)?;
        draft.seek(SeekFrom::Start(record.position))?;
        let mut raw=vec![0u8;record.bytes];draft.read_exact(&mut raw)?;
        let text=std::str::from_utf8(&raw)?;
        if literal(text)!=record.sha{return Err("E_INTEGRITY: protected passage changed".into())}
        if i!=0{after.update(b"\n\n");emitted+=2;}
        if revision==Some(i){
            let result=render(json!({"mode":"revise","direction":plan["edit"]["instruction"],"draft":text}),b)?;
            operations.update(operative::field(&result,"operationDigest")?.as_bytes());
            if result["complete"]!=true{unfinished+=1;}
            let revised=operative::field(&result,"text")?;
            if revised.len()as u64>allowance{return Err("E_RESOURCE_EXHAUSTED: complete selected correction".into())}
            let keep=operative::field(truth,"keep")?;
            if text==revised||keep.trim().chars().count()<8||!text.contains(keep)||!revised.contains(keep){
                failures+=1;
            }
            if let Some(start)=changed_at{
                if result["literalSha256"]!=literal(revised){return Err("E_INTEGRITY: changed revision source".into())}
                failed_consequences+=usize::from(!consequences::correct(truth,revised,start,i,true,b)?);
                changed=revised.to_owned();
                previous=changed.clone();
                if i==0{opening=changed.clone();}
            }
            let claims=read_report(revised,&final_order,&[(2*i,2*i+1),(2*i+1,2*i+2)],false,&mut seen,carried,b)?;
            if claims.missing!=0{failures+=1;}
            selected.add(&claims,&literal(revised));
            after.update(revised.as_bytes());emitted+=revised.len()as u64;
        }else if let Some(start)=changed_at.filter(|&start|i>start){
            // Same exact first revised section, effective opening,
            // previously emitted section and full draft as Studio. The
            // private labels never enter this request or its controls.
            let instruction=consequences::direction(plan,i-1,i-start-1,b)?;
            let live=[opening.len(),previous.len(),changed.len(),text.len(),instruction.len()]
                .into_iter().try_fold(0u64,|n,v|n.checked_add(v as u64).ok_or("E_LIMIT: affected section context"))?;
            let free=b.limits.memory_bytes.checked_sub(live.checked_mul(3).ok_or("E_LIMIT: affected passage scratch")?)
                .ok_or("E_RESOURCE_EXHAUSTED: complete consequence context")?;
            b.charge(live,0)?;
            let result=b.with_memory_cap(free,|b|render(json!({"mode":"revise-context","opening":opening,
                "previous":previous,"draft":text,"change":changed,"direction":instruction}),b))?;
            operations.update(operative::field(&result,"operationDigest")?.as_bytes());
            if result["complete"]!=true{unfinished+=1;}
            let actual=operative::field(&result,"text")?;
            if actual.len()as u64>allowance{return Err("E_RESOURCE_EXHAUSTED: carried Writing passage".into())}
            let sha=literal(actual);
            if result["literalSha256"]!=sha||result["revisedContextBytes"].as_u64().is_none_or(|n|n==0||n>changed.len()as u64){
                return Err("E_INTEGRITY: missing changed context or stale carried section".into())
            }
            if actual==text||!consequences::correct(truth,actual,start,i,true,b)?{failed_consequences+=1;}
            let closing=i+1==events.len();
            let edge=if closing{(0,2*i)}else{(2*i,2*i+2)};
            selected.add(&read_report(actual,&final_order,&[edge],closing,&mut seen,true,b)?,&sha);
            after.update(actual.as_bytes());emitted=emitted.checked_add(actual.len()as u64).ok_or("E_LIMIT: retained Writing bytes")?;
            previous=actual.to_owned();
        }else{
            let closing=i+1==events.len();
            let edge=if closing{(0,2*i)}else{(2*i,2*i+2)};
            selected.add(&read_report(text,&final_order,&[edge],closing,&mut seen,carried,b)?,&record.sha);
            after.update(text.as_bytes());emitted+=record.bytes as u64;
        }
        if emitted>max{return Err("E_LIMIT: complete retained document exceeds output allowance".into())}
    }
    // The pre-existing three-way relation assessment remains a separate
    // control, not a proxy for the delivered document or its chronology.
    let output=session.entailment_output(&q["relation"],&q["seed"],b,cancel.clone())?;
    let mut errors=entailment(&output["outputs"]["logits"],&q["target"])?;
    errors["sectionCount"]=json!(records.len());errors["incompleteFrontiers"]=json!(unfinished);
    errors["draftMissing"]=json!(original.missing as f64/original.count as f64);
    errors["finalMissing"]=json!(selected.missing as f64/(selected.count+usize::from(revision.is_some()))as f64);
    errors["insufficientProse"]=json!(original.short+selected.short+usize::from(original.prose.min(selected.prose)<1024));
    errors["repeatedFragments"]=json!(original.repetition().max(selected.repetition()));
    errors["contradictions"]=json!(original.violations+selected.violations);
    errors["missedConclusion"]=json!(original.closure+selected.closure);
    errors["failedRevision"]=json!(failures);errors["verifiedExport"]=json!(1);
    if let Some(start)=changed_at{
        let n=records.len()-start-1;
        errors["carriedSections"]=json!(n);
        errors["failedConsequences"]=json!(failed_consequences);
        errors["consequenceLoss"]=json!((failed_consequences as f64/(2.*n as f64)).min(1.));
    }
    let digest=operative::digest_metered("phone-controlled-report/1",&json!([format!("{:x}",before.finalize()),
        format!("{:x}",after.finalize()),format!("{:x}",operations.finalize()),output]),&mut |n|b.charge(n,0))?;
    let mut result=json!({"revision":session.source.revision(),"outputDigest":digest,"errors":errors,
        "scope":"literal ordered chronology with transitive closing and protected edits; not general literary acceptance",
        "canonicalWrite":false,"qualityAccepted":false});
    if carried{result["scope"]=json!("ordered report with protected, causally linked literal changes through conclusion; not open-ended judgement");}
    if q.get("visualKnowledge").is_some(){result["jointProducerSha256"]=q["producerSha256"].clone();}
    b.output(&result)?;Ok(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn explicit_closing_relation_is_required_and_inversions_count(){
        let c=AtomicBool::new(false);
        let mut b=Budget::new(Limits::default(),&c);
        let order=BTreeMap::from([("start".into(),0),("middle".into(),2),("end".into(),4)]);
        let list=read_report("Start Middle End",&order,&[(0,4)],true,&mut BTreeSet::new(),false,&mut b).unwrap();
        assert_eq!(list.closing_miss,1);
        let report=read_report("Start < End\nEnd < Start\nMissing < End",&order,&[(0,4)],true,&mut BTreeSet::new(),false,&mut b).unwrap();
        assert_eq!(report.closing_miss,0);
        assert_eq!(report.violations,2);
        let claims=read_report("mill = stopped | because flow = still",&order,&[],false,
            &mut BTreeSet::new(),true,&mut b).unwrap();
        assert_eq!(claims.prose,0);
        let mut fragments=BTreeSet::new();
        for fresh in [true,false]{
            let record=read_report("A unique phrase.",&order,&[],false,&mut fragments,false,&mut b).unwrap();
            assert_eq!(record.prose>0,fresh);
        }
    }
}
