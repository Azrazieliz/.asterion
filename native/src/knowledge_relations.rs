//! Recurrent associations in independent written observations. Antecedents
//! are unordered. Two cues may imply a third term only when their joint
//! conditional frequency exceeds either cue alone. These are associations,
//! never canonical facts, instructions or a license to assert identity.
use crate::{operative::Budget,Result};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use sha2::{Digest,Sha256};
fn terms(text:&str)->BTreeSet<String>{
    text.split(|c:char|!c.is_alphanumeric()).filter(|s|(2..=48).contains(&s.len()))
        .map(str::to_lowercase).filter(|s|s.len()<=48).collect()
}
pub(crate) fn discover(rows:&Value,brief:&str,b:&mut Budget<'_>)->Result<Value>{
    if rows.is_null(){return Ok(Value::Null)}
    let originals=rows.as_array().filter(|v|v.len()<=24).ok_or("E_TYPE: written originals")?;
    if originals.is_empty(){return Ok(Value::Null)}
    let mut roots=BTreeSet::new();let mut documents=BTreeSet::new();
    let mut postings=BTreeMap::<String,u32>::new();
    let mut hashes=Vec::new();
    for (i,row) in originals.iter().enumerate(){
        let text=row["text"].as_str().filter(|s|!s.trim().is_empty()&&s.len()<=8192).ok_or("E_TYPE: bounded written original")?;
        b.charge(text.len()as u64*128,0)?;
        let root=format!("{:x}",Sha256::digest(text.as_bytes()));
        let words=terms(text);
        if root!=row["sha256"]||!roots.insert(root.clone())||!documents.insert(words.clone()){
            return Err("E_EVIDENCE: repeated, equivalent or altered written observations".into())
        }
        hashes.push(root);
        for term in words{*postings.entry(term).or_default()|=1<<i;}
        if postings.len()>4096{return Err("E_LIMIT: written observation vocabulary".into())}
    }
    let focus=terms(brief);
    let mut vocabulary=postings.into_iter().filter(|(_,bits)|bits.count_ones()>=2&&(bits.count_ones()as usize)<originals.len()).collect::<Vec<_>>();
    vocabulary.sort_by_key(|(term,mask)|(!focus.contains(term),std::cmp::Reverse(mask.count_ones()),term.clone()));
    let omitted=vocabulary.len().saturating_sub(48);
    vocabulary.truncate(48);
    let mut candidates=Vec::new();
    let n=originals.len()as f64;
    let rate=|premise:u32,outcome:u32|((premise&outcome).count_ones()as f64+1.)/(premise.count_ones()as f64+2.);
    for (i,(_,a)) in vocabulary.iter().enumerate(){
        b.charge(vocabulary.len().pow(2)as u64*100,0)?;
        for (j,(_,z)) in vocabulary.iter().enumerate().skip(i){
            let joint=*a & *z;
            if joint.count_ones()<2{continue}
            for (k,(_,target)) in vocabulary.iter().enumerate(){
                if k==i||k==j{continue}
                let support=joint & *target;
                if support.count_ones()<2{continue}
                let baseline=if i==j{(target.count_ones()as f64+1.)/(n+2.)}else{rate(*a,*target).max(rate(*z,*target))};
                let lift=rate(joint,*target)-baseline;
                if lift>0.{candidates.push((lift,i,j,k,support,joint & !*target));}
            }
        }
    }
    candidates.sort_by(|a,z|z.0.total_cmp(&a.0).then_with(||z.4.count_ones().cmp(&a.4.count_ones())));
    let count=candidates.len();
    let mut rules=Vec::new();
    let mut seen=BTreeSet::new();
    for (lift,i,j,k,support,exceptions) in candidates{
        if !seen.insert((k,i!=j)){continue}
        let mut cues=vec![&vocabulary[i].0];
        if i!=j{cues.push(&vocabulary[j].0);}
        rules.push(json!({"when":cues,"associate":vocabulary[k].0,"conditionalGain":lift,
            "supportMask":support,"exceptionMask":exceptions,"recurrent":support.count_ones(),"exceptions":exceptions.count_ones()}));
        if rules.len()==32{break}
    }
    Ok(json!({"schema":"asterion.observed-associations/1","originals":hashes,"rules":rules,
        "searched":count,"omittedTerms":omitted,"canonical":false,"causality":"unknown"}))
}

pub(crate) struct Guidance{
    targets:Vec<String>,
    pins:Vec<Value>,
}
impl Guidance{
    pub(crate) fn bind(input:&Value,brief:&str)->Result<Self>{
        let mut targets=BTreeSet::new();let mut pins=Vec::new();
        if input.is_null(){return Ok(Self{targets:vec![],pins})}
        let rows=input.as_array().filter(|r|r.len()<=3).ok_or("E_TYPE: writing Knowledge roster")?;
        let words=terms(brief);
        let mut roles=BTreeSet::new();
        for row in rows{
            let graph=&row["relations"];
            let role=row["profile"].as_str().ok_or("E_TYPE: writing Knowledge role")?;
            if !matches!(role,"K02"|"K03"|"K01")||!roles.insert(role)||
                graph["schema"]!="asterion.observed-associations/1"||graph["canonical"]!=false{
                return Err("E_CONFLICT: incompatible narrative mechanism".into())
            }
            let rules=graph["rules"].as_array().filter(|a|!a.is_empty()&&a.len()<=32).ok_or("E_INCOMPLETE: no supported associations")?;
            for rule in rules{
                let cues=rule["when"].as_array().filter(|a|(1..=2).contains(&a.len())).ok_or("E_TYPE: cue arity")?;
                let term=rule["associate"].as_str().filter(|t|!t.is_empty()&&t.len()<=48).ok_or("E_TYPE: observed term")?;
                if cues.iter().all(|cue|cue.as_str().is_some_and(|s|words.contains(s)))&&
                    rule["recurrent"].as_u64().unwrap_or(0)>rule["exceptions"].as_u64().unwrap_or(u64::MAX)&&!words.contains(term){
                    targets.insert(term.to_owned());
                }
            }
            pins.push(json!({"namespace":row["namespace"],"revision":row["revision"],"sha256":row["sha256"],"profile":role}));
        }
        Ok(Self{targets:targets.into_iter().collect(),pins})
    }
    pub(crate) fn active(&self)->bool{!self.targets.is_empty()}
    // Reserve at most the structural-progress lane. All other beams and
    // final likelihoods remain the decoder's. No new tokens are injected.
    pub(crate) fn remaining(&self,raw:&[u8])->usize{
        let Some(colon)=raw.iter().position(|&x|x==b':')else{return 49};
        let suffix=raw[colon+1..].rsplit(|x|x.is_ascii()&&!x.is_ascii_alphanumeric()).next().unwrap_or_default();
        if suffix.is_empty(){return 49}
        self.targets.iter().filter(|t|t.as_bytes().get(..suffix.len()).is_some_and(|v|v.eq_ignore_ascii_case(suffix)))
            .map(|t|t.len()-suffix.len()).min().unwrap_or(49)
    }
    pub(crate) fn annotate(&self,results:&mut [Value]){
        if self.pins.is_empty(){return}
        for row in results{
            let words=terms(row["value"]["text"].as_str().unwrap_or_default());
            let used=self.targets.iter().filter(|t|words.contains(t.as_str())).collect::<Vec<_>>();
            row["knowledge"]=json!({"sources":self.pins,"matched":used,"activated":self.targets,"canonicalClaim":false});
        }
    }
}
