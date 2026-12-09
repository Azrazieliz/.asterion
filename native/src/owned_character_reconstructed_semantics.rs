//! The ordinary registered semantic first-hit observer applied to the exact
//! already assembled Character body. Never use a fresh proxy hull for linking.
use super::*;

pub(super) fn bind(candidate:&Value,request:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let scope=&candidate["reconstructionIdentity"];
    let frame=scope["frame"].as_str().filter(|v|!v.is_empty()).ok_or("E_SCOPE: actual reconstructed native frame")?;
    let source_component=policy["editableSemanticSurface"]["captureComponent"].as_str().filter(|v|!v.is_empty())
        .ok_or("E_SCOPE: signed native semantic capture domain")?;
    let asset=&candidate["asset"];
    let p=&policy["appearance"];let layer=&request["semanticLayer"];
    let maximum_views=count(&policy["maximumViews"])?;
    let raw=request["views"].as_array().filter(|rows|(3..=maximum_views).contains(&rows.len()))
        .ok_or("E_EVIDENCE: exact registered fit and held-out Character views")?;
    if candidate["state"]!="editable-original-bound-inferred-native-body"||candidate["canonicalMutation"]!=false
        ||asset["lengthUnit"]!="m"||asset["frame"]!=scope["frame"]||asset["space"]!="world"
        ||scope["characterForm"]!=p["semanticRegions"]["characterForm"]||p["semanticRegions"]["corroborateLocalizedFeatureAnchors"]!=true{
        return Err("E_SCOPE: exact immutable inferred body and source-evidenced semantic layer are required".into());
    }
    let selected=layer.as_str().ok_or("E_SCOPE: authorized Character semantic layer")?;
    if p["semanticRegions"]["layers"].get(selected).is_none(){return Err("E_PERMISSION: Character semantic layer is not enrolled".into());}
    let maxvertices=count(&policy["maximumVertices"])?;let maxfaces=count(&policy["maximumFaces"])?;
    let out=b.with_live_scope(|b|->Result<Value>{
        let declared=policy["editableSemanticSurface"]["witnesses"].as_array().filter(|v|v.len()==raw.len())
            .ok_or("E_EVIDENCE: exact signed Character semantic original roster")?;
        let identity=&candidate["source"];
        let geom=scope["registeredPoseSha256"].as_str().ok_or("E_SCOPE: registered Character rest-pose pin")?;
        let config=scope["bareConfigurationSha256"].as_str().ok_or("E_SCOPE: registered Character bare-state pin")?;
        for (original,declared) in raw.iter().zip(declared){
            b.charge(32,c)?;
            if original["evidenceRoot"]!=declared["evidence"]||original["partition"]!=declared["partition"]
                ||original["registeredPoseSha256"]!=geom||original["configurationSha256"]!=config
                ||original["characterForm"]!=scope["characterForm"]||original["nativeDepth"].is_null()
                ||original["surfaceAppearance"]["characterForm"]!=scope["characterForm"]{
                return Err("E_EVIDENCE: each semantic original must independently observe the exact registered Character form, pose and bare configuration".into());
            }
        }
        let (views,_)=registered_views(raw,policy,frame,source_component,None,None,b,c)?;
        // Observe all connected pieces in one depth order so a measured but
        // occluded feature never leaks through another native body component.
        let components=asset["components"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: native reconstructed body parts")?;
        let lineage=candidate["inferenceAndEvidence"].as_array().filter(|v|v.len()==components.len())
            .ok_or("E_INTEGRITY: exact reconstructed ancestry for semantic projections")?;
        let mut vertices=Vec::new();let mut triangles=Vec::new();let mut addresses=Vec::new();let mut ids=BTreeSet::new();
        for (part,evidence) in components.iter().zip(lineage){
            let id=part["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_SCOPE: native reconstructed component identity")?;
            if !ids.insert(id)||evidence["component"]!=id{return Err("E_INTEGRITY: one source authority per reconstructed component".into());}
            let first=vertices.len();let points=part["vertices"].as_array().ok_or("E_SCOPE: actual reconstructed component coordinates")?;
            let faces=part["triangles"].as_array().ok_or("E_SCOPE: actual reconstructed component incidence")?;
            let authority=evidence["faces"].as_array().filter(|v|v.len()==faces.len()).ok_or("E_INTEGRITY: exact retained original face provenance")?;
            if first.checked_add(points.len()).is_none_or(|v|v>maxvertices)||triangles.len().checked_add(faces.len()).is_none_or(|v|v>maxfaces){
                return Err("E_LIMIT: admitted reconstructed semantic surface traversal".into());
            }
            b.reserve(u64::try_from(points.len())?.checked_mul(96).and_then(|v|v.checked_add(u64::try_from(faces.len()).ok()?.checked_mul(192)?))
                .ok_or("E_LIMIT: actual reconstructed semantic topology")?)?;
            for point in points{b.charge(24,c)?;vertices.push(tuple::<3>(point)?);}
            for (face,(atom,provenance)) in faces.iter().zip(authority).enumerate(){
                b.charge(64,c)?;let row=values(atom,3)?;
                let corners=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
                if corners.iter().any(|&v|v>=points.len())||provenance["face"].as_u64()!=Some(u64::try_from(face)?){
                    return Err("E_INTEGRITY: actual oriented body-face and original ancestry differ".into());
                }
                triangles.push(corners.map(|i|i+first));addresses.push((id,face,provenance));
            }
        }
        let near=positive(&policy["minimumDepth"])?;
        let size=crate::native_program::value_bytes(p,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(size.checked_add(1024).ok_or("E_LIMIT: exact reconstructed semantic observer policy")?)?;
        let mut observer=p.clone();observer["requireNativeDepthForSemanticSamples"]=json!(true);
        let observed=appearance::infer(raw,&views,&vertices,&triangles,&observer,source_component,near,false,false,false,false,layer,b,c)?;
        let semantic=&observed["semanticRegions"];
        let domain=semantic["faceAssignments"].as_array().filter(|v|v.len()==addresses.len()).ok_or("E_INTEGRITY: actual observed semantic topology extent")?;
        let location=|global:usize|->Result<Value>{
            let (id,face,authority)=addresses.get(global).ok_or("E_INTEGRITY: exact observed semantic triangle address")?;
            Ok(json!({"component":id,"triangle":face,"originalSourcePatch":authority["sourcePatchIndex"],
                "originalSourceTriangle":authority["originalFace"],"anatomyAuthority":authority["anatomyAuthority"]}))
        };
        let mut bindings=Vec::new();let mut regions=Vec::new();
        for (i,assigned) in domain.iter().enumerate(){
            b.charge(64,c)?;b.reserve(768)?;
            let locator=location(i)?;
            bindings.push(json!({"locator":locator,"feature":assigned["feature"],"qualification":assigned["sourceQualification"],
                "state":if assigned.is_null(){"unresolved"}else{"independent-original-feature-supported"}}));
        }
        for region in semantic["regions"].as_array().ok_or("E_INTEGRITY: independently observed native feature regions")?{
            let seed=count(&region["regionSeedFace"])?;
            let anchor=&region["independentLocalizedAnchor"];
            let exact_anchor=if anchor.is_null(){Value::Null}else{
                let mut out=anchor.clone();out["nativeBodyLocator"]=location(count(&anchor["triangle"])?)?;out
            };
            let mut members=Vec::new();
            for face in region["faces"].as_array().ok_or("E_INTEGRITY: native semantic member face")?{
                b.charge(32,c)?;b.reserve(768)?;members.push(location(count(face)?)?);
            }
            let boundary=&semantic["regionBoundaryGraph"]["indexedByRegionSeedFace"][seed]["originalIndexedBoundary"];
            let mut boundaries=Vec::new();
            for item in boundary.as_array().ok_or("E_INTEGRITY: actual semantic topological boundary")?{
                b.charge(64,c)?;b.reserve(1024)?;
                let from=count(&item["fromNativeFace"])?;let atom=triangles.get(from).ok_or("E_INTEGRITY: exact native directed boundary parent face")?;let edge=values(&item["originalOrientedEdge"],2)?;
                let a=atom.iter().position(|v|edge[0].as_u64()==Some(*v as u64)).ok_or("E_INTEGRITY: actual directed semantic source edge")?;
                let z=atom.iter().position(|v|edge[1].as_u64()==Some(*v as u64)).ok_or("E_INTEGRITY: actual directed semantic end edge")?;
                boundaries.push(json!({"from":location(from)?,"orientedFaceCorners":[a,z],"to":if item["otherNativeFace"].is_null(){None}
                    else{Some(location(count(&item["otherNativeFace"])?)?)},"neighborFeature":item["otherFeature"],
                    "relation":item["relation"],"metricLengthEnclosureMetres":item["metricLengthEnclosureMetres"]}));
            }
            b.reserve(crate::native_program::value_bytes(&exact_anchor,b.max_bytes.saturating_sub(b.live_bytes),0)?+512)?;
            regions.push(json!({"feature":region["feature"],"seed":location(seed)?,"nativeFaceRoster":members,
                "directedBoundaries":boundaries,"independent2DTo3DAnchor":exact_anchor}));
        }
        Ok(json!({"state":if regions.is_empty(){"unresolved-no-independently-observed-character-feature"}else{"registered-reconstructed-character-feature-correspondence"},
            "scope":{"identity":scope,"bindingGeometryDigest":candidate["bindingGeometryDigest"],
                "attachmentCorrespondenceDigest":candidate["attachmentCorrespondenceDigest"],"layer":layer,
                "representationGeometryChanged":false,"unobservedFeatureLabelsInvented":false},
            "source":identity,"regions":regions,"faceBindings":bindings,"sourceObservations":observed["views"],
            "receiverTrainingRequired":false,"canonicalMutation":false}))
    })?;
    b.reserve(crate::native_program::value_bytes(&out,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;Ok(out)
}
