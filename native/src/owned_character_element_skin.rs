//! Independent clothing/equipment weights in an already registered Character
//! pose bank. The captured garment is never replaced with the body surface.
use super::*;
#[path="owned_character_element_rigid_region.rs"]mod rigid_region;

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
        let observed_body=body["bodySurface"]=="retained-independently-verified-open-metric-surface";
        if observed_body{
            if body["actualIndependentRestDepthReplay"]["state"]!="verified-reopened-open-depth-surface"||
                rig["retainedGeometryCoverage"]["observedOpenPatchOnly"]!=true||
                rig["retainedGeometryCoverage"]["wholeCharacterCoverageCertified"]!=false{
                return Err("E_EVIDENCE: independently measured element skin requires exact observed Character rest coverage".into());
            }
            let geometry=body["originalOpenGeometryCapturePins"].as_array().filter(|v|!v.is_empty())
                .ok_or("E_EVIDENCE: independent observed body original cohort for garment admission")?;
            for pin in geometry{b.charge(16,c)?;b.reserve(128)?;occupied.insert(key(pin)?);}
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
        let regional=&policy["observedRigidRegions"];
        if explicit.is_none()&&!support.is_object()&&(regional.is_null()||!support.is_null()){
            return Err("E_SCOPE: choose signed joint-catalogue candidates, exact local garment palettes, or original observed rigid regions".into());
        }
        let mut remaining=s.samples;
        if !regional.is_null()&&policy["partialSurface"].is_null(){
            return Err("E_SCOPE: signed partial scope required for original sparse rigid garment regions".into());
        }
        let samples=captures.iter().map(|row|->Result<Samples>{
            if !regional.is_null()&&row["measurements"].is_null(){
                b.charge(u64::try_from(xyz.len())?.checked_mul(4).ok_or("E_LIMIT: sparse garment original domain")?,c)?;
                b.reserve(u64::try_from(xyz.len())?.checked_mul(96).ok_or("E_LIMIT: sparse garment original domain")?)?;
                return Ok((0..xyz.len()).map(|_|None).collect());
            }
            read_samples(&row["measurements"],xyz.len(),&s,&mut remaining,b,c)
        }).collect::<Result<Vec<_>>>()?;
        let poses=captures.iter().enumerate().map(|(i,row)|Pose{scope:row,bank:&matrices[i],samples:&samples[i],heldout:row["partition"]=="heldout"}).collect::<Vec<_>>();
        let(fit,heldout):(Vec<_>,Vec<_>)=poses.iter().copied().partition(|pose|!pose.heldout);
        let mut weighted=Vec::new();
        for (i,&point) in points.iter().enumerate(){
            b.charge(24+u64::try_from(poses.len())?*8,c)?;
            let weight=if !regional.is_null()&&(support.is_null()||poses.iter().any(|p|p.samples[i].is_none())){None}
                else if let Some(roster)=explicit{fit_vertex(point,i,&roster[i],&poses,&s,max_influences,b,c)?}
                else{search.ok_or("E_SCOPE: local garment joint discovery requires an explicit conditioning policy")?.infer(point,i,support,&fit,&heldout,max_influences,&s,b,c)?};
            if let Some(ref weight)=weight{b.reserve(weight.retained_bytes()?)?;}
            weighted.push(weight);
        }
        if !regional.is_null(){
            b.reserve(u64::try_from(weighted.len())?)?;
            let direct=weighted.iter().map(Option::is_some).collect::<Vec<_>>();
            let measured=rigid_region::fit(regional,&points,faces,&poses,&mut weighted,&s,&mut remaining,b,c)?;
            let mut output=partial_surface(source,rig,&weighted,captures,&selected,policy,&rest_digest,Some((&direct,&measured)),b,c)?;
            output["receivingRigObservedSurfaceOnly"]=json!(observed_body);
            return Ok(output);
        }
        if weighted.iter().any(Option::is_none){
            if policy["partialSurface"].is_null(){
                return Err("E_EVIDENCE: observed garment cannot acquire one unqualified or underdetermined local skin vertex".into());
            }
            let mut output=partial_surface(source,rig,&weighted,captures,&selected,policy,&rest_digest,None,b,c)?;
            output["receivingRigObservedSurfaceOnly"]=json!(observed_body);
            return Ok(output);
        }
        let weighted=weighted.into_iter().map(|row|row.ok_or("E_INTEGRITY: checked complete garment skin support"))
            .collect::<std::result::Result<Vec<_>,_>>()?;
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
            "receivingRigObservedSurfaceOnly":observed_body,
            "maximumFitPositionResidualWithUncertaintyMetres":weighted.iter().fold(0f64,|m,v|m.max(v.max_fit)),
            "maximumHeldoutPositionResidualWithUncertaintyMetres":weighted.iter().fold(0f64,|m,v|m.max(v.max_check)),
            "bodyGeometryIncluded":false,"receiverTrainingRequired":false,"wholeBodyCollisionQualified":false,
            "articulationExtrapolationQualified":false,"heldoutUsedForFitting":false,"canonicalMutation":false}))
    })?;
    b.reserve(crate::native_program::value_bytes(&output,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;Ok(output)
}

fn partial_surface(source:&Value,rig:&Value,weights:&[Option<Acquired>],captures:&[Value],selected:&[Value],
    policy:&Value,rest_digest:&str,regional:Option<(&[bool],&rigid_region::RegionalFit)>,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let grant=&policy["partialSurface"];
    let minimum=count(&grant["minimumQualifiedFaces"])?;
    let fraction=count(&grant["minimumQualifiedFractionPpm"])?;
    if grant["schema"]!="asterion.character-observed-partial-element-skin/1"||minimum==0||!(1..=1_000_000).contains(&fraction){
        return Err("E_SCOPE: separately signed partial visible garment articulation grant".into());
    }
    let owner=&policy["elementIdentity"];
    let source_faces=source["faces"].as_array().ok_or("E_INTEGRITY: actual independently isolated original faces")?;
    b.reserve(u64::try_from(source_faces.len())?.checked_mul(288).ok_or("E_LIMIT: original qualified partial garment incidence")?)?;
    let mut qualified=Vec::new();let mut unresolved=Vec::new();
    let mut selected_vertices=BTreeSet::new();
    for (ordinal,face) in source_faces.iter().enumerate(){
        b.charge(64,c)?;
        let row=face.as_array().filter(|v|v.len()==3).ok_or("E_INTEGRITY: exact independently retained element triangle")?;
        let indices=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
        if indices.iter().any(|&i|i>=weights.len()){return Err("E_INTEGRITY: measured garment skin source face indices".into());}
        let within=regional.is_none_or(|(direct,fit)|fit.faces.contains(&ordinal)||indices.iter().all(|&i|direct[i]));
        if within&&indices.iter().all(|&i|weights[i].is_some()){
            qualified.push(ordinal);selected_vertices.extend(indices);
        }else{unresolved.push(ordinal);}
    }
    let mut original_pose_evidence=Vec::new();
    for (row,pose) in captures.iter().zip(selected){
        b.charge(48,c)?;b.reserve(768)?;
        original_pose_evidence.push(json!({"evidenceRoot":row["evidenceRoot"],"sourceWork":row["sourceWork"],
            "sourceMediaSha256":row["sourceMediaSha256"],"captureLineage":row["captureLineage"],"partition":row["partition"],
            "registeredPoseSha256":row["registeredPoseSha256"],"controlDigest":pose["controlDigest"]}));
    }
    let size=crate::native_program::value_bytes(source,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(size.checked_add(8192).ok_or("E_LIMIT: unchanged full original retained with regional skin proof")?)?;
    let mut result=json!({"state":"unresolved-insufficient-independent-element-surface-skin","native":source,"partialNative":null,
        "originalRestElementDigest":rest_digest,"bodyRigCatalogDigest":policy["bodyRigCatalogDigest"],
        "bodyGeometryDigest":policy["bodyGeometryDigest"],"originalElementPoseEvidence":original_pose_evidence,
        "observedSurfaceScope":{"actualOriginalFaceCount":source_faces.len(),"provisionallySupportedFaces":qualified,
            "unresolvedOriginalFaces":unresolved,"fullOriginalAvailable":true},
        "bodyGeometryIncluded":false,"receiverTrainingRequired":false,"wholeBodyCollisionQualified":false,
        "articulationExtrapolationQualified":false,"heldoutUsedForFitting":false,"canonicalMutation":false});
    if let Some((_,regional))=regional{
        b.reserve(crate::native_program::value_bytes(&regional.receipt,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        result["observedSurfaceScope"]["rigidRegionalFit"]=regional.receipt.clone();
    }
    if qualified.len()<minimum||qualified.len() as u128*1_000_000u128<(source_faces.len() as u128)*(fraction as u128){
        return Ok(result);
    }
    b.reserve(size.checked_mul(2).and_then(|v|v.checked_add(8192)).ok_or("E_LIMIT: standalone observed garment submesh and unchanged full original")?)?;
    let mut projection=source.clone();
    let eligible=qualified.iter().copied().collect::<BTreeSet<_>>();
    projection["faceOwnership"]=json!((0..source_faces.len()).map(|i|if eligible.contains(&i){vec![owner]}else{Vec::new()}).collect::<Vec<_>>());
    let isolated=crate::owned_element::isolate(&projection,owner,b,c)?;
    let vertex_ordinals=isolated["isolation"]["sourceVertices"].as_array().ok_or("E_BINDING: actual isolated original vertex correspondence")?;
    if isolated["isolation"]["sourceFaces"]!=json!(qualified)||
        vertex_ordinals.iter().map(count).collect::<Result<BTreeSet<_>>>()?!=selected_vertices{
        return Err("E_INTEGRITY: the independent garment region changed retained original vertex/face incidence".into());
    }
    let mut joint_indices=Vec::new();let mut skin_weights=Vec::new();
    for ordinal in vertex_ordinals{
        b.charge(48,c)?;b.reserve(512)?;
        let original=weights[count(ordinal)?].as_ref().ok_or("E_INTEGRITY: unresolved original cannot enter supported region skin")?;
        joint_indices.push(&original.ids[..original.count]);skin_weights.push(&original.weights[..original.count]);
    }
    let skin_policy=&policy["fitting"]["skinPolicy"];
    let owner_id=owner.as_str().ok_or("E_BINDING: existing native element role")?;
    let requests=captures.iter().zip(selected).filter(|(row,_)|row["partition"]=="heldout").map(|(row,control)|
        json!({"id":control["id"],"partition":"heldout","independent":true,"evidence":[row["evidenceRoot"]],"joints":control["joints"]})).collect::<Vec<_>>();
    let geometry=json!({"frame":rig["frame"],"units":"m","space":"rig-bind-world","matrixConvention":"row-major",
        "joints":rig["joints"],"inverse_bind_matrices":rig["inverse_bind_matrices"],"components":[{"id":owner,
            "vertices":isolated["vertices"],"triangles":isolated["faces"],"joint_indices":joint_indices,"weights":skin_weights}]});
    let witness=owned_skin::execute(&geometry,&json!({"components":[{"component":owner_id,"mode":"articulated"}],
        "jointAnchors":[],"poses":requests}),skin_policy,false,b,c)?;
    if witness["state"]!="native-rig-predicates-satisfied"{return Err("E_EVIDENCE: separately observed region failed true independent skin readback".into());}
    let mut native=isolated.clone();native["space"]=json!("rig-bind-world");native["deformation"]=json!("bind");
    for key in ["joints","inverse_bind_matrices","matrixConvention"]{native[key]=geometry[key].clone();}
    native["joint_indices"]=json!(joint_indices);native["weights"]=json!(skin_weights);
    let mut actual=crate::owned_element::isolate(&native,owner,b,c)?;
    for field in ["vertices","faces","faceOwnership","faceMaterials","colors","normals","uv","uvSets","tangents","morphTargets"]{
        if actual[field]!=isolated[field]{return Err("E_EVIDENCE: observed regional skin changed its own original material or shape".into());}
    }
    // A second isolation validates and prunes the skin catalogue but
    // rewrites its own extraction witness into submesh-local ordinals.
    // Independently verify and keep a separate oriented map to the original
    // full element used for fitting, rather than deriving an offset later.
    let native_faces=actual["faces"].as_array().ok_or("E_INTEGRITY: retained observed garment face bank")?;
    let original_vertices=source["vertices"].as_array().ok_or("E_INTEGRITY: original full garment vertex bank")?;
    let native_vertices=actual["vertices"].as_array().ok_or("E_INTEGRITY: retained observed garment vertex bank")?;
    if native_faces.len()!=qualified.len()||native_vertices.len()!=vertex_ordinals.len(){
        return Err("E_INTEGRITY: observed garment remapping lost original incidence".into());
    }
    for (vertex,ordinal) in native_vertices.iter().zip(vertex_ordinals){
        b.charge(48,c)?;
        if original_vertices.get(count(ordinal)?)!=Some(vertex){
            return Err("E_INTEGRITY: observed garment copied a different original vertex".into());
        }
    }
    for (face,&ordinal) in native_faces.iter().zip(&qualified){
        b.charge(96,c)?;
        let local=face.as_array().filter(|v|v.len()==3).ok_or("E_INTEGRITY: retained observed garment triangle")?;
        let original=source_faces[ordinal].as_array().filter(|v|v.len()==3).ok_or("E_INTEGRITY: original garment triangle")?;
        for (v,m) in local.iter().zip(original){
            if vertex_ordinals.get(count(v)?)!=Some(m){
                return Err("E_INTEGRITY: observed garment changed oriented original triangle incidence".into());
            }
        }
    }
    let map_bytes=u64::try_from(vertex_ordinals.len().checked_add(qualified.len()).ok_or("E_LIMIT: observed garment correspondence extent")?)?
        .checked_mul(192).and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: retained native garment correspondence")?;
    b.reserve(map_bytes)?;
    let correspondence=json!({"schema":"asterion.character-observed-element-articulation-correspondence/1",
        "originalRestElementDigest":rest_digest,"originalFaceCount":source_faces.len(),"originalVertexCount":original_vertices.len(),
        "originalFaces":qualified,"originalVertices":vertex_ordinals,"originalTriangleWindingPreserved":true});
    let correspondence_digest=digest("K01-observed-element-original-correspondence/v1",&correspondence,b,c)?;
    actual["originalArticulationCorrespondence"]=correspondence;
    result["observedSurfaceScope"]["originalCorrespondenceDigest"]=json!(correspondence_digest);
    result["state"]=json!("independently-observed-partial-element-skin");
    result["partialNative"]=actual;
    result["ordinaryNativeSkinVerification"]=witness["witness"].clone();
    result["observedSurfaceScope"]["originalFaces"]=json!(qualified);
    result["observedSurfaceScope"]["originalVertices"]=json!(selected_vertices);
    result["observedSurfaceScope"]["qualifiedArticulationRegionOnly"]=json!(true);
    let mut fit_error=0f64;let mut heldout_error=0f64;
    for ordinal in selected_vertices{
        b.charge(32,c)?;
        let measured=weights[ordinal].as_ref().ok_or("E_INTEGRITY: retained articulation vertex lacks fitted evidence")?;
        fit_error=fit_error.max(measured.max_fit);heldout_error=heldout_error.max(measured.max_check);
    }
    result["maximumFitPositionResidualWithUncertaintyMetres"]=json!(fit_error);
    result["maximumHeldoutPositionResidualWithUncertaintyMetres"]=json!(heldout_error);
    Ok(result)
}
