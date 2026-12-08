//! Signed sampled equivalence of actual native and independently reopened
//! conventional animation rasterizations. This is not viewer certification:
//! neither a matching exporter declaration nor matching asset hashes suffice.
use super::{mechanical_glb,number,Budget,Result,Value};
use crate::scene_asset::{NativeAsset,NativeView,RenderBudget,SceneRaster};
use serde_json::json;
use std::{cell::Cell,sync::atomic::AtomicBool};

struct Limits{
    width:u32,height:u32,maximum_color:u8,maximum_depth:f64,maximum_mismatch:usize,minimum_foreground:usize,
    require_all:bool,budget:RenderBudget,
}
impl Limits{
    fn from(value:&Value)->Result<Self>{
        let whole=|key:&str|value[key].as_u64().ok_or("E_TYPE: actual signed conventional sampled parity bound");
        if value["schema"]!="asterion.native-conventional-scene-sample-parity/1"{return Err("E_TYPE: signed scene sample parity policy".into());}
        let width=u32::try_from(whole("width")?)?;let height=u32::try_from(whole("height")?)?;
        let maximum_color=u8::try_from(whole("maximumChannelError8Bit")?)?;
        let maximum_depth=number(&value["maximumDepthDisplacementMetres"])?;
        let maximum_mismatch=usize::try_from(whole("maximumCoverageMismatchPixels")?)?;
        let minimum_foreground=usize::try_from(whole("minimumJointForegroundPixels")?)?;
        let require_all=value["requireParityForAlternate"].as_bool().ok_or("E_TYPE: explicit policy on a rendered alternate disagreement")?;
        let budget=RenderBudget::from_value(value.get("renderBudget"))?;
        if !(8..=1024).contains(&width)||!(8..=1024).contains(&height)||maximum_depth<0.||maximum_depth>0.01||
            maximum_color>16||minimum_foreground==0||minimum_foreground>width as usize*height as usize
            ||maximum_mismatch>width as usize*height as usize/100{
            return Err("E_SCOPE: independently bounded visible parity resolution and error admission".into());
        }
        Ok(Self{width,height,maximum_color,maximum_depth,maximum_mismatch,minimum_foreground,require_all,budget})
    }
}
fn time(value:&Value)->Result<(u64,u64)>{
    let [n,d]=crate::scene_camera_dolly::exact_time(value)?;
    Ok((n,d))
}
fn lt(a:(u64,u64),z:(u64,u64))->bool{u128::from(a.0)*u128::from(z.1)<u128::from(z.0)*u128::from(a.1)}

fn compare(first:&SceneRaster,rgba:&[u8],depth:&[f32],ids:&[u32],profile:&Limits,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let n=profile.width as usize*profile.height as usize;
    if first.width!=profile.width||first.height!=profile.height||
        [depth.len(),ids.len(),first.depth.len(),first.face_ids.len()].into_iter().any(|count|count!=n)
        ||rgba.len()!=n*4||first.rgba.len()!=n*4{
        return Err("E_INTEGRITY: actual independently reopened raster extent".into());
    }
    let(mut coverage_mismatch,mut jointly_visible,mut color,mut metric)=(0usize,0usize,0u8,0.0f64);
    let mut first_disagreement=None;
    for i in 0..n{
        if i%1024==0{b.charge(u64::try_from((n-i).min(1024))?.checked_mul(24).ok_or("E_LIMIT: bounded raster comparison work")?,c)?;}
        let a=first.face_ids[i]!=u32::MAX;let z=ids[i]!=u32::MAX;
        if first.depth[i].is_finite()!=a||depth[i].is_finite()!=z{
            return Err("E_BINDING: reopened surface coverage and metric depth disagree".into());
        }
        if a!=z{coverage_mismatch+=1;}
        if a&&z{jointly_visible+=1;}
        let channel=first.rgba[i*4..i*4+4].iter().zip(&rgba[i*4..i*4+4]).map(|(&p,&q)|p.abs_diff(q)).max().unwrap_or(0);
        let displacement=if a&&z{(f64::from(first.depth[i])-f64::from(depth[i])).abs()}else{0.};
        color=color.max(channel);metric=metric.max(displacement);
        if first_disagreement.is_none()&&(a!=z||channel>profile.maximum_color||displacement>profile.maximum_depth){
            first_disagreement=Some([i%profile.width as usize,i/profile.width as usize]);
        }
    }
    let matched=jointly_visible>=profile.minimum_foreground&&coverage_mismatch<=profile.maximum_mismatch
        &&color<=profile.maximum_color&&metric<=profile.maximum_depth;
    Ok(json!({"matched":matched,"jointForegroundPixels":jointly_visible,"coverageMismatchPixels":coverage_mismatch,
        "maximumRgbaChannelError8Bit":color,"maximumForegroundDepthDisplacementMetres":metric,"firstDisagreeingPixel":first_disagreement}))
}

pub(super) fn observe(native:&Value,bytes:&[u8],policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let profile=Limits::from(policy)?;
    let cameras=&native["explicitNativeViewCamera"];
    let light=&native["explicitNativeViewLighting"];
    let dimension=|k:&str|cameras[k].as_u64().filter(|n|*n>0&&*n<=u64::from(u32::MAX));
    let valid_aspect=dimension("width").zip(dimension("height")).is_some_and(|(w,h)|w*u64::from(profile.height)==h*u64::from(profile.width));
    let zero=|lane:&Value|lane.as_array().is_some_and(|v|v.len()==3&&v.iter().all(|n|n.as_f64()==Some(0.)));
    if !valid_aspect||!cameras["camera"].is_object()||!cameras["background"].is_array()||
        !zero(&light["ambient"])||!light.get("hemisphere").is_none_or(zero)||light["toneMap"]!="linear"||
        light["exposure"].as_f64()!=Some(1.)||light["directional"].as_array().is_none_or(Vec::is_empty){
        return Ok(json!({"state":"not-portable-under-signed-sample-parity",
            "reason":"needs same-aspect authored camera, shared background and portable-only directional lighting",
            "requiredForAlternate":profile.require_all}));
    }
    let samples=policy["samples"].as_array().filter(|v|(3..=16).contains(&v.len()))
        .ok_or("E_SCOPE: bounded exact native comparison clock with endpoint and interior samples")?;
    let duration=time(&native["timeline"]["duration"])?;
    let start=time(&samples[0])?;let last=time(&samples[samples.len()-1])?;
    if start!=(0,1)||last!=duration{return Err("E_CLOCK: signed native comparison samples must include exact origin and duration".into());}
    let comparison=b.with_live_scope(|b|->Result<_>{
        let raw=u64::try_from(bytes.len())?;
        b.reserve(raw)?;
        let pool=u64::try_from(profile.budget.decoded_bytes)?.min(b.max_bytes.saturating_sub(b.live_bytes));
        let area=u64::from(profile.width)*u64::from(profile.height);
        let scratch=area.checked_mul(16).and_then(|n|n.checked_add(16384)).ok_or("E_LIMIT: held native comparison raster and receipt scratch")?;
        let half=pool.checked_sub(scratch).ok_or("E_RESOURCE_EXHAUSTED: simultaneous parity surfaces and receipts")?/2;
        if half==0{return Err("E_RESOURCE_EXHAUSTED: both main and reopened scene workspace".into());}
        b.reserve(pool)?;
        let refined=|b:&Budget|->Result<RenderBudget>{
            let mut out=profile.budget.clone();out.decoded_bytes=usize::try_from(half)?;
            out.fragment_work=out.fragment_work.min(b.max_work.saturating_sub(b.work));Ok(out)
        };
        let prepare=Cell::new(0);
        let asset=NativeAsset::load_observed(bytes,&Value::Null,json!({"source":"independently reopened conventional animation bytes"}),&refined(b)?,c,&prepare);
        b.charge(prepare.get(),c)?;let asset=asset?;
        if !asset.describe()["portableProductionCamera"].is_object()||!asset.describe()["portableDirectionalLighting"].is_object(){
            return Ok(json!({"state":"conventional-camera-or-lighting-reopen-missing","requiredForAlternate":profile.require_all}));
        }
        let mut records=Vec::new();records.try_reserve_exact(samples.len())?;
        let mut all=true;let mut previous=None;
        for clock in samples{
            b.charge(256,c)?;
            let exact=time(clock)?;
            if previous.is_some_and(|a|!lt(a,exact)){return Err("E_CLOCK: strictly ordered authored raster comparison clocks".into());}
            previous=Some(exact);
            let seconds=exact.0 as f64/exact.1 as f64;
            if !mechanical_glb::exact_conventional_clock(clock,seconds as f32,b,c)?{
                return Ok(json!({"state":"nonrepresentable-comparison-clock","exactSourceSample":clock,"requiredForAlternate":profile.require_all}));
            }
            let view=json!({"camera":cameras["camera"],"cameraDolly":cameras["dolly"],
                "cameraSourceTime":clock,"lighting":light,"background":cameras["background"],"animation":0,"loopAnimation":false,"time":seconds});
            let mut work=0;
            let reference=crate::scene_asset::rasterize_native_scene_observed(native,&view,profile.width,profile.height,&refined(b)?,
                &|_,_,_|Err("E_DEPENDENCY: scene parity needs already admitted inline original texture bytes".into()),c,&mut work);
            b.charge(work,c)?;let reference=reference?;
            let conventional_settings=NativeView::from_value(&json!({"time":seconds,"animation":0,"loopAnimation":false,"background":cameras["background"]}))?;
            let mut work=0;
            let reopened=asset.render_observed(profile.width,profile.height,&conventional_settings,&refined(b)?,c,512,&mut work);
            b.charge(work,c)?;let reopened=reopened?;
            let mut receipt=compare(&reference,reopened.rgba(),reopened.depth(),reopened.face_ids(),&profile,b,c)?;
            all&=receipt["matched"]==true;
            receipt["sourceClock"]=clock.clone();records.push(receipt);
        }
        Ok(json!({"state":if all{"sampled-native-and-reopened-conventional-raster-parity"}else{"observed-conventional-raster-disagreement"},
            "width":profile.width,"height":profile.height,"samples":records,"requiredForAlternate":profile.require_all,
            "actualOriginalCameraAndLightsReopened":true,"sharedInspectionBackground":cameras["background"],
            "scope":"same owned raster comparison of independently decoded GLB and original native scene at signed exact samples",
            "crossViewerEquivalence":false,"continuousPixelEquivalence":false,"shadowOrIlluminationEquivalence":false}))
    })?;
    let retained=crate::native_program::value_bytes(&comparison,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.charge(retained.div_ceil(16)+1,c)?;b.reserve(retained)?;Ok(comparison)
}

#[cfg(test)]
mod future_raster_parity_source{
    use super::*;
    #[test]
    fn independently_reopened_render_binds_visible_depth_and_shading_at_source_interior_clock(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<29,1<<31);
        let a=json!({"numerator":0,"denominator":1});let m=json!({"numerator":1,"denominator":2});let z=json!({"numerator":1,"denominator":1});
        let bindings=(0..3).flat_map(|vertex|(0..3).map(move |axis|
            json!({"kind":"component","id":"panel","vertex":vertex,"axis":axis,"frame":"world","unit":"m"}))).collect::<Vec<_>>();
        let source=json!({
            "components":[{"id":"panel","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],
                "normals":[[0.,0.,1.],[0.,0.,1.],[0.,0.,1.]],"material":0}],
            "joints":[],"matrixConvention":"row-major","skinConvention":"world-joint-times-inverse-bind","componentCoordinates":"bind-world",
            "materials":[{"id":"solid","base_color":[0.2,0.6,0.4,1.],"metallic":0.,"roughness":0.8}],
            "explicitNativeViewLighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear",
                "directional":[{"direction":[0.,0.,1.],"radiance":[1.,1.,1.]}]},
            "explicitNativeViewCamera":{"width":32,"height":32,"background":[0,0,0,0],
                "camera":{"projection":"perspective","position":[0.,0.,3.],"target":[0.,0.,0.],"up":[0.,1.,0.],
                    "near":0.01,"far":10.,"verticalFovDegrees":55.}},
            "timeline":{"channels":[],"cloth":[],"times":[a,z],"duration":z,"coordinatePath":{
                "schema":"asterion.mechanical-coordinate-trajectory/1","interpolation":"linear","bindings":bindings,
                "states":[{"coordinates":[-1,-1,0,1,-1,0,0,1,0],"velocity":[0,0,0,0,0,0,0,0,0]},
                    {"coordinates":[-1,-1,0.125,1,-1,0.125,0,1,0.125],"velocity":[0,0,0,0,0,0,0,0,0]}],
                "segments":[{"startTime":0.,"dt":1.,"sourceClock":{"start":a,"end":z,"units":"s"}}]
            }}});
        let policy=json!({"schema":"asterion.native-conventional-scene-sample-parity/1","width":32,"height":32,
            "maximumChannelError8Bit":3,"maximumDepthDisplacementMetres":0.0001,"maximumCoverageMismatchPixels":0,
            "minimumJointForegroundPixels":16,"requireParityForAlternate":true,"samples":[a,m,z],
            "renderBudget":{"decodedBytes":67108864,"fragmentWork":50000000}});
        let (portable,_)=super::super::glb(&source,&mut b,&c).unwrap();
        let report=observe(&source,&portable,&policy,&mut b,&c).unwrap();
        assert_eq!(report["state"],"sampled-native-and-reopened-conventional-raster-parity");
        assert_eq!(report["samples"][1]["sourceClock"],m);
        assert_eq!(report["crossViewerEquivalence"],false);
        let mut mismatched=source;
        mismatched["materials"][0]["base_color"]=json!([1.,0.,0.,1.]);
        let report=observe(&mismatched,&portable,&policy,&mut b,&c).unwrap();
        assert_eq!(report["state"],"observed-conventional-raster-disagreement");
    }
}
