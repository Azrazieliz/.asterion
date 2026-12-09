//! Independent clothing/equipment weights in an already registered Character
//! pose bank. The captured garment is never replaced with the body surface.
use super::*;

pub(super) fn acquire(element:&Value,body:&Value,records:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let output=b.with_live_scope(|b|->Result<Value>{
        let owner=key(&policy["elementIdentity"])?;
        let source=&element["native"];
        let rig=&body["nativeRiggedBody"];
        if policy["schema"]!="asterion.character-independently-measured-element-rig/1"
            ||element["element"]!=owner||element["role"]!=policy["elementRole"]||element["canonicalMutation"]!=false
            ||source["isolation"]["owner"]!=owner||source["isolation"]["bodyGeometryIncluded"]!=false
            ||source["space"]!="world"||source["units"]!="m"||source["frame"]!=rig["frame"]||!source["transform"].is_null()
            ||source["weights"].as_array().is_some_and(|v|!v.is_empty())
            ||source["joint_indices"].as_array().is_some_and(|v|!v.is_empty())
            ||body["state"]!="exact-body-rig-bound-to-independently-measured-alternate-poses"||body["canonicalMutation"]!=false
            ||body["restPoseSha256"]!=policy["registeredRestPoseSha256"]||body["characterForm"]!=policy["characterForm"]
            ||body["actualRigCatalogDigest"]!=policy["bodyRigCatalogDigest"]||body["bindingGeometryDigest"]!=policy["bodyGeometryDigest"]{
            return Err("E_SCOPE: separately isolated garment at the exact registered Character rest geometry and rig".into());
        }
        let rest_digest=digest("K01-independent-isolated-element-rig-rest/v1",source,b,c)?;
        if rest_digest!=digest_pin(&policy["restElementDigest"])?{return Err("E_STALE: measured garment poses address different isolated original native geometry".into());}
        let shape_policy=&policy["fitting"];
        let s=Settings::read(shape_policy)?;
        let search=PaletteSearch::read(shape_policy)?;
        let registered=body["measuredPoseLibrary"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: actual retained original Character pose controls")?;
        let captures=records.as_array().filter(|v|(3..=16).contains(&v.len())).ok_or("E_EVIDENCE: original independently captured fit and held-out garment states")?;
        if policy["captures"].as_object().is_none_or(|v|v.len()!=captures.len()){return Err("E_EVIDENCE: exact complete enrolled garment capture group".into());}
        let owner_sources=body["sourceRigCapturePins"].as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: independent Character pose authority")?;
        let mut occupied=BTreeSet::new();
        for pin in owner_sources{
            b.charge(16,c)?;b.reserve(128)?;occupied.insert(key(pin)?);
        }
        // A renamed capture must not enter this independent fit under the
        // same exact mesh or already-used original evidence/appearance role.
        occupied.insert(key(&element["evidenceRoot"])?);
        for role in ["bareGeometryOriginals","equippedGeometryOriginals","independentObservations"]{
            if let Some(rows)=element["acquisition"][role].as_array(){for row in rows{
                for key_ in ["sourceMediaSha256","sha256","evidenceRoot","sourceWork","fitRoot","root"]{
                    if let Some(value)=row[key_].as_str(){b.charge(16,c)?;b.reserve(128)?;occupied.insert(value);}
                }
                for value in row["captureLineage"].as_array().into_iter().flatten(){b.charge(16,c)?;b.reserve(128)?;occupied.insert(key(value)?);}
                for member in ["bareOriginal","equippedOriginal"]{for field in ["sourceRoot","captureRoot","sha256","sourceWork"]{
                    if let Some(value)=row[member][field].as_str(){b.charge(16,c)?;b.reserve(128)?;occupied.insert(value);}
                }}
            }}
        }
        let detach=&element["acquisition"]["detachedOriginal"];
        for field in ["sourceWork","evidenceRoot","sourceMediaSha256"]{
            if let Some(value)=detach[field].as_str(){b.charge(16,c)?;b.reserve(128)?;occupied.insert(value);}
        }
        let mut selected=Vec::new();let mut fit_count=0;let mut heldout_count=0;let mut seen=BTreeSet::new();let mut observed_ids=BTreeSet::new();
        for capture in captures{
            b.charge(64,c)?;
            let root=key(&capture["evidenceRoot"])?;
            let pin=&policy["captures"][root];
            if capture["schema"]!="asterion.character-independent-measured-element-pose/1"||capture["elementIdentity"]!=owner
                ||capture["characterForm"]!=policy["characterForm"]||capture["bodyRigCatalogDigest"]!=policy["bodyRigCatalogDigest"]
                ||capture["bodyGeometryDigest"]!=policy["bodyGeometryDigest"]||capture["restElementDigest"]!=rest_digest
                ||capture["equippedConfigurationSha256"]!=policy["equippedConfigurationSha256"]
                ||capture["frame"]!=rig["frame"]||capture["units"]!="m"||capture["measurementState"]!="source-asserted-measured-isolated-element"
                ||["sourceMediaSha256","partition","registeredPoseSha256","controlDigest"].into_iter().any(|k|capture[k]!=pin[k]){
                return Err("E_EVIDENCE: original element observation is outside the exact independent captured pose admission".into());
            }
            let mut origins=BTreeSet::new();source_identity(capture,&mut origins,b,c)?;
            if origins.iter().any(|pin|seen.contains(pin)||occupied.contains(pin)){return Err("E_EVIDENCE: clothing observations overlap body, other captured garment or rest-source evidence".into());}
            seen.extend(origins);
            let mut found=None;
            for row in registered{
                b.charge(24,c)?;
                if row["id"]==capture["registeredPoseSha256"]{
                    if found.is_some(){return Err("E_INVARIANT: duplicate retained Character pose identity".into());}
                    found=Some(row);
                }
            }
            let found=found.ok_or("E_EVIDENCE: exact already observed Character pose not available for garment capture")?;
            if !observed_ids.insert(digest_pin(&found["id"])?)||found["partition"]!=capture["partition"]
                ||(!capture["controlDigest"].is_null()&&found["controlDigest"]!=capture["controlDigest"])
                ||digest("K01-measured-body-alternate-local-pose/v1",&found["joints"],b,c)?!=found["controlDigest"].as_str().ok_or("E_EVIDENCE: original retained pose controls")?{
                return Err("E_EVIDENCE: garment cannot substitute pose controls or promote a Character fit pose to independent validation".into());
            }
            let bytes=crate::native_program::value_bytes(found,b.max_bytes.saturating_sub(b.live_bytes),0)?;
            b.reserve(bytes.checked_add(256).ok_or("E_LIMIT: actual independent garment pose controls")?)?;
            selected.push(found.clone());
            match capture["partition"].as_str(){Some("fit")=>fit_count+=1,Some("heldout")=>heldout_count+=1,
                _=>return Err("E_EVIDENCE: exact garment capture partition".into())}
        }
        if fit_count<2||heldout_count==0{return Err("E_EVIDENCE: real independently reserved element deformation support".into());}
        let matrices=owned_skin::retained_skin_transform_bank(rig,&selected,&shape_policy["skinPolicy"],b,c)?;
        let xyz=source["vertices"].as_array().filter(|v|!v.is_empty()&&v.len()<=s.vertices).ok_or("E_LIMIT: exact independent original garment dimensions")?;
        let faces=source["faces"].as_array().filter(|v|!v.is_empty()).ok_or("E_GEOMETRY: actual original isolated element oriented topology")?;
        let max_influences=size(&shape_policy["skinPolicy"]["maximumInfluences"])?;
        b.reserve(u64::try_from(xyz.len())?.checked_mul(384).ok_or("E_LIMIT: retained measured garment regional fit")?)?;
        let points=xyz.iter().map(|p|{b.charge(24,c)?;tuple::<3>(p)}).collect::<Result<Vec<_>>>()?;
        let support=&policy["jointSupport"];
        let explicit=support.as_array().filter(|rows|rows.len()==xyz.len());
        if explicit.is_none()&&!support.is_object(){return Err("E_SCOPE: choose joint-catalogue candidates or exactly signed original local garment palettes".into());}
        let mut remaining=s.samples;
        let samples=captures.iter().map(|row|read_samples(&row["measurements"],xyz.len(),&s,&mut remaining,b,c)).collect::<Result<Vec<_>>>()?;
        let poses=captures.iter().enumerate().map(|(i,row)|Pose{scope:row,bank:&matrices[i],samples:&samples[i],heldout:row["partition"]=="heldout"}).collect::<Vec<_>>();
        let(fit,heldout):(Vec<_>,Vec<_>)=poses.iter().copied().partition(|pose|!pose.heldout);
        let mut weighted=Vec::new();
        for (i,&point) in points.iter().enumerate(){
            let weight=if let Some(roster)=explicit{fit_vertex(point,i,&roster[i],&poses,&s,max_influences,b,c)?}
                else{search.ok_or("E_SCOPE: local garment joint discovery requires an explicit conditioning policy")?.infer(point,i,support,&fit,&heldout,max_influences,&s,b,c)?};
            let Some(weight)=weight else{return Err("E_EVIDENCE: observed garment cannot acquire one unqualified or underdetermined local skin vertex".into());};
            b.reserve(weight.retained_bytes()?)?;weighted.push(weight);
        }
        let limit=b.max_bytes.saturating_sub(b.live_bytes);
        let rig_extent=crate::native_program::value_bytes(&rig["joints"],limit,0)?
            .checked_add(crate::native_program::value_bytes(&rig["inverse_bind_matrices"],limit,0)?).ok_or("E_LIMIT: authentic retained rig catalogue")?;
        b.reserve(u64::try_from(xyz.len())?.checked_mul(u64::try_from(max_influences)?.checked_mul(128)
            .and_then(|v|v.checked_add(512)).ok_or("E_LIMIT: operative garment joint and vertex payload")?)
            .and_then(|v|v.checked_add(u64::try_from(faces.len()).ok()?.checked_mul(192)?))
            .and_then(|v|v.checked_add(rig_extent.checked_mul(3)?)).ok_or("E_LIMIT: retained native garment skin output and encoded source")?)?;
        let skin_indices=weighted.iter().map(|row|&row.ids[..row.count]).collect::<Vec<_>>();
        let skin_weights=weighted.iter().map(|row|&row.weights[..row.count]).collect::<Vec<_>>();
        let skeletal=json!({"frame":rig["frame"],"units":"m","space":"rig-bind-world","matrixConvention":"row-major",
            "joints":rig["joints"],"inverse_bind_matrices":rig["inverse_bind_matrices"],"components":[{"id":owner,
                "vertices":xyz,"triangles":faces,"joint_indices":skin_indices,"weights":skin_weights}]});
        let mut reserve_poses=0u64;for status in &selected{reserve_poses=reserve_poses.checked_add(crate::native_program::value_bytes(&status["joints"],limit,0)?).and_then(|v|v.checked_add(1024)).ok_or("E_LIMIT: actual held-out garment pose controls")?;}
        b.reserve(reserve_poses)?;
        let requests=captures.iter().zip(selected.iter()).filter(|(row,_)|row["partition"]=="heldout").map(|(row,control)|
            json!({"id":control["id"],"partition":"heldout","independent":true,"evidence":[row["evidenceRoot"]],"joints":control["joints"]})).collect::<Vec<_>>();
        let witness=owned_skin::execute(&skeletal,&json!({"components":[{"component":owner,"mode":"articulated"}],"jointAnchors":[],"poses":requests}),
            &shape_policy["skinPolicy"],false,b,c)?;
        if witness["state"]!="native-rig-predicates-satisfied"{return Err("E_EVIDENCE: independent native garment skin reader refuses measured articulation".into());}
        let body_bytes=crate::native_program::value_bytes(&skeletal,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        let original_bytes=crate::native_program::value_bytes(source,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(body_bytes.checked_add(original_bytes).and_then(|v|v.checked_mul(3)).ok_or("E_LIMIT: native isolated skin and exact original material retention")?)?;
        let mut native=source.clone();native["space"]=json!("rig-bind-world");native["deformation"]=json!("bind");
        for key in ["joints","inverse_bind_matrices","matrixConvention"]{native[key]=skeletal[key].clone();}
        native["joint_indices"]=json!(skin_indices);native["weights"]=json!(skin_weights);
        let isolated=crate::owned_element::isolate(&native,&json!(owner),b,c)?;
        for field in ["vertices","faces","faceOwnership","faceMaterials","colors","normals","uv","uvSets","tangents","morphTargets"]{
            if isolated[field]!=source[field]{return Err("E_EVIDENCE: fitted garment skin changed or relabeled its original isolated rest geometry or material charts".into());}
        }
        let provenance=captures.iter().zip(&selected).map(|(row,pose)|json!({"evidenceRoot":row["evidenceRoot"],"sourceWork":row["sourceWork"],
            "sourceMediaSha256":row["sourceMediaSha256"],"captureLineage":row["captureLineage"],"partition":row["partition"],
            "registeredPoseSha256":row["registeredPoseSha256"],"controlDigest":pose["controlDigest"]})).collect::<Vec<_>>();
        Ok(json!({"state":"independently-observed-portable-element-skin","native":isolated,
            "originalRestElementDigest":rest_digest,"bodyRigCatalogDigest":policy["bodyRigCatalogDigest"],"bodyGeometryDigest":policy["bodyGeometryDigest"],
            "originalElementPoseEvidence":provenance,"ordinaryNativeSkinVerification":witness["witness"],
            "maximumFitPositionResidualWithUncertaintyMetres":weighted.iter().fold(0f64,|m,v|m.max(v.max_fit)),
            "maximumHeldoutPositionResidualWithUncertaintyMetres":weighted.iter().fold(0f64,|m,v|m.max(v.max_check)),
            "bodyGeometryIncluded":false,"receiverTrainingRequired":false,"wholeBodyCollisionQualified":false,
            "articulationExtrapolationQualified":false,"heldoutUsedForFitting":false,"canonicalMutation":false}))
    })?;
    b.reserve(crate::native_program::value_bytes(&output,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;Ok(output)
}
