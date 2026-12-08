//! Native directional visibility on actual posed renderer triangles.
//! This is one bounded hard-shadow instrument. It does not act as evidence
//! for an unrelated conventional renderer, environmental fill or penumbra.
use super::{cross,norm,position,sample,Asset,Coord,NativeMode,NativeView,V3};
use crate::{native_geometry::{Bvh,Interval,Ray},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy,Debug)]
pub(super) struct Policy{maximum_rays:u64,maximum_hits:usize,bias:f64,angular_radius:f64,angular_samples:usize,alpha_transmission:bool}
impl Policy{
    pub(super) fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.native-directional-hard-shadow/1"
            ||v.as_object().is_none_or(|fields|fields.keys().any(|k|!matches!(k.as_str(),
                "schema"|"maximumRays"|"maximumIntersectionsPerRay"|"surfaceBiasMetres"|"angularRadiusDegrees"|"angularSamples"|
                "allowScalarAlphaTransmission"))){
            return Err("E_TYPE: exact signed directional shadow sampling profile".into());
        }
        let maximum_rays=v["maximumRays"].as_u64().filter(|n|(1..=8_000_000).contains(n)).ok_or("E_LIMIT: native shadow ray grant")?;
        let maximum_hits=usize::try_from(v["maximumIntersectionsPerRay"].as_u64().filter(|n|(1..=64).contains(n))
            .ok_or("E_LIMIT: retained occluder hypotheses per shadow ray")?)?;
        let bias=v["surfaceBiasMetres"].as_f64().filter(|v|v.is_finite()&&(0. ..=0.001).contains(v))
            .ok_or("E_SCOPE: bounded explicit directional shadow ray bias in metres")?;
        let angular_radius=v.get("angularRadiusDegrees").map(|value|value.as_f64().filter(|v|v.is_finite()&&(0. ..=12.).contains(v))
            .ok_or("E_SCOPE: admitted directional emitter angular radius")).transpose()?.unwrap_or(0.);
        let angular_samples=v.get("angularSamples").map(|value|value.as_u64().filter(|n|matches!(*n,1|4|8|16))
            .ok_or("E_SCOPE: explicitly bounded individual emitter visibility samples")).transpose()?.unwrap_or(1) as usize;
        if (angular_radius==0.)!=(angular_samples==1){return Err("E_SCOPE: a nonzero angular emitter needs independently sampled directions".into());}
        let alpha_transmission=v.get("allowScalarAlphaTransmission").map(|value|value.as_bool()
            .ok_or("E_TYPE: explicit native surface alpha transmission policy")).transpose()?.unwrap_or(false);
        Ok(Self{maximum_rays,maximum_hits,bias,angular_radius,angular_samples,alpha_transmission})
    }
    pub(super) fn value(self)->Value{
        let mut value=json!({"schema":"asterion.native-directional-hard-shadow/1","maximumRays":self.maximum_rays,
            "maximumIntersectionsPerRay":self.maximum_hits,"surfaceBiasMetres":self.bias});
        if self.angular_samples>1{
            value["angularRadiusDegrees"]=json!(self.angular_radius);value["angularSamples"]=json!(self.angular_samples);
        }
        if self.alpha_transmission{value["allowScalarAlphaTransmission"]=json!(true);}
        value
    }
    pub(super) fn describe(self)->Value{json!({"source":self.value(),"actualPosedScene":true,
        "maskSampling":"actual level-zero transformed UV and vertex alpha",
        "angularVisibility":if self.angular_samples>1{"deterministic solid-angle emitter samples"}else{"point direction"},
        "scalarPerSurfaceAlphaTransmission":self.alpha_transmission,"globalIllumination":false})}
    fn directions(self,direction:V3)->([V3;16],usize){
        let mut values=[direction;16];
        if self.angular_samples==1{return (values,1);}
        let tangent=norm(cross(if direction[1].abs()<0.9{[0.,1.,0.]}else{[1.,0.,0.]},direction));
        let bitangent=cross(direction,tangent);
        let cosine_extent=1.-libm::cos(self.angular_radius.to_radians());
        for (i,out) in values.iter_mut().take(self.angular_samples).enumerate(){
            let cosine=1.-cosine_extent*((i as f64+0.5)/self.angular_samples as f64);
            let sine=libm::sqrt((1.-cosine*cosine).max(0.));
            let phase=i as f64*2.399_963_229_728_653;
            let a=libm::cos(phase)*sine;let z=libm::sin(phase)*sine;
            *out=norm(std::array::from_fn(|k|(f64::from(direction[k])*cosine+f64::from(tangent[k])*a+f64::from(bitangent[k])*z)as f32));
        }
        (values,self.angular_samples)
    }
}
struct Face{
    instance:usize, triangle:usize,
}
pub(super) struct Shadow{faces:Vec<Face>,tree:Bvh,meter:Budget,policy:Policy,rays:u64}
impl Shadow{
    pub(super) fn new(asset:&Asset,view:&NativeView,policy:Policy,available_bytes:usize,work:&mut u64,limit:u64,c:&AtomicBool)->Result<Self>{
        if view.mode!=NativeMode::Surface||view.lighting.directional.is_empty(){
            return Err("E_SCOPE: directional shadows require an actual lit native surface view".into());
        }
        let allowance=limit.checked_sub(*work).ok_or("E_RESOURCE_EXHAUSTED: shadow preparation outer work extent")?;
        let mut meter=Budget::new(u64::try_from(available_bytes)?,allowance);
        let prepared=(||->Result<_>{
        let extent=asset.instances.iter().filter(|i|view.includes(i)).try_fold(0usize,|sum,instance|{
            sum.checked_add(instance.geometry.triangles.len()).ok_or("E_LIMIT: all actual posed shadow triangles")
        })?;
        meter.reserve(u64::try_from(extent)?.checked_mul(64).and_then(|v|v.checked_add(2048))
            .ok_or("E_LIMIT: retained posed shadow primitive references")?)?;
        let mut faces=Vec::new();faces.try_reserve_exact(extent)?;
        for (i,instance) in asset.instances.iter().enumerate().filter(|(_,i)|view.includes(i)){
            for triangle in 0..instance.geometry.triangles.len(){
                meter.charge(16,c)?;
                let material=&asset.materials[instance.face_material(triangle)];
                if material.blend&&!policy.alpha_transmission{return Err("E_SCOPE: blended directional shadow surfaces need an explicit scalar transmission law".into());}
                faces.push(Face{instance:i,triangle});
            }
        }
        let tree=Bvh::build(faces.len(),8,|i|{
            let face=&faces[i];let instance=&asset.instances[face.instance];
            let g=&instance.geometry;
            Ok(g.triangles[face.triangle].map(|index|position(instance.world,g.positions[index as usize]).map(f64::from)))
        },&mut meter,c)?;
        Ok((faces,tree))
        })();
        *work=work.checked_add(meter.work).filter(|n|*n<=limit).ok_or("E_LIMIT: consumed directional shadow preparation work")?;
        let(faces,tree)=prepared?;
        Ok(Self{faces,tree,meter,policy,rays:0})
    }
    pub(super) fn visibility(&mut self,asset:&Asset,face:u32,point:V3,direction:V3,work:&mut u64,limit:u64,c:&AtomicBool)->Result<f32>{
        let policy=self.policy;
        let prep=u64::try_from(policy.angular_samples)?.checked_mul(384).ok_or("E_LIMIT: native shadow angular sampling work")?;
        *work=work.checked_add(prep).filter(|v|*v<=limit).ok_or("E_RESOURCE_EXHAUSTED: native shadow angular sampling work")?;
        let (directions,count)=policy.directions(direction);
        let mut transmitted=0.;
        for sample in directions.into_iter().take(count){
            transmitted+=self.ray(asset,face,point,sample,work,limit,c)?;
        }
        Ok(transmitted/count as f32)
    }
    fn ray(&mut self,asset:&Asset,face:u32,point:V3,direction:V3,work:&mut u64,limit:u64,c:&AtomicBool)->Result<f32>{
        let origin=point.map(f64::from);
        let direction=direction.map(f64::from);
        let receiver=usize::try_from(face)?;
        if receiver>=self.faces.len(){return Err("E_BINDING: actual rendered receiver is not in the posed shadow universe".into());}
        let before=self.meter.work;
        self.meter.max_work=before.checked_add(limit.checked_sub(*work).ok_or("E_RESOURCE_EXHAUSTED: directional shadow fragment work")?)
            .ok_or("E_LIMIT: aggregate directional shadow work")?;
        let result=(||->Result<f32>{
            self.meter.charge(32,c)?;
            self.rays=self.rays.checked_add(1).filter(|n|*n<=self.policy.maximum_rays)
                .ok_or("E_RESOURCE_EXHAUSTED: actual native directional shadow ray count")?;
            let mut excluded=[usize::MAX;65];excluded[0]=receiver;let mut used=1usize;
            let mut transmittance=1.0f32;
            for _ in 0..self.policy.maximum_hits{
                let hit=self.tree.closest(Ray{origin,direction},Interval::open(self.policy.bias,f64::INFINITY),&excluded[..used],&mut self.meter,c)?;
                let Some(hit)=hit else{return Ok(transmittance);};
                self.meter.charge(160,c)?;
                let source=&self.faces[hit.index];let instance=&asset.instances[source.instance];
                let material=&asset.materials[instance.face_material(source.triangle)];
                if material.mask.is_some()||material.blend{
                    let g=&instance.geometry;
                    let vertices=g.triangles[source.triangle].map(|i|i as usize);
                    let weights=hit.barycentric.map(|w|w as f32);
                    let mut opacity=material.base[3];
                    if let Some(colors)=&g.colors{
                        opacity*=vertices.into_iter().zip(weights).map(|(i,w)|colors[i][3]*w).sum::<f32>();
                    }
                    if let Some(texture)=&material.base_texture{
                        let uv=g.uvs.get(&texture.texcoord).ok_or("E_BINDING: actual posed shadow mask texture UV set")?;
                        let keyed=std::array::from_fn(|k|vertices.into_iter().zip(weights).map(|(i,w)|uv[i][k]*w).sum::<f32>());
                        opacity*=sample(&asset.images[texture.image],texture,Coord{uv:keyed,dx:[0.;2],dy:[0.;2]},true)[3];
                    }
                    if let Some(cutoff)=material.mask{
                        if opacity>=cutoff{return Ok(0.);}
                    }else{
                        transmittance*=1.-opacity.clamp(0.,1.);
                        if transmittance==0.{return Ok(0.);}
                    }
                    let at=excluded[..used].binary_search(&hit.index).err().ok_or("E_INVARIANT: duplicate actual shadow exclusion")?;
                    excluded.copy_within(at..used,at+1);excluded[at]=hit.index;used+=1;
                }else{return Ok(0.);}
            }
            // Inspect the path after the last admitted transparent candidate
            // before declaring it clear. An additional hit remains unknown.
            let more=self.tree.closest(Ray{origin,direction},Interval::open(self.policy.bias,f64::INFINITY),&excluded[..used],&mut self.meter,c)?;
            if more.is_none(){Ok(transmittance)}else{Err("E_RESOURCE_EXHAUSTED: actual transparent occluder chain exceeds shadow grant".into())}
        })();
        *work=work.checked_add(self.meter.work-before).filter(|v|*v<=limit).ok_or("E_RESOURCE_EXHAUSTED: actual native shadow comparisons")?;
        result
    }
}

#[cfg(test)]
mod future_directional_shadow_source{
    use super::*;
    use crate::scene_asset::{NativeAsset,RenderBudget};
    #[test]
    fn extended_light_visibility_and_scalar_transmission_follow_actual_layered_pose(){
        let c=AtomicBool::new(false);let mut work=0;
        let budget=RenderBudget::default();
        let receiver=json!({"id":"receiver","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],"material":0});
        let cover=|id:&str,z:f64,half:bool|json!({"id":id,"triangles":[[0,1,2]],"material":1,
            "vertices":if half{[[0.,-2.,z],[2.,-2.,z],[0.,2.,z]]}else{[[-2.,-2.,z],[2.,-2.,z],[0.,2.,z]]}});
        let view=|degrees,samples,alpha|NativeView::from_value(&json!({"lighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear",
            "directional":[{"direction":[0.,0.,1.],"radiance":[1.,1.,1.]}],
            "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":32,
                "maximumIntersectionsPerRay":4,"surfaceBiasMetres":0.00001,"angularRadiusDegrees":degrees,"angularSamples":samples,
                "allowScalarAlphaTransmission":alpha}}})).unwrap();
        let mesh=json!({"components":[receiver,cover("edge",1.,true)],"materials":[{"id":"body"},{"id":"opaque"}]});
        let asset=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let lamp=view(8.,8,false);
        let mut shadow=Shadow::new(&asset.asset,&lamp,lamp.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        let mixed=shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap();
        assert!(mixed>0.&&mixed<1.);
        let mesh=json!({"components":[receiver,cover("one",1.,false),cover("two",2.,false)],
            "materials":[{"id":"body"},{"id":"translucent","base_color":[1.,1.,1.,0.5],"gltf":{"alphaMode":"BLEND"}}]});
        let asset=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let lamp=view(0.,1,true);
        let mut shadow=Shadow::new(&asset.asset,&lamp,lamp.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        assert_eq!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),0.25);
        let unsupported=view(0.,1,false);
        assert!(Shadow::new(&asset.asset,&unsupported,unsupported.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).is_err());
    }

    #[test]
    fn actual_foreground_shadow_is_blocked_and_a_measured_mask_hole_transmits(){
        let c=AtomicBool::new(false);
        let mut mesh=json!({"components":[
            {"id":"receiver","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],"material":0},
            {"id":"cover","vertices":[[-1.,-1.,1.],[1.,-1.,1.],[0.,1.,1.]],"triangles":[[0,1,2]],"material":1}],
            "materials":[{"id":"receiver","base_color":[1.,1.,1.,1.]},{"id":"cover","base_color":[1.,1.,1.,1.],
                "gltf":{"alphaMode":"MASK","alphaCutoff":0.5}}]});
        let view=NativeView::from_value(&json!({"lighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear",
            "directional":[{"direction":[0.,0.,1.],"radiance":[1.,1.,1.]}],
            "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":1,
                "maximumIntersectionsPerRay":4,"surfaceBiasMetres":0.00001}}})).unwrap();
        let retained=NativeView::from_value(&view.value()).unwrap();
        assert_eq!(retained.directional_shadow.unwrap().value(),view.directional_shadow.unwrap().value());
        let budget=RenderBudget::default();
        let mut work=0;
        let asset=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let mut shadow=Shadow::new(&asset.asset,&view,view.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        assert_eq!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),0.);
        assert!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).is_err());
        mesh["materials"][1]["base_color"][3]=json!(0.);
        let open=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let mut shadow=Shadow::new(&open.asset,&view,view.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        assert_eq!(shadow.visibility(&open.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),1.);
    }
}
