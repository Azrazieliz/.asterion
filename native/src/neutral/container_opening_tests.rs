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

#[test]
fn latest_committed_locator_denial_never_selects_an_older_revision(){
    let fixture=fixture().unwrap();
    let first=Reader::open_revision(&fixture.path,ReadLimits::default(),fixture.first,|signed|fixture.trust.authorize(signed)).unwrap();
    let last=Reader::open(&fixture.path,ReadLimits::default(),|signed|fixture.trust.authorize(signed)).unwrap();
    assert_eq!(last.revision(),fixture.last);
    assert!(first.commit().locator_length<last.commit().locator_length);
    let limits=ReadLimits{directory_bytes:first.commit().locator_length-RECORD_BYTES,..Default::default()};
    let result=Reader::open(&fixture.path,limits,|signed|fixture.trust.authorize(signed));
    assert!(matches!(result,Err(error) if error.to_string().starts_with("E_RESOURCE_EXHAUSTED: committed locator")));
}

#[test]
fn unselected_large_payload_does_not_spend_callers_payload_grant(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let source=Reader::open(&fixture.path,ReadLimits::default(),|signed|fixture.trust.authorize(signed)).unwrap();
    let mut manifest=source.manifest().manifest.clone();manifest.parents=vec![source.revision()];
    let key=SigningKey::from_bytes(&[7;32]);let mut writer=Writer::append(&fixture.path,ReadLimits::default(),source.revision(),|signed|fixture.trust.authorize(signed)).unwrap();
    let large=writer.put(ChunkKind::NATIVE,&vec![0x5a;64<<10]).unwrap();manifest.owned_roots.insert(large);
    let expected=manifest.digest().unwrap();
    writer.commit(SignedManifest::sign(manifest,AuthorityScope::publication(source.manifest().manifest.namespace,0),&key).unwrap(),
        |signed|fixture.trust.authorize(signed),&cancel).unwrap();
    drop(writer);
    let limits=ReadLimits{raw_record_bytes:8<<10,stored_record_bytes:8<<10,..Default::default()};
    let reader=Reader::open(&fixture.path,limits,|signed|fixture.trust.authorize(signed)).unwrap();
    assert_eq!(reader.revision(),expected);
    assert_eq!(reader.reference(large).unwrap().raw_bytes,64<<10);
    assert!(matches!(reader.get_bounded(large,1<<20,&cancel),Err(error) if error.to_string().starts_with("E_RESOURCE_EXHAUSTED: native raw or stored")));
}

#[test]
fn short_metadata_reads_consume_the_local_reservation_without_a_refund(){
    let mut file=tempfile::tempfile().unwrap();file.write_all(b"abc").unwrap();
    let mut backing=Backing::physical(file);
    let cancel=AtomicBool::new(false);let debited=Cell::new(0u64);
    let charge=|_,bytes|->Result<()>{debited.set(debited.get()+bytes);Ok(())};
    let mut source=OpeningRead{file:&mut backing,read:0,reserved:0,maximum:20,cancel:&cancel,charge:&charge};
    let mut bytes=[0u8;16];
    assert_eq!(source.read(&mut bytes).unwrap(),3);
    assert_eq!(source.read(&mut bytes).unwrap(),0);
    assert!(source.read(&mut bytes).is_err());
    assert_eq!(source.read,3);
    assert_eq!(source.reserved,20);assert_eq!(debited.get(),20);
}

#[test]
fn branch_parent_cannot_borrow_the_live_storage_head_workspace(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let limits=ReadLimits{live_decode_bytes:32<<10,..Default::default()};
    let authorize=|signed:&SignedManifest|fixture.trust.authorize(signed);
    let first=Reader::open_revision_bounded(&fixture.path,limits,fixture.first,authorize,1<<20,&cancel).unwrap();
    let last=Reader::open_bounded(&fixture.path,limits,authorize,1<<20,&cancel).unwrap();
    assert_eq!(first.revision(),fixture.first);assert_eq!(last.revision(),fixture.last);
    drop(first);drop(last);
    let before=std::fs::metadata(&fixture.path).unwrap().len();
    assert!(Writer::append_branch_bounded(&fixture.path,limits,fixture.last,fixture.first,authorize,1<<20,&cancel).is_err());
    assert_eq!(std::fs::metadata(&fixture.path).unwrap().len(),before);
    assert_eq!(Reader::open(&fixture.path,ReadLimits::default(),authorize).unwrap().revision(),fixture.last);
}

#[test]
fn denied_payload_codec_work_cannot_publish_or_refund_its_physical_debit(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let source=Reader::open(&fixture.path,ReadLimits::default(),|signed|fixture.trust.authorize(signed)).unwrap();
    let mut child=source.manifest().manifest.clone();child.parents=vec![source.revision()];
    let key=SigningKey::from_bytes(&[7;32]);let mut writer=Writer::append(&fixture.path,ReadLimits::default(),source.revision(),|signed|fixture.trust.authorize(signed)).unwrap();
    let bytes=vec![0x67;7919];let digest=writer.put(ChunkKind::NATIVE,&bytes).unwrap();child.owned_roots.insert(digest);
    let committed=writer.head().unwrap().manifest.digest().unwrap();let stage=writer.physical_bytes();
    let signed=SignedManifest::sign(child,AuthorityScope::publication(source.manifest().manifest.namespace,0),&key).unwrap();
    let payload_read=Cell::new(0u64);let debit=Cell::new(0);
    let denied_work=(bytes.len()as u64)*40+512;
    let result=writer.commit_metered_with_scratch(signed,1<<20,|m|fixture.trust.authorize(m),&cancel,|reference,physical|{
        if reference.digest==digest{payload_read.set(payload_read.get()+physical);}
        Ok(1<<20)
    },&|work|{
        if work==denied_work{
            debit.set(debit.get()+1);
            return Err("E_RESOURCE_EXHAUSTED: authored payload work denial".into());
        }
        Ok(())
    });
    assert!(matches!(result,Err(error) if error.to_string().contains("authored payload work denial")));
    assert_eq!(debit.get(),1);assert_eq!(payload_read.get(),RECORD_BYTES+bytes.len()as u64);
    assert_eq!(writer.physical_bytes(),stage);assert_eq!(writer.head().unwrap().manifest.digest().unwrap(),committed);
    drop(writer);
    assert_eq!(Reader::open(&fixture.path,ReadLimits::default(),|m|fixture.trust.authorize(m)).unwrap().revision(),fixture.last);
}

#[test]
fn retry_verifies_retained_manifest_through_the_same_read_grant(){
    let fixture=fixture().unwrap();let cancel=AtomicBool::new(false);
    let source=Reader::open(&fixture.path,ReadLimits::default(),|signed|fixture.trust.authorize(signed)).unwrap();
    let mut child=source.manifest().manifest.clone();child.parents=vec![source.revision()];
    let key=SigningKey::from_bytes(&[7;32]);let mut writer=Writer::append(&fixture.path,ReadLimits::default(),source.revision(),|signed|fixture.trust.authorize(signed)).unwrap();
    let signed=SignedManifest::sign(child,AuthorityScope::publication(source.manifest().manifest.namespace,0),&key).unwrap();
    let manifest=writer.put(ChunkKind::MANIFEST,&signed.bytes().unwrap()).unwrap();
    let stage=writer.physical_bytes();let hits=Cell::new(0);
    let result=writer.commit_metered(signed,|m|fixture.trust.authorize(m),&cancel,|reference,_|{
        if reference.digest==manifest{hits.set(hits.get()+1);return Err("E_RESOURCE_EXHAUSTED: authored reuse grant denial".into());}
        Ok(1<<20)
    },&|_|Ok(()));
    assert!(matches!(result,Err(error) if error.to_string().contains("authored reuse grant denial")));
    assert_eq!(hits.get(),1);assert_eq!(writer.physical_bytes(),stage);
    assert_eq!(writer.head().unwrap().manifest.digest().unwrap(),fixture.last);
}
