//! Learn an ordinary editable dielectric GGX roughness from independent
//! directional-light RGB-D originals, using the existing fitted diffuse field
//! and exact visible geometry. Never infer a speculative lobe from diffuse or
//! display radiance alone.
use super::{array,count,dot,positive,vector,Budget,Bvh,Capture,Interval,Point,Policy,Ray,Result,Sample,SceneFace,Value};
use crate::owned_mechanics::interval::Range;
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};
const MIN_NATIVE_ROUGHNESS:f64=0.04;

pub(super) struct Observation<'a>{
    calibration:&'a str,illuminant:&'a str,direction:Point,radiance:Point,clipped:&'a [Value],sigma:&'a [Value],
}
fn unit(v:Point)->Result<Point>{
    let length=v[0].hypot(v[1]).hypot(v[2]);
    if !length.is_finite()||length<1e-8{return Err("E_EVIDENCE: independently observed nondegenerate optical direction".into());}
    Ok(v.map(|n|n/length))
}
impl<'a> Observation<'a>{
    pub(super) fn read(record:&'a Value,p:&Policy,n:usize)->Result<Self>{
        if record["schema"]!="asterion.registered-directional-linear-gloss/1"||
            record.as_object().is_none_or(|fields|fields.len()!=9)||
            record["irradianceConvention"]!="absolute-directional-radiance-before-cosine"||
            record["ambientAndUnmodeledLightAbsent"]!=true{
            return Err("E_EVIDENCE: original directional reflectance capture needs calibrated absolute radiance and controlled background".into());
        }
        let calibration=super::super::digest(&record["calibrationSha256"])?;
        let illuminant=record["illuminationIdentity"].as_str().filter(|v|!v.is_empty()&&v.len()<=p.label_bytes)
            .ok_or("E_EVIDENCE: exact original gloss illuminant identity")?;
        let source:Point=vector(&record["directionToLight"])?;
        if (dot(source,source)-1.).abs()>1e-7{return Err("E_EVIDENCE: actual registered unit direction to the original lamp".into());}
        let direction=unit(source)?;
        let radiance:Point=vector(&record["linearRadiance"])?;
        if radiance.iter().any(|v|*v<=0.){return Err("E_EVIDENCE: all controlled lamp channels must be independently measured and positive".into());}
        let clipped=array(&record["unclipped"])?;let sigma=array(&record["radianceSigma"])?;
        if clipped.len()!=n||sigma.len()!=n{return Err("E_EVIDENCE: complete original angular capture uncertainty lattice".into());}
        Ok(Self{calibration,illuminant,direction,radiance,clipped,sigma})
    }
}
struct Settings{
    samples:usize,boxes:usize,min_per_view:usize,min_views:usize,
    sigma:f64,width:f64,leaf:f64,cosine_span:f64,edge_margin:f64,independent_light_cosine:f64,
}
impl Settings {
    fn read(value:&Value)->Result<Self>{
        if value["schema"]!="asterion.e03-ordinary-dielectric-gloss-acquisition/1"{
            return Err("E_AUTHORITY: named original directional roughness acquisition contract".into());
        }
        let out=Self{
            samples:count(&value["maximumRetainedAngularSamples"])?,boxes:count(&value["maximumFitIntervals"])?,
            min_per_view:count(&value["minimumDepthMatchedPixelsPerView"])?,min_views:count(&value["minimumFitIlluminationViews"])?,
            sigma:positive(&value["maximumRadianceResidualSigma"])?,width:positive(&value["maximumCompatibleRoughnessWidth"])?,
            leaf:positive(&value["fitIntervalResolution"])?,cosine_span:positive(&value["minimumFitHalfAngleCosineSpan"])?,
            edge_margin:positive(&value["minimumInteriorBarycentricWeight"])?,
            independent_light_cosine:1.-positive(&value["minimumHeldoutLightDirectionCosineDeficit"])?,
        };
        if out.samples<1||out.boxes<2||out.min_per_view<1||out.min_views<2||out.sigma>10.||out.width>0.5||
            out.leaf<2f64.powi(-28)||out.leaf>out.width*0.25||out.cosine_span>=1.||out.edge_margin>=1./3.||!(0. ..1.).contains(&out.independent_light_cosine){
            return Err("E_AUTHORITY: bounded roughness identification and independent angular evidence policy".into());
        }
        Ok(out)
    }
}
#[derive(Clone,Copy)]
struct Row{ndl:f64,ndv:f64,ndh:f64,target:Range,certified_target:Range}
fn lower_limit(v:Range,minimum:f64)->Range{
    if v.defined{Range::interval(v.low.max(minimum),v.high.max(minimum))}else{v}
}
fn profile(r:Range,row:Row)->Range{
    let l=Range::exact(row.ndl);let v=Range::exact(row.ndv);
    let rough4=r.square().square();let ndh2=Range::exact(row.ndh).square();
    let distribution=rough4.div(lower_limit(Range::exact(std::f64::consts::PI)
        .mul(Range::exact(1.).sub(ndh2).add(ndh2.mul(rough4)).square()),1e-8));
    let k=r.add(Range::exact(1.)).square().mul(Range::exact(0.125));
    let smith=|a:Range|a.div(a.add(Range::exact(1.).sub(a).mul(k)));
    distribution.mul(smith(l)).mul(smith(v)).div(lower_limit(l.mul(v).mul(Range::exact(4.)),1e-8))
}
fn admits(predicted:Range,target:Range)->bool{
    predicted.defined&&predicted.low>=target.low&&predicted.high<=target.high
}
fn viable(predicted:Range,target:Range)->bool{
    !predicted.defined||predicted.low<=target.high&&target.low<=predicted.high
}
fn field_sample(sample:&Sample,obs:&Observation<'_>,normals:&[Point],colors:&[[f64;4]],observed:&[bool],
    faces:&[SceneFace],tree:&Bvh,settings:&Settings,b:&mut Budget,c:&AtomicBool)->Result<Option<Row>>{
    b.charge(220,c)?;
    if !obs.clipped[sample.pixel].as_bool().ok_or("E_EVIDENCE: independently measured radiance validity")?||
        sample.hit.barycentric_bounds.iter().any(|w|w[0]<settings.edge_margin)||
        sample.indices.iter().any(|i|!observed[*i]){return Ok(None);}
    let direction=obs.direction;
    let [a,z,q]=faces[sample.hit.index].points;
    let sub=|p:Point,q:Point|std::array::from_fn(|i|p[i]-q[i]);
    let e=sub(z,a);let f=sub(q,a);
    let geometric=unit([e[1]*f[2]-e[2]*f[1],e[2]*f[0]-e[0]*f[2],e[0]*f[1]-e[1]*f[0]])?;
    if dot(geometric,direction)<=0.{return Ok(None);}
    if tree.closest(Ray{origin:sample.hit.position,direction},Interval::open(0.,f64::INFINITY),&[sample.hit.index],b,c)?.is_some(){
        // Do not assume the measured source ray illuminated an occluded site.
        return Ok(None);
    }
    let n=unit(std::array::from_fn(|k|dot(sample.weights,sample.indices.map(|v|normals[v][k]))))?;
    let v=unit(sample.ray.direction.map(|v|-v))?;
    let ndl=dot(n,direction).clamp(0.,1.);let ndv=dot(n,v).clamp(0.0001,1.);
    if ndl<1e-4||dot(n,v)<=0.{return Ok(None);}
    let h=unit(std::array::from_fn(|i|v[i]+direction[i]))?;
    let ndh=dot(n,h).clamp(0.,1.);let vdh=dot(v,h).clamp(0.,1.);
    let fresnel=0.04+0.96*(1.-vdh).powi(5);
    let error:Point=vector(&obs.sigma[sample.pixel])?;
    if error.into_iter().any(|sigma|sigma<=0.){return Err("E_EVIDENCE: positive independently calibrated angular radiance uncertainty per channel".into());}
    let (mut lower,mut upper)=(f64::NEG_INFINITY,f64::INFINITY);
    let (mut certified_lower,mut certified_upper)=(f64::NEG_INFINITY,f64::INFINITY);
    for k in 0..3{
        let base=dot(sample.weights,sample.indices.map(|i|colors[i][k]));
        let gain=Range::exact(ndl).mul(Range::exact(obs.radiance[k]));
        // Match the native ordinary pinned metallic=0 BRDF parametrization.
        // RGB is the previously fitted linear diffuse, never a specular fit.
        let diffuse=Range::exact(1.).sub(Range::exact(fresnel)).mul(Range::exact(base))
            .div(Range::exact(std::f64::consts::PI)).mul(gain);
        let uncertainty=Range::exact(settings.sigma).mul(Range::exact(error[k]));
        let nominal=Range::exact(sample.color[k]);
        let slope=gain.mul(Range::exact(fresnel));
        let accept_lower=nominal.sub(uncertainty).sub(diffuse).div(slope);
        let accept_upper=nominal.add(uncertainty).sub(diffuse).div(slope);
        if !accept_lower.defined||!accept_upper.defined{return Err("E_NUMERIC: unresolved measured directional spectral envelope".into());}
        lower=lower.max(accept_lower.low);upper=upper.min(accept_upper.high);
        certified_lower=certified_lower.max(accept_lower.high);certified_upper=certified_upper.min(accept_upper.low);
    }
    let target=Range::interval(lower.max(0.),upper);
    if !target.defined{
        return Err("E_UNACCEPTED: original angular data disagrees with one shared passive dielectric lobe".into());
    }
    let certified_target=Range::interval(certified_lower.max(0.),certified_upper);
    if !certified_target.defined{return Err("E_UNACCEPTED: calibrated spectral uncertainty has no certifiably shared lobe".into());}
    Ok(Some(Row{ndl,ndv,ndh,target,certified_target}))
}

fn isolate(fit:&[Row],settings:&Settings,b:&mut Budget,c:&AtomicBool)->Result<Option<(f64,[f64;2],usize)>>{
    let mut stack=[(0.,0.);64];let mut len=1;stack[0]=(MIN_NATIVE_ROUGHNESS,1.);
    let mut low=f64::INFINITY;let mut high=f64::NEG_INFINITY;let mut candidate=None;
    let mut visited=0usize;
    while len>0{
        if visited==settings.boxes{return Err("E_LIMIT: calibrated continuous roughness isolation budget".into());}
        visited+=1;b.charge(64,c)?;len-=1;
        let (a,z)=stack[len];
        let r=Range::interval(a,z);
        let mut possible=true;let mut all=true;
        for &row in fit{
            b.charge(140,c)?;let guess=profile(r,row);
            if !viable(guess,row.target){possible=false;break;}
            all&=admits(guess,row.certified_target);
        }
        if !possible{continue;}
        let middle=(a+z)*0.5;
        if all||z-a<=settings.leaf{
            low=low.min(a);high=high.max(z);
            if all{candidate=Some(middle);}else if candidate.is_none(){
                let mut compatible=true;
                for &row in fit{
                    b.charge(140,c)?;
                    if !admits(profile(Range::exact(middle),row),row.certified_target){compatible=false;break;}
                }
                if compatible{candidate=Some(middle);}
            }
        }else{
            if len+2>stack.len(){return Err("E_LIMIT: continuous roughness subdivision stack".into());}
            stack[len]=(middle,z);stack[len+1]=(a,middle);len+=2;
        }
    }
    if high-low>settings.width{return Ok(None);}
    Ok(candidate.map(|value|(value,[low,high],visited)))
}

pub(super) fn fit(captures:&[Capture<'_>],asset:&Value,mesh:&Value,owner:usize,colors:&[[f64;4]],fitted_vertices:&[usize],
    faces:&[SceneFace],tree:&Bvh,p:&Policy,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        let settings=Settings::read(policy)?;
        let normals=array(&mesh["normals"])?;
        if normals.len()!=colors.len()||!asset["timeline"].is_null()||!mesh["parentComponent"].is_null()||
            !mesh["nodeTransform"].is_null()||!mesh["transform"].is_null(){
            return Err("E_EVIDENCE: calibrated original angular fit needs an exact shared posed metric frame and its native shading normals".into());
        }
        b.reserve(u64::try_from(normals.len())?.checked_mul(40).ok_or("E_LIMIT: original directional normals")?)?;
        let normals=normals.iter().map(|n|{b.charge(24,c)?;unit(vector(n)?)}).collect::<Result<Vec<_>>>()?;
        let mut observed=vec![false;normals.len()];
        for &index in fitted_vertices{b.charge(4,c)?;observed[index]=true;}
        if observed.iter().any(|v|!*v){
            return Err("E_EVIDENCE: one transferable common gloss factor requires fitted diffuse support across this editable material component".into());
        }
        let mut fitted=BTreeSet::new();let mut independent=BTreeSet::new();let mut captures_seen=BTreeSet::new();
        let mut fit_face_support=BTreeSet::new();let mut heldout_face_support=BTreeSet::new();
        let mut fit_lamps=Vec::new();let mut independent_lamps=Vec::new();
        for capture in captures{
            b.reserve(96)?;b.charge(96,c)?;
            if !captures_seen.insert(super::super::digest(capture.digest)?){return Err("E_EVIDENCE: duplicate raw capture cannot cross diffuse or angular evidence partitions".into());}
        }
        let mut fit_rows=Vec::new();let mut heldout=Vec::new();let mut fit_captures=Vec::new();
        let mut total=0usize;let mut minimum=1f64;let mut maximum=0f64;
        for capture in captures.iter().filter(|sample|sample.gloss.is_some()){
            let obs=capture.gloss.as_ref().ok_or("E_INVARIANT: actual registered gloss view")?;
            b.reserve(1024)?;b.charge(48,c)?;
            let (pool,directions)=if capture.heldout{(&mut independent,&mut independent_lamps)}else{(&mut fitted,&mut fit_lamps)};
            pool.insert(obs.illuminant);directions.push(obs.direction);
            let mut rows=Vec::new();
            capture.observe(faces,owner,tree,p,b,c,|s,b|{
                let Some(row)=field_sample(&s,obs,&normals,colors,&observed,faces,tree,&settings,b,c)? else{return Ok(());};
                if total>=settings.samples{return Err("E_LIMIT: retained original directional samples".into());}
                total+=1;b.reserve(192)?;rows.try_reserve(1)?;rows.push(row);
                let support=if capture.heldout{&mut heldout_face_support}else{&mut fit_face_support};
                if !support.contains(&s.hit.index){b.reserve(64)?;support.insert(s.hit.index);}
                Ok(())
            })?;
            if rows.len()<settings.min_per_view{
                return Err("E_EVIDENCE: controlled original gloss view lacks enough unclipped depth, shading and source unoccluded support".into());
            }
            let receipt=json!({"originalSha256":capture.digest,"calibrationSha256":obs.calibration,"illuminationIdentity":obs.illuminant,
                "matchedVisibleSamples":rows.len()});
            if capture.heldout{heldout.push((receipt,rows));}else{
                for row in &rows{b.charge(8,c)?;minimum=minimum.min(row.ndh);maximum=maximum.max(row.ndh);}
                // Budget retaining the original bank and the contiguous fitting
                // copy at the same time until this original buffer is dropped.
                let scratch=u64::try_from(rows.len())?.checked_mul(96).ok_or("E_LIMIT: original angular sample append")?;
                b.reserve(scratch)?;fit_rows.try_reserve(rows.len())?;fit_rows.extend(rows);b.release(scratch);fit_captures.push(receipt);
            }
        }
        if fitted.len()<settings.min_views||independent.is_empty()||!fitted.is_disjoint(&independent)||maximum-minimum<settings.cosine_span{
            return Err("E_EVIDENCE: directional gloss needs independent new lamp conditions and varying original fit half angles".into());
        }
        for held in &independent_lamps{for fit in &fit_lamps{
            b.charge(16,c)?;
            if dot(*held,*fit)>=settings.independent_light_cosine{
                return Err("E_EVIDENCE: held-out lobe observation repeats a fitted lamp direction within signed calibration tolerance".into());
            }
        }}
        let Some((candidate,compatible,boxes))=isolate(&fit_rows,&settings,b,c)? else{
            return Err("E_UNACCEPTED: original fit views do not identify editable isotropic roughness within the authorized uncertainty".into());
        };
        let portable=f64::from(candidate as f32);
        let mut heldout_receipts=Vec::new();
        for row in &fit_rows{
            b.charge(140,c)?;
            if !admits(profile(Range::exact(portable),*row),row.certified_target){
                return Err("E_UNACCEPTED: representable ordinary roughness is not supported by every original fit view".into());
            }
        }
        for (mut receipt,rows) in heldout{
            for row in &rows {
                b.charge(140,c)?;
                if !admits(profile(Range::exact(portable),*row),row.certified_target){
                    return Err("E_UNACCEPTED: separate original directional radiance cannot confirm the fitted editable roughness".into());
                }
            }
            receipt["validation"]=json!("separate-original-visible-lobe-within-registered-radiance-uncertainty");
            heldout_receipts.push(receipt);
        }
        Ok(json!({"schema":"asterion.e03-observed-ordinary-dielectric-ggx/1","roughness":portable,"fitCompatibleEnclosure":compatible,
            "fitIntervalsVisited":boxes,"fitViews":fit_captures,"heldoutViews":heldout_receipts,"lastFitHalfAngleCosineRange":[minimum,maximum],
            "dielectricNormalIncidenceFresnel":0.04,"maximumRadianceResidualSigma":settings.sigma,"heldoutUsedForFit":false,
            "fitObservedSceneFaceOrdinals":fit_face_support,"heldoutObservedSceneFaceOrdinals":heldout_face_support,
            "explicitAssumption":"one shared isotropic lobe on this editable material component; recorded measured strata do not prove constant angular response on unobserved faces",
            "scope":"common isotropic dielectric roughness with pre-fitted linear diffuse, known directional illumination and fixed Fresnel; no anisotropy, arbitrary specular color or empirical competence claim"}))
    })
}
