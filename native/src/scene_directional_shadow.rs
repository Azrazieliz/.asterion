//! Native directional visibility on actual posed renderer triangles.
//! The same admitted posed geometry also supports sampled environmental
//! diffuse irradiance and posed area emission without claiming viewer
//! equivalence or reflected light bounces.
use super::{cross,dot,norm,position,sample,vector3,Asset,Coord,NativeMode,NativeView,V3};
use crate::{native_geometry::{Bvh,Interval,Ray},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy,Debug)]
struct Environment{up:V3,sky:V3,ground:V3,samples:usize}
impl Environment{
    fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.native-cosine-sampled-diffuse-environment/1"||
            v.as_object().is_none_or(|m|m.len()!=5){
            return Err("E_SCOPE: typed native diffuse environment radiance and sample authority".into());
        }
        let up=vector3(&v["worldUp"])?;
        let sky=vector3(&v["skyRadiance"])?;let ground=vector3(&v["groundRadiance"])?;
        let samples=usize::try_from(v["samples"].as_u64().filter(|v|(4..=128).contains(v)).ok_or("E_LIMIT: explicit native environment sample grant")?)?;
        if (dot(up,up)-1.).abs()>2e-6||sky.iter().chain(&ground).any(|v|*v<0.||*v>1e6){
            return Err("E_RANGE: unit world environment orientation and nonnegative finite linear radiance".into());
        }
        Ok(Self{up,sky,ground,samples})
    }
    fn value(self)->Value{json!({"schema":"asterion.native-cosine-sampled-diffuse-environment/1","worldUp":self.up,
        "skyRadiance":self.sky,"groundRadiance":self.ground,"samples":self.samples})}
}

#[derive(Clone,Copy,Debug)]
pub(super) struct Policy{maximum_rays:u64,maximum_hits:usize,bias:f64,angular_radius:f64,angular_samples:usize,alpha_transmission:bool,
    environment:Option<Environment>,rgb_transmission:bool,emissive_area:bool}
impl Policy{
    pub(super) fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.native-directional-hard-shadow/1"
            ||v.as_object().is_none_or(|fields|fields.keys().any(|k|!matches!(k.as_str(),
                "schema"|"maximumRays"|"maximumIntersectionsPerRay"|"surfaceBiasMetres"|"angularRadiusDegrees"|"angularSamples"|
                "allowScalarAlphaTransmission"|"diffuseEnvironment"|"allowRGBSurfaceTransmission"|"includeEmissiveSurfaces"))){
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
        let environment=v.get("diffuseEnvironment").map(Environment::read).transpose()?;
        let rgb_transmission=v.get("allowRGBSurfaceTransmission").map(|v|v.as_bool()
            .ok_or("E_TYPE: explicitly authorized native primary-color light transmission")).transpose()?.unwrap_or(false);
        let emissive_area=v.get("includeEmissiveSurfaces").map(|v|v.as_bool()
            .ok_or("E_TYPE: explicit native emissive area transport policy")).transpose()?.unwrap_or(false);
        if emissive_area&&environment.is_none(){return Err("E_SCOPE: area emitters require an explicit native hemisphere sample grant".into());}
        Ok(Self{maximum_rays,maximum_hits,bias,angular_radius,angular_samples,alpha_transmission,environment,rgb_transmission,emissive_area})
    }
    pub(super) fn value(self)->Value{
        let mut value=json!({"schema":"asterion.native-directional-hard-shadow/1","maximumRays":self.maximum_rays,
            "maximumIntersectionsPerRay":self.maximum_hits,"surfaceBiasMetres":self.bias});
        if self.angular_samples>1{
            value["angularRadiusDegrees"]=json!(self.angular_radius);value["angularSamples"]=json!(self.angular_samples);
        }
        if self.alpha_transmission{value["allowScalarAlphaTransmission"]=json!(true);}
        if let Some(environment)=self.environment{value["diffuseEnvironment"]=environment.value();}
        if self.rgb_transmission{value["allowRGBSurfaceTransmission"]=json!(true);}
        if self.emissive_area{value["includeEmissiveSurfaces"]=json!(true);}
        value
    }
    pub(super) fn describe(self)->Value{json!({"source":self.value(),"actualPosedScene":true,
        "maskSampling":"actual level-zero transformed UV and vertex alpha",
        "angularVisibility":if self.angular_samples>1{"deterministic solid-angle emitter samples"}else{"point direction"},
        "scalarPerSurfaceAlphaTransmission":self.alpha_transmission,
        "authoredRGBSurfaceTransmission":self.rgb_transmission,
        "sampledPosedAreaEmission":self.emissive_area,
        "diffuseEnvironment":self.environment.map(|env|json!({"worldFrame":true,"samples":env.samples,
            "scope":"native cosine quadrature against actual posed obstruction; no reflected bounce or specular environment integration"})),
        "globalIllumination":false})}
    pub(super) fn has_environment(self)->bool{self.environment.is_some()}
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
pub(super) struct Shadow{faces:Vec<Face>,tree:Bvh,meter:Budget,policy:Policy,rays:u64,
    local_environment:Vec<[f64;3]>}
impl Shadow{
    pub(super) fn new(asset:&Asset,view:&NativeView,policy:Policy,available_bytes:usize,work:&mut u64,limit:u64,c:&AtomicBool)->Result<Self>{
        if view.mode!=NativeMode::Surface||(view.lighting.directional.is_empty()&&!policy.has_environment()){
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
                if material.ray_transmission.is_some()&&!policy.rgb_transmission{
                    return Err("E_SCOPE: an actual authored RGB transmitting surface requires its separately admitted native ray law".into());
                }
                if material.blend&&!policy.alpha_transmission&&material.ray_transmission.is_none(){
                    return Err("E_SCOPE: blended shadow surfaces need an actual typed transmission law".into());
                }
                faces.push(Face{instance:i,triangle});
            }
        }
        let tree=Bvh::build(faces.len(),8,|i|{
            let face=&faces[i];let instance=&asset.instances[face.instance];
            let g=&instance.geometry;
            Ok(g.triangles[face.triangle].map(|index|position(instance.world,g.positions[index as usize]).map(f64::from)))
        },&mut meter,c)?;
        let mut local_environment=Vec::new();
        if let Some(env)=policy.environment.filter(|env|policy.emissive_area||env.sky!=[0.;3]||env.ground!=[0.;3]){
            meter.reserve(u64::try_from(env.samples)?.checked_mul(32).ok_or("E_LIMIT: actual native cosine direction storage")?)?;
            local_environment.try_reserve_exact(env.samples)?;
            for i in 0..env.samples{
                meter.charge(256,c)?;
                let r2=(i as f64+0.5)/env.samples as f64;
                let angle=i as f64*2.399_963_229_728_653;
                let r=libm::sqrt(r2);
                local_environment.push([r*libm::cos(angle),r*libm::sin(angle),libm::sqrt(1.-r2)]);
            }
        }
        Ok((faces,tree,local_environment))
        })();
        *work=work.checked_add(meter.work).filter(|n|*n<=limit).ok_or("E_LIMIT: consumed directional shadow preparation work")?;
        let(faces,tree,local_environment)=prepared?;
        Ok(Self{faces,tree,meter,policy,rays:0,local_environment})
    }
    pub(super) fn visibility(&mut self,asset:&Asset,face:u32,point:V3,direction:V3,work:&mut u64,limit:u64,c:&AtomicBool)->Result<V3>{
        let policy=self.policy;
        let prep=u64::try_from(policy.angular_samples)?.checked_mul(384).ok_or("E_LIMIT: native shadow angular sampling work")?;
        *work=work.checked_add(prep).filter(|v|*v<=limit).ok_or("E_RESOURCE_EXHAUSTED: native shadow angular sampling work")?;
        let (directions,count)=policy.directions(direction);
        let mut transmitted=[0f32;3];
        for sample in directions.into_iter().take(count){
            let observed=self.ray(asset,face,point,sample,work,limit,c)?;
            for k in 0..3{transmitted[k]+=observed[k];}
        }
        Ok(transmitted.map(|v|v/count as f32))
    }
    /// E[incident radiance * visibility] under cosine importance
    /// sampling. The Lambertian π cancels in the consuming diffuse BRDF.
    /// We do not claim a continuous integral from finitely many samples.
    pub(super) fn diffuse_environment(&mut self,asset:&Asset,face:u32,point:V3,shading:V3,geometric:V3,
        work:&mut u64,limit:u64,c:&AtomicBool)->Result<V3>{
        let Some(env)=self.policy.environment else{return Ok([0.;3]);};
        if env.sky==[0.;3]&&env.ground==[0.;3]&&!self.policy.emissive_area{return Ok([0.;3]);}
        if shading.iter().chain(&geometric).any(|v|!v.is_finite())||dot(shading,shading)<0.5||dot(geometric,geometric)<0.5{
            return Err("E_SCOPE: actual oriented nondegenerate environment receiving facet".into());
        }
        let prep=u64::try_from(self.local_environment.len())?.checked_mul(256).ok_or("E_LIMIT: native cosine diffuse integration work")?;
        *work=work.checked_add(prep).filter(|v|*v<=limit).ok_or("E_RESOURCE_EXHAUSTED: actual native environmental sampling work")?;
        let tangent=norm(cross(if shading[1].abs()<0.9{[0.,1.,0.]}else{[1.,0.,0.]},shading));
        let bitangent=cross(shading,tangent);
        let mut sum=[0f64;3];
        for i in 0..self.local_environment.len(){
            let [u,v,z]=self.local_environment[i];
            let l=norm(std::array::from_fn(|k|(u*f64::from(tangent[k])+v*f64::from(bitangent[k])+z*f64::from(shading[k]))as f32));
            // Do not trace through the back of the actual geometric
            // receiving triangle when a normal map tilts the lobe.
            if dot(geometric,l)<=0.{continue;}
            let radiance=if dot(env.up,l)>=0.{env.sky}else{env.ground};
            let emissive=self.policy.emissive_area;
            if radiance==[0.;3]&&!emissive{continue;}
            let (visible,emitted)=self.transport(asset,face,point,l,emissive,work,limit,c)?;
            for k in 0..3{sum[k]+=f64::from(radiance[k])*f64::from(visible[k])+emitted[k];}
        }
        let value=sum.map(|accum|(accum/env.samples as f64)as f32);
        if value.iter().any(|x|!x.is_finite()){return Err("E_NUMERIC: finite native sampled emitter radiance".into());}
        Ok(value)
    }
    fn ray(&mut self,asset:&Asset,face:u32,point:V3,direction:V3,work:&mut u64,limit:u64,c:&AtomicBool)->Result<V3>{
        Ok(self.transport(asset,face,point,direction,false,work,limit,c)?.0)
    }
    fn transport(&mut self,asset:&Asset,face:u32,point:V3,direction:V3,emissive:bool,
        work:&mut u64,limit:u64,c:&AtomicBool)->Result<(V3,[f64;3])>{
        let origin=point.map(f64::from);
        let direction=direction.map(f64::from);
        let receiver=usize::try_from(face)?;
        if receiver>=self.faces.len(){return Err("E_BINDING: actual rendered receiver is not in the posed shadow universe".into());}
        let before=self.meter.work;
        self.meter.max_work=before.checked_add(limit.checked_sub(*work).ok_or("E_RESOURCE_EXHAUSTED: directional shadow fragment work")?)
            .ok_or("E_LIMIT: aggregate directional shadow work")?;
        let result=(||->Result<(V3,[f64;3])>{
            self.meter.charge(32,c)?;
            self.rays=self.rays.checked_add(1).filter(|n|*n<=self.policy.maximum_rays)
                .ok_or("E_RESOURCE_EXHAUSTED: actual native directional shadow ray count")?;
            let mut excluded=[usize::MAX;65];excluded[0]=receiver;let mut used=1usize;
            let mut transmittance=[1f32;3];
            let mut emission=[0f64;3];
            for _ in 0..self.policy.maximum_hits{
                let hit=self.tree.closest(Ray{origin,direction},Interval::open(self.policy.bias,f64::INFINITY),&excluded[..used],&mut self.meter,c)?;
                let Some(hit)=hit else{return Ok((transmittance,emission));};
                self.meter.charge(160,c)?;
                let source=&self.faces[hit.index];let instance=&asset.instances[source.instance];
                let material=&asset.materials[instance.face_material(source.triangle)];
                let g=&instance.geometry;
                let vertices=g.triangles[source.triangle].map(|i|i as usize);
                let weights=hit.barycentric.map(|w|w as f32);
                let tex=|texture:&super::Texture|->Result<[f32;4]>{
                    let uv=g.uvs.get(&texture.texcoord).ok_or("E_BINDING: actual posed transport texture UV set")?;
                    let keyed=std::array::from_fn(|k|vertices.into_iter().zip(weights).map(|(i,w)|uv[i][k]*w).sum::<f32>());
                    Ok(sample(&asset.images[texture.image],texture,Coord{uv:keyed,dx:[0.;2],dy:[0.;2]},true))
                };
                let coverage=if material.mask.is_some()||material.blend{
                    let mut opacity=material.base[3];
                    if let Some(colors)=&g.colors{
                        opacity*=vertices.into_iter().zip(weights).map(|(i,w)|colors[i][3]*w).sum::<f32>();
                    }
                    if let Some(texture)=&material.base_texture{opacity*=tex(texture)?[3];}
                    if let Some(cutoff)=material.mask{
                        if opacity>=cutoff{1.}else{0.}
                    }else{opacity.clamp(0.,1.)}
                }else{1.};
                if emissive&&coverage>0.&&material.emissive!=[0.;3]{
                    self.meter.charge(384,c)?;
                    let w=instance.world;
                    let mirrored=dot([w[0][0],w[0][1],w[0][2]],cross([w[1][0],w[1][1],w[1][2]],[w[2][0],w[2][1],w[2][2]]))<0.;
                    if material.double_sided||(hit.front_facing^mirrored){
                        let modulation=material.emissive_texture.as_ref().map(tex).transpose()?.unwrap_or([1.;4]);
                        for k in 0..3{emission[k]+=f64::from(transmittance[k])*f64::from(coverage)*
                            f64::from(material.emissive[k])*f64::from(modulation[k]);}
                    }
                }
                let pigment=material.ray_transmission.unwrap_or([0.;3]);
                // A cutout contributes either no interface or one full
                // interface. Blend coverage combines uncovered area with the
                // explicitly authored spectral-neutral or RGB layer response.
                for k in 0..3{transmittance[k]*=(1.-coverage)+coverage*pigment[k];}
                if transmittance==[0.;3]{return Ok(([0.;3],emission));}
                let at=excluded[..used].binary_search(&hit.index).err().ok_or("E_INVARIANT: duplicate actual shadow exclusion")?;
                excluded.copy_within(at..used,at+1);excluded[at]=hit.index;used+=1;

            }
            // Inspect the path after the last admitted transparent candidate
            // before declaring it clear. An additional hit remains unknown.
            let more=self.tree.closest(Ray{origin,direction},Interval::open(self.policy.bias,f64::INFINITY),&excluded[..used],&mut self.meter,c)?;
            if more.is_none(){Ok((transmittance,emission))}else{Err("E_RESOURCE_EXHAUSTED: actual transparent occluder chain exceeds shadow grant".into())}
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
        assert!(mixed.iter().all(|v|*v>0.&&*v<1.));
        let mesh=json!({"components":[receiver,cover("one",1.,false),cover("two",2.,false)],
            "materials":[{"id":"body"},{"id":"translucent","base_color":[1.,1.,1.,0.5],"gltf":{"alphaMode":"BLEND"}}]});
        let asset=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let lamp=view(0.,1,true);
        let mut shadow=Shadow::new(&asset.asset,&lamp,lamp.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        assert_eq!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),[0.25;3]);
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
        assert_eq!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),[0.;3]);
        assert!(shadow.visibility(&asset.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).is_err());
        mesh["materials"][1]["base_color"][3]=json!(0.);
        let open=NativeAsset::from_mesh(&mesh,Value::Null,&budget,&c).unwrap();
        let mut shadow=Shadow::new(&open.asset,&view,view.directional_shadow.unwrap(),1<<25,&mut work,1<<29,&c).unwrap();
        assert_eq!(shadow.visibility(&open.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<29,&c).unwrap(),[1.;3]);
    }
    #[test]
    fn native_environment_quadrature_reflects_original_world_blockers_and_spectral_radiance(){
        let c=AtomicBool::new(false);let mut work=0;
        let receiver=json!({"id":"receiver","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],"material":0});
        let blocker=json!({"id":"roof","vertices":[[-8.,-8.,0.125],[8.,-8.,0.125],[0.,8.,0.125]],"triangles":[[0,1,2]],"material":0});
        let view=NativeView::from_value(&json!({"lighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear","directional":[],
            "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":16,
                "maximumIntersectionsPerRay":4,"surfaceBiasMetres":0.00001,
                "diffuseEnvironment":{"schema":"asterion.native-cosine-sampled-diffuse-environment/1","worldUp":[0.,0.,1.],
                    "skyRadiance":[0.25,0.5,1.],"groundRadiance":[0.125,0.25,0.5],"samples":16}}}})).unwrap();
        let reopened=NativeView::from_value(&view.value()).unwrap();
        let policy=reopened.directional_shadow.unwrap();
        assert_eq!(view.directional_shadow.unwrap().value(),policy.value());
        let make=|components|NativeAsset::from_mesh(&json!({"components":components,"materials":[{"id":"opaque"}]}),
            Value::Null,&RenderBudget::default(),&c).unwrap();
        let clear=make(vec![receiver.clone()]);
        let zenith=[0.,0.,1.];let nadir=[0.,0.,-1.];
        let mut trace=Shadow::new(&clear.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&clear.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).unwrap(),[0.25,0.5,1.]);
        assert!(trace.diffuse_environment(&clear.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).is_err());
        let mut trace=Shadow::new(&clear.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&clear.asset,0,[0.;3],nadir,nadir,&mut work,1<<30,&c).unwrap(),[0.125,0.25,0.5]);
        let roof=make(vec![receiver,blocker]);
        let mut trace=Shadow::new(&roof.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&roof.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).unwrap(),[0.;3]);
    }

    #[test]
    fn dark_environment_receives_actual_posed_area_emission_only_from_an_admitted_face(){
        let c=AtomicBool::new(false);let mut work=0;
        let receiver=json!({"id":"receiver","vertices":[[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],"material":0});
        let emitter=|front:bool|json!({"id":"emitter","vertices":[[-8.,-8.,0.125],[8.,-8.,0.125],[0.,8.,0.125]],
            "triangles":[if front{[0,2,1]}else{[0,1,2]}],"material":1});
        let view=NativeView::from_value(&json!({"lighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear","directional":[],
            "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":16,
                "maximumIntersectionsPerRay":4,"surfaceBiasMetres":0.00001,"includeEmissiveSurfaces":true,"allowRGBSurfaceTransmission":true,
                "diffuseEnvironment":{"schema":"asterion.native-cosine-sampled-diffuse-environment/1","worldUp":[0.,0.,1.],
                    "skyRadiance":[0.,0.,0.],"groundRadiance":[0.,0.,0.],"samples":16}}}})).unwrap();
        let reopened=NativeView::from_value(&view.value()).unwrap();
        let policy=reopened.directional_shadow.unwrap();
        let make=|front|NativeAsset::from_mesh(&json!({"components":[receiver,emitter(front)],"materials":[{"id":"opaque"},
            {"id":"emitting","emissive":[0.25,0.5,0.125]}]}),Value::Null,&RenderBudget::default(),&c).unwrap();
        let zenith=[0.,0.,1.];
        let facing=make(true);
        let mut trace=Shadow::new(&facing.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&facing.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).unwrap(),[0.25,0.5,0.125]);
        let reversed=make(false);
        let mut trace=Shadow::new(&reversed.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&reversed.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).unwrap(),[0.;3]);
        let cover=json!({"id":"pane","vertices":[[-8.,-8.,0.0625],[8.,-8.,0.0625],[0.,8.,0.0625]],
            "triangles":[[0,1,2]],"material":2});
        let filtered=NativeAsset::from_mesh(&json!({"components":[receiver,emitter(true),cover],"materials":[{"id":"opaque"},
            {"id":"emitting","emissive":[0.25,0.5,0.125]},{"id":"filter","nativeRayTransmission":{
                "schema":"asterion.native-rgb-surface-light-transmission/1","linearRGB":[0.5,0.25,1.]}}]}),
            Value::Null,&RenderBudget::default(),&c).unwrap();
        let mut trace=Shadow::new(&filtered.asset,&reopened,policy,1<<25,&mut work,1<<30,&c).unwrap();
        assert_eq!(trace.diffuse_environment(&filtered.asset,0,[0.;3],zenith,zenith,&mut work,1<<30,&c).unwrap(),[0.125,0.125,0.125]);
    }

    #[test]
    fn actual_two_colored_interfaces_combine_full_rgb_and_explicit_coverage(){
        let c=AtomicBool::new(false);let mut work=0;
        let plane=|id:&str,z,material|json!({"id":id,"vertices":[[-2.,-2.,z],[2.,-2.,z],[0.,2.,z]],
            "triangles":[[0,1,2]],"material":material});
        let mesh=json!({"components":[plane("receiver",0.,0),plane("film-a",1.,1),plane("film-b",2.,1)],
            "materials":[{"id":"body"},{"id":"film","base_color":[1.,1.,1.,0.5],"alphaMode":"BLEND",
                "nativeRayTransmission":{"schema":"asterion.native-rgb-surface-light-transmission/1","linearRGB":[0.25,1.,0.]}}]});
        let a=NativeAsset::from_mesh(&mesh,Value::Null,&RenderBudget::default(),&c).unwrap();
        let mut settings=json!({"lighting":{"ambient":[0.,0.,0.],"exposure":1.,"toneMap":"linear",
            "directional":[{"direction":[0.,0.,1.],"radiance":[1.,1.,1.]}],
            "directionalShadow":{"schema":"asterion.native-directional-hard-shadow/1","maximumRays":16,
                "maximumIntersectionsPerRay":4,"surfaceBiasMetres":0.00001}}});
        let refused=NativeView::from_value(&settings).unwrap();
        assert!(Shadow::new(&a.asset,&refused,refused.directional_shadow.unwrap(),1<<24,&mut work,1<<28,&c).is_err());
        settings["lighting"]["directionalShadow"]["allowRGBSurfaceTransmission"]=json!(true);
        let view=NativeView::from_value(&settings).unwrap();
        let mut shadow=Shadow::new(&a.asset,&view,view.directional_shadow.unwrap(),1<<24,&mut work,1<<28,&c).unwrap();
        assert_eq!(shadow.visibility(&a.asset,0,[0.;3],[0.,0.,1.],&mut work,1<<28,&c).unwrap(),[0.390625,1.,0.25]);
    }

}
