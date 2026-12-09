//! Link an authored semantic material point to the actual posed renderer,
//! real viewport winner, depth and RGBA. These are sampled observations,
//! not a continuous occlusion proof from an interpolated image.
use super::{edge,position,Camera,NativeMode,NativeRendered,Screen,V3};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn label(v:&Value)->Result<&str>{v.as_str().filter(|x|!x.is_empty()).ok_or_else(||"E_BINDING: exact semantic surface probe string".into())}
fn number(v:&Value)->Result<f64>{v.as_f64().filter(|x|x.is_finite()).ok_or_else(||"E_TYPE: finite surface probe scalar".into())}
fn ordinal(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_BINDING: exact native source triangle ordinal")?)?)}

fn pixel_depth(screen:[Screen;3],xy:[f32;2],camera:&Camera)->Option<f64>{
    let [a,z,q]=screen;
    let area=edge(a.xy,z.xy,q.xy);
    if !area.is_finite()||area==0.{return None;}
    let weights=[edge(z.xy,q.xy,xy)/area,edge(q.xy,a.xy,xy)/area,edge(a.xy,z.xy,xy)/area];
    if weights.iter().any(|w|!w.is_finite()||*w<=16.*f32::EPSILON){return None;}
    let depth=if camera.orthographic{
        (0..3).map(|i|weights[i]*screen[i].camera_depth).sum::<f32>()
    }else{1./(0..3).map(|i|weights[i]*screen[i].inverse_depth).sum::<f32>()};
    (depth.is_finite()&&depth>=camera.near&&depth<=camera.far).then_some(f64::from(depth))
}

pub(super) fn observe(native:&Value,probes:&Value,frame:&NativeRendered,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;
    if probes.is_null(){return Ok(Value::Null);}
    if frame.view.mode!=NativeMode::Surface||!frame.view.isolation.is_empty()||frame.view.legacy{
        return Err("E_SCOPE: sample persistent material anchors only in the actual whole-scene surface viewport".into());
    }
    let rows=probes.as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: exact nonempty source-bound material probes")?;
    let parts=native["parts"].as_array().or_else(||native["components"].as_array()).ok_or("E_BINDING: actual native probe parts")?;
    let semantic=frame.evaluated.bindings.as_array().ok_or("E_BINDING: complete actual semantic surface bindings")?;
    let rendered=&frame.rendered;
    let camera=Camera::configured(frame.evaluated.bounds,rendered.width,rendered.height,&frame.view)?;
    let mut ids=BTreeSet::new();
    let mut result=Vec::new();result.try_reserve_exact(rows.len())?;
    for row in rows{
        b.charge(256,c)?;
        let identity=label(&row["id"])?;
        let component=label(&row["component"])?;
        let role=label(&row["role"])?;
        let triangle=ordinal(&row["triangle"])?;
        let tolerance=number(&row["maximumPixelDepthErrorMetres"])?;
        if row["schema"]!="asterion.native-semantic-surface-raster-probe/1"
            ||row.as_object().is_none_or(|v|v.len()!=7)||!ids.insert(identity)||tolerance<=0.{
            return Err("E_SCOPE: exact distinct named actual native semantic surface sample".into());
        }
        let raw=row["barycentric"].as_array().filter(|q|q.len()==3).ok_or("E_BINDING: actual persistent material point")?;
        let w=[number(&raw[0])?,number(&raw[1])?,number(&raw[2])?];
        if w.iter().any(|x|*x<=0.||*x>=1.)||(w.iter().sum::<f64>()-1.).abs()>1e-12{
            return Err("E_BINDING: normalized interior material-point correspondence".into());
        }
        b.reserve(u64::try_from(identity.len()+component.len()+role.len())?.checked_mul(4).and_then(|n|n.checked_add(4096))
            .ok_or("E_LIMIT: retained actual semantic material-point record")?)?;
        let mut selected=None;
        for (index,instance) in frame.evaluated.instances.iter().enumerate(){
            b.charge(16,c)?;
            if parts.get(instance.mesh).is_some_and(|p|p["id"]==component)&&selected.replace(index).is_some(){
                return Err("E_BINDING: exact singular actual native component at the probe".into());
            }
        }
        let i=selected.ok_or("E_BINDING: missing actual posed probe component")?;
        let instance=&frame.evaluated.instances[i];
        let bound=instance.geometry.triangles.get(triangle).ok_or("E_BINDING: retained actual source material face")?;
        let mut role_matches=parts[instance.mesh]["faceLabels"].as_array().and_then(|v|v.get(triangle)).is_some_and(|v|v==role);
        for binding in semantic{
            b.charge(16,c)?;
            role_matches|=binding["node"]==instance.node&&(binding["primitive"].is_null()||binding["primitive"]==instance.primitive)
                &&binding["triangle"]==triangle&&binding["target"]==role;
        }
        if !role_matches{return Err("E_BINDING: unobserved semantic role cannot be inferred merely from a physical material or triangle".into());}
        let corners=bound.map(|v|position(instance.world,instance.geometry.positions[v as usize]));
        let p:V3=std::array::from_fn(|k|(0..3).map(|j|w[j]*f64::from(corners[j][k])).sum::<f64>() as f32);
        let material=instance.face_material(triangle);
        let material=frame.evaluated.materials.get(material).ok_or("E_BINDING: actual posed probe material")?;
        let mut receipt=json!({"id":identity,"component":component,"role":role,"triangle":triangle,"barycentric":w,
            "worldPositionMetres":p,"evaluatedLinearBaseColor":material.base,
            "state":"outside-camera","pixel":null,"actualRgba":null,"actualDepthMetres":null,
            "targetDepthAtPixelCentreMetres":null,"winningFace":null});
        if let Some(projected)=camera.project(p,[0.;3]){
            if projected.camera_depth>=camera.near&&projected.camera_depth<=camera.far
                &&projected.xy[0]>=0.&&projected.xy[0]<rendered.width as f32
                &&projected.xy[1]>=0.&&projected.xy[1]<rendered.height as f32{
                let [x,y]=projected.xy.map(|z|z.floor() as usize);
                let xy=[x as f32+0.5,y as f32+0.5];
                let pixel=y*rendered.width as usize+x;
                let id=rendered.ids[pixel];
                let actual=rendered.depth[pixel];
                receipt["pixel"]=json!([x,y]);
                receipt["actualRgba"]=json!(&rendered.rgba[pixel*4..pixel*4+4]);
                receipt["actualDepthMetres"]=json!(actual.is_finite().then_some(actual));
                receipt["state"]=json!("unresolved-raster-footprint");
                if let [Some(a),Some(z),Some(q)]=corners.map(|v|camera.project(v,[0.;3])){
                    if let Some(expected)=pixel_depth([a,z,q],xy,&camera){
                        receipt["targetDepthAtPixelCentreMetres"]=json!(expected);
                        if id!=u32::MAX{
                            let mut winner=None;
                            for &(begin,instance_index) in rendered.faces.iter().rev(){
                                b.charge(8,c)?;
                                if begin<=id{winner=Some((instance_index,(id-begin)as usize));break;}
                            }
                            let (other,face)=winner.ok_or("E_INTEGRITY: actual raster winner has no native face")?;
                            let hit=&frame.evaluated.instances[other];
                            if face>=hit.geometry.triangles.len(){return Err("E_INTEGRITY: actual raster face index".into());}
                            let winner_component=parts.get(hit.mesh).ok_or("E_INTEGRITY: actual winner lacks an authored native component")?;
                            receipt["winningFace"]=json!({"component":winner_component["id"],"triangle":face});
                            if i==other&&face==triangle&&(f64::from(actual)-expected).abs()<=tolerance{
                                receipt["state"]=json!("observed-target-raster-fragment");
                            }else if f64::from(actual)+tolerance<expected{
                                let cover=&frame.evaluated.materials[hit.face_material(face)];
                                receipt["state"]=json!(if cover.blend||cover.ray_transmission.is_some(){
                                    "foreground-transmission-unresolved"
                                }else{"observed-opaque-foreground-raster-occlusion"});
                            }
                        }
                    }
                }
            }
        }
        result.push(receipt);
    }
    Ok(json!({"schema":"asterion.native-posed-semantic-raster-observation/1","points":result,
        "clockSeconds":frame.view.time,"continuousOcclusionProved":false,
        "scope":"pixel-centre observation of the actual rendered depth and indexed source role"}))
}

#[cfg(test)]
mod future_semantic_point_raster_fixtures{
    use super::*;
    use crate::scene_asset::{rasterize_native_scene,RenderBudget};

    #[test]
    fn actual_raster_changes_visibility_without_reassigning_the_original_material_role()->Result<()>{
        let cancel=AtomicBool::new(false);
        let budget=RenderBudget::default();
        let mut scene=json!({"components":[{
            "id":"cloth","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],
            "faceLabels":["painted-highlight"]
        }]});
        let mut view=json!({"mode":"surface","camera":{"position":[0.,0.,3.],"target":[0.,0.,0.],"up":[0.,1.,0.],
            "projection":"orthographic","height":3.,"near":0.1,"far":10.},
            "lighting":{"ambient":[1.,1.,1.],"exposure":1.,"toneMap":"linear","directional":[]},
            "nativeSurfacePointProbes":[{"schema":"asterion.native-semantic-surface-raster-probe/1","id":"highlight:cloth",
                "component":"cloth","triangle":0,"role":"painted-highlight",
                "barycentric":[0.25,0.25,0.5],"maximumPixelDepthErrorMetres":1e-5}]});
        let denied=|_:&str,_:usize,_:&AtomicBool|Err("E_EVIDENCE: unexpected external texture read in native fixture".into());
        let shown=rasterize_native_scene(&scene,&view,64,64,&budget,&denied,&cancel)?;
        let p=&shown.metadata["sampledSurfacePointObservation"]["points"][0];
        assert_eq!(p["state"],"observed-target-raster-fragment");
        assert_eq!(p["winningFace"]["component"],"cloth");
        assert_eq!(p["pixel"],json!([32,32]));
        scene["components"].as_array_mut().unwrap().push(json!({
            "id":"hair","vertices":[[-1.,-1.,0.5],[1.,-1.,0.5],[0.,1.,0.5]],"triangles":[[0,1,2]]
        }));
        let covered=rasterize_native_scene(&scene,&view,64,64,&budget,&denied,&cancel)?;
        let blocked=&covered.metadata["sampledSurfacePointObservation"]["points"][0];
        assert_eq!(blocked["state"],"observed-opaque-foreground-raster-occlusion");
        assert_eq!(blocked["winningFace"]["component"],"hair");
        assert_eq!(blocked["worldPositionMetres"],p["worldPositionMetres"]);
        assert_eq!(blocked["role"],p["role"]);
        view["nativeSurfacePointProbes"][0]["role"]=json!("unbound-role");
        assert!(rasterize_native_scene(&scene,&view,64,64,&budget,&denied,&cancel).is_err());
        Ok(())
    }
}
