//! Signed private retention of actual Creator-generated clinical views.
//! Study registration/qualification is independent and never implied here.
use super::*;

struct TemporaryStudy(PathBuf);
impl Drop for TemporaryStudy{
    fn drop(&mut self){let _=std::fs::remove_file(&self.0);}
}

fn study_id(owner:&str,pin:&str,label:&str)->Result<String>{
    let value=operative::digest("native-private-clinical-study-object",&json!([owner,pin,label]))?;
    let id=format!("{owner}:{}-{}-4{}-8{}-{}",&value[0..8],&value[8..12],&value[13..16],&value[17..20],&value[20..32]);
    SemanticId::from_str(&id)?;
    Ok(id)
}

impl NativeSession{
    pub(super) fn creator_clinical_panel(&self,work:&Work,configuration:&Value,state:&Value,q:&Value,
            b:&mut Budget<'_>,cancel:&Arc<AtomicBool>)->Result<Value>{
        if configuration["privateClinicalPanelStageGrant"]!=true||
            q.as_object().is_none_or(|fields|fields.keys().any(|key|!matches!(key.as_str(),
                "method"|"operation"|"job"|"attachment"|"seed"|"budget"|"maximumReplyBytes"))){
            return Err("E_PERMISSION: separately owner-granted private clinical study staging".into());
        }
        let candidate=&state["candidate"];
        let ns=operative::field(candidate,"namespace")?;
        let revision=operative::field(candidate,"revision")?;
        let base=Path::new(operative::field(candidate,"candidateFile")?);
        let target=target(configuration,&state["request"])?;
        if state["publication"]["published"]==true||candidate["state"]!="private_unpublished_candidate"||
            candidate["profile"]!="K01"||base.parent()!=Some(work.root.as_path())||
            target["namespace"]!=ns||Path::new(operative::field(target,"path")?)==base{
            return Err("E_AUTHORITY: panel staging may extend only the exact existing unpublished Character copy".into());
        }
        let maximum=configuration["maximumCandidateBytes"].as_u64().ok_or("E_RESOURCE: native clinical panel extent")?;
        let seed=q["seed"].as_i64().ok_or("E_TYPE: exact common independently constructed study seed")?;
        let step=|view:&str|json!({"method":"nativeCreator","operation":"clinicalCandidateStudy",
            "job":q["job"],"seed":seed,"view":view,"attachment":q["attachment"]});
        // Each perspective is authored by its own actual owned drawing
        // invocation, never a bitmap projection of the fitted body.
        let mut fit=self.creator_clinical_candidate_study(work,configuration,state,&step("fit"),b,cancel)?;
        let limit=b.limits.memory_bytes.min(self.available_memory()?);
        let first=crate::native_program::value_bytes(&fit,limit,0)?;
        let second_grant=limit.checked_sub(first).filter(|n|*n>=1<<20)
            .ok_or("E_RESOURCE_EXHAUSTED: two retained native clinical views")?;
        let _first=self.reserve_external(first)?;
        let mut held=b.with_memory_cap(second_grant,|b|
            self.creator_clinical_candidate_study(work,configuration,state,&step("heldout"),b,cancel))?;
        let second=crate::native_program::value_bytes(&held,second_grant,0)?;
        let _second=self.reserve_external(second)?;
        let live=second.checked_add(first)
            .ok_or("E_LIMIT: retained clinical panel memory")?;
        let stage_memory=limit.checked_sub(live).filter(|n|*n>=1<<20)
            .ok_or("E_RESOURCE_EXHAUSTED: panel staging while native views remain live")?;
        let lineage=fit["sourceCandidate"].clone();
        let authority=fit["producer"].clone();
        let raw_digest=|capture:&Value|->Result<String>{
            Ok(operative::field(&capture["result"]["artifacts"][0],"sha256")?.to_owned())
        };
        let images=[raw_digest(&fit)?,raw_digest(&held)?];
        if held["sourceCandidate"]!=lineage||held["producer"]!=authority||lineage["revision"]!=revision||
            lineage["namespace"]!=ns||fit["cameraProvenance"]["view"]!="fit"||held["cameraProvenance"]["view"]!="heldout"||
            fit["cameraProvenance"]["capture"]==held["cameraProvenance"]["capture"]||images[0]==images[1]{
            return Err("E_EVIDENCE: independently authored clinical views must use the same body and two distinct actual cameras and results".into());
        }
        let bind=json!({"source":lineage,"producer":authority,"images":images,"seed":seed,
            "originalCameras":[fit["cameraProvenance"],held["cameraProvenance"]]});
        let pin=operative::digest("native-private-clinical-panel",&bind)?;
        let panel_id=study_id(ns,&pin,"panel")?;
        let stable=work.root.join(format!("clinical-panel-{pin}.asterion"));
        let missing=match std::fs::symlink_metadata(&stable){
            Ok(m)if m.file_type().is_file()=>false,
            Ok(_)=>return Err("E_PERMISSION: private clinical panel is not an ordinary retained file".into()),
            Err(e)if e.kind()==std::io::ErrorKind::NotFound=>true,
            Err(e)=>return Err(e.into())
        };
        if missing{
            work.admit_growth(maximum.checked_mul(2).ok_or("E_LIMIT: private panel staging overlap")?,b)?;
            let temp=work.root.join(format!("clinical-stage-{pin}-{}",NamespaceId::mint()?));
            let _clean=TemporaryStudy(temp.clone());
            let mut chunks=Vec::new();let mut roots=Vec::new();let mut projected_bytes=4096u64;
            let mut objects=serde_json::Map::new();let mut views=Vec::new();
            for (index,capture) in [&mut fit,&mut held].into_iter().enumerate(){
                let role=["fit","heldout"][index];
                let construction=operative::field(&capture["result"],"construction")?.to_owned();
                let rows=capture["result"]["objects"].as_array_mut().ok_or("E_TYPE: actual editable drawing rows")?;
                let row=rows.iter_mut().find(|r|r["id"]==construction&&r["type"]=="owned:E01-construction")
                    .ok_or("E_EVIDENCE: actual editable clinical construction is unavailable")?;
                let mut native=row["payload"]["native"].take();
                if native.as_object().is_none_or(|r|r.get("nativeConstruction").is_none()){
                    return Err("E_EVIDENCE: clinical panel does not accept a flattened study in place of its native drawing".into());
                }
                let width=native["width"].as_u64().filter(|n|*n>0&&*n<=16384).ok_or("E_MEDIA: native clinical canvas width")?;
                let height=native["height"].as_u64().filter(|n|*n>0&&*n<=16384).ok_or("E_MEDIA: native clinical canvas height")?;
                b.charge(width.checked_mul(height).ok_or("E_LIMIT: retained clinical canvas")?.div_ceil(64),0)?;
                let art=&mut capture["result"]["artifacts"][0];
                let values=art["bytes"]["nativeBytes"].take();
                let raw=values.as_array().ok_or("E_EVIDENCE: original produced clinical PNG bytes")?;
                let block=(stage_memory/256).min(1<<20);
                if block<4096||raw.len()as u64>maximum/4{
                    return Err("E_RESOURCE_EXHAUSTED: actual clinical PNG write grant".into());
                }
                let mut spans=Vec::new();
                for slice in raw.chunks(usize::try_from(block)?){
                    projected_bytes=projected_bytes.checked_add((slice.len()as u64).checked_mul(64)
                        .and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: projected clinical PNG write")?)
                        .filter(|n|*n<=stage_memory/2).ok_or("E_RESOURCE_EXHAUSTED: bounded clinical artifact staging")?;
                    b.charge((slice.len()as u64).checked_mul(8).ok_or("E_LIMIT: clinical PNG staging work")?,0)?;
                    let bytes:Vec<u8>=slice.iter().map(|x|x.as_u64().and_then(|v|u8::try_from(v).ok())
                        .ok_or_else(||"E_TYPE: actual clinical PNG octet".into())).collect::<Result<_>>()?;
                    let digest=Digest::chunk(ChunkKind::NATIVE,&bytes).to_string();
                    use sha2::{Digest as HashDigest,Sha256};
                    let hash=format!("{:x}",Sha256::digest(&bytes));
                    chunks.push(json!({"kind":ChunkKind::NATIVE.0,"bytes":bytes,
                        "expectedDigest":digest,"expectedSha256":hash}));
                    roots.push(digest.clone());
                    spans.push(json!({"chunk":digest,"kind":ChunkKind::NATIVE.0,"bytes":slice.len()}));
                }
                let resource=study_id(ns,&pin,&format!("{role}-png"))?;
                let object=study_id(ns,&pin,role)?;
                objects.insert(resource.clone(),json!({"id":resource,"kind":"Object","type":"media:image","authority":ns,
                    "payload":{"mime":"image/png","size":raw.len(),"sha256":images[index],"chunks":spans,
                        "width":width,"height":height,"origin":"asterion-developed-unaccepted-clinical-study"}}));
                let pose=native["nativeConstruction"].get("state").is_some();
                if !pose{return Err("E_EVIDENCE: clinical editable construction state is absent".into());}
                // These are the already materialized image-plane primitives
                // of this new drawing. Do not relabel its 3D analytic state
                // or project the original body to manufacture a study path.
                let visible=json!({"frame":format!("native-private-clinical-{role}-pixels"),"units":"px",
                    "width":width,"height":height,"background":native["background"],"colorSpace":native["colorSpace"],
                    "regions":native["regions"],"paths":native["paths"],"layers":native["layers"]});
                let mut editable=visible;
                editable["native"]=native.take();editable["resource"]=json!(resource);
                editable["camera"]=capture["cameraProvenance"].clone();
                editable["sourceCandidate"]=lineage.clone();editable["producer"]=authority.clone();
                editable["producerConstruction"]=json!(construction);
                editable["producerReceiptDigest"]=json!(operative::digest("native-clinical-producer-receipt",&capture["nativeReceipt"])?);
                editable["appearanceAndLandmarkRegistration"]=json!("awaiting-independent-enrollment");
                editable["empiricalAcceptance"]=json!(false);
                objects.insert(object.clone(),json!({"id":object,"kind":"Object","type":"character:unaccepted-native-clinical-view","authority":ns,
                    "payload":editable}));
                views.push(json!({"role":role,"study":object,"resource":resource,
                    "bounds":[if index==0{10}else{512},10,478,980],"canvas":[width,height]}));
            }
            objects.insert(panel_id.clone(),json!({"id":panel_id,"kind":"Object","type":"character:unaccepted-native-clinical-panel",

                "authority":ns,"payload":{"source":lineage,"studies":views,"layout":"retained-two-native-editable-viewports",
                    "canonical":false,"independentAnatomicalAndPaletteAcceptance":"pending"}}));
            let mut options=trust_options(&self.trust);
            options["construct"]=json!(true);options["edit"]=json!(true);
            options["signingKeyFile"]=target["signingKeyFile"].clone();options["authorityEpoch"]=target["authorityEpoch"].clone();
            options["path"]=json!(base);options["baseFile"]=json!(base);options["expectedRevision"]=json!(revision);
            options["stagingPath"]=json!(temp);options["namespace"]=json!(ns);options["profile"]=json!("K01");
            options["maximumCandidateBytes"]=json!(maximum);
            options["chunks"]=json!(chunks);options["ownedRoots"]=json!(roots);options["evidenceRoots"]=json!([]);
            options["validationReceipts"]=json!([]);options["exports"]=json!({});
            options["records"]=json!({"objects":objects,"assertions":{},"relations":{},"mechanisms":{}});
            options["budget"]=serde_json::to_value(&b.limits)?;
            let staging_extent=crate::native_program::value_bytes(&options,stage_memory,0)?;
            let spare=stage_memory.checked_sub(staging_extent).filter(|n|*n>=1<<20)
                .ok_or("E_RESOURCE_EXHAUSTED: signed private clinical panel request and staging workspace")?;
            let _retained=self.reserve_external(staging_extent)?;
            let staged=b.with_memory_cap(spare,|b|crate::native_construct::stage_candidate_metered(&options,cancel,b))?;
            if staged["published"]!=false||staged["namespace"]!=ns{return Err("E_INTEGRITY: only a private same-owner clinical panel copy may be staged".into());}
            std::fs::hard_link(&temp,&stable)?;operative::durable::sync_directory(&work.root)?;
        }
        let read=memory::open_reader(&stable,None,false,&self.trust,0,b)?;
        if read.authority()!=AuthorityState::Authorized||read.manifest().manifest.namespace.to_string()!=ns||
            read.manifest().manifest.profile!=Some(Profile::Knowledge(1))||
            read.manifest().manifest.parents!=vec![Digest::from_str(revision)?]{
            return Err("E_INTEGRITY: private clinical panel lost its exact independently inspectable Character parent".into());
        }
        let read=PackageSnapshot::new(Arc::new(read));
        let panel=read.record("objects",&panel_id,b)?.ok_or("E_INCOMPLETE: signed private clinical panel")?;
        if panel["type"]!="character:unaccepted-native-clinical-panel"||panel["payload"]["source"]!=lineage||
            panel["payload"]["canonical"]!=false||panel["payload"]["studies"].as_array().is_none_or(|rows|rows.len()!=2){
            return Err("E_INTEGRITY: private clinical panel is not the actual signed unaccepted pair".into());
        }
        for (i,view) in panel["payload"]["studies"].as_array().unwrap().iter().enumerate(){
            let resource=read.record("objects",operative::field(view,"resource")?,b)?.ok_or("E_INCOMPLETE: retained clinical bytes")?;
            let art=read.record("objects",operative::field(view,"study")?,b)?.ok_or("E_INCOMPLETE: retained editable clinical object")?;
            if resource["payload"]["sha256"]!=images[i]||art["payload"]["resource"]!=view["resource"]||
                art["payload"]["sourceCandidate"]!=lineage||art["payload"]["empiricalAcceptance"]!=false{
                return Err("E_INTEGRITY: private clinical panel changed its exact editable views or native artifact lineage".into());
            }
        }
        let (sha,bytes)=store::digest_file(&stable,maximum,b)?;
        let result=json!({"schema":"asterion.native-creator-private-clinical-panel/1","job":state["id"],
            "candidateFile":stable,"candidateSha256":sha,"candidateBytes":bytes,"namespace":ns,
            "revision":read.revision(),"manifestChunk":read.reader.manifest().chunk_digest()?.to_string(),
            "object":panel_id,"sourceCandidate":lineage,"views":panel["payload"]["studies"],
            "published":false,"canonicalMutation":false,"independentAnatomicalAndPaletteAcceptance":"pending"});
        b.output(&result)?;b.check()?;
        Ok(result)
    }
}
