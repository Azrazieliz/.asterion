//! Independent held-out angular replay against an actual decoded conventional
//! mesh, active geometry and standard material. No construction fitting or
//! fitted shader samples are reused. The shared exact ray predicate and
//! original-camera enrollment preserve common geometric measurement rules.
use super::{array,count,dot,finite,positive,vector,Budget,Bvh,Capture,Interval,Point,Policy,Ray,Result,Sample,SceneFace,Value};
use serde_json::json;
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

struct Material{tint:Point,roughness:f64,ior:f64}
struct Attr{normals:Vec<Point>,rgb:Vec<Point>,material:Material}
fn unit(v:Point)->Result<Point>{
    let d=v[0].hypot(v[1]).hypot(v[2]);
    if !d.is_finite()||d<1e-8{return Err("E_EXPORT: active optical readback requires a finite surface or observation direction".into());}
    Ok(v.map(|n|n/d))
}
fn scalar_default(value:&Value,default:f64)->Result<f64>{
    if value.is_null(){return Ok(default);}
    value.as_f64().filter(|v|v.is_finite()).ok_or_else(||"E_EXPORT: finite actual decoded standard optical parameter".into())
}
fn actual_optical(material:&Value)->Result<Material>{
    let p=&material["pbrMetallicRoughness"];
    let factor=vector::<4>(&p["baseColorFactor"])?;
    if factor[3]!=1.||factor[..3].iter().any(|v|!(0. ..=1.).contains(v))||scalar_default(&p["metallicFactor"],1.)?!=0.||
        p.get("baseColorTexture").is_some()||p.get("metallicRoughnessTexture").is_some()||
        !material["normalTexture"].is_null()||!material["emissiveTexture"].is_null()||
        material["emissiveFactor"].as_array().is_some_and(|colors|colors.iter().any(|v|v.as_f64()!=Some(0.)))||
        !material["extensions"]["KHR_materials_unlit"].is_null()||
        material["alphaMode"].as_str().is_some_and(|s|s!="OPAQUE"){
        return Err("E_EXPORT: reopened captured gloss needs the actual opaque nonemissive ordinary dielectric law".into());
    }
    let roughness=scalar_default(&p["roughnessFactor"],1.)?;
    let ior=scalar_default(&material["extensions"]["KHR_materials_ior"]["ior"],1.5)?;
    if !(0. ..=1.).contains(&roughness)||ior<1.{
        return Err("E_EXPORT: actual decoded angular material outside the controlled measurable profile".into());
    }
    Ok(Material{tint:[factor[0],factor[1],factor[2]],roughness:roughness.max(0.04),ior})
}

/// Independent evaluation of the same exposed dielectric model, written
/// directly as a single reflected radiance equation instead of using the
/// fitting solver's interval specular-transfer and Fresnel-strips code.
fn prediction(normal:Point,outgoing:Point,to_light:Point,incident:Point,material:&Material,base:Point)->Result<Point>{
    let n=unit(normal)?;let v=unit(outgoing)?;let l=unit(to_light)?;
    let ni=dot(n,l).clamp(0.,1.);let no=dot(n,v).clamp(0.0001,1.);
    let h=unit(std::array::from_fn(|i|v[i]+l[i]))?;
    let nh=dot(n,h).clamp(0.,1.);let vh=dot(v,h).clamp(0.,1.);
    let optical=((material.ior-1.)/(material.ior+1.)).powi(2);
    let fresnel=optical+(1.-optical)*(1.-vh).powi(5);
    let r4=material.roughness.powi(4);
    let d=r4/(std::f64::consts::PI*((1.-nh*nh)+r4*nh*nh).powi(2)).max(1e-8);
    let k=(1.+material.roughness).powi(2)/8.;
    let visible=(ni/(ni*(1.-k)+k))*(no/(no*(1.-k)+k));
    let reflected=fresnel*d*visible/(4.*ni*no).max(1e-8);
    let mut result=[0.;3];
    for i in 0..3{result[i]=finite(incident[i]*ni*((1.-fresnel)*material.tint[i]*base[i]/std::f64::consts::PI+reflected))?;}
    Ok(result)
}
fn measure(s:&Sample,obs:&super::gloss::Observation<'_>,attr:&Attr,faces:&[SceneFace],tree:&Bvh,margin:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    b.charge(220,c)?;
    if !obs.clipped[s.pixel].as_bool().ok_or("E_EVIDENCE: original independently registered clipping mask")?||
        s.hit.barycentric_bounds.iter().any(|w|w[0]<margin){return Ok(None);}
    let [a,z,q]=faces[s.hit.index].points;
    let u:Point=std::array::from_fn(|i|z[i]-a[i]);let v:Point=std::array::from_fn(|i|q[i]-a[i]);
    let plane=unit([u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]])?;
    if dot(plane,obs.direction)<=0.||
        tree.closest(Ray{origin:s.hit.position,direction:obs.direction},Interval::open(0.,f64::INFINITY),&[s.hit.index],b,c)?.is_some(){
        return Ok(None);
    }
    let n=unit(std::array::from_fn(|i|dot(s.weights,s.indices.map(|j|attr.normals[j][i]))))?;
    let out=unit(s.ray.direction.map(|v|-v))?;
    if dot(n,obs.direction)<1e-4||dot(n,out)<=0.{return Ok(None);}
    let color=std::array::from_fn(|i|dot(s.weights,s.indices.map(|j|attr.rgb[j][i])));
    let expected=prediction(n,out,obs.direction,obs.radiance,&attr.material,color)?;
    let sigma:Point=vector(&obs.sigma[s.pixel])?;
    if sigma.iter().any(|n|*n<=0.){return Err("E_EVIDENCE: angular replay needs original nonzero channel uncertainty".into());}
    let mut maximum=0f64;
    for i in 0..3{maximum=maximum.max(finite((expected[i]-s.color[i]).abs()/sigma[i])?);}
    Ok(Some(maximum))
}

pub(super) fn observe(asset:&Value,decoded:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let result=b.with_live_scope(|b|{
        let policy=Policy::read(&inputs["policy"])?;
        let signed=&inputs["policy"]["directionalGloss"];
        let accepted=positive(&signed["maximumRadianceResidualSigma"])?;
        let margin=positive(&signed["minimumInteriorBarycentricWeight"])?;
        let min=count(&signed["minimumDepthMatchedPixelsPerView"])?;
        let max=count(&signed["maximumRetainedAngularSamples"])?;
        let sources=array(&inputs["sources"])?;
        let bindings=array(&inputs["receipts"])?;
        let reports=array(&asset["extras"]["asterionCapturedAppearance"])?;
        let components=array(&asset["components"])?;
        let mut angular=BTreeMap::new();
        for row in reports{
            b.charge(32,c)?;
            if row["directionalGloss"].is_null(){continue;}
            let key=row["component"].as_str().ok_or("E_EVIDENCE: actual angularly observed component identity")?;
            b.reserve(128)?;
            if angular.insert(key,&row["directionalGloss"]).is_some(){return Err("E_EVIDENCE: repeated actual angular material receipt".into());}
        }
        let mut faces=Vec::new();let mut per_mesh=BTreeMap::new();
        let nodes=array(&decoded["nodes"])?;
        let roots=array(&decoded["document"]["scenes"][count(&decoded["document"]["scene"])?]["nodes"])?;
        let mut active=BTreeSet::new();
        for node in roots{b.charge(8,c)?;b.reserve(64)?;active.insert(count(node)?);}
        for part in array(&decoded["parts"])?{
            b.charge(96,c)?;
            let owner=count(&part["mesh"])?;
            let node=nodes.get(owner).ok_or("E_EXPORT: actual opened angular mesh instance")?;
            let component=components.get(owner).ok_or("E_EXPORT: unsupported active opened mesh index")?;
            if !active.contains(&owner)||node["name"]!=component["id"]||node["mesh"].as_u64()!=Some(owner as u64)||
                !node["skin"].is_null()||!array(&node["children"])?.is_empty()||
                node["matrix"]!=json!([[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]])||part["mode"]!="Triangles"{
                return Err("E_EXPORT: angular replay assumes the same exact static open metric frame as independent captures".into());
            }
            if let Some(material)=part["material"].as_u64(){
                let entry=&decoded["document"]["materials"][usize::try_from(material)?];
                if entry["alphaMode"].as_str().is_some_and(|s|s!="OPAQUE"){
                    return Err("E_EXPORT: independently assembled angular visibility cannot treat a transparent transfer surface as opaque".into());
                }
            }
            let positions=array(&part["vertices"])?;let indices=array(&part["indices"])?;
            if indices.len()%3!=0{return Err("E_EXPORT: actual reopened optical triangle incidence".into());}
            let extent=u64::try_from(indices.len()/3)?.checked_mul(240).ok_or("E_LIMIT: decoded exact angular ray scene triangles")?;
            b.reserve(extent)?;faces.try_reserve(indices.len()/3)?;
            for triangle in indices.chunks_exact(3){
                b.charge(96,c)?;
                let local=[count(&triangle[0])?,count(&triangle[1])?,count(&triangle[2])?];
                if local.iter().any(|i|*i>=positions.len()){return Err("E_EXPORT: actual received optical triangle vertex incidence".into());}
                faces.push(SceneFace{owner,local,points:[vector(&positions[local[0]])?,vector(&positions[local[1]])?,vector(&positions[local[2]])?]});
            }
            let name=component["id"].as_str().ok_or("E_EXPORT: native optical component identity")?;
            if !angular.contains_key(name){continue;}
            let normals=array(&part["normals"])?;let colors=array(&part["colors"]["0"])?;
            if normals.len()!=positions.len()||colors.len()!=positions.len()||!part["morphTargets"].as_array().is_some_and(Vec::is_empty){
                return Err("E_EXPORT: missing complete observed angular normals/base-color domain or specular fit is not at the original static pose".into());
            }
            b.reserve(u64::try_from(positions.len())?.checked_mul(96).ok_or("E_LIMIT: actual decoded species of angular arrays")?)?;
            let normals=normals.iter().map(|n|{b.charge(32,c)?;unit(vector(n)?)}).collect::<Result<Vec<_>>>()?;
            let rgb=colors.iter().map(|v|->Result<Point>{
                b.charge(32,c)?;let v=vector::<4>(v)?;
                if v[3]!=1.||v[..3].iter().any(|v|!(0. ..=1.).contains(v)){
                    return Err("E_EXPORT: decoded ordinary angular data exceeds its actual opaque calibrated domain".into());
                }
                Ok([v[0],v[1],v[2]])
            }).collect::<Result<Vec<_>>>()?;
            let material=actual_optical(&decoded["document"]["materials"][count(&part["material"])?])?;
            if per_mesh.insert(owner,Attr{normals,rgb,material}).is_some(){
                return Err("E_EXPORT: calibrated angular replay cannot silently change the original unique material partition".into());
            }
        }
        let tree=Bvh::build(faces.len(),8,|i|Ok(faces[i].points),b,c)?;
        let mut checks=Vec::new();let mut checked_components=BTreeSet::new();
        for binding in bindings{
            b.charge(32,c)?;
            let key=binding["component"].as_str().ok_or("E_EVIDENCE: original calibration evidence name")?;
            let Some(declared)=angular.get(key)else{continue;};
            if !checked_components.insert(key){return Err("E_EVIDENCE: duplicate observed optical cohort binding".into());}
            let owner=components.iter().position(|v|v["id"]==key).ok_or("E_EXPORT: actual appearance component absent")?;
            let attr=per_mesh.get(&owner).ok_or("E_EXPORT: actual re-opened angular sampling fields absent")?;
            let mut observed=BTreeSet::new();let mut total=0usize;
            for receipt in array(&binding["sources"])?{
                b.charge(32,c)?;
                if receipt["partition"]!="heldout"{continue;}
                let raw=sources.get(count(&receipt["source"])?).ok_or("E_EVIDENCE: pinned original angular ordinal missing")?;
                let Some(capture)=Capture::read(raw,receipt,&asset["frame"],&policy)?else{continue;};
                let Some(obs)=&capture.gloss else{continue;};
                let digest=super::super::digest(capture.digest)?;
                let claimed=array(&declared["heldoutViews"])?.iter().find(|row|row["originalSha256"]==digest)
                    .ok_or("E_EVIDENCE: supplied angular original was not the actual independent enrolled view")?;
                if !observed.insert(digest)||claimed["illuminationIdentity"]!=obs.illuminant||claimed["calibrationSha256"]!=obs.calibration{
                    return Err("E_EVIDENCE: changed original independent optical cohort or calibration".into());
                }
                let mut n=0usize;let mut error=0f64;
                let visible=capture.observe(&faces,owner,&tree,&policy,b,c,|s,b|{
                    let Some(residual)=measure(&s,obs,attr,&faces,&tree,margin,b,c)?else{return Ok(());};
                    total=total.checked_add(1).filter(|v|*v<=max).ok_or("E_LIMIT: bounded independent decoded optical sample domain")?;
                    n=n.checked_add(1).ok_or("E_LIMIT: optical sample count")?;
                    error=error.max(residual);Ok(())
                })?;
                if n<min||error>accepted{
                    return Err("E_UNACCEPTED: actual decoded editable surface fails separate original angular radiance or coverage".into());
                }
                b.reserve(1280)?;
                checks.push(json!({"component":key,"originalSha256":digest,"illuminationIdentity":obs.illuminant,"calibrationSha256":obs.calibration,
                    "actualDepthMatchedSamples":visible,"actualComparedAngularSamples":n,"maximumRadianceResidualSigma":error,
                    "emittedRoughness":attr.material.roughness,"emittedIor":attr.material.ior}));
            }
            if observed.len()!=array(&declared["heldoutViews"])?.len(){
                return Err("E_EVIDENCE: missing complete immutable held-out scene optical cohort".into());
            }
        }
        if checked_components.len()!=angular.len()||checks.is_empty(){
            return Err("E_EVIDENCE: original angular replay must cover every explicitly fitted active material".into());
        }
        Ok(json!({"schema":"asterion.e03-reopened-original-directional-material-observation/1",
            "decodedSourceSha256":decoded["sourceSha256"],"observedComponents":checked_components.len(),"heldoutObservations":checks,
            "actualConventionalGeometryAndOpticalFactorsReplayed":true,"heldoutUsedForFitting":false,
            "scope":"original calibrated opaque dielectric directional sample response, not an arbitrary scene or unrelated-viewer raster equivalence claim"}))
    })?;
    b.reserve(crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;Ok(result)
}
