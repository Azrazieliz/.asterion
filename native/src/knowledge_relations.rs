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
    let geometry=spatial(originals,b)?;
    let semantic=crate::native_program::semantic_memory::from_written_originals(originals,b)?;
    Ok(json!({"geometry":geometry,"schema":"asterion.observed-associations/1","originals":hashes,"rules":rules,
        "semanticMemory":semantic["memory"],"semanticReasoning":semantic,
        "searched":count,"omittedTerms":omitted,"canonical":false,"causality":"unknown"}))
}

pub(crate) struct Guidance{
    targets:Vec<String>,
    requirements:Vec<u128>,
    pins:Vec<Value>,
    paths:Vec<Value>,
    withheld:Vec<String>,
}
struct Link{
    cues:Vec<String>,
    target:String,
    role:String,
    ambiguous:bool,
    sources:BTreeSet<String>,
    support:u32,
    exceptions:u32,
}
impl Guidance{
    pub(crate) fn bind(input:&Value,brief:&str)->Result<Self>{
        let mut pins=Vec::new();
        if input.is_null(){return Ok(Self{targets:vec![],requirements:vec![],pins,paths:vec![],withheld:vec![]})}
        let rows=input.as_array().filter(|r|r.len()<=6).ok_or("E_TYPE: writing Knowledge roster")?;
        let words=terms(brief);
        let mut roles=BTreeSet::new();
        let mut links=Vec::new();
        for row in rows{
            let graph=&row["relations"];
            let role=row["profile"].as_str().ok_or("E_TYPE: writing Knowledge role")?;
            if !matches!(role,"K02"|"K03"|"K01"|"K04"|"K05"|"K06")||!roles.insert(role)||
                graph["schema"]!="asterion.observed-associations/1"||graph["canonical"]!=false{
                return Err("E_CONFLICT: incompatible narrative mechanism".into())
            }
            if graph["semanticOnly"]==true{
                if graph["semanticMemory"]["schema"]!="asterion.semantic-memory/1"||graph["rules"]!=json!([])||
                    graph["grounding"]["schema"]!="asterion.study-grounding/1"{
                    return Err("E_INTEGRITY: measured semantic source".into())
                }
                pins.push(json!({"namespace":row["namespace"],"revision":row["revision"],"sha256":row["sha256"],"profile":role}));
                continue
            }
            // Only the three existing lexical roles may consume bitset slots.
            if !matches!(role,"K01"|"K02"|"K03"){return Err("E_TYPE: unsupported lexical role".into())}
            let originals=graph["originals"].as_array().filter(|v|(3..=24).contains(&v.len())).ok_or("E_EVIDENCE: writing sources")?;
            let mut ids=BTreeSet::new();
            for id in originals{
                let id=id.as_str().filter(|s|s.len()==64&&s.bytes().all(|v|v.is_ascii_hexdigit())).ok_or("E_EVIDENCE: document digest")?;
                if !ids.insert(id){return Err("E_EVIDENCE: duplicate document".into())}
            }
            let semantic=graph["semanticMemory"]["schema"]=="asterion.semantic-memory/1"&&
                graph["semanticMemory"]["signatures"].as_object().is_some_and(|s|!s.is_empty());
            let rules=graph["rules"].as_array().filter(|a|a.len()<=32&&(!a.is_empty()||semantic)).ok_or("E_INCOMPLETE: no supported associations or retained semantic vocabulary")?;
            for rule in rules{
                let cues=rule["when"].as_array().filter(|a|(1..=2).contains(&a.len())).ok_or("E_TYPE: cue arity")?;
                let term=rule["associate"].as_str().filter(|t|!t.is_empty()&&t.len()<=48).ok_or("E_TYPE: observed term")?;
                let cues=cues.iter().map(|s|s.as_str().filter(|w|!w.is_empty()&&w.len()<=48&&*w!=term)
                    .map(str::to_owned).ok_or("E_TYPE: writing cue")).collect::<std::result::Result<Vec<_>,_>>()?;
                let mask=|k:&str|rule[k].as_u64().filter(|&v|v<(1u64<<originals.len())).ok_or("E_EVIDENCE: observation mask");
                let positive=mask("supportMask")?;let negative=mask("exceptionMask")?;
                let support=positive.count_ones();let exceptions=negative.count_ones();
                if positive&negative!=0||support<2||rule["recurrent"]!=support||rule["exceptions"]!=exceptions{
                    return Err("E_EVIDENCE: contradictory association counts".into())
                }
                let sources=originals.iter().enumerate().filter(|(i,_)|(positive|negative)&(1u64<<*i)!=0)
                    .map(|(_,v)|v.as_str().unwrap_or_default().to_owned()).collect();
                links.push(Link{cues,target:term.to_owned(),role:role.to_owned(),ambiguous:support<=exceptions,sources,support,exceptions});
            }
            pins.push(json!({"namespace":row["namespace"],"revision":row["revision"],"sha256":row["sha256"],"profile":role}));
        }
        // Only bridge distinct roles with disjoint original evidence. Never
        // close cycles by feeding a derived term back into the same file.
        // Each layer reads the preceding layer, independent of input order.
        links.sort_by_key(|l|(l.exceptions,std::cmp::Reverse(l.support),l.role.clone(),l.target.clone(),l.cues.clone()));
        let mut paths=Vec::new();
        let mut withheld=BTreeSet::new();
        let mut reached=BTreeMap::<String,(BTreeSet<String>,BTreeSet<String>)>::new();
        for step in 1..=roles.len(){
            let mut next=BTreeMap::new();
            for link in &links{
                if words.contains(&link.target)||reached.contains_key(&link.target)||next.contains_key(&link.target){continue}
                let mut used=BTreeSet::new();let mut sources=BTreeSet::new();
                let mut valid=true;
                for cue in &link.cues{
                    if words.contains(cue){continue}
                    let Some((r,s))=reached.get(cue)else{valid=false;break};
                    used.extend(r.iter().cloned());sources.extend(s.iter().cloned());
                }
                if !valid||used.contains(&link.role)||!sources.is_disjoint(&link.sources){continue}
                if link.ambiguous||links.iter().any(|other|other.target==link.target&&other.cues==link.cues&&other.ambiguous){
                    withheld.insert(link.target.clone());continue
                }
                used.insert(link.role.clone());sources.extend(link.sources.iter().cloned());
                paths.push(json!({"depth":step,"profile":link.role,"when":link.cues,"associate":link.target,
                    "support":link.support,"exceptions":link.exceptions}));
                next.insert(link.target.clone(),(used,sources));
            }
            if next.is_empty(){break}
            reached.extend(next);
        }
        withheld.retain(|term|!reached.contains_key(term));
        // Each earlier dependency occupies one bit. Three rosters with
        // 32 rules each fit without a per-beam graph or term allocation.
        let targets=reached.into_keys().collect::<Vec<_>>();
        let mut requirements=vec![0u128;targets.len()];
        for path in &paths{
            let target=path["associate"].as_str().ok_or("E_TYPE: association target")?;
            let k=targets.binary_search_by(|s|s.as_str().cmp(target)).map_err(|_|"E_TYPE: unreachable term")?;
            for cue in path["when"].as_array().ok_or("E_TYPE: association cue")?{
                let cue=cue.as_str().ok_or("E_TYPE: cue")?;
                if let Ok(i)=targets.binary_search_by(|s|s.as_str().cmp(cue)){
                    requirements[k]|=(1u128<<i)|requirements[i];
                }
            }
        }
        Ok(Self{targets,requirements,pins,paths,withheld:withheld.into_iter().collect()})
    }
    pub(crate) fn active(&self)->bool{!self.targets.is_empty()}
    // Reserve at most the structural-progress lane. All other beams and
    // final likelihoods remain the decoder's. No new tokens are injected.
    pub(crate) fn frontier(&self,raw:&[u8])->(u128,usize){
        let Some(colon)=raw.iter().position(|&x|x==b':')else{return (0,0)};
        let body=&raw[colon+1..];
        // An unfinished word or UTF-8 scalar cannot unlock its dependents.
        let end=body.iter().rposition(|x|x.is_ascii()&&!x.is_ascii_alphanumeric()).map_or(0,|i|i+1);
        let mut present=0u128;
        if let Ok(text)=std::str::from_utf8(&body[..end]){
            for term in text.split(|c:char|!c.is_alphanumeric()).filter(|v|(2..=48).contains(&v.len())){
                if let Ok(i)=self.targets.binary_search(&term.to_lowercase()){present|=1u128<<i;}
            }
        }
        let mut eligible=0u128;
        for (i,&needed) in self.requirements.iter().enumerate(){
            if needed & !present==0&&present&(1u128<<i)==0{eligible|=1u128<<i;}
        }
        (eligible,present.count_ones()as usize)
    }
    pub(crate) fn remaining(&self,raw:&[u8],frontier:(u128,usize))->usize{
        let Some(colon)=raw.iter().position(|&x|x==b':')else{return 49};
        let suffix=raw[colon+1..].rsplit(|x|x.is_ascii()&&!x.is_ascii_alphanumeric()).next().unwrap_or_default();
        let base=(self.targets.len()-frontier.1)*50;
        if suffix.is_empty(){return base+49}
        base+self.targets.iter().enumerate().filter(|(i,t)|frontier.0&(1u128<<*i)!=0&&
            t.as_bytes().get(..suffix.len()).is_some_and(|v|v.eq_ignore_ascii_case(suffix)))
            .map(|(_,t)|t.len()-suffix.len()).min().unwrap_or(49)
    }
    pub(crate) fn annotate(&self,results:&mut [Value]){
        if self.pins.is_empty(){return}
        for row in results{
            let words=terms(row["value"]["text"].as_str().unwrap_or_default());
            let used=self.targets.iter().filter(|t|words.contains(t.as_str())).collect::<Vec<_>>();
            let missing=self.paths.iter().filter(|path|{
                let present=|s:&Value|s.as_str().is_some_and(|v|words.contains(v));
                present(&path["associate"])&&path["when"].as_array().is_some_and(|cues|cues.iter().any(|cue|
                    cue.as_str().is_some_and(|s|self.targets.iter().any(|t|t==s))&&!present(cue)))
            }).collect::<Vec<_>>();
            row["knowledge"]=json!({"missingBridges":missing,"sources":self.pins,"matched":used,"activated":self.targets,"paths":self.paths,"withheld":self.withheld,"canonicalClaim":false});
        }
    }
}

// Written observations may also carry a typed, falsifiable picture of a
// scene. Infer conditional constraints only where all endpoints co-occur.
// Missing endpoints are unknown, not negative observations.
fn spatial(originals:&[Value],b:&mut Budget<'_>)->Result<Value>{
    type Edge=(String,String,String);
    let mut present=BTreeMap::<String,u32>::new();
    let mut observations=BTreeMap::<Edge,u32>::new();
    for (i,row) in originals.iter().enumerate(){
        let text=row["text"].as_str().ok_or("E_TYPE: written observation")?;
        for line in text.lines().map(str::trim).filter_map(|s|s.strip_prefix("@scene ")){
            b.charge(16384,0)?;
            let fields=line.split_whitespace().collect::<Vec<_>>();
            if fields.len()!=3||!matches!(fields[1],"above"|"left"|"touch"|"inside"|"larger"|"focus")||
                fields[0]==fields[2]||[fields[0],fields[2]].iter().any(|w|w.len()>32||
                    !w.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'_'|b'-'))){
                return Err("E_TYPE: expected @scene part relation other".into())
            }
            let (mut a,mut z)=(fields[0],fields[2]);
            if fields[1]=="touch"&&a>z{std::mem::swap(&mut a,&mut z);}
            *present.entry(a.to_owned()).or_default()|=1<<i;
            *present.entry(z.to_owned()).or_default()|=1<<i;
            *observations.entry((a.into(),fields[1].into(),z.into())).or_default()|=1<<i;
            if observations.len()>128{return Err("E_LIMIT: spatial observation graph".into())}
        }
    }
    let mut constraints=Vec::new();let mut unresolved=Vec::new();
    for ((a,op,z),&mask) in &observations{
        let joint=present[a]&present[z];
        let reverse=if op=="touch"{0}else{*observations.get(&(z.clone(),op.clone(),a.clone())).unwrap_or(&0)};
        let rule=json!({"terms":[a,op,z],"support":mask,"opposing":reverse,"unconfirmed":joint & !mask});
        if mask.count_ones()>=3&&reverse==0&&mask.count_ones()*4>=joint.count_ones()*3{
            constraints.push(rule);
        }else{unresolved.push(rule);}
    }
    Ok(json!({"active":constraints,"unresolved":unresolved,"canonical":false}))
}
