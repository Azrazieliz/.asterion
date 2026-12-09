//! Reuse a real measured pose binding and independently checked
//! diffuse coefficients on the exact same native Character attachment.
use super::{count,digest_pin,key,tuple,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn unresolved(reason:&str)->Value{
    json!({"state":reason,"nativeRiggedAppearanceBody":null,"canonicalMutation":false})
}
fn array(value:&Value)->Result<&[Value]>{
    value.as_array().map(Vec::as_slice).ok_or_else(||"E_BINDING: exact native Character surface evidence array".into())
}
fn ids(value:&Value)->Result<[usize;3]>{
    let row=array(value)?;
    if row.len()!=3{return Err("E_BINDING: original ordered native Character triangle".into());}
    Ok([count(&row[0])?,count(&row[1])?,count(&row[2])?])
}

pub(super) fn bind(rig:&Value,appearance:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if rig["bodySurface"]!="local-measured-attachment"||appearance["bodySurface"]!="local-measured-attachment"{
        return Err("E_SCOPE: character rig and material must separately target the same local measured attachment".into());
    }
    let body=&rig["nativeRiggedBody"];
    if body.is_null()||rig["state"]!="exact-body-rig-bound-to-independently-measured-alternate-poses"{
        return Ok(unresolved("unresolved-no-independently-bound-native-rig-on-the-selected-attachment"));
    }
    let from_fit=appearance["state"]=="directly-acquired-independent-bare-body-diffuse";
    if !from_fit&&appearance["state"]!="independently-verified-retained-body-diffuse-surface"{
        return Ok(unresolved("unresolved-no-independently-supported-native-diffuse-on-the-selected-attachment"));
    }
    let result=b.with_live_scope(|b|->Result<Value>{
        let digest=digest_pin(&rig["bindingGeometryDigest"])?;
        let source=if from_fit{&appearance["retainedFieldCandidate"]["payload"]}else{appearance};
        if digest!=digest_pin(&source["bodyGeometryDigest"])?||
            digest!=super::body_rig::body_geometry_digest(body,b,c)?{
            return Err("E_BINDING: independently measured Character rig and diffuse field bind different native surface geometry".into());
        }
        let parts=array(&body["components"])?;
        if parts.len()!=1{return Err("E_BINDING: exact single selected local measured-character component".into());}
        let part=&parts[0];let part_id=key(&part["id"])?;
        let positions=array(&part["vertices"])?;
        let triangles=array(&part["triangles"])?;
        if array(&part["joint_indices"])?.len()!=positions.len()||array(&part["weights"])?.len()!=positions.len(){
            return Err("E_BINDING: full actual retained joint support for the exact native body attachment".into());
        }
        let bytes=crate::native_program::value_bytes(body,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(bytes)?;b.charge(bytes.div_ceil(16)+1,c)?;
        let mut scene=body.clone();
        b.reserve(u64::try_from(triangles.len())?.checked_mul(192).ok_or("E_LIMIT: actual combined native body face material map")?)?;
        let mut materials=vec![json!({"baseColor":[0.5,0.5,0.5,1.]})];
        let mut face_materials=vec![0;triangles.len()];
        let mut joined=Vec::new();let mut claimed=BTreeSet::new();
        let degree=if from_fit{count(&source["texture"]["degree"])?}else{
            let parts=array(&source["components"])?;
            if parts.len()!=1||parts[0]["component"]!=part_id{
                return Err("E_BINDING: retained appearance must belong to the exact attached rig component".into());
            }
            count(&parts[0]["degree"])?
        };
        if !(1..=12).contains(&degree){return Err("E_SCOPE: actual combined native body chart degree".into());}
        let coefficients=(degree+1)*(degree+2)/2;
        let mut insert=|face:usize,chart:&Value,source_face:usize,b:&mut Budget|->Result<()>{
            b.charge(96,c)?;
            if face>=triangles.len()||!claimed.insert(face){
                return Err("E_BINDING: only one independently supported fitted chart per actual attached body face".into());
            }
            if chart["state"]!="independently-supported-nonuniform-diffuse-chart"{
                return Err("E_EVIDENCE: actual native chart did not pass independent bare appearance checks".into());
            }
            let controls=array(&chart["controls"])?;
            if controls.len()!=coefficients{return Err("E_BINDING: complete original triangular diffuse controls".into());}
            for color in controls{
                b.charge(32,c)?;
                if tuple::<3>(color)?.iter().any(|v|!(0. ..=1.).contains(v)){
                    return Err("E_EVIDENCE: independently supported native diffuse values must be passive".into());
                }
            }
            let bytes=crate::native_program::value_bytes(&chart["controls"],b.max_bytes.saturating_sub(b.live_bytes),0)?;
            b.reserve(bytes.checked_add(1024).ok_or("E_LIMIT: retained operative native body chart")?)?;
            face_materials[face]=materials.len();
            materials.push(json!({"nativeDiffuseReflectance":{"schema":"asterion.native-triangular-bernstein-diffuse/1",
                "degree":degree,"controlsLinearRGB":chart["controls"]}}));
            joined.push(json!({"nativeTriangle":face,"originalChart":source_face}));
            Ok(())
        };
        if from_fit{
            let geometry=&source["geometry"];
            let points=array(&geometry["vertices"])?;
            let faces=array(&geometry["triangles"])?;
            let charts=array(&source["texture"]["charts"])?;
            if source["texture"]["colorSpace"]!="linear-srgb"||faces.len()!=charts.len(){
                return Err("E_BINDING: actual independently acquired linear diffuse source inventory".into());
            }
            for binding in array(&source["bindings"])?{
                b.charge(80,c)?;
                let target=count(&binding["targetTriangle"])?;
                let original=count(&binding["sourceTriangle"])?;
                if binding["targetComponent"]!=part_id||target>=triangles.len()||original>=faces.len()||
                    charts[original]["face"]!=json!(original){
                    return Err("E_BINDING: exact fitted native body chart source-to-target binding".into());
                }
                let source_ids=ids(&faces[original])?;
                let target_ids=ids(&triangles[target])?;
                for k in 0..3{
                    if points.get(source_ids[k]).zip(positions.get(target_ids[k])).is_none_or(|(a,z)|a!=z){
                        return Err("E_BINDING: actual material chart must preserve the rig triangle's original oriented corners".into());
                    }
                }
                insert(target,&charts[original],original,b)?;
            }
        }else{
            let field=&source["components"][0];
            let charts=array(&field["charts"])?;
            if field["colorSpace"]!="linear-srgb"||charts.len()!=triangles.len(){
                return Err("E_BINDING: retained chart set must cover the exact oriented native rig face addresses".into());
            }
            for (face,chart) in charts.iter().enumerate(){
                b.charge(48,c)?;
                if chart["controls"].is_null(){continue;}
                if chart["face"]!=json!(face)||chart["independentNewHeldoutViews"].as_u64().unwrap_or(0)==0{
                    return Err("E_EVIDENCE: retained rigged-body chart needs actual independent original reobservation".into());
                }
                insert(face,chart,count(&chart["retainedSourceTriangle"])?,b)?;
            }
        }
        if joined.is_empty(){return Ok(unresolved("unresolved-no-compatible-native-rig-and-appearance-binding"));}
        let applied=joined.len();
        scene["materials"]=Value::Array(materials);
        scene["components"][0]["faceMaterials"]=json!(face_materials);
        Ok(json!({"schema":"asterion.character-measured-native-rig-and-diffuse-binding/1",
            "state":"native-measured-rig-and-diffuse-operate-on-the-same-attached-body",
            "nativeRiggedAppearanceBody":scene,"bindingGeometryDigest":digest,"actualRigCatalogDigest":rig["actualRigCatalogDigest"],
            "supportedNativeFaces":applied,"unresolvedNativeFaces":triangles.len()-applied,
            "chartedNativeFaces":joined,"unknownAppearanceUsesNeutralDiagnosticOnly":true,
            "nativeGeometryAndSkinWeightsAltered":false,"wholeCharacterCoverageCertified":false,"canonicalMutation":false}))
    })?;
    b.reserve(crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
    Ok(result)
}

// Both measured outputs must come from the exact same enrolled source.
// Build only renderer material bindings; never touch the rest shape or skin.
pub(super) fn bind_metric(rig:&Value,appearance:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if rig["bodySurface"]!="retained-independently-verified-metric-surface"||
        rig["canonicalMutation"]!=false||appearance["canonicalMutation"]!=false||
        rig["geometrySource"]!=appearance["geometrySource"]||rig["scope"]!=appearance["scope"]{
        return Err("E_BINDING: independent metric rig and appearance do not identify the same retained Character surface".into());
    }
    let source=&rig["geometrySource"];
    let _=digest_pin(&source["candidateDigest"])?;
    let body=&rig["nativeRiggedBody"];
    let direct=appearance["schema"]=="asterion.creator-character-metric-material/1";
    let success=if direct{appearance["material"]["state"]=="directly-acquired-independent-bare-body-diffuse"}
        else{appearance["state"]=="measured-metric-surface-appearance-candidate"};
    if rig["state"]!="exact-body-rig-bound-to-independently-measured-alternate-poses"||!success||body.is_null(){
        return Ok(unresolved("unresolved-no-complete-metric-rig-and-supported-appearance"));
    }
    let result=b.with_live_scope(|b|{
        let geometry=super::body_rig::body_geometry_digest(body,b,c)?;
        if geometry!=digest_pin(&rig["bindingGeometryDigest"])?{return Err("E_BINDING: actual retained metric rig geometry digest".into());}
        let catalog=digest_pin(&rig["actualRigCatalogDigest"])?;
        let parts=array(&body["components"])?;
        if parts.len()!=1||parts[0]["id"]!=rig["scope"]["component"]||body["frame"]!=rig["scope"]["frame"]||body["units"]!="m"{
            return Err("E_BINDING: original exact metric rig component and frame".into());
        }
        let part=&parts[0];let field=&appearance["appearance"];
        let positions=array(&part["vertices"])?;let faces=array(&part["triangles"])?;
        let (texture,flat,observed)=if direct{
            let retained=&appearance["material"]["retainedFieldCandidate"]["payload"];
            if retained["schema"]!="asterion.character-retained-body-diffuse-field/1"||
                appearance["bindingGeometryDigest"]!=geometry||retained["bodyGeometryDigest"]!=geometry||
                retained["geometry"]["vertices"]!=part["vertices"]||retained["geometry"]["triangles"]!=part["triangles"]||
                retained["characterForm"]!=rig["scope"]["canonicalForm"]||retained["registeredStateSha256"]!=rig["scope"]["registeredPose"]||
                retained["bareConfigurationSha256"]!=rig["scope"]["registeredConfigurationSha256"]||
                super::independent_body_appearance::field_digest(retained,b,c)?!=digest_pin(&retained["retainedFieldDigest"])?{
                return Err("E_BINDING: exact independently fitted Creator material does not bind the measured rig rest geometry and original material domain".into());
            }
            (&retained["texture"],None,None)
        }else{
            let flat=array(&field["faceMaterials"])?;
            let observed=array(&field["faceObservations"])?;
            if field["colorSpace"]!="linear-srgb"||flat.len()!=faces.len()||observed.len()!=faces.len(){
                return Err("E_BINDING: ordered independently supported diffuse face assignments".into());
            }
            (&field["texture"],Some(flat),Some(observed))
        };
        if array(&part["weights"])?.len()!=positions.len()||array(&part["joint_indices"])?.len()!=positions.len(){
            return Err("E_BINDING: ordered actual measured rig skin assignment".into());
        }
        let charts=if texture.is_null(){None}else{
            let degree=count(&texture["degree"])?;
            let charts=array(&texture["charts"])?;
            if texture["colorSpace"]!="linear-srgb"||!(1..=12).contains(&degree)||charts.len()!=faces.len(){
                return Err("E_BINDING: complete actual same-surface metric diffuse chart inventory".into());
            }
            Some((degree,charts))
        };
        let bytes=crate::native_program::value_bytes(body,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(bytes.checked_add(u64::try_from(faces.len())?.checked_mul(256).ok_or("E_LIMIT: metric appearance incidence")?)
            .ok_or("E_LIMIT: metric rig material overlay")?)?;
        b.charge(bytes.div_ceil(16)+1,c)?;
        let mut scene=body.clone();
        let mut materials=vec![json!({"baseColor":[0.5,0.5,0.5,1.]})];
        let mut indices=Vec::new();indices.try_reserve_exact(faces.len())?;
        let mut supported=0usize;let mut detailed=0usize;
        for i in 0..faces.len(){
            let face_material=flat.map_or(&Value::Null,|rows|&rows[i]);
            b.charge(64,c)?;
            let chart=charts.and_then(|(degree,rows)|{
                (rows[i]["state"]=="independently-supported-nonuniform-diffuse-chart").then_some((degree,&rows[i]))
            });
            let material=if let Some((degree,chart))=chart{
                if count(&chart["face"])?!=i||array(&chart["controls"])?.len()!=(degree+1)*(degree+2)/2{
                    return Err("E_BINDING: exact original triangular image coordinates and coefficients".into());
                }
                for color in array(&chart["controls"])?{
                    b.charge(32,c)?;
                    if tuple::<3>(color)?.iter().any(|v|!(0. ..=1.).contains(v)){
                        return Err("E_BINDING: actual metric passive diffuse chart".into());
                    }
                }
                let n=crate::native_program::value_bytes(&chart["controls"],b.max_bytes.saturating_sub(b.live_bytes),0)?;
                b.reserve(n.checked_add(1024).ok_or("E_LIMIT: actual retained metric chart")?)?;
                detailed+=1;
                Some(json!({"nativeDiffuseReflectance":{"schema":"asterion.native-triangular-bernstein-diffuse/1",
                    "degree":degree,"controlsLinearRGB":chart["controls"]}}))
            }else if !face_material.is_null(){
                let observed=observed.ok_or("E_BINDING: retained original flat metric color observations")?;
                if count(&observed[i]["face"])?!=i||observed[i]["material"]!=*face_material
                    ||observed[i]["state"]!="inferred-heldout-supported-face-diffuse"
                    ||observed[i]["heldoutIndependentViews"].as_u64().unwrap_or(0)==0{
                    return Err("E_EVIDENCE: actual flat metric face lacks independent registered support".into());
                }
                let row=array(&field["materials"])?.get(count(face_material)?).ok_or("E_BINDING: actual flat metric material")?;
                let [r,g,b_]=tuple::<3>(&row["linearRgb"])?;
                if [r,g,b_].iter().any(|v|!(0. ..=1.).contains(v)){return Err("E_RANGE: normalized flat metric diffuse color".into());}
                b.reserve(1024)?;
                Some(json!({"baseColor":[r,g,b_,1.]}))
            }else{None};
            if let Some(material)=material{indices.push(materials.len());materials.push(material);supported+=1;}
            else{indices.push(0);}
        }
        if supported==0{return Ok(unresolved("unresolved-no-supported-metric-body-material"));}
        scene["materials"]=Value::Array(materials);
        scene["components"][0]["faceMaterials"]=json!(indices);
        Ok(json!({"schema":"asterion.character-measured-metric-rig-and-diffuse/1",
            "state":"native-measured-rig-and-diffuse-operate-on-the-same-metric-surface",
            "nativeRiggedAppearanceBody":scene,"scope":rig["scope"],"geometrySource":source,
            "bindingGeometryDigest":geometry,"actualRigCatalogDigest":catalog,
            "supportedNativeFaces":supported,"unresolvedNativeFaces":faces.len()-supported,"chartFaces":detailed,
            "unknownAppearanceUsesNeutralDiagnosticOnly":true,"nativeGeometryAndSkinWeightsAltered":false,
            "wholeCharacterCoverageCertified":false,"canonicalMutation":false}))
    })?;
    let bytes=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(bytes)?;b.charge(bytes.div_ceil(16)+1,c)?;
    Ok(result)
}

#[cfg(test)]
mod future_source_fixtures{
    use super::*;
    #[test]
    fn measured_metric_material_binds_exact_rig_shape_and_does_not_color_unknown_faces()->Result<()>{
        let c=AtomicBool::new(false);let mut budget=Budget::new(1<<25,1<<26);
        let scope=json!({"component":"metric-body","frame":"original-frame","canonicalForm":"actual-form"});
        let source=json!({"candidateDigest":"1".repeat(64),"revision":"measured-depth-revision"});
        let body=json!({"frame":"original-frame","units":"m","components":[{"id":"metric-body",
            "vertices":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],"triangles":[[0,1,2],[0,2,3]],
            "joint_indices":[[0],[0],[0],[0]],"weights":[[1.],[1.],[1.],[1.]]}]});
        let digest=super::super::body_rig::body_geometry_digest(&body,&mut budget,&c)?;
        let rig=json!({"bodySurface":"retained-independently-verified-metric-surface","canonicalMutation":false,
            "state":"exact-body-rig-bound-to-independently-measured-alternate-poses",
            "nativeRiggedBody":body,"bindingGeometryDigest":digest,"actualRigCatalogDigest":"a".repeat(64),
            "geometrySource":source,"scope":scope});
        let mut appearance=json!({"state":"measured-metric-surface-appearance-candidate","canonicalMutation":false,
            "geometrySource":source,"scope":scope,"appearance":{"colorSpace":"linear-srgb","texture":null,"faceMaterials":[0,null],
                "faceObservations":[{"face":0,"material":0,"state":"inferred-heldout-supported-face-diffuse","heldoutIndependentViews":1},
                    {"face":1,"material":null,"state":"unresolved-insufficient-independent-visible-evidence"}],
                "materials":[{"linearRgb":[0.2,0.3,0.4]}]}});
        let result=bind_metric(&rig,&appearance,&mut budget,&c)?;
        assert_eq!(result["supportedNativeFaces"],1);
        assert_eq!(result["unresolvedNativeFaces"],1);
        let actual=&result["nativeRiggedAppearanceBody"]["components"][0];
        assert_eq!(actual["faceMaterials"],json!([1,0]));
        for key in ["vertices","triangles","weights","joint_indices"]{assert_eq!(actual[key],body["components"][0][key]);}
        appearance["geometrySource"]["revision"]=json!("other");
        assert!(bind_metric(&rig,&appearance,&mut budget,&c).is_err());
        Ok(())
    }

    #[test]
    fn creator_metric_rig_consumes_exact_independently_fitted_charts_and_retains_skin_order()->Result<()>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);
        let scope=json!({"component":"metric-body","frame":"original-frame","canonicalForm":"actual-form",
            "registeredPose":"previous-pose","registeredConfigurationSha256":"bare"});
        let source=json!({"candidateDigest":"1".repeat(64)});
        let part=json!({"id":"metric-body","vertices":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],
            "triangles":[[0,1,2],[0,2,3]],"joint_indices":[[0],[0],[0],[0]],"weights":[[1.],[1.],[1.],[1.]]});
        let body=json!({"frame":"original-frame","units":"m","components":[part]});
        let geometry=super::super::body_rig::body_geometry_digest(&body,&mut b,&c)?;
        let rig=json!({"bodySurface":"retained-independently-verified-metric-surface","canonicalMutation":false,
            "state":"exact-body-rig-bound-to-independently-measured-alternate-poses",
            "nativeRiggedBody":body,"bindingGeometryDigest":geometry,"actualRigCatalogDigest":"a".repeat(64),
            "geometrySource":source,"scope":scope});
        let mut field=json!({"schema":"asterion.character-retained-body-diffuse-field/1",
            "characterForm":"actual-form","registeredStateSha256":"previous-pose","bareConfigurationSha256":"bare",
            "bodyGeometryDigest":geometry,"geometry":{"vertices":part["vertices"],"triangles":part["triangles"]},
            "texture":{"colorSpace":"linear-srgb","degree":1,"charts":[
                {"face":0,"state":"independently-supported-nonuniform-diffuse-chart","controls":[[0.4,0.2,0.3],[0.2,0.3,0.4],[0.4,0.3,0.2]]},
                {"face":1,"state":"unresolved","controls":null}]}});
        field["retainedFieldDigest"]=json!(super::super::independent_body_appearance::field_digest(&field,&mut b,&c)?);
        let mut appearance=json!({"schema":"asterion.creator-character-metric-material/1",
            "canonicalMutation":false,"geometrySource":source,"scope":scope,"bindingGeometryDigest":geometry,
            "material":{"state":"directly-acquired-independent-bare-body-diffuse","retainedFieldCandidate":{"payload":field}}});
        let scene=bind_metric(&rig,&appearance,&mut b,&c)?;
        let read=&scene["nativeRiggedAppearanceBody"]["components"][0];
        assert_eq!(read["weights"],part["weights"]);
        assert_eq!(read["joint_indices"],part["joint_indices"]);
        assert_eq!(read["faceMaterials"],json!([1,0]));
        assert_eq!(scene["unresolvedNativeFaces"],1);
        appearance["material"]["retainedFieldCandidate"]["payload"]["texture"]["charts"][0]["controls"][1]=json!([0.3,0.3,0.4]);
        assert!(bind_metric(&rig,&appearance,&mut b,&c).is_err());
        Ok(())
    }

    #[test]
    fn matched_native_pose_and_color_preserve_actual_retained_geometry_influence_and_chart_order(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);
        let points=[[0.,0.,1.],[1.,0.,1.],[0.,1.,1.]];
        let body=json!({"frame":"metric","units":"m","components":[{"id":"body-measured-local-attachment-0",
            "vertices":points,"triangles":[[0,1,2]],"joint_indices":[[0],[0],[0]],"weights":[[1.],[1.],[1.]]}],
            "joints":[{"id":"body-root"}]});
        let digest=super::super::body_rig::body_geometry_digest(&body,&mut b,&c).unwrap();
        let rig=json!({"state":"exact-body-rig-bound-to-independently-measured-alternate-poses",
            "bodySurface":"local-measured-attachment","bindingGeometryDigest":digest,"nativeRiggedBody":body});
        let controls=[[0.,0.,1.],[0.,1.,0.],[1.,0.,0.]];
        let mut appearance=json!({"state":"directly-acquired-independent-bare-body-diffuse","bodySurface":"local-measured-attachment",
            "retainedFieldCandidate":{"payload":{"bodyGeometryDigest":digest,"geometry":{"vertices":points,"triangles":[[0,1,2]]},
                "bindings":[{"targetComponent":"body-measured-local-attachment-0","targetTriangle":0,"sourceTriangle":0}],
                "texture":{"degree":1,"colorSpace":"linear-srgb","charts":[{
                    "state":"independently-supported-nonuniform-diffuse-chart","face":0,"controls":controls}]}}}});
        let actual=bind(&rig,&appearance,&mut b,&c).unwrap();
        let mesh=&actual["nativeRiggedAppearanceBody"];
        assert_eq!(mesh["components"][0]["weights"],body["components"][0]["weights"]);
        assert_eq!(mesh["components"][0]["faceMaterials"],json!([1]));
        assert_eq!(mesh["materials"][1]["nativeDiffuseReflectance"]["controlsLinearRGB"],json!(controls));
        assert_eq!(actual["supportedNativeFaces"],1);
        appearance["retainedFieldCandidate"]["payload"]["geometry"]["triangles"][0]=json!([2,1,0]);
        assert!(bind(&rig,&appearance,&mut b,&c).unwrap_err().to_string().contains("original oriented corners"));
    }
}
