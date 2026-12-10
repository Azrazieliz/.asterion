//! Separate text- and evidence-level observations; no creative model is used
//! to score its own output or to supply the frozen expected content.
use super::{count,list,measured,Measurement};
use crate::{operative::{self,Budget},Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};

fn extent(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: exact text scalar index")?)?)}
fn scalars(value:&Value,maximum:usize,b:&mut Budget<'_>)->Result<Vec<char>>{
    let text=value.as_str().ok_or("E_TYPE: independently decoded literal document")?;
    let mut chars=Vec::new();
    for ch in text.chars(){b.charge(ch.len_utf8() as u64+1,0)?;
        if chars.len()>=maximum{return Err("E_LIMIT: independent literal document scalar extent".into());}
        chars.push(ch);
    }
    Ok(chars)
}

fn find_ordered(hay:&[char],pat:&[char],b:&mut Budget<'_>)->Result<Option<usize>>{
    if pat.is_empty(){return Ok(Some(0));}
    let mut prefix=vec![0usize;pat.len()];let mut matched=0;
    for i in 1..pat.len(){
        b.charge(2,0)?;
        while matched>0&&pat[i]!=pat[matched]{b.charge(1,0)?;matched=prefix[matched-1];}
        if pat[i]==pat[matched]{matched+=1;}prefix[i]=matched;
    }
    matched=0;
    for (i,&ch) in hay.iter().enumerate(){
        b.charge(2,0)?;
        while matched>0&&ch!=pat[matched]{b.charge(1,0)?;matched=prefix[matched-1];}
        if ch==pat[matched]{matched+=1;if matched==pat.len(){return Ok(Some(i+1));}}
    }
    Ok(None)
}

pub(super) fn selected_text(actual:&Value,truth:&Value,spec:&Value,b:&mut Budget<'_>)->Result<Option<Measurement>>{
    let maximum=count(&spec["maximumElements"])?;
    let expected=scalars(&truth["originalText"],maximum,b)?;
    let output=scalars(actual,maximum,b)?;
    let edits=list(&truth["editableSpans"])?;
    if edits.is_empty()||edits.len()>count(&spec["maximumChecks"])?{return Err("E_SCOPE: independently fixed nonempty editable ranges".into());}
    let mut islands=Vec::with_capacity(edits.len()+1);let mut cursor=0;let mut previous=None;
    for span in edits{
        b.charge(4,0)?;
        let a=extent(&span["start"])?;let z=extent(&span["end"])?;
        if a<cursor||z<a||z>expected.len()||previous==Some(a){return Err("E_SCOPE: ordered disjoint exact editable Unicode scalars".into());}
        islands.push(&expected[cursor..a]);cursor=z;previous=Some(a);
    }
    islands.push(&expected[cursor..]);
    let protected=islands.iter().map(|text|text.len()).sum::<usize>();
    if protected==0{return Ok(None);}
    let first=islands[0];let last=*islands.last().ok_or("E_INTERNAL: protected document edges")?;
    b.charge(u64::try_from(first.len())?.saturating_add(u64::try_from(last.len())?),0)?;
    if first.len().saturating_add(last.len())>output.len()||!output.starts_with(first)||!output.ends_with(last){
        return measured(1.,protected,json!({"protectedScalars":protected,"protectedEdgeChanged":true,"sameOrderedUnselectedText":false}));
    }
    let mut from=first.len();let until=output.len()-last.len();
    for (index,island) in islands[1..islands.len()-1].iter().enumerate(){
        let Some(end)=find_ordered(&output[from..until],island,b)?else{
            return measured(1.,protected,json!({"protectedScalars":protected,"missingStableIsland":index+1,"sameOrderedUnselectedText":false}));};
        from+=end;
    }
    measured(0.,protected,json!({"protectedScalars":protected,"sameOrderedUnselectedText":true,
        "derivation":"independent-literal-alignment-with-fixed-outside-edges","producerEditMapUsed":false}))
}

fn normalized(value:&Value,commitment:&Value,speaker:&Value,workspace:u64,retained:&mut u64,b:&mut Budget<'_>)->Result<Vec<u8>>{
    // Use the instrument's admitted workspace, not a stale 4 KiB
    // serialized-size approximation for a live nested JSON object.
    // Charge the actual tree before cloning, include canonical
    // normalization/escaping and sort scratch, and retain each result.
    let available=workspace.checked_sub(*retained).ok_or("E_RESOURCE_EXHAUSTED: independent semantic commitment storage")?;
    let mut bytes=0u64;
    for field in [value,commitment,speaker]{
        bytes=bytes.checked_add(crate::native_program::value_bytes(field,available,0)?)
            .ok_or("E_LIMIT: independent semantic commitment extent")?;
    }
    let scratch=bytes.checked_mul(16).and_then(|n|n.checked_add(8192)).ok_or("E_LIMIT: independent semantic commitment scratch")?;
    if scratch>available{return Err("E_RESOURCE_EXHAUSTED: independent semantic commitment scratch".into());}
    b.charge(bytes,0)?;
    let mut claim=value.as_object().ok_or("E_TYPE: actual independent typed semantic commitment")?.clone();
    claim.remove("reference");
    let clock=match claim.get("time"){Some(time) if !time.is_null()=>json!(crate::native_program::observation_rational(time,b)?),_=>Value::Null};
    claim.insert("time".into(),clock);
    if let Some(participants)=claim.get_mut("participants"){
        let mut rows=list(participants)?.iter().map(|v|v.as_str().ok_or("E_TYPE: actual independent participant")).collect::<std::result::Result<Vec<_>,_>>()?;
        b.charge(rows.iter().map(|v|v.len()as u64).sum::<u64>().saturating_mul(rows.len()as u64+1),0)?;
        rows.sort_unstable();rows.dedup();*participants=json!(rows);
    }
    let normalized=operative::canonical(&json!({"claim":claim,"commitment":commitment,"speaker":speaker}))?;
    let extent=u64::try_from(normalized.capacity())?.checked_add(256).ok_or("E_LIMIT: independent normalized commitment storage")?;
    *retained=retained.checked_add(extent).filter(|n|*n<=workspace)
        .ok_or("E_RESOURCE_EXHAUSTED: independent semantic commitment storage")?;
    Ok(normalized)
}

pub(super) fn commitments(actual:&Value,truth:&Value,spec:&Value,b:&mut Budget<'_>)->Result<Option<Measurement>>{
    let namespace=operative::field(spec,"semanticObserverNamespace")?;
    let revision=operative::field(spec,"semanticObserverRevision")?;
    let mechanism=operative::field(spec,"semanticObserverMechanism")?;
    let observer=&actual["observer"];
    let producer=operative::field(truth,"producerNamespace")?;
    if namespace==producer||observer["namespace"]!=namespace||observer["revision"]!=revision||observer["mechanism"]!=mechanism||
        observer["receipt"].as_str().is_none_or(str::is_empty){
        return Err("E_EVIDENCE: exact separate pinned semantic observer".into());
    }
    let text=operative::field(actual,"text")?;
    let maximum=count(&spec["maximumElements"])?;
    b.charge(text.len() as u64,0)?;
    if text.chars().count()>maximum{return Err("E_LIMIT: actual independent semantic text extent".into());}
    let sha=format!("{:x}",Sha256::digest(text.as_bytes()));
    let result=&observer["result"];
    if result["literalSha256"]!=sha{return Err("E_EVIDENCE: semantic observer did not read the literal decoded export".into());}
    if result["status"]!="one-supported-reading"||result["interpretation"]["complete"]!=true{return Ok(None);}
    let required=list(&truth["requiredCommitments"])?;
    let forbidden=list(&truth["forbiddenCommitments"])?;
    let rules=count(&spec["maximumChecks"])?;
    let size=required.len().checked_add(forbidden.len()).ok_or("E_LIMIT: semantic truth count")?;
    if size==0||size>rules{return Err("E_SCOPE: nonempty frozen semantic truth and exclusion set".into());}
    let workspace=super::workspace(spec)?;
    let mut retained=u64::try_from(rules)?.checked_mul(64).ok_or("E_LIMIT: independent semantic roster")?;
    let mut expected=Vec::new();expected.try_reserve_exact(required.len())?;
    for item in required{expected.push(normalized(&item["claim"],&item["commitment"],&item["speaker"],workspace,&mut retained,b)?);}
    let mut excluded=Vec::new();excluded.try_reserve_exact(forbidden.len())?;
    for item in forbidden{excluded.push(normalized(&item["claim"],&item["commitment"],&item["speaker"],workspace,&mut retained,b)?);}
    let mut covered=0usize;let mut worst=0usize;
    let mut misses=Vec::new();
    for entry in list(&result["interpretation"]["readings"])?{
        b.branch()?;
        if entry["supportedInterpretation"]!=true||entry["check"]["compatible"]!=true||entry["check"]["completeLiteralCoverage"]!=true{return Ok(None);}
        if covered>=rules{return Err("E_LIMIT: maximum independent readings".into());}
        let mut observed=std::collections::BTreeSet::new();let mut occurrences=0usize;
        let mut reading_retained=retained;
        for clause in list(&entry["reading"]["clauses"])?{
            for claim in list(&clause["claims"])?{
                b.charge(4,0)?;
                occurrences+=1;if occurrences>rules{return Err("E_LIMIT: independent observed semantic scope".into());}
                observed.insert(normalized(claim,&clause["commitment"],&clause["speaker"],workspace,&mut reading_retained,b)?);
            }
        }
        let mut failed=0usize;
        for known in &expected{b.charge(known.len() as u64,0)?;if !observed.contains(known){failed+=1;}}
        for known in &excluded{b.charge(known.len() as u64,0)?;if observed.contains(known){failed+=1;}}
        worst=worst.max(failed);covered+=1;misses.push(failed);
        if covered>rules{return Err("E_LIMIT: maximum independent readings".into());}
    }
    if covered==0{return Ok(None);}
    measured(worst as f64/size as f64,size,json!({"literalSha256":sha,"failedByReading":misses,
        "separateObserver":true,"canonicalTruthWritten":false,"literaryAcceptance":false}))
}
