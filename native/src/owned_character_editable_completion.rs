//! Build the actual editable native body from one already checked assembly.
//! Original coverage, independently supported charts, extrapolation and
//! diagnostic display remain separate authorities, even on one triangle.
use super::*;

const CHART_RGB:&str="asterion.native-triangular-bernstein-diffuse/1";
const SOURCE_SCHEMA:&str="asterion.character-editable-reconstructed-body/1";
type Weights=[[[f64;2];3];3];

struct Paint{degree:usize,controls:Vec<Point>,authority:&'static str,error:f64,independent_residual:Option<f64>}
fn vector_bank(rows:&Value,n:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Point>>{
    b.reserve(u64::try_from(n)?.checked_mul(32).ok_or("E_LIMIT: actual editable chart coefficient bank")?)?;
    rows.as_array().filter(|v|v.len()==n).ok_or("E_BINDING: exact editable diffuse control extent")?.iter().map(|row|{
        b.charge(32,c)?;
        let p=tuple::<3>(row)?;
        if p.iter().any(|v|!(0. ..=1.).contains(v)){
            return Err("E_EVIDENCE: owned editable diffuse coefficients must be finite unit reflectance".into());
        }
        Ok(p)
    }).collect()
}
fn chart_count(degree:usize)->Result<usize>{
    if !(1..=12).contains(&degree){return Err("E_LIMIT: native drawable diffuse chart degree".into());}
    Ok((degree+1)*(degree+2)/2)
}
fn residual(value:&Value)->Result<f64>{
    value.as_f64().filter(|v|v.is_finite()&&*v>=0.).ok_or_else(||"E_EVIDENCE: actual independent original color residual required".into())
}
fn accepted_body_paint(field:&Value,row:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Paint>>{
    if row["controls"].is_null(){return Ok(None);}
    if row["state"]!="independently-reobserved-retained-material-on-actual-native-pose"||row["refitPerformed"]!=false||
        field["schema"]!="asterion.character-depth-diffuse-texture-field/1"||field["colorSpace"]!="linear-srgb"{
        return Err("E_EVIDENCE: only independently reobserved chart coefficients can be rebound from the accepted rig".into());
    }
    let coverage=&row["independentCoverage"];
    if count(&coverage["minimumIndependentChecks"])?==0||
        count(&coverage["qualifiedIndependentChecks"])?<count(&coverage["minimumIndependentChecks"])?{
        return Err("E_EVIDENCE: exact independent posed color coverage for editable reuse".into());
    }
    let degree=size(&field["degree"])?;
    let controls=vector_bank(&row["controls"],chart_count(degree)?,b,c)?;
    Ok(Some(Paint{degree,controls,authority:"independently-observed-rest-and-posed-native-diffuse",
        error:row["maximumSubtriangleCoefficientError"].as_f64().unwrap_or(0.),
        independent_residual:Some(residual(&row["maximumVerifiedChannelResidual"])?)}))
}
fn patch_paint(patch:&Value,face:usize,source:[usize;3],weights:Weights,maximum:f64,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<Paint>>{
    if let Some(field)=patch.get("hiddenTexture").filter(|v|!v.is_null()){
        if field["schema"]!="asterion.character-depth-diffuse-texture-field/1"||field["colorSpace"]!="linear-srgb"{
            return Err("E_BINDING: actual separately qualified hidden texture chart form".into());
        }
        let row=field["charts"].as_array().and_then(|v|v.get(face)).ok_or("E_BINDING: actual hidden texture face catalog")?;
        if row["face"]!=json!(face){return Err("E_BINDING: hidden texture face ownership differs from its original surface".into());}
        if !row["controls"].is_null(){
            let authority=match row["state"].as_str(){
                Some("independently-supported-nonuniform-diffuse-chart")=>"independently-observed-original-hidden-chart",
                Some("independently-checked-inferred-diffuse-texture-from-verified-boundaries")=>"boundary-inferred-diffuse-on-occluded-native-chart",
                _=>return Err("E_EVIDENCE: unqualified hidden color controls must remain unresolved".into()),
            };
            let degree=size(&field["degree"])?;
            let original=vector_bank(&row["controls"],chart_count(degree)?,b,c)?;
            let (controls,error)=super::super::independent_body_appearance::restrict_controls(&original,degree,weights,b,c)?;
            if error>maximum{return Ok(None);}
            return Ok(Some(Paint{degree,controls,authority,error,
                independent_residual:row["maximumHeldoutChannelResidualWithUncertainty"].as_f64().or_else(||
                    row.pointer("/continuation/independentColorObservation/maximumHeldoutChannelResidualWithUncertainty").and_then(Value::as_f64))}));
        }
    }
    let Some(field)=patch.get("appearance").filter(|v|!v.is_null())else{return Ok(None);};
    if field["schema"]!="asterion.character-surface-appearance/1"||field["kind"]!="vertex-diffuse-albedo"||
        field["colorSpace"]!="linear-srgb"||field["inferredVerticesNeverObserved"]!=true||field["interpolation"]!="barycentric"{
        return Err("E_EVIDENCE: inferred diffuse needs its actual admitted harmonic source field".into());
    }
    let colors=field["valuePerVertex"].as_array().ok_or("E_BINDING: actual inferred vertex diffuse roster")?;
    b.reserve(128)?;
    let mut original=Vec::with_capacity(3);
    for id in source.into_iter().rev(){
        let value=tuple::<3>(colors.get(id).ok_or("E_BINDING: original inferred vertex diffuse index")?)?;
        if value.iter().any(|v|!(0. ..=1.).contains(v)){return Err("E_EVIDENCE: inferred original diffuse is out of gamut".into());}
        original.push(value);
    }
    let (controls,error)=super::super::independent_body_appearance::restrict_controls(&original,1,weights,b,c)?;
    if error>maximum{return Ok(None);}
    Ok(Some(Paint{degree:1,controls,authority:"harmonic-diffuse-inference-from-checked-source-vertices",error,
        independent_residual:None}))
}
fn add(a:Point,z:Point)->Point{std::array::from_fn(|i|a[i]+z[i])}
fn sub(a:Point,z:Point)->Point{std::array::from_fn(|i|a[i]-z[i])}
fn cross(a:Point,z:Point)->Point{[a[1]*z[2]-a[2]*z[1],a[2]*z[0]-a[0]*z[2],a[0]*z[1]-a[1]*z[0]]}
fn normal(v:Point)->Result<Point>{
    let d=v[0].hypot(v[1]).hypot(v[2]);
    if !d.is_finite()||d==0.{return Err("E_UNRESOLVED: editable actual body normal cannot be represented".into());}
    Ok(v.map(|x|x/d))
}
fn source_chart(piece:&Piece,face:usize,display:[Point;3],receipt:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<([usize;3],Weights)>{
    let source=*piece.faces.get(face).ok_or("E_BINDING: exact original face address behind editable reconstruction")?;
    let actual=source.map(|v|piece.vertices[v]);
    let mut weights=[[[0.;2];3];3];
    for (i,p) in display.into_iter().enumerate(){
        weights[i]=exact_seam::source_corner_weights(p,actual,b,c)?
            .ok_or("E_UNACCEPTED: editable reconstructed face left its original oriented material chart")?;
    }
    if receipt["originalFaceCornerCorrespondence"]["sourceVertexIndices"]!=json!(source)
        ||receipt["originalFaceCornerCorrespondence"]["cornerBarycentricBounds"]!=json!(weights){
        return Err("E_INTEGRITY: editable native face correspondence disagrees with independently reopened original atoms".into());
    }
    Ok((source,weights))
}

pub(super) fn build(assembled:&Value,pieces:&[Piece],patches:&BTreeMap<usize,&Value>,policy:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<Value>{
    b.charge(0,c)?;
    if policy["schema"]!="asterion.character-editable-inferred-body-policy/1"||
        assembled["state"]!="independently-checked-inferred-patch-attached-to-retained-body"||
        assembled["allInferredPatchBoundaryEdgesAttached"]!=true||assembled["canonicalMutation"]!=false{
        return Err("E_SCOPE: actual independently attached original K01 reconstruction and editable body grant".into());
    }
    b.with_live_scope(|b|{
        let maximum=positive(&policy["maximumChartProjectionChannelError"])?;
        let target=positive(&policy["targetEdgeLengthMetres"])?;
        if maximum>1.{return Err("E_SCOPE: normalized editable color projection bound".into());}
        let native=&assembled["nativeBody"];
        if native["space"]!="world"||native["deformation"]!="final"||native["units"]!="m"{
            return Err("E_BINDING: exact native editable reconstruction frame and metric positions".into());
        }
        let geom=super::super::body_rig::body_geometry_digest(native,b,c)?;
        let correspondence=attached_rig::original_attachment_digest(assembled,b,c)?;
        let source=native["components"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: actual reconstructed parts")?;
        let maps=assembled["sourceMaps"].as_array().filter(|v|v.len()==source.len()).ok_or("E_BINDING: actual editable face lineage")?;
        let material=&assembled["combinedMaterialAndRig"]["nativePosedMaterial"];
        let posed=if material.is_null(){None}else{
            if material["restGeometryDigest"]!=geom||material["attachmentCorrespondenceDigest"]!=correspondence{
                return Err("E_BINDING: independently checked material is from a different reconstructed body".into());
            }
            Some(material["posedMaterialComponents"].as_array().filter(|v|v.len()==source.len())
                .ok_or("E_BINDING: complete accepted body paint incidence")?)
        };
        let resident=crate::native_program::value_bytes(native,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(resident.checked_add(8192).ok_or("E_LIMIT: native reconstructed body materialization")?)?;
        let mut asset=native.clone();
        let mut materials=vec![json!({"nativeDiffuseReflectance":{"schema":"asterion.native-lambertian-reflectance/1",
            "linearRGB":[0.5,0.5,0.5]}})];
        let mut requirements=Vec::new();let mut regions=Vec::new();let mut all=Vec::new();
        let(mut observed,mut inferred,mut unresolved)=(0usize,0usize,0usize);
        for (part_index,(part,map)) in source.iter().zip(maps).enumerate(){
            let name=part["id"].as_str().ok_or("E_BINDING: exact editable body part identity")?;
            if map["component"]!=name{return Err("E_BINDING: exact parallel editable body part identity".into());}
            let raw_points=part["vertices"].as_array().ok_or("E_BINDING: actual reconstructed positions")?;
            let faces=part["triangles"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: actual reconstructed surface")?;
            let lineage=map["faceSources"].as_array().filter(|v|v.len()==faces.len()).ok_or("E_BINDING: complete reconstructed face sources")?;
            b.reserve(u64::try_from(raw_points.len())?.checked_mul(224)
                .and_then(|n|n.checked_add(u64::try_from(faces.len()).ok()?.checked_mul(1024)?))
                .ok_or("E_LIMIT: bounded native editable face and position tables")?)?;
            let mut points=Vec::new();
            for point in raw_points{b.charge(24,c)?;points.push(tuple::<3>(point)?);}
            let mut normals=vec![[0.;3];points.len()];
            let mut fixed=BTreeSet::new();let mut editable=BTreeSet::new();
            let(mut labels,mut colors,mut evidence)=(Vec::new(),Vec::new(),Vec::new());
            for (f,(face,receipt)) in faces.iter().zip(lineage).enumerate(){
                b.charge(96,c)?;
                let row=face.as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual triangular surface")?;
                let ids=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
                if ids.iter().any(|v|*v>=points.len()){return Err("E_BINDING: actual editable vertex incidence".into());}
                let display=ids.map(|j|points[j]);
                let n=cross(sub(display[1],display[0]),sub(display[2],display[0]));
                for id in ids{normals[id]=add(normals[id],n);}
                let src=count(&receipt["sourcePatchIndex"])?;
                let original=count(&receipt["sourceFace"])?;
                let piece=pieces.get(src).ok_or("E_BINDING: actual retained editable source component")?;
                if receipt["sourceKind"]!=piece.family||piece.face_source.get(original)!=Some(&original){
                    return Err("E_INTEGRITY: reconstructed editable source changes its original face identity".into());
                }
                let (corner_ids,weights)=source_chart(piece,original,display,receipt,b,c)?;
                let patch=patches.get(&src);
                let label=if let Some(patch)=patch{
                    let locked=patch["directlyMeasuredOrAnchored"].as_array().filter(|v|v.len()==piece.vertices.len())
                        .ok_or("E_BINDING: actual acquired shape must keep all independently locked source vertices")?;
                    for (id,mix) in ids.into_iter().zip(weights){
                        let free=(0..3).any(|k|locked[corner_ids[k]]==false&&mix[k][0]>0.);
                        if !free{fixed.insert(id);}
                    }
                    let name=format!("inferred-chart:{src}");
                    editable.insert(name.clone());name
                }else{fixed.extend(ids);String::from("measured-protected")};
                labels.push(label);
                let mut paint=None;
                if let Some(fields)=posed{
                    let field=&fields[part_index];
                    let rows=field["charts"].as_array().filter(|v|v.len()==faces.len()).ok_or("E_BINDING: actual body material chart extent")?;
                    if field["component"]!=name||rows[f]["face"]!=json!(f){return Err("E_BINDING: actual accepted material face identity".into());}
                    paint=accepted_body_paint(field,&rows[f],b,c)?;
                }
                if paint.is_none(){
                    if let Some(patch)=patch{paint=patch_paint(patch,original,corner_ids,weights,maximum,b,c)?;}
                }
                let authority=if patch.is_some(){"inferred-supported-anatomy"}else{"retained-original-measured-anatomy"};
                if let Some(paint)=paint.filter(|p|p.error.is_finite()&&p.error>=0.&&p.error<=maximum){
                    let index=materials.len();
                    b.reserve(u64::try_from(paint.controls.len())?.checked_mul(256).and_then(|v|v.checked_add(512))
                        .ok_or("E_LIMIT: actual drawable reconstructed color field")?)?;
                    materials.push(json!({"nativeDiffuseReflectance":{"schema":CHART_RGB,"degree":paint.degree,
                        "controlsLinearRGB":paint.controls}}));
                    colors.push(index);
                    if paint.authority.contains("inferred")||paint.authority.contains("inference"){inferred+=1;}else{observed+=1;}
                    evidence.push(json!({"face":f,"sourcePatchIndex":src,"originalFace":original,"anatomyAuthority":authority,
                        "diffuseAuthority":paint.authority,"originalHeldoutChannelResidual":paint.independent_residual,
                        "maximumChartProjectionChannelError":paint.error,"unknownSurfaceColorIsNotAClaim":false}));
                }else{
                    unresolved+=1;colors.push(0);
                    evidence.push(json!({"face":f,"sourcePatchIndex":src,"originalFace":original,"anatomyAuthority":authority,
                        "diffuseAuthority":"unresolved","originalHeldoutChannelResidual":null,
                        "maximumChartProjectionChannelError":null,"unknownSurfaceColorIsNotAClaim":true}));
                }
            }
            let boundary=map["nativeOpenBoundaryEdges"].as_array().ok_or("E_BINDING: actual native open-edge roster")?;
            let mut features=Vec::new();
            for edge in boundary{
                let edge=edge.as_array().filter(|v|v.len()==2).ok_or("E_BINDING: actual native open edge")?;
                let ids=[count(&edge[0])?,count(&edge[1])?];
                if ids.iter().any(|v|*v>=points.len()){return Err("E_BINDING: actual native open vertex".into());}
                fixed.extend(ids);
                features.push(json!({"vertices":ids,"kind":"seam"}));
            }
            // A face label is actionable only if it owns at least one
            // unlocked interior vertex that no other region can move.
            let mut ownership=vec![None::<&str>;points.len()];
            let mut mixed=vec![false;points.len()];
            for (face,label) in faces.iter().zip(&labels){
                for atom in face.as_array().ok_or("E_INTEGRITY: editable triangle roster")?{
                    b.charge(16,c)?;
                    let vertex=count(atom)?;
                    if let Some(prior)=ownership[vertex]{
                        if prior!=label{mixed[vertex]=true;}
                    }else{ownership[vertex]=Some(label);}
                }
            }
            let mut actionable=BTreeSet::new();
            for (vertex,label) in ownership.into_iter().enumerate(){
                if let Some(label)=label.filter(|l|editable.contains(*l)){
                    if !mixed[vertex]&&!fixed.contains(&vertex){actionable.insert(label.to_owned());}
                }
            }
            let emitted=&mut asset["components"][part_index];
            let scoped=normals.into_iter().map(normal).collect::<Result<Vec<_>>>()?;
            emitted["normals"]=json!(scoped);emitted["material"]=json!(0);emitted["faceMaterials"]=json!(colors);
            emitted["topologyVertices"]=json!((0..points.len()).collect::<Vec<_>>());
            emitted["faceLabels"]=json!(labels);
            emitted["uv"]=json!(vec![[0.;2];points.len()]);
            emitted["weights"]=json!([]);emitted["joint_indices"]=json!([]);
            requirements.push(json!({"component":name,"connectedComponents":1,"boundaryLoops":if boundary.is_empty(){Some(0)}else{None},
                "genusSum":null,"targetEdgeLength":target,"uvMode":"recover","protectedVertices":fixed,"featureEdges":features,
                "faceLabels":labels}));
            if !actionable.is_empty(){regions.push(json!({"component":name,"faceLabels":actionable}));}
            all.push(json!({"component":name,"faces":evidence,"protectedVertices":fixed}));
        }
        asset["lengthUnit"]=json!("m");asset["joints"]=json!([]);asset["materials"]=Value::Array(materials);
        asset["surfaceConstruction"]=json!({"components":requirements});
        let mut result=json!({"schema":SOURCE_SCHEMA,"state":"editable-original-bound-inferred-native-body",
            "asset":asset,"reconstructionIdentity":{"characterForm":native["characterForm"],"frame":native["frame"],
                "registeredPoseSha256":native["registeredPoseSha256"],"bareConfigurationSha256":native["bareConfigurationSha256"]},
            "bindingGeometryDigest":geom,"attachmentCorrespondenceDigest":correspondence,"faceEvidence":all,
            "inferredEditRegions":regions,"appearanceCoverage":{"independentlySupportedFaces":observed,
                "inferredDiffuseFaces":inferred,"unresolvedFaces":unresolved,
                "unknownFacesUseDiagnosticAppearanceOnly":unresolved>0},
            "rigState":"not-substituted-by-editable-frozen-body","claimsWholeBodyCoverage":false,"canonicalMutation":false,
            "receiverTrainingRequired":false,"empiricalAcceptance":"pending"});
        result["editableDigest"]=json!(super::super::body_rig::digest("K01-editable-reconstructed-body/v1",&result,b,c)?);
        Ok(result)
    })
}
