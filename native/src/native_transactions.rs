//! Concrete immutable-package admission for the existing host's local or
//! multi-store transaction journals. The journal stores only publication
//! vectors/decisions; it is not a library knowledge or execution service.
use crate::{native_session::{projection,verify_statement},native_construct,
    neutral::{ChunkRead,cbor,identity::{Digest,NamespaceId,SemanticId,TrustedKeys},container::{Reader,ReadLimits},merkle::MerkleMap},
    operative::{self,Budget,Limits,transactions::{Admission,HeadVector,ReadGuard,Proposal,DecisionReceipt,Journal}},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},path::PathBuf,str::FromStr,sync::atomic::AtomicBool};

pub struct PackageAdmission {
    pub files:BTreeMap<String,PathBuf>,pub trust:TrustedKeys,
    pub coordinators:BTreeSet<String>,pub independent_evaluators:BTreeSet<String>,
    pub participant:String,
}
pub fn publish_local(journal:&Journal,participant:&str,parent:HeadVector,namespace:&str,revision:&str,
    files:BTreeMap<String,PathBuf>,trust:TrustedKeys,key:&ed25519_dalek::SigningKey,
    writes:BTreeSet<String>,cancel:&AtomicBool)->Result<HeadVector>{
    use ed25519_dalek::Signer;
    if writes.is_empty(){return Err("E_TYPE: empty canonical publication".into());}
    let admission=PackageAdmission{files,trust,participant:participant.into(),coordinators:BTreeSet::from([namespace.into()]),independent_evaluators:BTreeSet::new()};
    let source=admission.reader(namespace,revision)?;
    let mut reads=Vec::new();
    for(name,old)in &parent.heads{
        if admission.files.contains_key(name){
            let reader=admission.reader(name,old)?;
            reads.push(ReadGuard{namespace:name.clone(),revision:old.clone(),records:BTreeMap::new(),
                ranges:reader.manifest().manifest.semantic_roots.iter().map(|(table,root)|(table.clone(),root.to_string())).collect(),constraints:BTreeSet::new()});
        }
    }
    let id=operative::digest("local-publication",&json!({"participant":participant,"parent":parent,"namespace":namespace,"revision":revision}))?;
    let mut proposal=Proposal{id:id.clone(),parent,heads:BTreeMap::from([(namespace.into(),revision.into())]),reads,
        writes:BTreeMap::from([(namespace.into(),writes)]),obligations:Vec::new(),witnesses:BTreeSet::new(),authority:Value::Null,
        retention_roots:source.manifest().manifest.required_roots(true).into_iter().map(|root|root.to_string()).collect(),coordinator:Some(namespace.into())};
    let sign=|domain:&str,body:&Value|->Result<Value>{
        let digest=operative::digest(domain,body)?;let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
        Ok(json!({"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(digest.as_bytes()).to_bytes())}))
    };
    let mut body=serde_json::to_value(&proposal)?;body.as_object_mut().ok_or("E_TYPE: proposal")?.remove("authority");
    proposal.authority=json!({"grants":[{"namespace":namespace,"proof":sign("transaction-proposal",&body)?}]});
    let mut budget=Budget::new(Limits::default(),cancel);
    let proposal_digest=journal.prepare(&proposal,&admission,&mut budget)?;
    let votes=BTreeMap::from([(participant.to_owned(),proposal_digest.clone())]);
    let common=json!({"transaction":id,"decision":"commit","proposals":votes,"votes":votes});
    journal.record_coordinator(&id,&json!({"coordinator":namespace,"body":common,"proof":sign("coordinator-decision",&common)?}))?;
    let mut receipt=DecisionReceipt{transaction:id,proposal_digest:proposal_digest.clone(),coordinator:namespace.into(),
        decision:crate::operative::transactions::Decision::Commit,participants:BTreeMap::from([(participant.into(),proposal_digest)]),signature:Value::Null};
    let mut body=serde_json::to_value(&receipt)?;body.as_object_mut().ok_or("E_TYPE: decision")?.remove("signature");
    receipt.signature=sign("transaction-decision",&body)?;
    journal.decide(&receipt,&admission)
}
impl PackageAdmission{
    fn reader(&self,namespace:&str,revision:&str)->Result<Reader>{
        let reader=Reader::open_revision(self.files.get(namespace).ok_or("E_UNAVAILABLE: transaction participant file")?,ReadLimits::default(),Digest::from_str(revision)?,|m|self.trust.authorize(m))?;
        if reader.manifest().manifest.namespace.to_string()!=namespace{return Err("E_AUTHORITY: participant namespace".into());}Ok(reader)
    }
    fn signed_chunk(&self,id:&str)->Result<Value>{
        let digest=Digest::from_str(id)?;
        for path in self.files.values(){
            let reader=Reader::open(path,ReadLimits::default(),|m|self.trust.authorize(m))?;
            if let Ok(chunk)=reader.get(digest){
                let record=projection(&cbor::decode(&chunk.bytes,Default::default())?)?;
                let body=record.get("payload").unwrap_or(&record);
                let issuer=operative::field(body,"issuer")?;
                if !self.independent_evaluators.contains(issuer){return Err("E_AUTHORITY: independent transaction evaluator is not granted".into());}
                verify_statement(&self.trust,issuer,"transaction-witness",&body["statement"],&body["proof"])?;
                return Ok(body["statement"].clone());
            }
        }Err("E_UNAVAILABLE: signed transaction witness bytes".into())
    }
}
impl Admission for PackageAdmission{
    fn authorize(&self,p:&Proposal)->Result<()>{
        let mut body=serde_json::to_value(p)?;body.as_object_mut().ok_or("E_TYPE: transaction")?.remove("authority");
        let grants=p.authority["grants"].as_array().ok_or("E_AUTHORITY: per-owner transaction grants")?;
        for(namespace,revision)in &p.heads{
            let parsed=NamespaceId::from_str(namespace)?;let target=self.reader(namespace,revision)?;
            if target.manifest().manifest.namespace!=parsed{return Err("E_AUTHORITY: target independent owner".into());}
            let write=p.writes.get(namespace).ok_or("E_PERMISSION: owner write footprint")?;
            if write.is_empty(){return Err("E_PERMISSION: empty write footprint".into());}
            for id in write{if SemanticId::from_str(id)?.namespace!=parsed{return Err("E_AUTHORITY: foreign proposition write".into());}}
            // A signature binds the full proposed revision; the declared
            // semantic footprint must also include every changed record so
            // impact and reconciliation cannot be bypassed by omission.
            let previous=p.parent.heads.get(namespace).map(|revision|self.reader(namespace,revision)).transpose()?;
            for table in ["objects","assertions","relations","mechanisms"]{
                let cancellation=AtomicBool::new(false);
                for(reader,other)in [(previous.as_ref(),Some(&target)),(Some(&target),previous.as_ref())]{
                    if let Some(reader)=reader{
                        let map=MerkleMap{root:reader.manifest().manifest.semantic_roots.get(table).copied()};
                        let other_map=MerkleMap{root:other.and_then(|r|r.manifest().manifest.semantic_roots.get(table).copied())};
                        if map.root==other_map.root{continue;}
                        let mut cursor=None;
                        loop{
                            let page=map.range(reader,&[],None,cursor.as_ref(),1024,100_000,&cancellation)?;
                            for(raw,hash)in page.entries{
                                let other_hash=other.map(|r|other_map.get(r,&raw)).transpose()?.flatten();
                                if other_hash!=Some(hash){
                                    if raw.len()!=32{return Err("E_INTEGRITY: semantic index key extent".into());}
                                    let id=SemanticId{namespace:NamespaceId(raw[..16].try_into()?),local:raw[16..].try_into()?};id.validate()?;
                                    if !write.contains(&id.to_string()){return Err("E_PERMISSION: undeclared changed semantic record".into());}
                                }
                            }
                            match page.next{Some(next)=>cursor=Some(next),None=>break}
                        }
                    }
                }
            }
            let grant=grants.iter().find(|grant|grant["namespace"]==*namespace).ok_or("E_AUTHORITY: missing file-owner signature")?;
            verify_statement(&self.trust,namespace,"transaction-proposal",&body,&grant["proof"])?;
        }
        if let Some(coordinator)=&p.coordinator{
            if !self.coordinators.contains(coordinator){return Err("E_AUTHORITY: coordinator is not granted".into());}
        }Ok(())
    }
    fn validate_read(&self,guard:&ReadGuard,current:&HeadVector)->Result<()>{
        if current.heads.get(&guard.namespace)!=Some(&guard.revision){return Err("E_CONFLICT: transaction read revision".into());}
        let reader=self.reader(&guard.namespace,&guard.revision)?;
        for(key,expected)in &guard.records{
            let(table,id)=key.split_once('/').ok_or("E_TYPE: semantic read guard")?;
            if !matches!(table,"objects"|"assertions"|"relations"|"mechanisms"){return Err("E_TYPE: read guard table".into());}
            let id=SemanticId::from_str(id)?;
            if id.namespace.to_string()!=guard.namespace{return Err("E_SCOPE: foreign read record".into());}
            let hash=(MerkleMap{root:reader.manifest().manifest.semantic_roots.get(table).copied()}).get(&reader,&id.key())?;
            if hash.map(|d|d.to_string()).as_deref()!=Some(expected.as_str())&&!(hash.is_none()&&expected=="absent"){
                return Err("E_CONFLICT: semantic compare guard".into());
            }
        }
        // The entire canonical table root guards selected ranges, including
        // negative/empty reads and phantoms, without a lossy index dependency.
        for(table,expected)in &guard.ranges{
            let actual=reader.manifest().manifest.semantic_roots.get(table).map(ToString::to_string);
            if actual.as_deref()!=Some(expected.as_str())&&!(actual.is_none()&&expected=="absent"){return Err("E_CONFLICT: predicate/range root".into());}
        }
        for constraint in &guard.constraints{reader.get(Digest::from_str(constraint)?)?;}
        Ok(())
    }
    fn verify_closure(&self,namespace:&str,revision:&str,roots:&BTreeSet<String>)->Result<()>{
        let reader=self.reader(namespace,revision)?;let cancellation=AtomicBool::new(false);
        reader.verify_closure(true,&cancellation)?;
        for root in roots{
            let digest=Digest::from_str(root)?;
            let mut found=false;
            if reader.get(digest).is_ok(){
                crate::neutral::closure::plan(&reader,&BTreeSet::from([digest]),Default::default(),&cancellation)?;found=true;
            }else{
                for path in self.files.values(){
                    let retained=Reader::open(path,ReadLimits::default(),|m|self.trust.authorize(m))?;
                    if retained.get(digest).is_ok(){
                        crate::neutral::closure::plan(&retained,&BTreeSet::from([digest]),Default::default(),&cancellation)?;found=true;break;
                    }
                }
            }
            if !found{return Err("E_UNAVAILABLE: transaction retention root has no materialized closure".into());}
        }Ok(())
    }
    fn witness_state(&self,p:&Proposal)->Result<Value>{
        let mut checks=serde_json::Map::new();let mut evidence=Vec::new();
        for witness in &p.witnesses{
            let statement=self.signed_chunk(witness)?;
            if statement["transaction"]!=p.id||statement["heads"]!=serde_json::to_value(&p.heads)?{return Err("E_STALE: transaction witness scope".into());}
            for(name,value)in statement["checks"].as_object().ok_or("E_TYPE: signed exact checks")?{
                if checks.insert(name.clone(),value.clone()).is_some(){return Err("E_CONFLICT: duplicate independent check assertion".into());}
            }
            evidence.push(statement);
        }
        Ok(json!({"transaction":p.id,"heads":p.heads,"checks":checks,"evidence":evidence}))
    }
    fn verify_decision(&self,receipt:&DecisionReceipt)->Result<()>{
        if !self.coordinators.contains(&receipt.coordinator){return Err("E_AUTHORITY: untrusted decision coordinator".into());}
        if receipt.participants.get(&self.participant)!=Some(&receipt.proposal_digest){return Err("E_INTEGRITY: participant prepare vote is not in the signed decision".into());}
        let mut body=serde_json::to_value(receipt)?;body.as_object_mut().ok_or("E_TYPE: decision")?.remove("signature");
        verify_statement(&self.trust,&receipt.coordinator,"transaction-decision",&body,&receipt.signature)?;Ok(())
    }
}
fn admission(q:&Value)->Result<PackageAdmission>{
    let files=q["files"].as_object().ok_or("E_TYPE: host participant files")?.iter()
        .map(|(namespace,path)|Ok((namespace.clone(),PathBuf::from(path.as_str().ok_or("E_TYPE: participant path")?)))).collect::<Result<_>>()?;
    let read_set=|name:&str|->Result<BTreeSet<String>>{
        if q[name].is_null(){return Ok(BTreeSet::new());}
        q[name].as_array().ok_or("E_TYPE: granted authorities")?.iter().map(|v|v.as_str().map(str::to_owned).ok_or_else(||"E_TYPE: authority namespace".into())).collect()
    };
    Ok(PackageAdmission{files,trust:native_construct::trust(q)?,coordinators:read_set("coordinators")?,independent_evaluators:read_set("independentEvaluators")?,participant:operative::field(q,"participant")?.into()})
}
pub fn request(q:&Value,cancel:&AtomicBool)->Result<Value>{
    let operation=operative::field(q,"operation")?;
    if !matches!(operation,"state"|"inspect"|"proposalDigest"|"prepared"|"coordinatorDecision")&&q["transactionGrant"]!=true{return Err("E_PERMISSION: host transaction capability".into());}
    let journal=Journal::open(operative::field(q,"journal")?)?;let authority=admission(q)?;
    let mut budget=Budget::new(q.get("budget").map(|v|serde_json::from_value::<Limits>(v.clone())).transpose()?.unwrap_or_default(),cancel);
    match operation{
        "state"|"inspect"=>Ok(serde_json::to_value(journal.current()?)?),
        "proposalDigest"=>{
            let proposal:Proposal=serde_json::from_value(q["proposal"].clone())?;
            Ok(json!({"proposalDigest":operative::digest("prepared-proposal",&serde_json::to_value(&proposal)?)?}))
        }
        "prepared"=>{
            let prepared=journal.prepared(operative::field(q,"transaction")?)?;
            Ok(match prepared{Some(proposal)=>json!({"prepared":true,"proposalDigest":operative::digest("prepared-proposal",&proposal)?}),
                None=>json!({"prepared":false})})
        }
        "coordinatorDecision"=>{
            let transaction=operative::field(q,"transaction")?;
            if !journal.has_coordinator_decision(transaction)?{return Ok(json!({"found":false}));}
            let record=journal.coordinator_decision(transaction)?;
            let coordinator=operative::field(&record,"coordinator")?;
            if !authority.coordinators.contains(coordinator){return Err("E_AUTHORITY: coordinator record authority".into());}
            verify_statement(&authority.trust,coordinator,"coordinator-decision",&record["body"],&record["proof"])?;
            Ok(json!({"found":true,"record":record}))
        }
        "recordCoordinator"=>{
            let record=&q["record"];let coordinator=operative::field(record,"coordinator")?;
            if !authority.coordinators.contains(coordinator){return Err("E_AUTHORITY: coordinator record authority".into());}
            verify_statement(&authority.trust,coordinator,"coordinator-decision",&record["body"],&record["proof"])?;
            let transaction=operative::field(&record["body"],"transaction")?;
            let decision=&record["body"]["decision"];
            let proposals=record["body"]["proposals"].as_object().ok_or("E_TYPE: coordinator participants")?;
            let votes=record["body"]["votes"].as_object().ok_or("E_TYPE: durable prepare votes")?;
            if decision!="commit"&&decision!="abort"{return Err("E_TYPE: coordinator decision".into());}
            if proposals.is_empty()||votes.iter().any(|(id,vote)|proposals.get(id)!=Some(vote))||
                decision=="commit"&&(proposals.len()!=votes.len()){
                return Err("E_INTEGRITY: COMMIT requires every exact participant prepare vote".into());
            }
            journal.record_coordinator(transaction,record)?;
            Ok(json!({"transaction":transaction,"decision":decision,"durable":true}))
        }
        "initialize"=>{
            let heads:BTreeMap<String,String>=serde_json::from_value(q["heads"].clone())?;
            journal.initialize(heads,|vector|{for(namespace,revision)in &vector.heads{authority.reader(namespace,revision)?;}Ok(())})?;
            Ok(serde_json::to_value(journal.current()?)?)
        }
        "prepare"=>{
            let proposal:Proposal=serde_json::from_value(q["proposal"].clone())?;
            let receipt=journal.prepare(&proposal,&authority,&mut budget)?;
            Ok(json!({"status":"prepared","transaction":proposal.id,"proposalDigest":receipt,"published":false,"budget":budget.receipt()}))
        }
        "decide"=>{
            let receipt:DecisionReceipt=serde_json::from_value(q["receipt"].clone())?;
            Ok(json!({"status":"decided","vector":journal.decide(&receipt,&authority)?}))
        }
        "recover"=>Ok(json!({"recovery":journal.recover(&authority)?})),
        "signProposal"|"signDecision"|"signCoordinator"=>{
            use std::io::Read;use ed25519_dalek::Signer;
            let namespace=operative::field(q,"namespace")?;let namespace_id=NamespaceId::from_str(namespace)?;
            let mut secret=Vec::new();std::fs::File::open(operative::field(q,"signingKeyFile")?)?.take(33).read_to_end(&mut secret)?;
            if secret.len()!=32{return Err("E_AUTHORITY: signing key extent".into());}
            let key=ed25519_dalek::SigningKey::from_bytes(secret.as_slice().try_into()?);secret.fill(0);
            if !authority.trust.keys.get(&namespace_id).is_some_and(|keys|keys.contains(&key.verifying_key().to_bytes()))||authority.trust.revoked.contains(&key.verifying_key().to_bytes()){
                return Err("E_AUTHORITY: host transaction signing authority".into());
            }
            let(domain,mut body)=match operation{"signProposal"=>("transaction-proposal",q["proposal"].clone()),
                "signDecision"=>("transaction-decision",q["receipt"].clone()),_=>("coordinator-decision",q["body"].clone())};
            if operation!="signCoordinator"{body.as_object_mut().ok_or("E_TYPE: signed transaction body")?.remove(if operation=="signProposal"{"authority"}else{"signature"});}
            let digest=operative::digest(domain,&body)?;
            let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
            Ok(json!({"namespace":namespace,"proof":{"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(digest.as_bytes()).to_bytes())},"bodyDigest":digest}))
        }
        _=>Err("E_UNSUPPORTED: host transaction operation".into()),
    }
}
