//! Rebind an exact native affine morph subdivision to actual reopened
//! conventional delta and weight accessors, including all seam aliases.
use super::{array,count,number,vector};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn portable<const N:usize>(value:&Value)->Result<[f64;N]>{
    let output=vector::<N>(value)?.map(|v|f64::from(v as f32));
    if output.iter().any(|v|!v.is_finite()){return Err("E_EXPORT: nonfinite actual portable morph coefficient".into());}
    Ok(output)
}
pub(super) fn observe(component:&Value,decoded:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let history=&component["surfacePositionMorphRefinements"];
    if history.is_null(){return Ok(Value::Null);}
    let history=array(history)?;
    let vertices=array(&component["topologyVertices"])?;
    let extent=array(&decoded["vertices"])?.len();
    let authored=array(component.get("morphTargets").or_else(||component.get("morph_targets"))
        .ok_or("E_EXPORT: missing retained native morph targets")?)?;
    let morphs=array(&decoded["morphTargets"])?;
    let default_weights=array(&decoded["morphWeights"])?;
    let signed_weights=component.get("morphWeights").or_else(||component.get("morph_weights")).map(array).transpose()?;
    if history.is_empty()||extent!=vertices.len()||history.len()>extent||morphs.is_empty()||morphs.len()!=authored.len()
        ||default_weights.len()!=morphs.len()||signed_weights.is_some_and(|w|w.len()!=morphs.len()){
        return Err("E_EXPORT: incomplete native affine morph refinement or portable counterpart".into());
    }
    for (slot,(authored,decoded)) in authored.iter().zip(morphs).enumerate(){
        b.charge(32,c)?;
        if !decoded["normals"].is_null()||!decoded["tangents"].is_null(){
            return Err("E_EXPORT: reopened affine position-only refinement gained another morph field".into());
        }
        let expected=array(&authored["positions"])?;
        let actual=array(&decoded["positions"])?;
        let default=match signed_weights{None=>0.,Some(w)=>number(&w[slot])?};
        if expected.len()!=extent||actual.len()!=extent||(default as f32).to_bits()!=(number(&default_weights[slot])? as f32).to_bits(){
            return Err("E_EXPORT: full actual pose delta range or default weight changed".into());
        }
        for (value,output) in expected.iter().zip(actual){
            b.charge(36,c)?;
            if portable::<3>(value)?!=portable::<3>(output)?{
                return Err("E_EXPORT: actual decoded native morph target changed a retained vertex coefficient".into());
            }
        }
    }
    let mut inserted=BTreeSet::new();
    for record in history{
        b.charge(48,c)?;
        let pair=array(&record["priorTopologyEdge"])?;
        let top=count(&record["insertedTopologyVertex"])?;
        let aliases=array(&record["actualRenderAliases"])?;
        if record["schema"]!="asterion.native-affine-position-morph-refinement/1"||count(&record["targetCount"])?!=morphs.len()
            ||pair.len()!=2||!(1..=2).contains(&aliases.len()){
            return Err("E_BINDING: actual affine position morph source incidence".into());
        }
        let wanted=[count(&pair[0])?,count(&pair[1])?];
        for alias in aliases{
            b.charge(64,c)?;b.reserve(96)?;
            let midpoint=count(&alias["renderVertex"])?;
            let edge=array(&alias["previousRenderEdge"])?;
            if edge.len()!=2||midpoint>=extent||count(&vertices[midpoint])?!=top||!inserted.insert(midpoint){
                return Err("E_BINDING: actual retained position morph alias identity".into());
            }
            let edge=[count(&edge[0])?,count(&edge[1])?];
            if edge.iter().any(|&i|i>=extent)||[count(&vertices[edge[0]])?,count(&vertices[edge[1]])?]!=wanted{
                return Err("E_EXPORT: actual native morph subdivision endpoint ancestry disagrees".into());
            }
            for morph in morphs{
                b.charge(96,c)?;
                let v=array(&morph["positions"])?;
                let (expected,error)=crate::native_geometry::midpoint_with_error(
                    portable::<3>(&v[edge[0]])?,portable::<3>(&v[edge[1]])?,b,c)?;
                if error!=0.||expected!=portable::<3>(&v[midpoint])?{
                    return Err("E_EXPORT: reopened position morph no longer preserves the original affine edge".into());
                }
            }
        }
    }
    b.reserve(1024)?;
    Ok(json!({"actualPortablePositionMorphTargets":morphs.len(),"actualReopenedMorphAliases":inserted.len(),
        "exactDecodedPositionDeltaMidpoints":true,"fullOriginalTargetOrderAndWeightsChecked":true,
        "normalTangentAndNonlinearDeformation":"not admitted for this exact refinement"}))
}

#[cfg(test)]
mod future_decoded_morph_refinement_fixtures{
    use super::*;
    #[test]
    fn reopened_actual_delta_coefficients_and_default_weights_are_sensitive_to_substitution(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<22);
        let positions=json!([[0,0,0],[2,0,0],[0,1,0],[1,0,0]]);
        let deltas=json!([[0,0,0],[0,0,0.5],[0,0,0],[0,0,0.25]]);
        let mut stored=json!({"topologyVertices":[10,11,12,13],"morphWeights":[0.125],
            "morphTargets":[{"positions":deltas}],"surfacePositionMorphRefinements":[{
                "schema":"asterion.native-affine-position-morph-refinement/1","priorTopologyEdge":[10,11],
                "insertedTopologyVertex":13,"targetCount":1,"actualRenderAliases":[{"previousRenderEdge":[0,1],"renderVertex":3}]
            }]});
        let mut decoded=json!({"vertices":positions,"morphWeights":[0.125],
            "morphTargets":[{"positions":deltas,"normals":null,"tangents":null}]});
        assert_eq!(observe(&stored,&decoded,&mut b,&c).unwrap()["actualReopenedMorphAliases"],1);
        decoded["morphWeights"][0]=json!(0.5);
        assert!(observe(&stored,&decoded,&mut b,&c).is_err());
        decoded["morphWeights"][0]=json!(0.125);
        decoded["morphTargets"][0]["positions"][3][2]=json!(0.375);
        assert!(observe(&stored,&decoded,&mut b,&c).is_err());
        stored["morphTargets"][0]["positions"][3][2]=json!(0.375);
        assert!(observe(&stored,&decoded,&mut b,&c).is_err());
    }
}
