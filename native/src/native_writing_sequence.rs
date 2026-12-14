//! One signed Writing operation per ordered section. This path is used by
//! ordinary Studio and by private observation. It never consumes an answer
//! key, semantic judgement or observation. It cannot write a document.
use super::*;
use sha2::{Digest as _,Sha256};

fn text<'a>(q:&'a Value,key:&str)->Result<&'a str>{
    operative::field(q,key).and_then(|s|if s.trim().is_empty(){Err("E_TYPE: nonempty writing instruction".into())}else{Ok(s)})
}
fn excerpt(s:&str,n:usize,opening:bool)->&str{
    if n>=s.len(){return s}
    if opening{
        let mut k=n;
        while k>0&&!s.is_char_boundary(k){k-=1;}
        &s[..k]
    }else{
        let mut k=s.len()-n;
        while k<s.len()&&!s.is_char_boundary(k){k+=1;}
        &s[k..]
    }
}
impl NativeSession{
    // Keep the complete owner's brief, directions, and replacement target.
    // Only the two explicitly identified continuity excerpts may contract.
    fn writing_capture(&self,q:&Value,b:&mut Budget<'_>)->Result<(String,[usize;2])>{
        let brief=text(q,"brief")?;
        let mode=text(q,"mode")?;
        let bound=self.probe_input_slots("produce/document","tokens",b)?;
        let fit=|s:&str,b:&mut Budget<'_>|->Result<bool>{
            // Exactly the serialized captured_context read by owned_decode
            // for this signed sequence.decode graph (not textOnly).
            match self.probe_text("produce/document",&serde_json::to_string(s)?,bound,true,b){
                Ok(_)=>Ok(true),
                Err(e) if e.to_string().starts_with("E_BUDGET: actual native token sequence exceeds")=>Ok(false),
                Err(e)=>Err(e)
            }
        };
        if mode=="open"{
            if !fit(brief,b)?{return Err("E_CAPACITY: brief exceeds the signed Writing context".into())}
            return Ok((brief.to_owned(),[0,0]))
        }
        let direction=text(q,"direction")?;
        if mode=="revise"{
            let draft=text(q,"draft")?;
            let captured=format!("{brief}\nRevise: {direction}\nSection:\n{draft}");
            if !fit(&captured,b)?{return Err("E_CAPACITY: complete section and revision direction do not fit".into())}
            return Ok((captured,[0,0]))
        }
        if mode!="continue"{return Err("E_TYPE: unsupported Writing section action".into())}
        let opening=text(q,"opening")?;
        let previous=text(q,"previous")?;
        let mut keep=opening.len().max(previous.len());
        while keep!=0{
            b.charge((opening.len()+previous.len()+brief.len()+direction.len())as u64,0)?;
            let start=excerpt(opening,keep,true);
            let end=excerpt(previous,keep,false);
            if start.trim().is_empty()||end.trim().is_empty(){break}
            let capture=if opening==previous&&start==end{
                format!("{brief}\nPrevious:\n{end}\nContinue: {direction}")
            }else{format!("{brief}\nOpening:\n{start}\nLast:\n{end}\nContinue: {direction}")};
            if fit(&capture,b)?{return Ok((capture,[start.len(),end.len()]))}
            keep/=2;
        }
        Err("E_CAPACITY: no room for both continuity excerpts and the full new direction".into())
    }

    pub(crate) fn writing_section(&self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let manifest=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!manifest.dependencies.is_empty()||
            manifest.profile!=Some(Profile::Executable(7))||!manifest.exports.contains_key("produce/document"){
            return Err("E_PERMISSION: current self-contained Writing edition required".into())
        }
        let bytes=crate::native_program::value_bytes(q,b.limits.memory_bytes,0)?;
        let reserve=bytes.checked_mul(5).and_then(|v|v.checked_add(65536)).ok_or("E_LIMIT: writing request")?;
        let free=b.limits.memory_bytes.checked_sub(reserve).ok_or("E_RESOURCE_EXHAUSTED: Writing context")?;
        let _held=self.reserve_external(reserve)?;
        b.with_memory_cap(free,|b|{
            let (capture,carry)=self.writing_capture(q,b)?;
            let input_digest=format!("{:x}",Sha256::digest(capture.as_bytes()));
            let mut inputs=json!({"captured_context":capture});
            if let Some(rules)=q.get("knowledge"){
                if !rules.as_array().ok_or("E_TYPE: Writing relations")?.is_empty(){inputs["visualKnowledge"]=rules.clone();}
            }
            let mut request=json!({"operation":"produce/document","seed":vec![0u8;32]});
            request["inputs"]=inputs;
            let observed=self.invoke_metered(&request,b,cancel.clone())?;
            if observed["namespace"]!=self.source.namespace()||observed["revision"]!=self.source.revision(){
                return Err("E_STALE: Writing changed during generation".into())
            }
            self.check_output_retention(&observed["dependencies"],"local",&cancel)?;
            let result=&observed["result"];
            let first=result["values"].as_array().and_then(|a|a.first()).ok_or("E_INCOMPLETE: no finished Writing literal")?;
            let literal=text(&first["value"],"text")?;
            b.charge(literal.len()as u64*16,0)?;
            let digest=operative::digest_metered("production-probe",result,&mut |n|b.charge(n,0))?;
            let answer=json!({"schema":"asterion.writing-section/1","revision":self.source.revision(),
                "namespace":self.source.namespace(),"operationDigest":digest,"capturedSha256":input_digest,
                "carryBytes":carry,"literalSha256":format!("{:x}",Sha256::digest(literal.as_bytes())),
                "text":literal,"complete":result["complete"]==true,"qualityAccepted":false,"canonicalWrite":false});
            b.output(&answer)?;
            Ok(answer)
        })
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn continuity_never_splits_unicode(){
        assert_eq!(excerpt("là",2,true),"l");
        assert_eq!(excerpt("là",2,false),"à");
        assert_eq!(excerpt("abc",5,true),"abc");
    }
}
