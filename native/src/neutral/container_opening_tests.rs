//! Deferred hostile-opening/resource regressions. No fixture or test has been
//! executed in the source-only implementation phase.
use super::*;
use crate::neutral::identity::{AuthorityScope,NamespaceId,RevisionManifest,TrustedKeys,SIGNATURE_WORK};
use ed25519_dalek::SigningKey;

struct Fixture{directory:tempfile::TempDir,path:std::path::PathBuf,trust:TrustedKeys,first:Digest,last:Digest}
fn fixture()->Result<Fixture>{
    // Authored nonsecret test key; never a production signing capability.
    let key=SigningKey::from_bytes(&[7;32]);let directory=tempfile::tempdir()?;let path=directory.path().join("opening.asterion");let cancel=AtomicBool::new(false);
    let namespace=NamespaceId::mint()?;let mut trust=TrustedKeys::default();trust.keys.insert(namespace,BTreeSet::from([key.verifying_key().to_bytes()]));
    let mut writer=Writer::create(&path,ReadLimits::default())?;let genesis=Genesis::bind(namespace,"counterexample",&key)?;
    let root=writer.put(ChunkKind::AUTHORITY,&genesis.bytes()?)?;let manifest=RevisionManifest::new(namespace,root,None)?;
    let first=manifest.digest()?;writer.commit(SignedManifest::sign(manifest.clone(),AuthorityScope::publication(namespace,0),&key)?,|signed|trust.authorize(signed),&cancel)?;
    let mut second=manifest;second.parents=vec![first];second.discovery=crate::neutral::cbor::Value::text("second immutable root");let last=second.digest()?;
    writer.commit(SignedManifest::sign(second,AuthorityScope::publication(namespace,0),&key)?,|signed|trust.authorize(signed),&cancel)?;drop(writer);
    Ok(Fixture{directory,path,trust,first,last})
}

#[test]
fn denied_signature_stops_before_genesis_or_recovery_can_spend_more(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    for denied in 1..=3{
        let signatures=Cell::new(0usize);let denied_at=Cell::new(None);let reads=Cell::new(0u64);
        let charge=|work,read|->Result<()>{
            assert!(denied_at.get().is_none(),"resource denial must be terminal, not interpreted as a corrupt footer");
            reads.set(reads.get()+read);
            if work==SIGNATURE_WORK{signatures.set(signatures.get()+1);if signatures.get()==denied{
                denied_at.set(Some(reads.get()));return Err("E_RESOURCE_EXHAUSTED: authored denied crypto reservation".into());}}
            Ok(())
        };
        let result=Reader::open_metered(&fixture.path,ReadLimits::default(),None,AuthorityState::Authorized,
            |signed|fixture.trust.authorize_metered(signed,&|work|charge(work,0)),1<<20,&cancel,&charge);
        assert!(result.is_err());assert_eq!(signatures.get(),denied);assert_eq!(denied_at.get(),Some(reads.get()));
    }
}

#[test]
fn pinned_history_bills_every_actual_origin_and_genesis_check(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let open=|revision|->Result<(Reader,usize,u64)>{
        let signatures=Cell::new(0usize);let reads=Cell::new(0u64);
        let charge=|work,read|->Result<()>{if work==SIGNATURE_WORK{signatures.set(signatures.get()+1);}reads.set(reads.get()+read);Ok(())};
        let reader=Reader::open_metered(&fixture.path,ReadLimits::default(),revision,AuthorityState::Authorized,
            |signed|fixture.trust.authorize_metered(signed,&|work|charge(work,0)),1<<20,&cancel,&charge)?;
        Ok((reader,signatures.get(),reads.get()))
    };
    let(latest,count,reads)=open(None).unwrap();assert_eq!(latest.revision(),fixture.last);assert_eq!(count,3);
    assert!(reads>=latest.recovery().metadata_read_bytes);
    let(prior,old_count,old_reads)=open(Some(fixture.first)).unwrap();assert_eq!(prior.revision(),fixture.first);
    assert!(old_count>count&&old_reads>reads);assert!(!prior.recovery().retained_logical_revision);
}

#[test]
fn a_shared_native_budget_denies_before_the_first_unfunded_crypto_operation(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let shared=Arc::new(crate::operative::ReadMeter::new(1<<20));
    let mut budget=crate::operative::Budget::with_reads(crate::operative::Limits{work:SIGNATURE_WORK-1,read_bytes:1<<20,
        memory_bytes:32<<20,..Default::default()},&cancel,shared.clone());
    let result=crate::native_open::reader(&fixture.path,ReadLimits{live_decode_bytes:32<<20,..Default::default()},None,Some(&fixture.trust),&mut budget);
    assert!(result.is_err());assert!(budget.work<SIGNATURE_WORK);assert!(budget.read_bytes>0);
    assert_eq!(shared.used(),budget.read_bytes);
    cancel.store(true,Ordering::Release);let before=(budget.work,budget.read_bytes);
    assert!(crate::native_open::reader(&fixture.path,ReadLimits::default(),None,Some(&fixture.trust),&mut budget).is_err());
    assert_eq!(before,(budget.work,budget.read_bytes));
}

#[test]
fn private_append_and_reopen_use_the_same_work_and_read_meter(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);let mut budget=crate::operative::Budget::new(
        crate::operative::Limits{work:1_000_000_000,read_bytes:4<<20,memory_bytes:128<<20,..Default::default()},&cancel);
    let source=Arc::new(crate::native_open::reader(&fixture.path,ReadLimits::default(),None,Some(&fixture.trust),&mut budget).unwrap());
    let before=budget.work;let writer=crate::native_open::private(source.clone(),fixture.directory.path(),ReadLimits::default(),&fixture.trust,&mut budget).unwrap();
    assert!(budget.work>=before+SIGNATURE_WORK);
    let after=budget.work;let reopened=crate::native_open::read_private(writer,&fixture.trust,&mut budget).unwrap();
    assert_eq!(reopened.revision(),source.revision());assert!(budget.work>=after+3*SIGNATURE_WORK);
}
