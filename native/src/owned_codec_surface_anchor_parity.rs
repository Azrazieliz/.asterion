//! Independently observe persistent authored material points in the
//! original and conventional posed views. Ordinary same-pixel parity
//! cannot show that a selected feature's actual posed UV, material
//! controls, indexed draw or occluder survived a conventional export.
use super::{AtomicBool,Budget,Limits,Result,SceneRaster,Value,json,number};
use crate::scene_asset::{NativeRendered,semantic_surface_probe::{ConventionalProbe,observe_reopened_points}};

const ON:&str="observed-target-raster-fragment";
const COVER:&str="observed-opaque-foreground-raster-occlusion";

fn vector<const N:usize>(v:&Value)->Result<[f64;N]>{
    let rows=v.as_array().filter(|v|v.len()==N).ok_or("E_INTEGRITY: exact measured semantic surface vector extent")?;
    let mut out=[0.;N];for (out,row) in out.iter_mut().zip(rows){*out=number(row)?;}Ok(out)
}
fn triangle(v:&Value)->Result<[u32;3]>{
    let array=v.as_array().filter(|v|v.len()==3).ok_or("E_INTEGRITY: complete actual observed triangle indices")?;
    let mut result=[0u32;3];
    for (out,v) in result.iter_mut().zip(array){*out=u32::try_from(v.as_u64().ok_or("E_BINDING: actual oriented surface vertex index")?)?;}
    Ok(result)
}
fn same_oriented(a:[u32;3],z:[u32;3])->bool{(0..3).any(|j|(0..3).all(|k|a[k]==z[(j+k)%3]))}
fn distance<const N:usize>(a:[f64;N],z:[f64;N])->f64{(0..N).fold(0f64,|sum,k|sum.hypot(a[k]-z[k]))}
fn maximum_delta<const N:usize>(a:&Value,z:&Value)->Result<f64>{
    let a=vector::<N>(a)?;let z=vector::<N>(z)?;
    Ok(a.into_iter().zip(z).map(|(x,y)|(x-y).abs()).fold(0.,f64::max))
}
fn map_delta(a:&Value,z:&Value,sampler:bool,b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    let a=a.as_object().ok_or("E_INTEGRITY: actual original texture coordinates")?;
    let z=z.as_object().ok_or("E_INTEGRITY: actual decoded texture coordinates")?;
    if a.len()!=z.len(){return Ok(None);}
    let mut worst=0f64;
    for (key,x) in a{
        b.charge(96,c)?;
        let Some(y)=z.get(key) else{return Ok(None);};
        let delta=if sampler{
            if x["textureCoordinateSet"]!=y["textureCoordinateSet"]{return Ok(None);}
            maximum_delta::<2>(&x["atEvaluatedSamplerMap"],&y["atEvaluatedSamplerMap"])?
        }else{maximum_delta::<2>(x,y)?};
        worst=worst.max(delta);
    }
    Ok(Some(worst))
}
fn factors(a:&Value,z:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    if ["blended","unlit","doubleSided"].into_iter().any(|key|!a[key].is_boolean()||a[key]!=z[key]){return Ok(None);}
    let mut worst=maximum_delta::<4>(&a["linearBaseColor"],&z["linearBaseColor"])?
        .max(maximum_delta::<3>(&a["emissiveLinearRgb"],&z["emissiveLinearRgb"])?);
    for field in ["metallicity","roughness","normalMapScale","occlusionStrength","opaqueOrMaskCutoff"]{
        b.charge(40,c)?;
        if a[field].is_null()!=z[field].is_null(){return Ok(None);}
        if !a[field].is_null(){worst=worst.max((number(&a[field])?-number(&z[field])?).abs());}
    }
    Ok(Some(worst))
}
pub(super) struct Observation<'a>{
    points:&'a Value,min_visible:usize,max_unresolved:usize,world:f64,uv:f64,factor:f64,screen:f64,
}
impl<'a> Observation<'a>{
    pub(super) fn read(raw:&'a Value,profile:&Limits,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if raw["schema"]!="asterion.native-conventional-semantic-surface-parity/1"||raw.as_object().is_none_or(|o|o.len()!=8)||
            !profile.require_all||!profile.require_component||profile.maximum_front_opacity.is_none(){
            return Err("E_TYPE: signed bound surface observation needs actual conventional front-fragment and component parity".into());
        }
        let points=&raw["points"];
        let rows=points.as_array().filter(|v|(1..=64).contains(&v.len())).ok_or("E_LIMIT: bounded distinct persistent intermediate surface probes")?;
        let limit=|key:&str,maximum:f64|->Result<f64>{
            let v=number(&raw[key])?;
            if !(0. ..=maximum).contains(&v){return Err("E_SCOPE: independently bounded source and reopened surface anchor tolerances".into());}Ok(v)
        };
        let count=|key:&str|->Result<usize>{Ok(usize::try_from(raw[key].as_u64().ok_or("E_TYPE: surface anchor minimum coverage")?)?)};
        let min_visible=count("minimumJointVisibleAnchorPoints")?;let max_unresolved=count("maximumUnresolvedAnchorPoints")?;
        if !(1..=rows.len()).contains(&min_visible)||max_unresolved>rows.len()-min_visible{
            return Err("E_SCOPE: explicit meaningful jointly visible observation floor".into());
        }
        for p in rows{
            b.charge(144,c)?;
            if p["schema"]!="asterion.native-semantic-surface-raster-probe/1"||
                ["id","component","role"].into_iter().any(|s|p[s].as_str().is_none_or(|s|s.is_empty()||s.len()>256))||
                !(0. ..=0.01).contains(&number(&p["maximumPixelDepthErrorMetres"])?){
                return Err("E_SCOPE: exact source-authorized semantic anchor, role and pixel ray budget".into());
            }
        }
        Ok(Self{points,min_visible,max_unresolved,world:limit("maximumWorldDisplacementMetres",0.01)?,
            uv:limit("maximumTextureCoordinateError",0.01)?,factor:limit("maximumMaterialFactorError",0.01)?,
            screen:limit("maximumProjectedAnchorErrorPixels",4.)?})
    }
    pub(super) fn points(&self)->&Value{self.points}
    pub(super) fn count(&self)->usize{self.points.as_array().map_or(0,Vec::len)}
    pub(super) fn observe(&self,source:&SceneRaster,decoded:&NativeRendered,profile:&Limits,b:&mut Budget,c:&AtomicBool)->Result<Value>{
        let source_report=&source.metadata["sampledSurfacePointObservation"];
        let references=source_report["points"].as_array().filter(|v|v.len()==self.count())
            .ok_or("E_EVIDENCE: original renderer did not actually bind every selected material point")?;
        let requested=self.points.as_array().ok_or("E_BINDING: exact selected source probes")?;
        let mut probes=Vec::new();probes.try_reserve_exact(references.len())?;
        b.reserve(u64::try_from(references.len())?.checked_mul(96).ok_or("E_LIMIT: independently bound semantic point batch")?)?;
        for (reference,request) in references.iter().zip(requested){
            b.charge(160,c)?;
            if ["id","component","role","triangle"].into_iter().any(|key|reference[key]!=request[key]){
                return Err("E_EVIDENCE: original renderer selected a different authored semantic surface anchor".into());
            }
            let component=reference["component"].as_str().ok_or("E_BINDING: actual original anchor component")?;
            probes.push(ConventionalProbe{component,oriented_indices:triangle(&reference["orientedVertexIndices"])?,
                barycentric:vector::<3>(&reference["barycentric"])?,pixel_depth_tolerance:number(&request["maximumPixelDepthErrorMetres"])?});
        }
        let reopened=observe_reopened_points(decoded,&probes,b,c)?;
        let mut records=Vec::new();records.try_reserve_exact(references.len())?;
        let (mut visible,mut occluded,mut unresolved)=(0usize,0usize,0usize);
        let mut matches=true;
        for (((reference,request),wire),probe) in references.iter().zip(requested).zip(reopened).zip(probes){
            b.charge(144,c)?;
            let depth_error=|field:&str|->Result<Option<f64>>{
                if reference[field].is_null()||wire[field].is_null(){return Ok(None);}
                Ok(Some((number(&reference[field])?-number(&wire[field])?).abs()))
            };
            let world=distance(vector::<3>(&reference["worldPositionMetres"])?,vector::<3>(&wire["worldPositionMetres"])?);
            let uv=map_delta(&reference["actualUvSets"],&wire["actualUvSets"],false,b,c)?;
            let sampler=map_delta(&reference["actualEvaluatedSamplerCoordinates"],&wire["actualEvaluatedSamplerCoordinates"],true,b,c)?;
            let factors=factors(&reference["actualEvaluatedMaterialFactors"],&wire["actualEvaluatedMaterialFactors"],b,c)?;
            let both_visible=reference["state"]==ON&&wire["state"]==ON;
            let both_covered=reference["state"]==COVER&&wire["state"]==COVER;
            visible+=usize::from(both_visible);occluded+=usize::from(both_covered);
            unresolved+=usize::from(!both_visible&&!both_covered);
            let mut matched=reference["state"]==wire["state"]&&world<=self.world&&uv.is_some_and(|v|v<=self.uv)&&
                sampler.is_some_and(|v|v<=self.uv)&&factors.is_some_and(|v|v<=self.factor);
            let mut raster=Value::Null;
            if both_visible||both_covered{
                let base=&reference["winningFace"];let conventional=&wire["winningFace"];
                let same_winner=base["component"]==conventional["component"]&&
                    same_oriented(triangle(&base["orientedVertexIndices"])?,triangle(&conventional["orientedVertexIndices"])?);
                let pixel=distance(vector::<2>(&reference["pixel"])?,vector::<2>(&wire["pixel"])?);
                let rgba=maximum_delta::<4>(&reference["actualRgba"],&wire["actualRgba"])?;
                let opacity=depth_error("winningFragmentOpacity8Bit")?;
                let depth=depth_error("actualDepthMetres")?;
                let target_depth=depth_error("targetDepthAtPixelCentreMetres")?;
                matched&=same_winner&&pixel<=self.screen&&rgba<=f64::from(profile.maximum_color)&&
                    opacity.is_some_and(|v|v<=f64::from(profile.maximum_front_opacity.unwrap_or(0)))&&
                    depth.is_some_and(|v|v<=profile.maximum_depth)&&target_depth.is_some_and(|v|v<=profile.maximum_depth);
                raster=json!({"sameActualOrientedWinningDraw":same_winner,"pixelDisplacement":pixel,
                    "actualRgbaDelta8Bit":rgba,"actualVisibleFragmentOpacityDelta8Bit":opacity,
                    "actualWinnerDepthErrorMetres":depth,"pixelRayTargetDepthErrorMetres":target_depth});
            }
            matches&=matched;
            let held=crate::native_program::value_bytes(reference,b.max_bytes.saturating_sub(b.live_bytes),0)?;
            b.reserve(held.checked_add(1024).ok_or("E_LIMIT: retained original and reopened anchor receipts")?)?;
            records.push(json!({"pointId":request["id"],"originalSemanticRole":request["role"],"component":probe.component,
                "matched":matched,"worldErrorMetres":world,"uvError":uv,"transformedSamplerCoordinateError":sampler,
                "materialFactorError":factors,"raster":raster,"original":reference,"reopened":wire}));
        }
        Ok(json!({"matched":matches&&visible>=self.min_visible&&unresolved<=self.max_unresolved,
            "jointObservedAnchorFragments":visible,"jointObservedOpaqueAnchorOcclusions":occluded,"unresolvedAnchors":unresolved,
            "originalRasterSourceDigest":source.metadata["source"],"anchors":records,
            "scope":"original role and independently reopened oriented material point at the actual posed source time; not a claim that GLB contains the source semantic role vocabulary",
            "continuousOcclusionProved":false}))
    }
}
