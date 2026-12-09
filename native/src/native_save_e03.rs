//! Explicit owner-only publication of an actual locally retained E03 scene.
//! The same native staging and append writer build both candidate and commit;
//! conventional GLB bytes are streamed from the verified, live artifact.
use super::*;
use sha2::{Digest as HashDigest,Sha256};
const PAGE:u64=1<<20;

fn save_id(owner:NamespaceId,origin:&str,role:&str)->SemanticId{
    let hash=Digest::domain(b"ordinary-e03-saved-scene-id/v1",format!("{origin}\0{role}").as_bytes());
    let mut local=[0u8;16];local.copy_from_slice(&hash.0[..16]);
    local[6]=(local[6]&15)|0x40;local[8]=(local[8]&63)|0x80;
    SemanticId{namespace:owner,local}
}
fn record(owner:&str,id:&str,kind:&str,payload:Value)->Value{
    json!({"id":id,"kind":"Object","type":kind,"authority":owner,"payload":payload})
}

impl NativeSession{
    pub(super) fn native_scene_save_offer(&self,result:&Value)->Option<Value>{
        if !self.edit||self.signing.is_none()||self.output_only||
            self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(3))||
            result["namespace"]!=self.source.namespace()||result["revision"]!=self.source.revision(){return None;}
        let outputs=result["outputs"].as_array().filter(|rows|rows.len()==1)?;
        let id=outputs[0]["object"].as_str()?;
        let item=self.generated.get(id)?;
        let body=&item["payload"];
        if item["type"]!="media:mesh"||body["consumption"]!=json!([]){return None;}
        self.retained_output_right(id,body,"local").ok()?;
        self.retained_output_right(id,body,"export").ok()?;
        let resource=body["resource"].as_str()?;
        let construction=body["construction"].as_str()?;
        let (artifact,_)=self.retained_local_e03_media(resource).ok()?;
        let constructed=self.generated.get(construction)?;
        let payload=&constructed["payload"];
        if constructed["type"]!="owned:E03-construction"||payload["consumption"]!=json!([])||
            artifact["construction"]!=construction||payload["exportVerification"]["state"]!="verified-structure"||
            payload["exportVerification"]["sourceSha256"]!=artifact["sha256"]||payload["asset"]["lengthUnit"]!="m"||
            payload["asset"]["components"].as_array().is_none_or(Vec::is_empty)||
            !self.source.reader.manifest().manifest.exports.contains_key(payload["surfaceProducer"].as_str()?){
            return None;
        }
        let exports=body["exports"].as_array().filter(|rows|rows.len()==1)?;
        if exports[0]["format"]!="glb"||exports[0]["resource"]!=resource{return None;}
        Some(json!({"object":id,"namespace":self.source.namespace(),"revision":self.source.revision()}))
    }

    fn retained_local_e03_media(&self,id:&str)->Result<(&Value,&NativeBuffer)>{
        let row=self.generated.get(id).ok_or("E_REFERENT: actual locally retained geometry artifact")?;
        let payload=&row["payload"];
        if row["type"]!="native:resource"||payload["mime"]!="model/gltf-binary"||
            payload["originRevision"]!=self.source.revision()||payload["consumption"]!=json!([]){
            return Err("E_SCOPE: native scene Save currently accepts only local source-owned GLB production".into());
        }
        self.retained_output_right(id,payload,"local")?;
        self.retained_output_right(id,payload,"export")?;
        let buffer=self.artifacts.get(id).ok_or("E_REFERENT: actual locally retained GLB bytes")?;
        if payload["size"].as_u64()!=Some(buffer.len())||buffer.len()<28{return Err("E_INTEGRITY: actual retained E03 GLB extent".into());}
        Ok((payload,buffer))
    }

    /// Reopen the exact host-owned transient artifact on both candidate
    /// staging and guarded publication. Never accept bytes or a pathname
    /// supplied by the file, or encode the complete GLB into a JSON array.
    pub(super) fn write_saved_e03_media(&self,writer:&mut Writer,snapshot:&Value,b:&mut Budget<'_>)->Result<()>{
        let Some(media)=snapshot.get("retainedE03Media")else{return Ok(());};
        if self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(3)){
            return Err("E_SCOPE: retained native scene Save is an E03-only owner effect".into());
        }
        let origin=operative::field(media,"actualResource")?;
        let target=operative::field(media,"savedResource")?;
        let (actual,buffer)=self.retained_local_e03_media(origin)?;
        let saved=&snapshot["objects"][target];
        let descriptor=&saved["payload"];
        if saved["type"]!="native:resource"||saved["authority"]!=self.source.namespace()||
            descriptor["mime"]!=actual["mime"]||descriptor["size"]!=actual["size"]||
            descriptor["sha256"]!=actual["sha256"]||descriptor["sourceProduction"]["resource"]!=origin{
            return Err("E_INTEGRITY: exact staged native scene byte binding".into());
        }
        let rows=descriptor["chunks"].as_array().ok_or("E_TYPE: saved E03 GLB page descriptors")?;
        if rows.len() as u64!=buffer.len().div_ceil(PAGE){return Err("E_INTEGRITY: saved GLB page count".into());}
        let mut total=Sha256::new();
        for (i,row) in rows.iter().enumerate(){
            b.check()?;
            let start=(i as u64).checked_mul(PAGE).ok_or("E_LIMIT: saved GLB page offset")?;
            let end=start.checked_add(PAGE).ok_or("E_LIMIT: saved GLB page end")?.min(buffer.len());
            let _page=self.reserve_external((end-start).checked_mul(2).ok_or("E_LIMIT: simultaneous saved GLB input and encoder")?)?;
            let bytes=buffer.read(start,end,b)?;
            b.charge((end-start).checked_mul(2).ok_or("E_LIMIT: native GLB validation work")?,0)?;
            let hash=Digest::chunk(ChunkKind::NATIVE,&bytes);
            if row["chunk"]!=hash.to_string()||row["kind"]!=ChunkKind::NATIVE.0||row["bytes"]!=end-start{
                return Err("E_INTEGRITY: saved GLB page digest or extent changed before publication".into());
            }
            total.update(&bytes);
            if crate::native_storage::put(writer,ChunkKind::NATIVE,&bytes,b)?!=hash{
                return Err("E_INTEGRITY: staged GLB page digest differs".into());
            }
        }
        if actual["sha256"]!=format!("{:x}",total.finalize()){
            return Err("E_INTEGRITY: whole actual retained GLB digest changed".into());
        }
        Ok(())
    }

    pub(super) fn save_local_e03_scene(&mut self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        if !self.edit||self.signing.is_none()||self.foreign_request(q)||
            self.source.reader.manifest().manifest.profile!=Some(Profile::Executable(3)){
            return Err("E_AUTHORITY: native retained scene Save needs the current E03 source owner".into());
        }
        let operation=operative::field(q,"operation")?;
        if !matches!(operation,"prepare"|"commit"){return Err("E_OPERATION: native scene Save".into());}
        if operation=="commit"&&q["publicationGrant"]!=true{return Err("E_PERMISSION: explicit owner grant for native scene publication".into());}
        let expected=operative::field(q,"expected")?.to_owned();
        if expected!=self.source.revision(){return Err("E_STALE: select the exact live source revision before Save".into());}
        let output_id=operative::field(q,"object")?;
        let output=self.generated.get(output_id).ok_or("E_REFERENT: select an actual current E03 production")?;
        let result=&output["payload"];
        if output["type"]!="media:mesh"||result["consumption"]!=json!([]){
            return Err("E_SCOPE: this Save can publish only a local source-owned editable geometry production".into());
        }
        self.retained_output_right(output_id,result,"local")?;
        self.retained_output_right(output_id,result,"export")?;
        let old_construction=operative::field(result,"construction")?;
        let old_resource=operative::field(result,"resource")?;
        let (artifact,buffer)=self.retained_local_e03_media(old_resource)?;
        let construction=self.generated.get(old_construction).ok_or("E_REFERENT: actual verified E03 construction")?;
        let payload=&construction["payload"];
        let producer=operative::field(payload,"surfaceProducer")?;
        if construction["type"]!="owned:E03-construction"||payload["consumption"]!=json!([])||
            !self.source.reader.manifest().manifest.exports.contains_key(producer)||
            payload["exportVerification"]["state"]!="verified-structure"||payload["exportVerification"]["sourceSha256"]!=artifact["sha256"]||
            artifact["construction"]!=old_construction||payload["asset"]["lengthUnit"]!="m"||
            payload["asset"]["components"].as_array().is_none_or(Vec::is_empty){
            return Err("E_EVIDENCE: the exact independent conventional readback and native metric construction must be retained".into());
        }
        let export=result["exports"].as_array().filter(|rows|rows.len()==1).and_then(|rows|rows.first())
            .filter(|row|row["format"]=="glb"&&row["resource"]==old_resource)
            .ok_or("E_EVIDENCE: exact retained producer GLB export")?;
        let owner=self.source.reader.manifest().manifest.namespace;
        let namespace=owner.to_string();
        let output_id_new=save_id(owner,output_id,"result").to_string();
        let construction_id=save_id(owner,output_id,"construction").to_string();
        let resource_id=save_id(owner,output_id,"glb").to_string();
        let catalogue_id=save_id(owner,output_id,"catalogue").to_string();
        let pages=buffer.len().div_ceil(PAGE);
        let projection=[result,payload,artifact,export].iter().try_fold(0u64,|held,value|->Result<u64>{
            let extent=crate::native_program::value_bytes(value,b.limits.memory_bytes,0)?;
            held.checked_add(extent).ok_or_else(||"E_LIMIT: owned scene Save payload projection".into())
        })?;
        let admission=projection.checked_mul(5).and_then(|n|n.checked_add(pages.checked_mul(3072)?))
            .and_then(|n|n.checked_add(65536)).filter(|n|*n<=b.limits.memory_bytes/2)
            .ok_or("E_RESOURCE_EXHAUSTED: actual native scene, GLB pages and coexistence with staging")?;
        let projected=self.reserve_external(admission)?;
        b.charge(admission.div_ceil(16)+1,0)?;
        let mut chunks=Vec::new();chunks.try_reserve_exact(usize::try_from(pages)?)?;
        for index in 0..pages{
            let start=index.checked_mul(PAGE).ok_or("E_LIMIT: native Save GLB page offset")?;
            let end=start.checked_add(PAGE).ok_or("E_LIMIT: native Save GLB page end")?.min(buffer.len());
            let _page=self.reserve_external(end-start)?;
            let bytes=buffer.read(start,end,b)?;b.charge((end-start).div_ceil(16)+1,0)?;
            chunks.push(json!({"chunk":Digest::chunk(ChunkKind::NATIVE,&bytes).to_string(),"kind":ChunkKind::NATIVE.0,"bytes":end-start}));
        }
        let origin=json!({"namespace":namespace,"revision":expected,"producer":producer,"object":output_id,
            "construction":old_construction,"resource":old_resource,"glbSha256":artifact["sha256"]});
        let mut saved_mesh=result.clone();
        let mut saved_native=payload.clone();
        for item in [&mut saved_mesh,&mut saved_native]{
            let object=item.as_object_mut().ok_or("E_TYPE: saved actual E03 result")?;
            for field in ["consumption","outputRights"]{object.remove(field);}
            object.insert("sourceProduction".into(),origin.clone());
        }
        saved_mesh["resource"]=json!(resource_id);saved_mesh["construction"]=json!(construction_id);
        saved_mesh["exports"][0]["resource"]=json!(resource_id);
        let resource=record(&namespace,&resource_id,"native:resource",json!({"size":artifact["size"],"mime":artifact["mime"],
            "sha256":artifact["sha256"],"filename":export["filename"],"construction":construction_id,"chunks":chunks,
            "sourceProduction":origin}));
        let catalogue=record(&namespace,&catalogue_id,"owned:E03-editable-scene-reference",json!({
            "title":result["title"],"construction":construction_id,"producer":producer,"representation":"editable-metric-scene",
            "sourceProduction":origin}));
        let origin_id=old_resource.to_owned();
        let baseline_budget=b.limits.memory_bytes.checked_sub(admission).filter(|n|*n>=65536)
            .ok_or("E_RESOURCE_EXHAUSTED: staged baseline and owned scene outputs")?;
        let before=b.with_memory_cap(baseline_budget,|b|self.snapshot_source_bounded(&self.source,None,b))?;
        let needed=crate::native_program::value_bytes(&before,baseline_budget,0)?.checked_mul(2)
            .filter(|n|n.checked_add(admission).is_some_and(|total|total<=b.limits.memory_bytes/2))
            .ok_or("E_RESOURCE_EXHAUSTED: staged baseline and owned scene outputs")?;
        let reserved=self.reserve_external(needed)?;
        let mut candidate=before.clone();
        let objects=candidate["objects"].as_object_mut().ok_or("E_TYPE: current E03 profile objects")?;
        let mut affected=BTreeSet::new();
        for item in [record(&namespace,&output_id_new,"media:mesh",saved_mesh),
            record(&namespace,&construction_id,"owned:E03-construction",saved_native),resource,catalogue]{
            let id=operative::field(&item,"id")?.to_owned();
            if self.generated.contains_key(&id)||self.source.record("objects",&id,b)?.is_some()||objects.insert(id.clone(),item).is_some(){
                return Err("E_CONFLICT: saved geometry identity already exists; inspect the current head before reattempting".into());
            }
            affected.insert(id);
        }
        candidate["retainedE03Media"]=json!({"actualResource":origin_id,"savedResource":resource_id});
        let required=before["mandatoryReconciliation"].as_array().into_iter().flatten().map(|value|
            value.as_str().map(str::to_owned).ok_or("E_TYPE: signed E03 reconciliation operation")).collect::<std::result::Result<BTreeSet<_>,_>>()?;
        // Private staging takes its own exact reservation for these same
        // two trees and the native writer, without double-counting copies.
        drop(projected);drop(reserved);
        let protected=self.validate_staged_behavior(&before,&candidate,&affected,&required,b,cancel)?;
        candidate["stagedBehaviorAdmission"]=protected;
        let candidate_revision=candidate["stagedBehaviorAdmission"]["candidate"].clone();
        let ids=json!({"object":output_id_new,"construction":construction_id,"catalogue":catalogue_id,"resource":resource_id});
        if operation=="prepare"{
            let result=json!({"status":"staged","namespace":namespace,"revision":expected,"candidateRevision":candidate_revision,
                "savedScene":ids,"published":false});
            b.output(&result)?;return Ok(result);
        }
        if q["candidateRevision"]!=candidate_revision{return Err("E_CONFLICT: confirm the exact privately staged scene revision before publishing".into());}
        drop(before);
        let mut result=self.publish(&candidate,&expected,b)?;
        result["savedScene"]=ids;result["candidateRevision"]=candidate_revision;
        Ok(result)
    }
}
