//! Reconstruct captured linear appearance on the actual editable E03 surface.
//! Unknown lighting stays radiance. Only calibrated independent original
//! Lambertian exposure measurements may support relightable diffuse color.
use super::{array,count,dot,finite,inverse,mul,positive,real,vector,Point,Policy};
use crate::{native_geometry::{Bvh,Interval,Ray},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

struct SceneFace{owner:usize,local:[usize;3],points:[Point;3]}
struct Sample{indices:[usize;3],weights:Point,color:Point,gain:Point,gain_error:Point,radiance_error:Point}
struct Lamp<'a>{
    calibration:&'a str,exposure:&'a str,scale:&'a str,gain:&'a [Value],gain_error:&'a [Value],
    radiance_error:&'a [Value],unclipped:&'a [Value],
}
impl<'a> Lamp<'a>{
    fn read(value:&'a Value,p:&Policy,n:usize)->Result<Self>{
        if value["schema"]!="asterion.registered-lambertian-radiance-transfer/1"||value.as_object().is_none_or(|v|v.len()!=8){
            return Err("E_EVIDENCE: exact registered original diffuse transfer and uncertainty".into());
        }
        let label=|field|->Result<&'a str>{value[field].as_str().filter(|v|!v.is_empty()&&v.len()<=p.label_bytes)
            .ok_or_else(||"E_EVIDENCE: calibrated original radiometry identity".into())};
        let calibration=super::digest(&value["calibrationSha256"])?;
        let exposure=label("illuminantIdentity")?;let scale=label("reflectanceScale")?;
        let gain=array(&value["transfer"])?;let gain_error=array(&value["transferSigma"])?;
        let radiance_error=array(&value["radianceSigma"])?;let unclipped=array(&value["unclipped"])?;
        if [gain.len(),gain_error.len(),radiance_error.len(),unclipped.len()].into_iter().any(|len|len!=n){
            return Err("E_EVIDENCE: actual transfer measurement must address the complete original RGB-D lattice".into());
        }
        Ok(Self{calibration,exposure,scale,gain,gain_error,radiance_error,unclipped})
    }
    fn pixel(&self,i:usize)->Result<Option<(Point,Point,Point)>>{
        let unclipped=self.unclipped[i].as_bool().ok_or("E_EVIDENCE: original radiometry clipping mask")?;
        if !unclipped||self.gain[i].is_null(){return Ok(None);}
        let gain:Point=vector(&self.gain[i])?;
        let gain_error:Point=vector(&self.gain_error[i])?;
        let radiance_error:Point=vector(&self.radiance_error[i])?;
        if gain_error.into_iter().any(|e|e<=0.)||radiance_error.into_iter().any(|e|e<=0.){
            return Err("E_EVIDENCE: original radiometry must supply positive measured channel uncertainties".into());
        }
        if gain.into_iter().zip(gain_error).zip(radiance_error).any(|((g,e),r)|g<=e+r){return Ok(None);}
        Ok(Some((gain,gain_error,radiance_error)))
    }
}
struct Capture<'a>{width:usize,depth:&'a [Value],sigma:&'a [Value],valid:&'a [Value],confidence:&'a [Value],rgb:&'a [Value],
    origin:Point,intrinsics:[Point;3],heldout:bool,digest:&'a Value,lamp:Option<Lamp<'a>>}

impl<'a> Capture<'a>{
    fn read(original:&'a Value,receipt:&'a Value,frame:&Value,p:&Policy)->Result<Option<Self>>{
        let record=&original["value"];let color=&record["registeredLinearRgb"];
        if color.is_null(){return Ok(None);}
        if color["schema"]!="asterion.calibrated-depth-linear-rgb/1"||color["observable"]!="captured-linear-radiance"||
            color["calibration"].as_object().is_none_or(|v|v.is_empty())||
            &receipt["frame"]!=frame||receipt["state"]!="source-asserted-measured"||receipt["explicitOriginalPartition"]!=true||
            receipt["resourcePin"]["sha256"]!=original["sha256"]||receipt["sha256"]!=original["sha256"]||
            receipt["handle"]!=original["handle"]{
            return Err("E_EVIDENCE: original color requires a co-registered, immutable calibrated depth capture and explicit fit/heldout authority".into());
        }
        let heldout=match receipt["partition"].as_str(){Some("fit")=>false,Some("heldout")=>true,
            _=>return Err("E_EVIDENCE: signed independent RGB-D partition".into())};
        let width=count(&record["width"])?;let height=count(&record["height"])?;
        let n=width.checked_mul(height).filter(|n|*n>0&&*n<=p.pixels).ok_or("E_LIMIT: calibrated RGB-D raster")?;
        let depth=array(&record["depth"])?;let sigma=array(&record["sigma"])?;let valid=array(&record["valid"])?;
        let confidence=array(&record["confidence"])?;let rgb=array(&color["pixels"])?;
        if [depth.len(),sigma.len(),valid.len(),confidence.len(),rgb.len()].into_iter().any(|len|len!=n){
            return Err("E_EVIDENCE: original RGB and depth samples must have the same complete calibrated lattice".into());
        }
        let camera=vector_camera(&receipt["camera"])?;
        let intrinsics=inverse(camera.map(|r|[r[0],r[1],r[2]]),p)?;
        let origin=mul(intrinsics,camera.map(|r|-r[3]));
        let lamp=color.get("registeredLampTransfer").filter(|v|!v.is_null()).map(|v|Lamp::read(v,p,n)).transpose()?;
        Ok(Some(Self{width,depth,sigma,valid,confidence,rgb,origin,intrinsics,heldout,digest:&original["sha256"],lamp}))
    }
    fn observe(&self,faces:&[SceneFace],owner:usize,tree:&Bvh,p:&Policy,b:&mut Budget,c:&AtomicBool,
        mut use_sample:impl FnMut(Sample,&mut Budget)->Result<()>) -> Result<usize>{
        let mut count=0;
        for i in 0..self.rgb.len(){
            b.charge(96,c)?;
            if self.rgb[i].is_null()||self.valid[i]!=true{continue;}
            let origin=self.origin;let direction=mul(self.intrinsics,[(i%self.width) as f64,(i/self.width) as f64,1.]);
            let depth=positive(&self.depth[i])?;
            let confidence=real(&self.confidence[i])?;
            if depth<=p.min_depth||confidence<p.min_confidence{continue;}
            let sigma=positive(&self.sigma[i])?;let radius=p.closed_heldout_first_hit_sigma.ok_or("E_EVIDENCE: calibrated original RGB-D depth acceptance")?*sigma;
            let upper=depth+radius;let lower=depth-radius;
            if !upper.is_finite()||lower<=p.min_depth{continue;}
            let color:Point=vector(&self.rgb[i])?;
            if color.into_iter().any(|v|!(0. ..=1.).contains(&v)){return Err("E_EVIDENCE: finite calibrated linear color range".into());}
            let Some(hit)=tree.closest(Ray{origin,direction},Interval::closed(p.min_depth,upper),&[],b,c)? else{continue};
            let face=&faces[hit.index];
            if face.owner!=owner||!hit.front_facing||hit.parameter_bounds[0]<lower||hit.parameter_bounds[1]>upper{continue;}
            let weights=hit.barycentric;
            if weights.iter().any(|w|!w.is_finite()||*w<0.){continue;}
            let (gain,gain_error,radiance_error)=if let Some(lamp)=&self.lamp{
                let Some(triple)=lamp.pixel(i)? else{continue};
                triple
            }else{([1.;3],[0.;3],[1.;3])};
            use_sample(Sample{indices:face.local,weights,color,gain,gain_error,radiance_error},b)?;
            count+=1;
        }
        Ok(count)
    }
}
fn vector_camera(camera:&Value)->Result<[[f64;4];3]>{
    let rows=array(camera)?;
    if rows.len()!=3{return Err("E_EVIDENCE: three observed calibrated projection rows".into());}
    Ok([vector(&rows[0])?,vector(&rows[1])?,vector(&rows[2])?])
}

fn scene(asset:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<SceneFace>>{
    let mut scene=Vec::new();
    for (owner,mesh) in array(&asset["components"])?.iter().enumerate(){
        let points=array(&mesh["vertices"])?;
        let faces=array(&mesh["triangles"])?;
        b.reserve(u64::try_from(faces.len())?.checked_mul(240).ok_or("E_LIMIT: calibrated active scene triangles")?)?;
        scene.try_reserve(faces.len())?;
        for face in faces{
            b.charge(96,c)?;
            let row=array(face)?;
            if row.len()!=3{return Err("E_TYPE: actual RGB-D active scene triangle".into());}
            let local=[count(&row[0])?,count(&row[1])?,count(&row[2])?];
            if local.into_iter().any(|v|v>=points.len()){return Err("E_EVIDENCE: actual RGB-D surface triangle incidence".into());}
            let triangle=[vector(&points[local[0]])?,vector(&points[local[1]])?,vector(&points[local[2]])?];
            scene.push(SceneFace{owner,local,points:triangle});
        }
    }
    Ok(scene)
}

/// Pass one splats only original FIT first hits. Pass two re-traces held-out
/// originals and emits per-capture residual and coverage without fitting them.
pub(crate) fn apply(asset:&Value,reconstruction:&Value,sources:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let output=b.with_live_scope(|b|{
        let p=Policy::read(policy)?;
        let maximum_normalized=policy.get("maximumHeldoutReflectanceResidualSigma").map(positive).transpose()?;
        let reports=array(&reconstruction["components"])?;let originals=array(sources)?;
        let charge=crate::native_program::value_bytes(asset,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(charge)?;b.charge(charge.div_ceil(16)+1,c)?;
        let faces=scene(asset,b,c)?;
        let tree=Bvh::build(faces.len(),8,|i|Ok(faces[i].points),b,c)?;
        let mut result=asset.clone();
        let meshes=result["components"].as_array_mut().ok_or("E_TYPE: actual editable RGB-D surface")?;
        let mut attachments=Vec::new();let mut diagnostics=Vec::new();
        for (owner,mesh) in meshes.iter_mut().enumerate(){
            b.charge(32,c)?;
            let Some(report)=reports.iter().find(|r|r["component"]==mesh["id"]) else{continue};
            let mut captures=Vec::new();
            for receipt in array(&report["sources"])?{
                b.charge(32,c)?;
                let original=originals.get(count(&receipt["source"])?).ok_or("E_EVIDENCE: original RGB-D source ordinal")?;
                if let Some(view)=Capture::read(original,receipt,&asset["frame"],&p)?{
                    b.reserve(512)?;captures.push(view);
                }
            }
            if captures.is_empty(){continue;}
            if !captures.iter().any(|v|!v.heldout)||!captures.iter().any(|v|v.heldout){
                return Err("E_EVIDENCE: color reconstruction requires both fitted and separate original held-out captures".into());
            }
            let relightable=captures.iter().any(|capture|capture.lamp.is_some());
            let mut reference_scale=None;
            if relightable{
                if maximum_normalized.is_none(){return Err("E_AUTHORITY: no signed held-out reflectance verification threshold".into());}
                let (mut fit,mut heldout)=(std::collections::BTreeSet::new(),std::collections::BTreeSet::new());
                for capture in &captures{
                    b.charge(32,c)?;
                    let lamp=capture.lamp.as_ref().ok_or("E_EVIDENCE: measured-light and unknown-light originals may not share one diffuse fit")?;
                    if reference_scale.replace(lamp.scale).is_some_and(|p|p!=lamp.scale){
                        return Err("E_EVIDENCE: fitted material requires the same calibrated diffuse reference scale".into());
                    }
                    if capture.heldout{heldout.insert(lamp.exposure);}else{fit.insert(lamp.exposure);}
                }
                if !fit.is_disjoint(&heldout){return Err("E_EVIDENCE: held-out material must be independently measured under different illumination".into());}
            }
            let material=count(&mesh["material"])?;
            if asset["materials"].get(material).is_none_or(|v|v["id"]!="unmeasured-diagnostic-surface")||
                !mesh["colors"].is_null()||mesh["faceMaterials"].as_array().is_some_and(|rows|!rows.is_empty()){
                return Err("E_AUTHORITY: observed RGB-D appearance cannot overwrite the mesh's independent authored material".into());
            }
            let name=mesh["id"].as_str().ok_or("E_TYPE: native RGB-D component identity")?.to_owned();
            let (colors,observed_vertices,checks,fit_iterations,fit_converged)=b.with_live_scope(|b|{
                let n=array(&mesh["vertices"])?.len();
                if n==0{return Err("E_EVIDENCE: captured appearance requires an actual editable vertex field".into());}
                b.reserve(u64::try_from(n)?.checked_mul(384).ok_or("E_LIMIT: calibrated appearance accumulation")?)?;
                let mut accum=vec![[[0.;3];2];n];
                let mut normal=vec![BTreeMap::<usize,Point>::new();n];
                for capture in captures.iter().filter(|v|!v.heldout){
                    capture.observe(&faces,owner,&tree,&p,b,c,|s,b|{
                        for (v,w) in s.indices.into_iter().zip(s.weights).filter(|(_,w)|*w>0.){
                            b.charge(32,c)?;
                            for k in 0..3{
                                let gain=s.gain[k];
                                accum[v][0][k]=finite(accum[v][0][k]+w*gain*s.color[k])?;
                                accum[v][1][k]=finite(accum[v][1][k]+w*gain*gain)?;
                            }
                            for (j,a) in s.indices.into_iter().zip(s.weights).filter(|(_,a)|*a>0.){
                                if !normal[v].contains_key(&j){b.reserve(160)?;}
                                let term=normal[v].entry(j).or_insert([0.;3]);
                                for (k,value) in term.iter_mut().enumerate(){*value=finite(*value+w*a*s.gain[k]*s.gain[k])?;}
                            }
                        }
                        Ok(())
                    })?;
                }
                let mut colors=Vec::with_capacity(n);let mut observed=Vec::new();
                for (i,[rhs,weights]) in accum.iter().copied().enumerate(){
                    b.charge(16,c)?;
                    if weights.iter().all(|w|*w>0.){
                        let [r,g,z]=std::array::from_fn(|k|(rhs[k]/weights[k]).clamp(0.,1.));
                        colors.push([r,g,z,1.]);observed.push(i);
                    }else{colors.push([0.5,0.5,0.5,1.]);}
                }
                if observed.is_empty(){return Err("E_EVIDENCE: no calibrated RGB-D first hits observe the editable surface".into());}
                // Solve the actual barycentric observation system in bounded
                // [0,1] linear colour. The area-weighted field is a numerical
                // stabilizer only; it never creates coverage for unknown rows.
                let ridge=f64::EPSILON.sqrt();
                let mut completed=0usize;let mut converged=false;
                for _ in 0..p.iterations{
                    let mut change=0f64;
                    for &i in &observed{
                        b.charge(48,c)?;
                        let diagonal=*normal[i].get(&i).ok_or("E_INVARIANT: captured appearance normal matrix diagonal")?;
                        let stabilize=diagonal.map(|d|ridge*d);
                        let mut rhs:[f64;3]=std::array::from_fn(|k|accum[i][0][k]+stabilize[k]*accum[i][0][k]/accum[i][1][k]);
                        for (&j,&term) in &normal[i]{
                            b.charge(12,c)?;
                            if j!=i{for k in 0..3{rhs[k]-=term[k]*colors[j][k];}}
                        }
                        for (k,term) in rhs.into_iter().enumerate(){
                            let next=finite(term/(diagonal[k]+stabilize[k]))?.clamp(0.,1.);
                            change=change.max((next-colors[i][k]).abs());
                            colors[i][k]=next;
                        }
                    }
                    completed+=1;
                    if change<=ridge{converged=true;break;}
                }
                if relightable&&!converged{return Err("E_INCOMPLETE: bounded diffuse reconstruction did not settle on an observed field".into());}
                let mut checks=Vec::new();let mut compared=0usize;
                for capture in captures.iter().filter(|v|v.heldout){
                    let(mut count,mut square,mut maximum,mut maximum_sigma)=(0usize,0f64,0f64,0f64);
                    let hits=capture.observe(&faces,owner,&tree,&p,b,c,|s,_|{
                        if s.indices.into_iter().zip(s.weights).any(|(v,w)|w>0.&&accum[v][1].contains(&0.)){return Ok(());}
                        let estimate:Point=std::array::from_fn(|k|dot(s.weights,s.indices.map(|v|colors[v][k])));
                        let error:Point=std::array::from_fn(|k|estimate[k]*s.gain[k]-s.color[k]);
                        if relightable{
                            for k in 0..3{
                                let envelope=finite(s.radiance_error[k]+estimate[k]*s.gain_error[k])?;
                                maximum_sigma=maximum_sigma.max(finite(error[k].abs()/envelope)?);
                            }
                        }
                        square=finite(square+dot(error,error))?;maximum=maximum.max(error.into_iter().fold(0f64,|m,v|m.max(v.abs())));count+=1;
                        Ok(())
                    })?;
                    if relightable&&(count==0||maximum_sigma>maximum_normalized.ok_or("E_INVARIANT: held-out reflectance tolerance")?){
                        return Err("E_UNACCEPTED: calibrated held-out illumination cannot confirm the fitted diffuse surface".into());
                    }
                    compared=compared.checked_add(count).ok_or("E_LIMIT: held-out appearance sample count")?;
                    checks.push(json!({"originalSha256":capture.digest,"visibleDepthMatchedSamples":hits,"comparedFitFieldSamples":count,
                        "maximumAbsoluteChannelResidual":if count==0{None}else{Some(maximum)},
                        "rmsChannelResidual":if count==0{None}else{Some((square/(3.*count as f64)).sqrt())},
                        "illumination":capture.lamp.as_ref().map(|lamp|lamp.exposure),
                        "calibrationSha256":capture.lamp.as_ref().map(|lamp|lamp.calibration),
                        "maximumRadianceResidualSigma":relightable.then_some(maximum_sigma)}));
                }
                if compared==0{return Err("E_EVIDENCE: no independent original covers the fitted RGB-D appearance".into());}
                Ok((colors,observed,checks,completed,converged))
            })?;
            let returned=u64::try_from(colors.len())?.checked_mul(264).and_then(|n|n.checked_add(u64::try_from(checks.len()).ok()?.checked_mul(768)?))
                .ok_or("E_LIMIT: simultaneously retained editable appearance and original checks")?;
            b.reserve(returned)?;
            diagnostics.push(json!({"component":&name,"authority":if relightable{"original-calibrated-diffuse-reflectance-candidate"}else{"captured-linear-radiance-not-intrinsic-reflectance"},
                "initialFitObservedVertexIndices":observed_vertices,"initialFitUnobservedVertexCount":colors.len()-observed_vertices.len(),
                "unknownDisplayColor":[0.5,0.5,0.5,1.], "heldoutViews":checks,
                "displayLaw":if relightable{"glTF-diffuse-base-color-approximation-not-an-exact-native-scattering-law"}else{"unlit-captured-linear-radiance-not-relightable-material"},
                "reflectanceScale":reference_scale,"maximumHeldoutReflectanceResidualSigma":if relightable{maximum_normalized}else{None},
                "fitMethod":"box-constrained-barycentric-original-view-least-squares","fitIterations":fit_iterations,"fitConverged":fit_converged,"heldoutUsedForFit":false,
                "originalFitSha256":captures.iter().filter(|v|!v.heldout).map(|v|v.digest).collect::<Vec<_>>(),
                "empiricalAcceptance":"pending"}));
            mesh["colors"]=json!(colors);
            attachments.push((mesh["id"].clone(),json!({"id":format!("captured-appearance:{name}"),"base_color":[1.,1.,1.,1.],
                "unlit":!relightable,"metallic":0.,"roughness":1.})));
        }
        for (name,material) in attachments{
            let materials=result["materials"].as_array_mut().ok_or("E_TYPE: calibrated native appearance material catalogue")?;
            let i=materials.len();materials.push(material);
            let mesh=result["components"].as_array_mut().and_then(|rows|rows.iter_mut().find(|v|v["id"]==name))
                .ok_or("E_INVARIANT: preserved native RGB-D component")?;
            mesh["material"]=json!(i);
        }
        if diagnostics.is_empty(){return Err("E_EVIDENCE: no selected reconstruction component owns the admitted original color views".into());}
        result["extras"]["asterionCapturedAppearance"]=json!(diagnostics);
        Ok(json!({"asset":result}))
    })?;
    let amount=crate::native_program::value_bytes(&output,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(amount)?;b.charge(amount.div_ceil(16)+1,c)?;
    Ok(output)
}


pub(crate) fn verify_reopened(asset:&Value,decoded:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let Some(report)=asset.pointer("/extras/asterionCapturedAppearance") else{return Ok(None)};
    if decoded.pointer("/document/extras/asterionCapturedAppearance")!=Some(report){
        return Err("E_EXPORT: conventional scene omitted original RGB-D sample authority and unknown regions".into());
    }
    let parts=array(&decoded["parts"])?;
    let document_nodes=array(&decoded["nodes"])?;
    let mut verified=0usize;
    for (i,component) in array(&asset["components"])?.iter().enumerate(){
        b.charge(32,c)?;
        let name=&component["id"];
        if !array(report)?.iter().any(|r|&r["component"]==name){continue;}
        let mut meshes=parts.iter().filter(|part|part["mesh"].as_u64()==Some(i as u64));
        let part=meshes.next().ok_or("E_EXPORT: missing original RGB-D mesh")?;
        // The conventional verifier already checks every material partition
        // has identical COLOR_0 and that each face keeps its intended material.
        if document_nodes.iter().filter(|node|node["mesh"].as_u64()==Some(i as u64)&& &node["name"]==name).count()!=1{
            return Err("E_EXPORT: captured appearance escaped its exact original editable component".into());
        }
        let material=count(&part["material"])?;
        let wanted_unlit=asset["materials"][material]["unlit"]==true;
        let reopened_unlit=decoded["document"]["materials"][material]["extensions"]["KHR_materials_unlit"].is_object();
        if wanted_unlit!=reopened_unlit{
            return Err("E_EXPORT: conventional reopening changed the admitted captured-radiance or diffuse material law".into());
        }
        let source=array(&component["colors"])?;let actual=array(&part["colors"]["0"])?;
        if source.len()!=actual.len(){return Err("E_EXPORT: captured appearance vertex count changed".into());}
        for (x,y) in source.iter().zip(actual){
            b.charge(16,c)?;
            if vector::<4>(x)?.map(|v|f64::from(v as f32))!=vector::<4>(y)?{
                return Err("E_EXPORT: independently parsed COLOR_0 disagrees with the original captured appearance".into());
            }
        }
        verified=verified.checked_add(1).ok_or("E_LIMIT: decoded RGB-D components")?;
    }
    if verified!=array(report)?.len(){return Err("E_EXPORT: missing or repeated captured appearance component".into());}
    Ok(Some(json!({"actualDecodedColorComponents":verified,"nativeAppearanceProvenancePreserved":true})))
}

#[cfg(test)] mod tests{
    use super::*;
    fn original(sha:&str,color:Point)->Value{
        json!({"handle":{"namespace":"source","revision":sha,"object":"source:rgbd"},
            "resourcePin":{"sha256":sha,"revision":sha},"sha256":sha,"value":{"width":3,"height":3,
                "depth":vec![1.;9],"valid":vec![true;9],"confidence":vec![1.;9],"sigma":vec![0.01;9],
                "registeredLinearRgb":{"schema":"asterion.calibrated-depth-linear-rgb/1","observable":"captured-linear-radiance",
                    "calibration":{"original":true},"pixels":vec![color;9]}}})
    }
    fn receipt(index:usize,source:&Value,role:&str)->Value{
        json!({"source":index,"sha256":source["sha256"],"handle":source["handle"],"resourcePin":source["resourcePin"],
            "frame":"world","state":"source-asserted-measured","explicitOriginalPartition":true,"partition":role,
            "camera":[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.]]})
    }
    #[test]
    fn separate_capture_lighting_recovers_editable_diffuse_instead_of_one_baked_exposure()->Result<()>{
        fn capture(source:&str,light:&str,gain:Point,diffuse:Point)->Value{
            let rgb=std::array::from_fn(|k|gain[k]*diffuse[k]);
            let mut item=original(source,rgb);
            item["value"]["registeredLinearRgb"]["registeredLampTransfer"]=json!({
                "schema":"asterion.registered-lambertian-radiance-transfer/1","illuminantIdentity":light,
                "calibrationSha256":if light=="first"{"a".repeat(64)}else{"b".repeat(64)},
                "reflectanceScale":"registered-Lambertian-white-reference", "transfer":vec![gain;9],
                "transferSigma":vec![[0.0001;3];9],"radianceSigma":vec![[0.0001;3];9],"unclipped":vec![true;9]});
            item
        }
        let diffuse=[0.35,0.28,0.41];
        let fit=capture("original-fit","first",[0.45,0.6,0.7],diffuse);
        let heldout=capture("original-heldout","independent",[0.95,0.8,0.4],diffuse);
        let report=json!({"components":[{"component":"sheet","sources":[receipt(0,&fit,"fit"),receipt(1,&heldout,"heldout")]}]});
        let asset=json!({"frame":"world","materials":[{"id":"unmeasured-diagnostic-surface"}],"components":[{
            "id":"sheet","material":0,"vertices":[[-1.,-1.,1.],[-1.,5.,1.],[5.,-1.,1.]],"triangles":[[0,1,2]]}]});
        let mut policy=crate::owned_poisson::tests::policy();
        policy["maximumClosedHeldoutFirstHitSigma"]=json!(2.);policy["maximumHeldoutReflectanceResidualSigma"]=json!(3.);
        policy["requireExplicitDepthPartition"]=json!(true);policy["minimumHeldoutSamples"]=json!(1);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<27);
        let material=apply(&asset,&report,&json!([&fit,&heldout]),&policy,&mut b,&c)?;
        assert_eq!(material["asset"]["materials"][1]["unlit"],false);
        for raw in array(&material["asset"]["components"][0]["colors"])?{
            let color=vector::<4>(raw)?;
            for k in 0..3{assert!((color[k]-diffuse[k]).abs()<1e-10);}
        }
        let mut mismatched=heldout.clone();
        mismatched["value"]["registeredLinearRgb"]["pixels"]=json!(vec![[0.1;3];9]);
        assert!(apply(&asset,&report,&json!([&fit,&mismatched]),&policy,&mut b,&c).is_err());
        let mut same=heldout;
        same["value"]["registeredLinearRgb"]["registeredLampTransfer"]["illuminantIdentity"]=json!("first");
        assert!(apply(&asset,&report,&json!([&fit,same]),&policy,&mut b,&c).is_err());
        Ok(())
    }
    #[test]
    fn fit_rgbd_does_not_learn_or_report_color_from_heldout_or_occluded_sources()->Result<()>{
        let fit=original("fit",[0.2,0.3,0.4]);let hold=original("hold",[0.9,0.3,0.4]);
        let result=json!({"components":[{"component":"sheet","sources":[receipt(0,&fit,"fit"),receipt(1,&hold,"heldout")]}]});
        let originals=json!([fit,hold]);
        let mut policy=crate::owned_poisson::tests::policy();policy["maximumClosedHeldoutFirstHitSigma"]=json!(2.);
        policy["requireExplicitDepthPartition"]=json!(true);policy["minimumHeldoutSamples"]=json!(1);
        let asset=json!({"frame":"world","materials":[{"id":"unmeasured-diagnostic-surface"}],"components":[{
            "id":"sheet","material":0,"vertices":[[-1.,-1.,1.],[-1.,5.,1.],[5.,-1.,1.]],"triangles":[[0,1,2]]}]});
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<27);
        let got=apply(&asset,&result,&originals,&policy,&mut b,&c)?;
        let material=&got["asset"]["components"][0];
        let field=array(&material["colors"])?;
        for row in field{
            assert!((real(&row[0])?-0.2).abs()<1e-12);
        }
        let proof=&got["asset"]["extras"]["asterionCapturedAppearance"][0];
        assert!((real(&proof["heldoutViews"][0]["maximumAbsoluteChannelResidual"])?-0.7).abs()<1e-12);
        assert_eq!(proof["heldoutUsedForFit"],false);
        let recovered=field.iter().map(|row|vector::<4>(row).map(|p|p.map(|v|f64::from(v as f32)))).collect::<Result<Vec<_>>>()?;
        let mut reopened=json!({"document":{"extras":got["asset"]["extras"],"materials":[{},{"extensions":{"KHR_materials_unlit":{}}}]},"nodes":[{"mesh":0,"name":"sheet"}],
            "parts":[{"mesh":0,"material":1,"colors":{"0":recovered}}]});
        assert!(verify_reopened(&got["asset"],&reopened,&mut b,&c)?.is_some());
        reopened["parts"][0]["colors"]["0"][1][0]=json!(0.7);
        assert!(verify_reopened(&got["asset"],&reopened,&mut b,&c).is_err());
        let mut covered=asset.clone();
        covered["components"].as_array_mut().ok_or("E_FIXTURE: editable active scene")?.push(json!({
            "id":"occluder","material":0,"vertices":[[-1.,-1.,0.5],[-1.,5.,0.5],[5.,-1.,0.5]],"triangles":[[0,1,2]]}));
        assert!(apply(&covered,&result,&originals,&policy,&mut b,&c).is_err());
        Ok(())
    }
}
