//! Exact external association after independently admitted native K01 publication.
//! The existing collection work directory is the durable outbox. The partner
//! retains sole canonical authority; its mirrored claim never replaces native
//! verification. No association is complete until the actual signed snapshot
//! binds the terminal receipt and the published Character file.
use super::*;
use super::runner::task_body;
use crate::native_session::learning_cycle::Work;

const INTENT:&str="native-collection-external-association-intent";
const RECEIPT:&str="nexus-collection-association-receipt";
const PREFLIGHT:&str="nexus-collection-association-preflight";

fn current_value<'a>(row:&'a Value,external:bool)->&'a Value{
    if external{&row["sourceRecord"]["payload"]}else{row}
}
pub(super) fn associated_target(row:&Value)->&Value{
    if row["sourceRecord"]["payload"]["character"].is_object(){&row["sourceRecord"]["payload"]["character"]}else{&row["character"]}
}
pub(super) fn associated_maintenance(row:&Value)->&Value{
    if row["sourceRecord"]["payload"]["character"].is_object(){&row["sourceRecord"]["payload"]["maintenance"]}else{&row["maintenance"]}
}
fn read(work:&Work,name:&str,b:&mut Budget<'_>)->Result<Option<Value>>{
    let path=work.root.join(name);
    if !path.exists(){return Ok(None);}
    if !std::fs::symlink_metadata(&path)?.file_type().is_file(){return Err("E_PERMISSION: private association journal must be an ordinary file".into());}
    Ok(Some(operative::transactions::read_json_bounded(&path,4<<20,b)?))
}
fn retain(work:&Work,name:&str,value:&Value,b:&mut Budget<'_>)->Result<()>{
    let bytes=operative::canonical(value)?;
    if bytes.len()>4<<20{return Err("E_RESOURCE: association checkpoint extent".into());}
    work.admit_growth(bytes.len()as u64,b)?;
    input_store::retain_output(b,bytes.len()as u64)?;
    operative::durable::create_immutable(&work.root.join(name),&bytes)?;
    operative::durable::sync_directory(&work.root)?;Ok(())
}
fn bind_intent(body:&Value,spec:&TaskSpec,configuration:&Value,owner:&str,revision:&str)->Result<()>{
    let context=task_body(spec);
    if body["protocol"]!="asterion.native-collection-external-association/1"||body["owner"]!=owner||body["baseline"]!=revision||
        body["run"]!=context["run"]||body["scope"]!=context["scope"]||body["task"]!=spec.id||body["identity"]!=context["identity"]||
        body["requestDigest"]!=context["requestDigest"]||body["nativeNamespace"]!=configuration["taxonomy"]["namespace"]||
        body["entryObject"]!=context["entry"]["object"]||body["externalRequest"]["mutation"]["ownerContext"]!=context["requestDigest"]{
        return Err("E_AUTHORITY: retained external association is not the exact independently admitted collection task".into());
    }Ok(())
}
fn receipt_body(intent:&Value,receipt:&Value)->Result<Value>{
    let request=&intent["externalRequest"];let mutation=&request["mutation"];
    let state=operative::field(receipt,"state")?;
    if !matches!(state,"pending"|"committed"|"unchanged"|"conflict"|"rejected")||receipt["idempotencyKey"]!=mutation["idempotencyKey"]{
        return Err("E_INTEGRITY: external association receipt changed exact transaction".into());
    }
    Digest::from_str(operative::field(receipt,"mutationDigest")?)?;
    if matches!(state,"committed"|"unchanged"){
        if receipt["previousRevision"]!=mutation["expectedRevision"]||receipt["atomic"]!=true||
            receipt["duplicateDetectionPerformed"]!=true||receipt["relationshipsResolved"]!=true{
            return Err("E_INTEGRITY: incomplete authoritative association transaction".into());
        }
        let effects=receipt["effects"].as_array().filter(|v|v.len()==1).ok_or("E_INTEGRITY: exact single association effect required")?;
        if effects[0]["canonicalNamespace"]!="CH"||effects[0]["canonicalId"]!=intent["identity"]{
            return Err("E_IDENTITY: external association attempted to allocate or replace another Character identity".into());
        }
        for field in ["revision","receiptId"]{operative::field(receipt,field)?;}
        operative::field(&effects[0],"entryRevision")?;
    }
    Ok(json!({"intentDigest":operative::digest(INTENT,intent)?,"run":intent["run"],"task":intent["task"],
        "identity":intent["identity"],"nativeNamespace":intent["nativeNamespace"],"providerPackage":request["providerPackage"],
        "providerSigner":request["providerSigner"],"canonicalAuthority":mutation["canonicalAuthority"],
        "authorityEpoch":mutation["authorityEpoch"],"receipt":receipt}))
}
pub(super) fn external_facts(row:&Value)->Result<Value>{
    let source=&row["sourceRecord"];
    if source["canonicalNamespace"]!="CH"||!source["payload"].is_object(){return Err("E_INTEGRITY: exact external CH source record missing".into());}
    let mut value=source.clone();
    value.as_object_mut().ok_or("E_TYPE: source record")?.remove("revision");
    let payload=value["payload"].as_object_mut().ok_or("E_TYPE: source payload")?;
    for field in ["character","associationStatus","maintenance","revision"]{payload.remove(field);}
    Ok(value)
}
// A revision-only advance may be reconciled before the first transaction.
// An actual fact or association change is never silently rebased, including
// an update to maintenance evidence by another independently authorized task.
fn association_source_rebase(frozen:&Value,current:&Value)->Result<Value>{
    let facts=external_facts(frozen)?;
    if facts!=external_facts(current)?{
        return Err("E_CONFLICT: actual canonical facts changed since approved construction; native Character retained".into());
    }
    let old=&frozen["sourceRecord"];let now=&current["sourceRecord"];
    for field in ["character","associationStatus","maintenance"]{
        if old["payload"].get(field)!=now["payload"].get(field){
            return Err("E_CONFLICT: actual canonical association changed since approved construction; native Character retained".into());
        }
    }
    let prior=operative::field(old,"revision")?;let current=operative::field(now,"revision")?;
    Ok(json!({"frozenEntryRevision":prior,"currentEntryRevision":current,
        "revisionOnly":prior!=current,"sourceFactsDigest":operative::digest("collection-external-source-facts/1",&facts)?,
        "priorAssociationDigest":operative::digest("collection-external-source-association/1",&json!({
            "character":old["payload"]["character"],"associationStatus":old["payload"]["associationStatus"],"maintenance":old["payload"]["maintenance"]}))?}))
}
impl NativeSession{
    fn collection_external_issuer(&self,configuration:&Value)->Result<String>{
        if self.embedded_library.is_some()||configuration["externalAssociationGrant"]!=true{return Err("E_PERMISSION: separately owner-granted external association required".into());}
        let issuer=operative::field(configuration,"associationHostIssuer")?.to_owned();
        NamespaceId::from_str(&issuer)?;
        let host=self.task_runtime.as_ref().and_then(|r|r.get("canonicalAuthority")).ok_or("E_PERMISSION: actual canonical authority host required")?;
        if host["writebackGrant"]!=true||host["snapshotGrant"]!=true{return Err("E_PERMISSION: canonical writeback and snapshot reconciliation grants required".into());}
        Ok(issuer)
    }
    // Called only after actual E09 independent review, K01 publication and
    // verification of the signed native file. Return a pending effect or the
    // authenticated external source projection from a reconciled snapshot.
    pub(super) fn collection_external_association(&self,configuration:&Value,call:&StageCall,taxonomy:&mut NativeSession,
        authority:&Value,snapshot_pending:bool,current:&Value,target:&Value,maintenance:&Value,b:&mut Budget<'_>)->Result<Value>{
        let issuer=self.collection_external_issuer(configuration)?;
        if authority["mode"]!="external-authority"||authority["completeSnapshot"]!=true{return Err("E_INCOMPLETE: complete authoritative snapshot required".into());}
        let context=task_body(&call.spec);let construction=&context["construction"];
        let work=Work::open(construction,operative::field(context,"job")?,true)?;
        let existing=read(&work,"association-intent.json",b)?;
        let envelope=if let Some(value)=existing{value}else{
            if snapshot_pending{return Err("E_PENDING: reconcile existing authority snapshot before a new association".into());}
            let source_rebase=association_source_rebase(&context["entry"],&current["payload"])?;
            let prior=current_value(&current["payload"],true);
            if !prior["character"].is_null()&&prior["character"]["namespace"]!=target["namespace"]{
                return Err("E_CONFLICT: external authority has another independent Character owner".into());
            }
            let expected=taxonomy.source.revision().to_owned();
            let action=json!({"operation":"update","canonicalNamespace":"CH","canonicalId":context["identity"],
                "object":context["entry"]["object"],"expectedEntryRevision":current["payload"]["sourceRecord"]["revision"],
                "associationOnly":true,"changes":{"character":target,"associationStatus":"associated","maintenance":maintenance},
                "intent":"Associate this independently admitted native Character without changing canonical facts.",
                "contextId":context["requestDigest"],"evidence":call.spec.request["evidence"],"retention":configuration["associationRetention"]});
            let effect=taxonomy.maintain_canonical_inner(&expected,&action,b)?;
            if effect["status"]!="external-canonical-required"||effect["published"]!=false||effect["namespace"]!=configuration["taxonomy"]["namespace"]{
                return Err("E_AUTHORITY: association did not resolve to the actual external authority".into());
            }
            let body=json!({"protocol":"asterion.native-collection-external-association/1","owner":self.source.namespace(),
                "baseline":self.source.revision(),"run":context["run"],"scope":context["scope"],"task":call.spec.id,"identity":context["identity"],
                "requestDigest":context["requestDigest"],"nativeNamespace":taxonomy.source.namespace(),"entryObject":context["entry"]["object"],
                "target":target,"maintenance":maintenance,"sourceFacts":external_facts(&current["payload"])?,
                "sourceRebase":source_rebase,"issuer":issuer,"externalRequest":effect["externalCanonical"]});
            let signed=sign(self.signing.as_ref().ok_or("E_AUTHORITY: collection association owner")?,INTENT,&body,b)?;
            retain(&work,"association-intent.json",&signed,b)?;signed
        };
        let intent=verify(&envelope,self.source.namespace(),INTENT,&self.trust,b)?;
        bind_intent(&intent,&call.spec,configuration,self.source.namespace(),self.source.revision())?;
        if intent["issuer"]!=issuer||intent["target"]!=*target||intent["maintenance"]!=*maintenance{
            return Err("E_INTEGRITY: retained external association changed independently verified construction".into());
        }
        let receipt=read(&work,"association-receipt.json",b)?;
        if let Some(signed)=receipt.as_ref(){
            let body=verify(signed,&issuer,RECEIPT,&self.trust,b)?;
            if body!=receipt_body(&intent,&body["receipt"])?{return Err("E_INTEGRITY: retained authority receipt changed intent".into());}
            let actual=&body["receipt"];
            if matches!(actual["state"].as_str(),Some("rejected"|"conflict")){
                return Ok(json!({"state":"conflict","externalAssociation":envelope,"externalReceipt":signed,"reason":"Authority refused the exact association; published native file remains retained."}));
            }
            if !snapshot_pending&&matches!(actual["state"].as_str(),Some("committed"|"unchanged"))&&authority["revision"]==actual["revision"]{
                let effect=&actual["effects"][0];let record=&current["payload"]["sourceRecord"];
                if record["revision"]!=effect["entryRevision"]||record["canonicalId"]!=context["identity"]||
                    external_facts(&current["payload"])?!=intent["sourceFacts"]||
                    record["payload"]["character"]!=*target||record["payload"]["maintenance"]!=*maintenance||
                    record["payload"]["associationStatus"]!="associated"{
                    return Err("E_INTEGRITY: signed external snapshot does not contain the exact independently reviewed association and unchanged canonical facts".into());
                }
                return Ok(json!({"state":"associated","externalReceipt":signed,"authorityRevision":authority["revision"],
                    "entryRevision":record["revision"],"nativeRevision":taxonomy.source.revision()}));
            }
        }
        Ok(json!({"state":"pending","externalAssociation":envelope,"externalReceipt":receipt}))
    }
    pub(super) fn collection_external_handoff(&self,configuration:&Value,journal:&mut Journal,run:&Value,q:&Value,b:&mut Budget<'_>)->Result<Value>{
        let issuer=self.collection_external_issuer(configuration)?;
        let task=operative::field(q,"task")?;let spec=journal.specification(task,b)?;
        let context=task_body(&spec);
        if context["run"]!=run["id"]||context["scope"]!=run["scope"]||spec.entry.namespace!=self.source.namespace()||
            spec.entry.revision!=self.source.revision(){return Err("E_AUTHORITY: external association not in this authenticated collection run".into());}
        let (_,checkpoint)=journal.historical_checkpoint(task,None,b)?;
        if checkpoint.phase!="association"||checkpoint.native_state["externalAssociation"].is_null(){
            return Err("E_STATE: no durable pending independently admitted association".into());
        }
        let work=Work::open(&context["construction"],operative::field(context,"job")?,true)?;
        let signed=read(&work,"association-intent.json",b)?.ok_or("E_INTEGRITY: actual external association intent missing")?;
        if signed!=checkpoint.native_state["externalAssociation"]{return Err("E_INTEGRITY: association intent and task checkpoint differ".into());}
        let intent=verify(&signed,self.source.namespace(),INTENT,&self.trust,b)?;
        bind_intent(&intent,&spec,configuration,self.source.namespace(),self.source.revision())?;
        if intent["issuer"]!=issuer{return Err("E_AUTHORITY: association host issuer changed".into());}
        let operation=operative::field(q,"operation")?;
        let previous=read(&work,"association-receipt.json",b)?;
        if operation=="externalAssociationPreflight"{
            if previous.is_some(){return Err("E_STATE: terminal external receipt already retained; reconcile snapshot instead".into());}
            let body=json!({"run":run["id"],"scope":run["scope"],"task":task,"nativeNamespace":intent["nativeNamespace"],
                "intentDigest":operative::digest(INTENT,&intent)?,"requestDigest":operative::digest("collection-external-request",&intent["externalRequest"])?});
            let verified=if q["proof"].is_null(){false}else{b.charge(6_400_000,0)?;verify_statement(&self.trust,&issuer,PREFLIGHT,&body,&q["proof"])?;true};
            let result=json!({"body":body,"digest":operative::digest(PREFLIGHT,&body)?,"issuer":issuer,"verifiedHostKey":verified});
            b.output(&result)?;return Ok(result);
        }
        let actual=if operation=="externalAssociationReceiptDigest"{&q["receipt"]}else{&q["receipt"]["body"]["receipt"]};
        let body=receipt_body(&intent,actual)?;
        if operation=="externalAssociationReceiptDigest"{
            let result=json!({"body":body,"digest":operative::digest(RECEIPT,&body)?,"issuer":issuer,"signatureRequired":true});
            b.output(&result)?;return Ok(result);
        }
        if operation!="externalAssociationHandoff"||q["receipt"]["body"]!=body{return Err("E_INTEGRITY: association receipt body mismatch".into());}
        b.charge(6_400_000,0)?;
        verify_statement(&self.trust,&issuer,RECEIPT,&body,&q["receipt"]["proof"])?;
        if let Some(previous)=previous{
            if previous!=q["receipt"]{return Err("E_CONFLICT: terminal authoritative association receipt already retained".into());}
        }else if actual["state"]!="pending"{retain(&work,"association-receipt.json",&q["receipt"],b)?;}
        let result=json!({"protocol":"asterion.native-collection/1","run":run["id"],"task":task,"phase":"association",
            "externalAssociation":signed,"externalReceipt":q["receipt"],"populationComplete":false,"localCanonicalWrite":false});
        b.output(&result)?;Ok(result)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn source_revision_rebase_requires_identical_facts_and_prior_association(){
        let frozen=json!({"sourceRecord":{"canonicalNamespace":"CH","canonicalId":"CH000001","revision":"r1",
            "payload":{"name":"original","series":"SE000001","character":{"namespace":"owner","revision":"v1"},"maintenance":{"verification":"proof"},"associationStatus":"associated"}}});
        let mut current=frozen.clone();current["sourceRecord"]["revision"]=json!("r2");
        assert_eq!(association_source_rebase(&frozen,&current).unwrap()["revisionOnly"],true);
        for (field,value) in [("name",json!("different")),("series",json!("SE000002")),("maintenance",json!({"verification":"other"})),("character",json!({"namespace":"owner","revision":"v2"}))]{
            let mut changed=current.clone();changed["sourceRecord"]["payload"][field]=value;
            assert!(association_source_rebase(&frozen,&changed).is_err());
        }
    }
    #[test]fn association_receipt_cannot_allocate_another_identity(){
        let intent=json!({"identity":"CH000001","externalRequest":{"mutation":{"idempotencyKey":"same","expectedRevision":"old"}}});
        let receipt=json!({"state":"committed","idempotencyKey":"same","mutationDigest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "previousRevision":"old","revision":"new","receiptId":"receipt","atomic":true,"duplicateDetectionPerformed":true,"relationshipsResolved":true,
            "effects":[{"canonicalNamespace":"CH","canonicalId":"CH000002","entryRevision":"new-entry"}]});
        assert!(receipt_body(&intent,&receipt).is_err());
    }
}
