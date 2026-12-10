//! Calibrated straight-through homogeneous optical acquisition. All fit and
//! held-out lengths come from the actual independently closed native shell,
//! not supplied thickness, screen alpha, or an assumed rectangular volume.
use super::{check,hash,json,volume_absorption,NativeAsset,NativeView,RenderBudget,Result,Value};
use crate::{native_geometry::{Point,Ray},owned_inference::Budget,owned_mechanics::interval::{log_range,Range}};
use std::{cell::Cell,collections::BTreeSet,sync::atomic::AtomicBool};
#[path="scene_volume_affine_acquisition.rs"]mod affine;
pub(crate) use affine::{acquire as acquire_affine,verify_saved as verify_saved_affine};

fn rows(v:&Value)->Result<&[Value]>{v.as_array().map(Vec::as_slice).ok_or_else(||"E_TYPE: complete measured optical source rows".into())}
fn scalar(v:&Value)->Result<f64>{v.as_f64().filter(|x|x.is_finite()).ok_or_else(||"E_EVIDENCE: finite measured optical scalar".into())}
fn positive(v:&Value)->Result<f64>{let n=scalar(v)?;if n<=0.{return Err("E_EVIDENCE: positive measured optical bound".into());}Ok(n)}
fn point(v:&Value)->Result<Point>{
    let a=rows(v)?;if a.len()!=3{return Err("E_EVIDENCE: exact calibrated ray or RGB channels".into());}
    Ok([scalar(&a[0])?,scalar(&a[1])?,scalar(&a[2])?])
}
fn digest(v:&Value)->Result<&str>{
    v.as_str().filter(|s|s.len()==64&&s.bytes().all(|x|x.is_ascii_digit()||(b'a'..=b'f').contains(&x))).ok_or_else(||"E_EVIDENCE: exact original measured source hash".into())
}
fn label(v:&Value)->Result<&str>{v.as_str().filter(|s|!s.is_empty()&&s.len()<=1024).ok_or_else(||"E_EVIDENCE: exact bounded measured identity".into())}
struct Policy{volume:volume_absorption::Policy,renderer:Value,upper:f64,width:f64,separation:f64,residual:f64,samples:usize,per_view:usize,render_rays:u64}
impl Policy{
    fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.e03-closed-shell-absorption-acquisition/1"||v.as_object().is_none_or(|v|v.len()!=10){
            return Err("E_AUTHORITY: exact signed homogeneous optical acquisition profile".into());
        }
        let renderer=v["nativeVolumePolicy"].clone();
        if renderer["schema"]!="asterion.native-posed-homogeneous-absorption/1"{
            return Err("E_AUTHORITY: signed native homogeneous path traversal policy".into());
        }
        let out=Self{volume:volume_absorption::Policy::read(&renderer)?,renderer,
            upper:positive(&v["maximumAbsorptionPerMetre"])?,
            width:positive(&v["maximumCompatibleAbsorptionWidth"])?,
            separation:positive(&v["minimumIndependentPathDifferenceMetres"])?,
            residual:positive(&v["maximumMeasuredResidualSigma"])?,
            samples:usize::try_from(v["maximumMeasuredRays"].as_u64().ok_or("E_LIMIT: signed native optical sample count")?)?,
            per_view:usize::try_from(v["minimumRaysPerOriginal"].as_u64().ok_or("E_LIMIT: minimum measured paths per actual original")?)?,
            render_rays:v["maximumNativePreviewRays"].as_u64().filter(|n|(1..=8_000_000).contains(n))
                .ok_or("E_LIMIT: exact separate native transparent preview ray grant")?};
        if out.upper>f64::from(f32::MAX)||out.width>=out.upper||out.residual>10.||out.per_view==0||out.per_view>out.samples||
            v["measurementLaw"]!="unscattered-nonrefracting-calibrated-transmission"{
            return Err("E_AUTHORITY: actual passive optical profile, sample coverage and identifiable coefficient bounds".into());
        }
        Ok(out)
    }
}
struct Capture<'a>{source:&'a str,calibration:&'a str,fit:bool,rays:&'a [Value]}
#[derive(Clone,Copy)]
struct Measurement{ray:Ray,detector:f64,compatible:[Range;3],accepted:[Range;3]}
impl Measurement{
    fn read(v:&Value,sigma:f64)->Result<Self>{
        if v.as_object().is_none_or(|m|m.len()!=8)||v["unclipped"]!=true{
            return Err("E_EVIDENCE: calibrated unclipped separate direct and through-band observations".into());
        }
        let origin=point(&v["originMetres"])?;let direction=point(&v["direction"])?;
        let norm=direction[0].hypot(direction[1]).hypot(direction[2]);
        if (norm-1.).abs()>1e-8{return Err("E_EVIDENCE: signed ray in a common metric frame must have unit direction".into());}
        let detector=positive(&v["detectorDistanceMetres"])?;
        let open=point(&v["withoutSpecimenLinearRgb"])?;let through=point(&v["throughSpecimenLinearRgb"])?;
        let open_error=point(&v["withoutSpecimenSigma"])?;let through_error=point(&v["throughSpecimenSigma"])?;
        let mut compatible=[Range::exact(0.);3];let mut accepted=compatible;
        for k in 0..3{
            let w=Range::exact(open[k]);let f=Range::exact(through[k]);
            if open_error[k]<=0.||through_error[k]<=0.{return Err("E_EVIDENCE: positive independent radiometer uncertainties".into());}
            let dw=Range::exact(open_error[k]).mul(Range::exact(sigma));
            let df=Range::exact(through_error[k]).mul(Range::exact(sigma));
            let low=f.sub(df).div(w.add(dw));let high=f.add(df).div(w.sub(dw));
            if !low.defined||!high.defined||w.sub(dw).low<=0.||low.low<=0.||low.high>1.{
                return Err("E_EVIDENCE: measured through/open ratio is not resolved on a passive, unsaturated channel".into());
            }
            compatible[k]=Range::interval(low.low,high.high.min(1.));
            accepted[k]=Range::interval(low.high,high.low.min(1.));
            if !compatible[k].defined||!accepted[k].defined{return Err("E_UNIDENTIFIED: original optical ratio confidence interval".into());}
        }
        Ok(Self{ray:Ray{origin,direction},detector,compatible,accepted})
    }
}
fn material(coefficient:Point)->Value{
    json!({"id":"qualified-transparent-absorption","base_color":[1,1,1,0],"alphaMode":"BLEND",
        "nativeVolumeAbsorption":{"schema":"asterion.native-homogeneous-absorption-coefficient/1",
            "inverseMetresLinearRGB":coefficient}})
}
pub(super) fn parse_original(raw:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Value,String)>{
    if let Some(bytes)=raw.pointer("/bytes/nativeBytes"){
        let data=rows(bytes)?;
        let extent=u64::try_from(data.len())?;
        return b.with_live_scope(|b|{
            b.reserve(extent.checked_mul(2).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: actual unresolved radiometry bytes")?)?;
            let mut mem=Vec::new();mem.try_reserve_exact(data.len())?;
            for chunk in data.chunks(16384){
                b.charge(u64::try_from(chunk.len())?,c)?;
                for byte in chunk{mem.push(u8::try_from(byte.as_u64().ok_or("E_TYPE: original optical encoded byte")?)?);}
            }
            let sha=hash(&mem);
            if raw["sha256"]!=sha.as_str(){return Err("E_EVIDENCE: raw measured optical original changed before parsing".into());}
            let mut limits=crate::operative::Limits::default();
            limits.memory_bytes=b.max_bytes.saturating_sub(b.live_bytes);
            limits.work=b.max_work.saturating_sub(b.work);
            let mut syntax=crate::operative::Budget::new(limits,c);
            let measured=crate::operative::transactions::json_extent(&mem,&mut syntax);
            b.charge(syntax.work,c)?;
            b.reserve(measured?)?;
            Ok((serde_json::from_slice(&mem)?,sha))
        });
    }
    let value=&raw["value"];
    let authority=crate::native_program::value_bytes(value,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.with_live_scope(|b|{
        b.reserve(authority.checked_mul(2).ok_or("E_LIMIT: canonical pinned original radiometry")?)?;
        b.charge(authority.div_ceil(8)+1,c)?;
        Ok((value.clone(),hash(crate::canonical(value)?.as_bytes())))
    })
}
fn prepare(component:&Value,coefficient:Point,policy:&Policy,b:&mut Budget,c:&AtomicBool)->Result<volume_absorption::Volumes>{
    prepare_material(component,material(coefficient),policy.volume,b,c)
}
fn prepare_material(component:&Value,law:Value,policy:volume_absorption::Policy,b:&mut Budget,c:&AtomicBool)->Result<volume_absorption::Volumes>{
    let bytes=crate::native_program::value_bytes(component,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(bytes.checked_mul(2).and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: retained editable calibration shell")?)?;
    b.charge(bytes.div_ceil(8)+1,c)?;
    let mut isolated=component.clone();isolated["material"]=json!(0);
    let native=json!({"joints":[],"materials":[law],"components":[isolated]});
    let mut render=RenderBudget::default();
    render.decoded_bytes=render.decoded_bytes.min(usize::try_from(b.max_bytes.saturating_sub(b.live_bytes))?);
    render.fragment_work=render.fragment_work.min(b.max_work.saturating_sub(b.work));
    let performed=Cell::new(0u64);
    let loaded=NativeAsset::from_mesh_resources_observed(&native,json!({}),&render,&|_,_,_|Err("E_SCOPE: original calibration shell cannot use an external raster".into()),c,&performed);
    b.charge(performed.get(),c)?;
    let loaded=loaded?;
    b.reserve(loaded.resident_bytes()?)?;
    let view=NativeView::default();
    volume_absorption::Volumes::prepare(&loaded.asset,&view,Some(policy),b,c)?.ok_or_else(||"E_BINDING: actual absorbing closed volume was not constructed".into())
}
fn extent(measured:Measurement,scene:&volume_absorption::Volumes,b:&mut Budget,c:&AtomicBool)->Result<Range>{
    b.with_live_scope(|b|{
        let path=scene.trace(measured.ray,b,c)?;
        path.measured_extent(measured.detector,b,c)
    })
}

pub(crate) fn acquire(asset:&Value,component:&Value,sources:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let answer=b.with_live_scope(|b|{
        let frame=label(&asset["frame"])?;
        let raws=rows(sources)?;
        b.reserve(u64::try_from(raws.len())?.checked_mul(384).ok_or("E_LIMIT: immutable absorption original inventory")?)?;
        let mut decoded=Vec::new();decoded.try_reserve_exact(raws.len())?;
        for raw in raws{
            let (value,observed)=parse_original(raw,b,c)?;
            b.reserve(crate::native_program::value_bytes(&value,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            decoded.push((value,observed));
        }
        let first=&decoded.first().ok_or("E_EVIDENCE: actual pinned absorption originals")?.0;
        let target=if component.is_null(){label(&first["component"])?}else{label(component)?};
        let from_original=policy.is_null();
        let p=Policy::read(if from_original{&first["acquisitionPolicy"]}else{policy})?;
        let components=rows(&asset["components"])?;
        let mut matching=components.iter().enumerate().filter(|(_,v)|v["id"].as_str()==Some(target));
        let (slot,original)=matching.next().ok_or("E_BINDING: actual calibrated transparent component")?;
        if matching.next().is_some()||!asset["timeline"].is_null()||!original["parentComponent"].is_null()||
            original["faceMaterials"].as_array().is_some_and(|v|!v.is_empty())||!original["colors"].is_null()||
            original["joint_indices"].as_array().is_some_and(|v|!v.is_empty()){
            return Err("E_SCOPE: actual measured opaque diagnostic shell in one defined static native pose".into());
        }
        let base=usize::try_from(original["material"].as_u64().ok_or("E_BINDING: actual selected diagnostic material")?)?;
        if rows(&asset["materials"])?.get(base).is_none_or(|v|v["id"]!="unmeasured-diagnostic-surface"){
            return Err("E_AUTHORITY: calibrated absorption may not overwrite an already owned material law".into());
        }
        let mut captures=Vec::new();captures.try_reserve_exact(raws.len())?;
        let mut seen=BTreeSet::new();let mut calibrations=BTreeSet::new();let mut count=0usize;
        for (raw,(measured,observed)) in raws.iter().zip(&decoded){
            check(c)?;b.charge(256,c)?;
            let sha=digest(&raw["sha256"])?;
            if !seen.insert(sha)||raw["resourcePin"]["sha256"]!=sha||raw["handle"]["revision"]!=raw["resourcePin"]["revision"]||
                label(&raw["handle"]["namespace"])?.is_empty()||label(&raw["handle"]["object"])?.is_empty()||observed.as_str()!=sha||
                measured["schema"]!="asterion.calibrated-isolated-transmission-original/1"||measured["frame"]!=frame||
                measured["component"]!=target||raw.get("partition").is_some_and(|v|v!=&measured["partition"])||
                from_original&&measured["acquisitionPolicy"]!=first["acquisitionPolicy"]||
                measured["scatteringRefractionAndSurfaceLossAbsent"]!=true{
                return Err("E_EVIDENCE: exact signed isolated straight-through original and metric specimen identity".into());
            }
            let calibration=digest(&measured["calibrationSha256"])?;
            if !calibrations.insert(calibration){return Err("E_EVIDENCE: distinct original optical calibration conditions required".into());}
            let fit=match measured["partition"].as_str(){Some("fit")=>true,Some("heldout")=>false,
                _=>return Err("E_EVIDENCE: separate original fit and heldout optical authority".into())};
            let rays=rows(&measured["rays"])?;
            count=count.checked_add(rays.len()).filter(|n|*n<=p.samples).ok_or("E_LIMIT: aggregate signed optical ray inventory")?;
            if rays.len()<p.per_view{return Err("E_EVIDENCE: too few measured rays in actual optical original".into());}
            captures.push(Capture{source:sha,calibration,fit,rays});
        }
        if captures.iter().filter(|v|v.fit).count()<2||!captures.iter().any(|x|!x.fit){
            return Err("E_EVIDENCE: two original acquisitions and at least one withheld optical original".into());
        }
        b.reserve(u64::try_from(count)?.checked_mul(48).ok_or("E_LIMIT: retained optical fit path lengths")?)?;
        let mut fit_lengths=Vec::new();fit_lengths.try_reserve_exact(count)?;
        let mut enclosure=[Range::interval(0.,p.upper);3];
        let fit_views=b.with_live_scope(|b|{
            let probe=prepare(original,[1.;3],&p,b,c)?;
            let mut fit_views=Vec::new();
            for camera in captures.iter().filter(|v|v.fit){
                b.reserve(384)?;
                for ray in camera.rays{
                    b.charge(384,c)?;let measured=Measurement::read(ray,p.residual)?;
                    let length=extent(measured,&probe,b,c)?;
                    fit_lengths.push(length);
                    for k in 0..3{
                        let coefficient=log_range(measured.compatible[k],b,c)?.neg().div(length);
                        if !coefficient.defined{return Err("E_UNIDENTIFIED: exact original absorption coefficient inequality".into());}
                        enclosure[k]=Range::interval(enclosure[k].low.max(coefficient.low),enclosure[k].high.min(coefficient.high));
                        if !enclosure[k].defined{return Err("E_UNACCEPTED: calibrated originals disagree with one homogeneous passive absorption material".into());}
                    }
                }
                fit_views.push(json!({"originalSha256":camera.source,"calibrationSha256":camera.calibration,"fitPaths":camera.rays.len()}));
            }
            Ok(fit_views)
        })?;
        b.reserve(crate::native_program::value_bytes(&json!(fit_views),b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        let min=fit_lengths.iter().map(|v|v.high).fold(f64::INFINITY,f64::min);
        let max=fit_lengths.iter().map(|v|v.low).fold(0.,f64::max);
        if max-min<p.separation||enclosure.iter().any(|v|v.high-v.low>p.width){
            return Err("E_UNIDENTIFIED: calibrated optical exposures do not resolve the three coefficients at independent physical path lengths".into());
        }
        let coefficient:Point=enclosure.map(|v|f64::from((v.low+(v.high-v.low)*0.5)as f32));
        let accepted=b.with_live_scope(|b|{
            let actual=prepare(original,coefficient,&p,b,c)?;let mut output=Vec::new();
            for camera in &captures{
                let mut novel=false;let mut residual=0f64;
                for ray in camera.rays{
                    b.charge(384,c)?;let measured=Measurement::read(ray,p.residual)?;
                    b.with_live_scope(|b|{
                        let path=actual.trace(measured.ray,b,c)?;
                        let length=path.measured_extent(measured.detector,b,c)?;
                        if !camera.fit{
                            let mut novel_path=true;
                            for prior in &fit_lengths{
                                b.charge(16,c)?;
                                if (length.low-prior.high).max(prior.low-length.high)<p.separation{novel_path=false;break;}
                            }
                            novel|=novel_path;
                        }
                        let transmitted=path.at(Some([measured.detector;2]),b,c)?;
                        for k in 0..3{
                            let band=measured.accepted[k];let observed=f64::from(transmitted[k]);
                            if observed<band.low||observed>band.high{
                                return Err("E_UNACCEPTED: actual renderer absorption on the exact closed geometry rejects an original measurement".into());
                            }
                            residual=residual.max((observed-(band.low+band.high)*0.5).abs());
                        }
                        Ok(())
                    })?;
                }
                if !camera.fit{
                    if !novel{return Err("E_EVIDENCE: withheld original reuses fit chord lengths instead of a new observable optical path".into());}
                    b.reserve(512)?;
                    output.push(json!({"originalSha256":camera.source,"calibrationSha256":camera.calibration,
                        "observedRendererPaths":camera.rays.len(),"maximumAbsoluteMeasuredTransmissionResidual":residual,
                        "independentLengthObservable":true}));
                }
            }
            Ok(output)
        })?;
        b.reserve(crate::native_program::value_bytes(&json!(accepted),b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        let asset_bytes=crate::native_program::value_bytes(asset,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(asset_bytes.checked_add(16384).ok_or("E_LIMIT: actual retained calibrated native transparent surface")?)?;
        b.charge(asset_bytes.div_ceil(8)+1,c)?;
        let mut result=asset.clone();
        let catalog=result["materials"].as_array_mut().ok_or("E_BINDING: native optical material catalog")?;
        let new=catalog.len();catalog.push(material(coefficient));
        result["components"][slot]["material"]=json!(new);
        let proof=json!({"schema":"asterion.observed-native-homogeneous-absorption/1","component":target,
            "inverseMetresLinearRGB":coefficient,"coefficientEnclosures":enclosure.map(|v|[v.low,v.high]),
            "fitOriginals":fit_views,"heldoutOriginals":accepted,"heldoutUsedForFitting":false,
            "exactGeometryPathUsedByRenderer":true,"nativeVolumePolicy":p.renderer,
            "renderLighting":{"ambient":[0,0,0],"directional":[],"exposure":1,"toneMap":"linear",
                "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":p.render_rays,
                    "maximumIntersectionsPerRay":1,"surfaceBiasMetres":0,"volumeAbsorption":p.renderer,"attenuateCameraBackground":true}},
            "conventionalReadback":"not-claimed-for-variable-world-chord-length",
            "scope":"isolated nonrefracting unscattered homogeneous attenuation on actual independently closed shell"});
        result["extras"]["asterionMeasuredAbsorption"]=proof.clone();
        Ok(json!({"asset":result,"independentObservation":proof}))
    })?;
    let bytes=crate::native_program::value_bytes(&answer,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(bytes)?;b.charge(bytes.div_ceil(16)+1,c)?;Ok(answer)
}

#[cfg(test)]
mod fixtures{
    use super::*;
    fn original(id:&str,partition:&str,rays:Value)->Value{
        let value=json!({"schema":"asterion.calibrated-isolated-transmission-original/1","frame":"world","component":"glass",
            "partition":partition,"calibrationSha256":hash(id.as_bytes()),"scatteringRefractionAndSurfaceLossAbsent":true,"rays":rays});
        // Fractional radiometry belongs in the pinned native byte payload, not the
        // integer-only portable JSON wire canonicalizer.
        let bytes=serde_json::to_vec(&value).unwrap();
        let sha=hash(&bytes);
        json!({"sha256":sha,"partition":partition,"resourcePin":{"sha256":sha,"revision":sha},
            "handle":{"namespace":"original","object":"source:calibrated-through-measurement","revision":sha},"bytes":{"nativeBytes":bytes}})
    }
    #[test]
    fn exact_shell_originals_fit_native_transparency_and_render_original_backdrop()->Result<()>{
        let coefficient=[0.25f64,0.5,1.0];
        let measured=|origin:Point,direction:Point,length:f64|{
            json!({"originMetres":origin,"direction":direction,"detectorDistanceMetres":5,"unclipped":true,
                "withoutSpecimenLinearRgb":[1,1,1],"throughSpecimenLinearRgb":coefficient.map(|v|(-v*length).exp()),
                "withoutSpecimenSigma":[1e-5,1e-5,1e-5],"throughSpecimenSigma":[1e-5,1e-5,1e-5]})
        };
        let normal=measured([0.25,0.3,-1.],[0.,0.,1.],1.);
        let wide=5f64.sqrt();
        let slant=measured([-0.25,0.3,-1.],[1./wide,0.,2./wide],wide/2.);
        let unseen=measured([-0.625,0.3,-1.],[0.6,0.,0.8],1.25);
        let good=json!([original("normal","fit",json!([normal])),
            original("slant","fit",json!([slant])),original("independent","heldout",json!([unseen]))]);
        let mesh=json!({"frame":"world","joints":[],"materials":[{"id":"unmeasured-diagnostic-surface"}],
            "components":[{"id":"glass","material":0,
                "vertices":[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],
                "triangles":[[0,2,1],[0,3,2],[4,5,6],[4,6,7],[0,4,7],[0,7,3],[1,2,6],[1,6,5],[0,1,5],[0,5,4],[3,7,6],[3,6,2]]}]});
        let policy=json!({"schema":"asterion.e03-closed-shell-absorption-acquisition/1",
            "measurementLaw":"unscattered-nonrefracting-calibrated-transmission",
            "maximumAbsorptionPerMetre":20,"maximumCompatibleAbsorptionWidth":0.006,"minimumIndependentPathDifferenceMetres":0.03,
            "maximumMeasuredResidualSigma":3,"maximumMeasuredRays":32,"minimumRaysPerOriginal":1,"maximumNativePreviewRays":100000,
            "nativeVolumePolicy":{"schema":"asterion.native-posed-homogeneous-absorption/1","maximumIndependentShellPairs":1000,
                "maximumCrossingsPerRay":32,"maximumPathLengthUncertaintyMetres":1e-6}});
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<30);
        let result=acquire(&mesh,&json!("glass"),&good,&policy,&mut b,&c)?;
        let proof=&result["independentObservation"];
        assert_eq!(proof["heldoutOriginals"][0]["observedRendererPaths"],1);
        assert!(point(&proof["inverseMetresLinearRGB"])?.into_iter().zip(coefficient).all(|(a,z)|(a-z).abs()<1e-4));
        let palette=RenderBudget::default();
        let native=NativeAsset::from_mesh(&result["asset"],json!({}),&palette,&c)?;
        let viewport=json!({"background":[255,255,255,255],
            "camera":{"position":[0.5,0.5,-2],"target":[0.5,0.5,0],"up":[0,1,0],"projection":"orthographic","height":0.75,"near":0.01,"far":10}});
        let camera=NativeView::from_value(&viewport)?;
        let image=native.render(12,12,&camera,&palette,&c)?;
        let mut explicit=viewport;explicit["lighting"]=proof["renderLighting"].clone();
        let reference=native.render(12,12,&NativeView::from_value(&explicit)?,&palette,&c)?;
        assert_eq!(image.rgba(),reference.rgba());
        let pixel=&image.rgba()[4*(6*12+6)..4*(6*12+7)];
        let expected=coefficient.map(|sigma|{
            let v=(-sigma).exp();((1.055*v.powf(1./2.4)-0.055)*255.).round()as u8
        });
        assert!(pixel[..3].iter().zip(expected).all(|(a,z)|a.abs_diff(z)<=2));
        let mut different=good;
        let mut falsified=unseen;
        falsified["throughSpecimenLinearRgb"]=json!([0.40,0.31,0.20]);
        different[2]=original("different measured reference","heldout",json!([falsified]));
        assert!(acquire(&mesh,&json!("glass"),&different,&policy,&mut b,&c).is_err());
        different[2]=original("same chord in different capture","heldout",json!([normal]));
        assert!(acquire(&mesh,&json!("glass"),&different,&policy,&mut b,&c).is_err());
        Ok(())
    }
}
