//! Future D22/G03/G12 transaction falsification over real signed neutral files.
//! These tests are source only during the Checkpoint 19 implementation phase.
use asterion_store::{Result,native_session::native_value,native_transactions::PackageAdmission,
    neutral::{ChunkKind,ChunkWrite,cbor,container::{Writer,Reader,ReadLimits},
        identity::{NamespaceId,SemanticId,Genesis,RevisionManifest,SignedManifest,AuthorityScope,TrustedKeys,Digest},merkle::MerkleMap},
    operative::{self,Budget,Limits,transactions::{Admission,Journal,HeadVector,ReadGuard,Proposal,DecisionReceipt,Decision}}};
use ed25519_dalek::{SigningKey,Signer};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf},sync::atomic::AtomicBool};

struct Fixture{path:PathBuf,key:SigningKey,namespace:NamespaceId,object:SemanticId,
    old:Digest,new:Digest,old_record:Digest,trust:TrustedKeys}
fn fixture(path:&Path,byte:u8)->Result<Fixture>{
    // Explicit deterministic conformance keys; never production credentials.
    let key=SigningKey::from_bytes(&[byte;32]);
    let mut raw=[byte;16];raw[6]=0x40|(raw[6]&15);raw[8]=0x80|(raw[8]&63);let namespace=NamespaceId(raw);
    let mut local=[byte.wrapping_add(1);16];local[6]=0x40|(local[6]&15);local[8]=0x80|(local[8]&63);
    let object=SemanticId{namespace,local};object.validate()?;
    let mut trust=TrustedKeys::default();trust.keys.insert(namespace,BTreeSet::from([key.verifying_key().to_bytes()]));
    let mut writer=Writer::create(path,ReadLimits::default())?;
    let genesis=writer.put(ChunkKind::AUTHORITY,&Genesis::bind(namespace,"deferred-transaction-conformance",&key)?.bytes()?)?;
    let record=|remaining:u64|json!({"id":object.to_string(),"kind":"Object","type":"constraint:remaining-tolerance",
        "authority":namespace.to_string(),"payload":{"remaining":remaining}});
    let old_record=writer.put(ChunkKind::OBJECT,&cbor::encode(&native_value(&record(1))?,Default::default())?)?;
    let map=MerkleMap::default().insert(&mut writer,&object.key(),old_record)?;
    let mut manifest=RevisionManifest::new(namespace,genesis,None)?;
    manifest.semantic_roots.insert("objects".into(),map.root.ok_or("absent semantic root")?);
    let signed=SignedManifest::sign(manifest,AuthorityScope::publication(namespace,0),&key)?;
    let old=signed.manifest.digest()?;
    writer.commit(signed,|m|trust.authorize(m),&AtomicBool::new(false))?;drop(writer);
    let reader=Reader::open(path,ReadLimits::default(),|m|trust.authorize(m))?;
    let mut manifest=reader.manifest().manifest.clone();manifest.parents=vec![old];
    let mut writer=Writer::append(path,ReadLimits::default(),old,|m|trust.authorize(m))?;
    let changed=writer.put(ChunkKind::OBJECT,&cbor::encode(&native_value(&record(0))?,Default::default())?)?;
    let map=(MerkleMap{root:manifest.semantic_roots.get("objects").copied()}).insert(&mut writer,&object.key(),changed)?;
    manifest.semantic_roots.insert("objects".into(),map.root.ok_or("absent changed semantic root")?);
    let signed=SignedManifest::sign(manifest,AuthorityScope::publication(namespace,0),&key)?;
    let new=signed.manifest.digest()?;
    writer.commit(signed,|m|trust.authorize(m),&AtomicBool::new(false))?;
    Ok(Fixture{path:path.into(),key,namespace,object,old,new,old_record,trust})
}
fn proof(key:&SigningKey,domain:&str,body:&Value)->Result<Value>{
    let hash=operative::digest(domain,body)?;let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
    Ok(json!({"publicKey":hex(&key.verifying_key().to_bytes()),"signature":hex(&key.sign(hash.as_bytes()).to_bytes())}))
}
fn proposal(id:&str,parent:HeadVector,target:&Fixture,read:&[&Fixture],coordinator:&Fixture)->Result<Proposal>{
    let mut p=Proposal{id:id.into(),parent,heads:BTreeMap::from([(target.namespace.to_string(),target.new.to_string())]),
        reads:read.iter().map(|file|ReadGuard{namespace:file.namespace.to_string(),revision:file.old.to_string(),
            records:BTreeMap::from([(format!("objects/{}",file.object),file.old_record.to_string())]),ranges:BTreeMap::new(),constraints:BTreeSet::new()}).collect(),
        writes:BTreeMap::from([(target.namespace.to_string(),BTreeSet::from([target.object.to_string()]))]),
        obligations:Vec::new(),witnesses:BTreeSet::new(),authority:Value::Null,retention_roots:BTreeSet::new(),coordinator:Some(coordinator.namespace.to_string())};
    let mut body=serde_json::to_value(&p)?;body.as_object_mut().ok_or("proposal object")?.remove("authority");
    p.authority=json!({"grants":[{"namespace":target.namespace.to_string(),"proof":proof(&target.key,"transaction-proposal",&body)?}]});Ok(p)
}
fn decision(p:&Proposal,digest:&str,coordinator:&Fixture,value:Decision)->Result<DecisionReceipt>{
    let mut receipt=DecisionReceipt{transaction:p.id.clone(),proposal_digest:digest.into(),coordinator:coordinator.namespace.to_string(),
        decision:value,participants:BTreeMap::from([("local-store".into(),digest.into())]),signature:Value::Null};
    let mut body=serde_json::to_value(&receipt)?;body.as_object_mut().ok_or("receipt object")?.remove("signature");
    receipt.signature=proof(&coordinator.key,"transaction-decision",&body)?;Ok(receipt)
}
fn admission(files:&[&Fixture],coordinator:&Fixture)->PackageAdmission{
    let mut trust=TrustedKeys::default();for file in files{trust.keys.extend(file.trust.keys.clone());}
    PackageAdmission{files:files.iter().map(|file|(file.namespace.to_string(),file.path.clone())).collect(),trust,
        coordinators:BTreeSet::from([coordinator.namespace.to_string()]),independent_evaluators:BTreeSet::new(),participant:"local-store".into()}
}

#[test]
fn write_skew_is_rejected_before_publication_and_old_snapshots_remain_readable()->Result<()>{
    let root=tempfile::tempdir()?;let a=fixture(&root.path().join("a.asterion"),11)?;let b=fixture(&root.path().join("b.asterion"),21)?;
    let authority=admission(&[&a,&b],&a);let journal=Journal::open(root.path().join("heads"))?;
    journal.initialize(BTreeMap::from([(a.namespace.to_string(),a.old.to_string()),(b.namespace.to_string(),b.old.to_string())]),|_|Ok(()))?;
    let parent=journal.current()?;let pa=proposal("consume-a",parent.clone(),&a,&[&a,&b],&a)?;let pb=proposal("consume-b",parent.clone(),&b,&[&a,&b],&a)?;
    let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
    let vote=journal.prepare(&pa,&authority,&mut budget)?;
    assert!(journal.prepare(&pb,&authority,&mut budget).is_err());
    assert_eq!(journal.current()?,parent);
    let updated=journal.decide(&decision(&pa,&vote,&a,Decision::Commit)?,&authority)?;
    assert_eq!(updated.heads[&a.namespace.to_string()],a.new.to_string());
    assert_eq!(updated.heads[&b.namespace.to_string()],b.old.to_string());
    assert!(journal.prepare(&pb,&authority,&mut budget).is_err());
    assert_eq!(Reader::open_revision(&a.path,ReadLimits::default(),a.old,|m|a.trust.authorize(m))?.revision(),a.old);
    assert_eq!(journal.prepare(&pa,&authority,&mut budget)?,vote);
    assert_eq!(journal.decide(&decision(&pa,&vote,&a,Decision::Commit)?,&authority)?,updated);
    Ok(())
}

#[test]
fn a_missing_coordinator_decision_blocks_and_an_authorized_abort_releases_reservations()->Result<()>{
    let root=tempfile::tempdir()?;let file=fixture(&root.path().join("participant.asterion"),31)?;
    let authority=admission(&[&file],&file);let path=root.path().join("journal");let journal=Journal::open(&path)?;
    journal.initialize(BTreeMap::from([(file.namespace.to_string(),file.old.to_string())]),|_|Ok(()))?;
    let parent=journal.current()?;let p=proposal("interrupted-prepare",parent.clone(),&file,&[&file],&file)?;
    let cancel=AtomicBool::new(false);let mut budget=Budget::new(Limits::default(),&cancel);
    let vote=journal.prepare(&p,&authority,&mut budget)?;drop(journal);
    let recovered=Journal::open(&path)?;let pending=recovered.recover(&authority)?;
    assert_eq!(pending[0]["status"],"prepared_pending_decision");assert_eq!(recovered.current()?,parent);
    let mut forged=decision(&p,&vote,&file,Decision::Commit)?;forged.participants.clear();
    assert!(recovered.decide(&forged,&authority).is_err());
    assert_eq!(recovered.decide(&decision(&p,&vote,&file,Decision::Abort)?,&authority)?,parent);
    let next=proposal("new-attempt",parent,&file,&[&file],&file)?;
    recovered.prepare(&next,&authority,&mut budget)?;Ok(())
}

#[test]
fn undeclared_changes_and_absent_retention_bytes_do_not_pass_admission()->Result<()>{
    let root=tempfile::tempdir()?;let file=fixture(&root.path().join("candidate.asterion"),41)?;
    let authority=admission(&[&file],&file);let parent=HeadVector{epoch:0,heads:BTreeMap::from([(file.namespace.to_string(),file.old.to_string())]),transaction:None};
    let mut p=proposal("hidden-change",parent,&file,&[&file],&file)?;
    let wrong=SemanticId::mint(file.namespace)?.to_string();p.writes.insert(file.namespace.to_string(),BTreeSet::from([wrong]));
    let mut body=serde_json::to_value(&p)?;body.as_object_mut().ok_or("proposal object")?.remove("authority");
    p.authority=json!({"grants":[{"namespace":file.namespace.to_string(),"proof":proof(&file.key,"transaction-proposal",&body)?}]});
    assert!(authority.authorize(&p).is_err());
    assert!(authority.verify_closure(&file.namespace.to_string(),&file.new.to_string(),&BTreeSet::from(["00".repeat(32)])).is_err());
    Ok(())
}

#[test]
fn aborted_physical_candidates_do_not_replace_the_published_head()->Result<()>{
    let root=tempfile::tempdir()?;let file=fixture(&root.path().join("owned.asterion"),51)?;
    let journal=Journal::open(root.path().join("head-vector"))?;
    journal.initialize(BTreeMap::from([(file.namespace.to_string(),file.old.to_string())]),|_|Ok(()))?;
    let namespace=file.namespace.to_string();let keys=BTreeMap::from([(namespace.clone(),vec![file.key.verifying_key().to_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>()])]);
    let session=asterion_store::native_session::NativeSession::open(&file.path,&json!({"trustedKeys":keys,
        "publication":{"journal":root.path().join("head-vector"),"participant":"local-store"}}))?;
    use asterion_store::operative::Snapshot;
    assert_eq!(session.source.revision(),file.old.to_string());
    assert_eq!(Reader::open(&file.path,ReadLimits::default(),|m|file.trust.authorize(m))?.revision(),file.new);
    Ok(())
}
