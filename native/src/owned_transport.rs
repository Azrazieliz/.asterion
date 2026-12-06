//! Bounded spectral Monte Carlo transport over actual, file-owned native state.
//!
//! The kernel owns no scene prior, material recognizer, camera estimator, image
//! model or artistic rule. An E02 file supplies those mechanisms independently.
//! Its immutable program supplies the transport admission and numerical policy;
//! the scene supplies real triangles, spectra, light powers and lens units.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::sync::atomic::AtomicBool;

const PI:f64=std::f64::consts::PI;
#[derive(Clone,Copy,Debug)]
struct V([f64;3]);
impl V{
    fn add(self,r:Self)->Self{Self([self.0[0]+r.0[0],self.0[1]+r.0[1],self.0[2]+r.0[2]])}
    fn sub(self,r:Self)->Self{Self([self.0[0]-r.0[0],self.0[1]-r.0[1],self.0[2]-r.0[2]])}
    fn scale(self,s:f64)->Self{Self([self.0[0]*s,self.0[1]*s,self.0[2]*s])}
    fn dot(self,r:Self)->f64{self.0.iter().zip(r.0).map(|(a,b)|a*b).sum()}
    fn cross(self,r:Self)->Self{Self([self.0[1]*r.0[2]-self.0[2]*r.0[1],self.0[2]*r.0[0]-self.0[0]*r.0[2],self.0[0]*r.0[1]-self.0[1]*r.0[0]])}
    fn norm(self)->f64{libm::sqrt(self.dot(self))}
    fn unit(self)->Result<Self>{let n=self.norm();if !n.is_finite()||n<=0.{return Err("E_NUMERIC: zero or nonfinite transport direction".into());}Ok(self.scale(1./n))}
}
fn real(v:&Value)->Result<f64>{v.as_f64().filter(|v|v.is_finite()).ok_or_else(||"E_TYPE: finite physical transport scalar".into())}
fn count(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: transport integer extent")?)?)}
fn vec3(v:&Value)->Result<V>{let a=v.as_array().filter(|a|a.len()==3).ok_or("E_TYPE: actual physical three-vector")?;Ok(V([real(&a[0])?,real(&a[1])?,real(&a[2])?]))}
fn reserve(b:&mut Budget,n:usize,width:usize)->Result<()>{b.reserve(u64::try_from(n.checked_mul(width).ok_or("E_LIMIT: transport allocation")?)?)}
fn spectrum(v:&Value,n:usize,maximum:Option<f64>,b:&mut Budget)->Result<Vec<f64>>{
    let rows=v.as_array().filter(|rows|rows.len()==n).ok_or("E_TYPE: actual spectrum matches the owned wavelength table")?;
    reserve(b,n,8)?;rows.iter().map(|v|{let v=real(v)?;if v<0.||maximum.is_some_and(|m|v>m){return Err("E_TYPE: physical spectrum outside its declared domain".into());}Ok(v)}).collect()
}
struct Rng{seed:[u8;32],counter:u64}
impl Rng{
    fn next(&mut self,b:&mut Budget,c:&AtomicBool)->Result<f64>{
        b.charge(1,c)?;let mut h=Sha256::new();h.update(b"asterion-owned-spectral-transport-v1");h.update(self.seed);h.update(self.counter.to_le_bytes());
        self.counter=self.counter.checked_add(1).ok_or("E_LIMIT: transport random stream exhausted")?;
        let hash=h.finalize();let n=u64::from_le_bytes(hash[..8].try_into()?);Ok(((n>>11)as f64+0.5)*(1./9007199254740992.))
    }
}
#[derive(Clone,Copy)]struct Ray{origin:V,direction:V}
#[derive(Clone,Copy)]struct Triangle{points:[V;3],normal:V,area:f64,material:usize,object:usize}
struct Material{kind:String,reflectance:Vec<f64>,eta:Vec<f64>,k:Vec<f64>,emission:Vec<f64>,roughness:f64,two_sided:bool,medium:Option<usize>}
struct Medium{absorption:Vec<f64>,scattering:Vec<f64>,g:Vec<f64>,eta:Vec<f64>}
struct Point{position:V,intensity:Vec<f64>}
#[derive(Clone,Copy)]struct Bounds{lower:V,upper:V}
impl Bounds{
    fn empty()->Self{Self{lower:V([f64::INFINITY;3]),upper:V([f64::NEG_INFINITY;3])}}
    fn include(&mut self,p:V){for i in 0..3{self.lower.0[i]=self.lower.0[i].min(p.0[i]);self.upper.0[i]=self.upper.0[i].max(p.0[i]);}}
    fn hit(&self,r:Ray,maximum:f64)->bool{let mut low=0f64;let mut high=maximum;for axis in 0..3{
        if r.direction.0[axis]==0.{if r.origin.0[axis]<self.lower.0[axis]||r.origin.0[axis]>self.upper.0[axis]{return false;}continue;}
        let a=(self.lower.0[axis]-r.origin.0[axis])/r.direction.0[axis];let d=(self.upper.0[axis]-r.origin.0[axis])/r.direction.0[axis];
        low=low.max(a.min(d));high=high.min(a.max(d));if low>high{return false;}
    }true}
}
struct Node{bounds:Bounds,left:Option<usize>,right:Option<usize>,triangles:Vec<usize>}
struct Scene{triangles:Vec<Triangle>,materials:Vec<Material>,media:Vec<Medium>,points:Vec<Point>,environment:Vec<f64>,nodes:Vec<Node>,root:usize,emitters:Vec<usize>}
#[derive(Clone,Copy)]struct Hit{distance:f64,triangle:usize,point:V,normal:V,front:bool}
impl Scene{
    fn build(&mut self,mut ids:Vec<usize>,leaf:usize,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        b.charge(ids.len()as u64,c)?;let mut bounds=Bounds::empty();let mut centroids=Bounds::empty();
        for id in &ids{let t=self.triangles[*id];for p in t.points{bounds.include(p);}centroids.include(t.points[0].add(t.points[1]).add(t.points[2]).scale(1./3.));}
        let index=self.nodes.len();reserve(b,1,std::mem::size_of::<Node>())?;self.nodes.push(Node{bounds,left:None,right:None,triangles:vec![]});
        if ids.len()<=leaf{self.nodes[index].triangles=ids;return Ok(index);}
        let axis=(0..3).max_by(|a,d|(centroids.upper.0[*a]-centroids.lower.0[*a]).total_cmp(&(centroids.upper.0[*d]-centroids.lower.0[*d]))).ok_or("E_INVARIANT: transport axis")?;
        ids.sort_by(|a,d|{let a=self.triangles[*a];let d=self.triangles[*d];let av=a.points.iter().map(|p|p.0[axis]).sum::<f64>();let dv=d.points.iter().map(|p|p.0[axis]).sum::<f64>();av.total_cmp(&dv)});
        let tail=ids.split_off(ids.len()/2);let left=self.build(ids,leaf,b,c)?;let right=self.build(tail,leaf,b,c)?;
        self.nodes[index].left=Some(left);self.nodes[index].right=Some(right);Ok(index)
    }
    fn intersect(&self,ray:Ray,maximum:f64,epsilon:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<Hit>>{
        let mut stack=vec![self.root];let mut best=maximum;let mut found=None;
        while let Some(index)=stack.pop(){b.charge(1,c)?;let node=&self.nodes[index];if !node.bounds.hit(ray,best){continue;}
            if let Some(left)=node.left{stack.push(left);}if let Some(right)=node.right{stack.push(right);}
            for id in &node.triangles{b.charge(1,c)?;let t=self.triangles[*id];let e1=t.points[1].sub(t.points[0]);let e2=t.points[2].sub(t.points[0]);
                let p=ray.direction.cross(e2);let determinant=e1.dot(p);if determinant==0.{continue;}let inverse=1./determinant;
                let s=ray.origin.sub(t.points[0]);let u=s.dot(p)*inverse;if !(0. ..=1.).contains(&u){continue;}
                let q=s.cross(e1);let v=ray.direction.dot(q)*inverse;if v<0.||u+v>1.{continue;}
                let distance=e2.dot(q)*inverse;if !distance.is_finite()||distance<=epsilon||distance>=best{continue;}
                let front=ray.direction.dot(t.normal)<0.;best=distance;found=Some(Hit{distance,triangle:*id,point:ray.origin.add(ray.direction.scale(distance)),normal:if front{t.normal}else{t.normal.scale(-1.)},front});
            }
        }Ok(found)
    }
    fn emitter_pdf(&self,from:V,hit:Hit)->f64{
        if self.emitters.is_empty()||!self.emitters.contains(&hit.triangle){return 0.;}
        let t=self.triangles[hit.triangle];let delta=hit.point.sub(from);let distance2=delta.dot(delta);let cosine=t.normal.dot(delta.scale(-1./libm::sqrt(distance2))).abs();
        if cosine<=0.{0.}else{distance2/(cosine*t.area*(self.emitters.len()+1)as f64)}
    }
}
fn basis(normal:V)->Result<(V,V)>{let axis=if normal.0[2].abs()<0.999{V([0.,0.,1.])}else{V([0.,1.,0.])};let x=axis.cross(normal).unit()?;Ok((x,normal.cross(x)))}
fn to_local(v:V,n:V)->Result<V>{let(x,y)=basis(n)?;Ok(V([v.dot(x),v.dot(y),v.dot(n)]))}
fn to_world(v:V,n:V)->Result<V>{let(x,y)=basis(n)?;x.scale(v.0[0]).add(y.scale(v.0[1])).add(n.scale(v.0[2])).unit()}
fn fresnel(cosine:f64,eta_i:f64,eta_t:f64)->f64{
    let c=cosine.abs().min(1.);let sine2=(eta_i/eta_t).powi(2)*(1.-c*c);if sine2>=1.{return 1.;}
    let t=libm::sqrt(1.-sine2);let p=(eta_t*c-eta_i*t)/(eta_t*c+eta_i*t);let s=(eta_i*c-eta_t*t)/(eta_i*c+eta_t*t);(p*p+s*s)*0.5
}
fn conductor_fresnel(cosine:f64,eta:f64,k:f64)->f64{
    let c=cosine.abs().min(1.);let c2=c*c;let s2=1.-c2;let eta2=eta*eta;let k2=k*k;
    let t0=eta2-k2-s2;let a2b2=libm::sqrt(t0*t0+4.*eta2*k2);let a=libm::sqrt((a2b2+t0)*0.5);
    let rs=(a2b2+c2-2.*a*c)/(a2b2+c2+2.*a*c);let rp=rs*(c2*a2b2+s2*s2-2.*a*c*s2)/(c2*a2b2+s2*s2+2.*a*c*s2);(rs+rp)*0.5
}
fn ggx_d(h:V,a:f64)->f64{if h.0[2]<=0.{return 0.;}let d=h.0[2]*h.0[2]*(a*a-1.)+1.;a*a/(PI*d*d)}
fn ggx_g1(v:V,a:f64)->f64{let c=v.0[2].abs();if c==0.{0.}else{2./(1.+libm::sqrt(1.+a*a*(1.-c*c).max(0.)/(c*c)))}}
fn half_sample(wo:V,alpha:f64,u:f64,v:f64)->Result<V>{
    let stretched=V([alpha*wo.0[0],alpha*wo.0[1],wo.0[2]]).unit()?;
    let length=stretched.0[0]*stretched.0[0]+stretched.0[1]*stretched.0[1];
    let t1=if length>0.{V([-stretched.0[1],stretched.0[0],0.]).scale(1./libm::sqrt(length))}else{V([1.,0.,0.])};let t2=stretched.cross(t1);
    let radius=libm::sqrt(u);let phi=2.*PI*v;let x=radius*libm::cos(phi);let mut y=radius*libm::sin(phi);let s=0.5*(1.+stretched.0[2]);
    y=(1.-s)*libm::sqrt((1.-x*x).max(0.))+s*y;
    let h=t1.scale(x).add(t2.scale(y)).add(stretched.scale(libm::sqrt((1.-x*x-y*y).max(0.))));
    V([alpha*h.0[0],alpha*h.0[1],h.0[2].max(0.)]).unit()
}
fn reflect(wo:V,h:V)->V{h.scale(2.*wo.dot(h)).sub(wo)}
fn refract(wo:V,h:V,ratio:f64)->Option<V>{let cosine=wo.dot(h);let sine2=ratio*ratio*(1.-cosine*cosine).max(0.);if sine2>=1.{None}else{Some(wo.scale(-ratio).add(h.scale(ratio*cosine-libm::sqrt(1.-sine2))))}}
fn bsdf(m:&Material,wo:V,wi:V,w:usize,eta_i:f64,eta_t:f64)->Result<(f64,f64)>{
    if wo.0[2]<=0.||wi.0[2]==0.{return Ok((0.,0.));}
    if m.kind=="diffuse"{return Ok(if wi.0[2]>0.{(m.reflectance[w]/PI,wi.0[2]/PI)}else{(0.,0.)});}
    if m.roughness==0.{return Ok((0.,0.));}
    let reflection=wi.0[2]>0.;if !reflection&&m.kind=="conductor"{return Ok((0.,0.));}
    let eta=eta_t/eta_i;let mut h=if reflection{wi.add(wo)}else{wi.scale(eta).add(wo)}.unit()?;if h.0[2]<0.{h=h.scale(-1.);}
    let vh=wo.dot(h);let lh=wi.dot(h);if vh<=0.||lh*wi.0[2]<=0.{return Ok((0.,0.));}
    let alpha=m.roughness*m.roughness;let d=ggx_d(h,alpha);let g=ggx_g1(wo,alpha)*ggx_g1(wi,alpha);
    let f=if m.kind=="conductor"{conductor_fresnel(vh,m.eta[w]/eta_i,m.k[w]/eta_i)}else{fresnel(vh,eta_i,eta_t)};
    let visible=d*ggx_g1(wo,alpha)*vh/wo.0[2];
    if reflection{Ok((m.reflectance[w]*f*d*g/(4.*wo.0[2]*wi.0[2]),visible*(if m.kind=="conductor"{1.}else{f})/(4.*lh.abs())))}
    else{let denominator=(lh+vh/eta).powi(2);if denominator==0.{return Ok((0.,0.));}
        Ok((m.reflectance[w]*(1.-f)*d*g*(lh*vh/(wi.0[2]*wo.0[2]*denominator)).abs()/(eta*eta),visible*(1.-f)*lh.abs()/denominator))}
}
struct Scatter{direction:V,weight:f64,pdf:f64,delta:bool,transmission:bool}
fn scatter(m:&Material,wo:V,w:usize,eta_i:f64,eta_t:f64,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<Option<Scatter>>{
    if m.kind=="diffuse"{let u=rng.next(b,c)?;let p=2.*PI*rng.next(b,c)?;let r=libm::sqrt(u);let wi=V([r*libm::cos(p),r*libm::sin(p),libm::sqrt(1.-u)]);return Ok(Some(Scatter{direction:wi,weight:m.reflectance[w],pdf:wi.0[2]/PI,delta:false,transmission:false}));}
    let h=if m.roughness==0.{V([0.,0.,1.])}else{half_sample(wo,m.roughness*m.roughness,rng.next(b,c)?,rng.next(b,c)?)?};
    let f=if m.kind=="conductor"{1.}else{fresnel(wo.dot(h),eta_i,eta_t)};
    let transmission=m.kind=="dielectric"&&rng.next(b,c)?>=f;
    let wi=if transmission{match refract(wo,h,eta_i/eta_t){Some(v)=>v,None=>return Ok(None)}}else{reflect(wo,h)};
    if wi.0[2]==0.||((wi.0[2]<0.)!=transmission){return Ok(None);}
    if m.roughness==0.{let weight=if transmission{(eta_i/eta_t).powi(2)}else if m.kind=="conductor"{conductor_fresnel(wo.0[2],m.eta[w]/eta_i,m.k[w]/eta_i)}else{1.};
        return Ok(Some(Scatter{direction:wi,weight:weight*m.reflectance[w],pdf:if transmission{1.-f}else{f},delta:true,transmission}));}
    let(value,pdf)=bsdf(m,wo,wi,w,eta_i,eta_t)?;if pdf<=0.{return Ok(None);}Ok(Some(Scatter{direction:wi,weight:value*wi.0[2].abs()/pdf,pdf,delta:false,transmission}))
}
fn power(a:f64,d:f64)->f64{if a==0.{0.}else{let ratio=d/a;1./(1.+ratio*ratio)}}
fn hg(cosine:f64,g:f64)->f64{let d=1.+g*g-2.*g*cosine;(1.-g*g)/(4.*PI*d*libm::sqrt(d))}
fn phase_sample(direction:V,g:f64,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<V>{
    let u=rng.next(b,c)?;let cosine=if g.abs()<1e-8{1.-2.*u}else{let s=(1.-g*g)/(1.-g+2.*g*u);((1.+g*g-s*s)/(2.*g)).clamp(-1.,1.)};
    let phi=2.*PI*rng.next(b,c)?;let sine=libm::sqrt((1.-cosine*cosine).max(0.));to_world(V([sine*libm::cos(phi),sine*libm::sin(phi),cosine]),direction)
}
fn attenuation(scene:&Scene,medium:Option<usize>,distance:f64,w:usize)->f64{medium.map(|id|{let extinction=scene.media[id].absorption[w]+scene.media[id].scattering[w];if extinction==0.{1.}else{libm::exp(-extinction*distance)}}).unwrap_or(1.)}
struct LightSample{direction:V,distance:f64,radiance:f64,pdf:f64}
fn sample_light(scene:&Scene,p:V,w:usize,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<LightSample>{
    let choices=scene.emitters.len()+1;let index=(rng.next(b,c)?*choices as f64)as usize;
    if index==scene.emitters.len(){let z=1.-2.*rng.next(b,c)?;let phi=2.*PI*rng.next(b,c)?;let r=libm::sqrt(1.-z*z);return Ok(LightSample{direction:V([r*libm::cos(phi),r*libm::sin(phi),z]),distance:f64::INFINITY,radiance:scene.environment[w],pdf:1./(4.*PI*choices as f64)});}
    let t=scene.triangles[scene.emitters[index]];let u=libm::sqrt(rng.next(b,c)?);let v=rng.next(b,c)?;let target=t.points[0].scale(1.-u).add(t.points[1].scale(u*(1.-v))).add(t.points[2].scale(u*v));
    let delta=target.sub(p);let distance=delta.norm();let direction=delta.scale(1./distance);let cosine=t.normal.dot(direction.scale(-1.));let m=&scene.materials[t.material];
    Ok(LightSample{direction,distance,radiance:if cosine>0.||m.two_sided{m.emission[w]}else{0.},pdf:if cosine==0.{f64::INFINITY}else{distance*distance/(cosine.abs()*t.area*choices as f64)}})
}
fn direct(scene:&Scene,p:V,n:Option<V>,wo:V,material:Option<&Material>,g:f64,w:usize,eta_i:f64,eta_t:f64,medium:Option<usize>,transmitted_medium:Option<usize>,epsilon:f64,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let evaluate=|direction:V|->Result<(f64,f64)>{if let(Some(normal),Some(m))=(n,material){let local=to_local(direction,normal)?;let(f,pdf)=bsdf(m,to_local(wo,normal)?,local,w,eta_i,eta_t)?;Ok((f*local.0[2].abs(),pdf))}else{let phase=hg(wo.scale(-1.).dot(direction),g);Ok((phase,phase))}};
    let light=sample_light(scene,p,w,rng,b,c)?;let mut value=0.;
    let active_medium=|direction:V|if n.is_some_and(|n|n.dot(direction)<0.){transmitted_medium}else{medium};
    if light.radiance>0.&&light.pdf.is_finite()&&light.distance>epsilon*2.{let(f,pdf)=evaluate(light.direction)?;
        if f>0.&&scene.intersect(Ray{origin:p.add(light.direction.scale(epsilon)),direction:light.direction},light.distance-epsilon*2.,epsilon,b,c)?.is_none(){
            value+=f*light.radiance*attenuation(scene,active_medium(light.direction),light.distance,w)*power(light.pdf,pdf)/light.pdf;
        }
    }
    for light in &scene.points{let delta=light.position.sub(p);let distance=delta.norm();if distance<=epsilon{continue;}let direction=delta.scale(1./distance);let(f,_)=evaluate(direction)?;
        if f>0.&&scene.intersect(Ray{origin:p.add(direction.scale(epsilon)),direction},distance-epsilon*2.,epsilon,b,c)?.is_none(){value+=f*light.intensity[w]*attenuation(scene,active_medium(direction),distance,w)/(distance*distance);}}
    Ok(value)
}
struct Trace{radiance:f64,terminated:bool,bounces:usize}
fn trace(scene:&Scene,mut ray:Ray,w:usize,initial_media:&[(usize,usize)],maximum_bounces:usize,roulette:usize,epsilon:f64,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<Trace>{
    let mut stack=initial_media.to_vec();let mut throughput=1.;let mut radiance=0.;let mut previous_pdf=0.;let mut previous_delta=true;let mut previous=ray.origin;
    for bounce in 0..maximum_bounces{b.charge(1,c)?;let hit=scene.intersect(ray,f64::INFINITY,epsilon,b,c)?;let distance=hit.map(|hit|hit.distance).unwrap_or(f64::INFINITY);let current=stack.last().map(|(_,m)|*m);
        if let Some(id)=current{let medium=&scene.media[id];let extinction=medium.absorption[w]+medium.scattering[w];
            if extinction>0.{let free=-libm::log(rng.next(b,c)?)/extinction;if free<distance{
                throughput*=medium.scattering[w]/extinction;if throughput==0.{return Ok(Trace{radiance,terminated:true,bounces:bounce+1});}
                let position=ray.origin.add(ray.direction.scale(free));radiance+=throughput*direct(scene,position,None,ray.direction.scale(-1.),None,medium.g[w],w,medium.eta[w],medium.eta[w],current,current,epsilon,rng,b,c)?;
                let direction=phase_sample(ray.direction,medium.g[w],rng,b,c)?;previous_pdf=hg(ray.direction.dot(direction),medium.g[w]);previous_delta=false;previous=position;ray=Ray{origin:position.add(direction.scale(epsilon)),direction};
                if bounce>=roulette{let survival=throughput.abs().clamp(0.05,0.95);if rng.next(b,c)?>survival{return Ok(Trace{radiance,terminated:true,bounces:bounce+1});}throughput/=survival;}continue;
            }}
        }
        let Some(hit)=hit else{let light_pdf=1./(4.*PI*(scene.emitters.len()+1)as f64);radiance+=throughput*scene.environment[w]*if previous_delta{1.}else{power(previous_pdf,light_pdf)};return Ok(Trace{radiance,terminated:true,bounces:bounce+1});};
        let triangle=scene.triangles[hit.triangle];let material=&scene.materials[triangle.material];
        if hit.front||material.two_sided{radiance+=throughput*material.emission[w]*if previous_delta{1.}else{power(previous_pdf,scene.emitter_pdf(previous,hit))};}
        let eta_i=current.map(|id|scene.media[id].eta[w]).unwrap_or(1.);
        let transmitted_medium=if hit.front{material.medium}else{stack.iter().rev().nth(1).map(|(_,id)|*id)};
        let eta_t=if hit.front{material.eta[w]}else{transmitted_medium.map(|id|scene.media[id].eta[w]).unwrap_or(1.)};
        let wo=ray.direction.scale(-1.);radiance+=throughput*direct(scene,hit.point,Some(hit.normal),wo,Some(material),0.,w,eta_i,eta_t,current,transmitted_medium,epsilon,rng,b,c)?;
        let Some(scattered)=scatter(material,to_local(wo,hit.normal)?,w,eta_i,eta_t,rng,b,c)?else{return Ok(Trace{radiance,terminated:true,bounces:bounce+1});};
        throughput*=scattered.weight;if !throughput.is_finite()||!radiance.is_finite(){return Err("E_NUMERIC: spectral transport left its finite domain".into());}
        if scattered.transmission{if hit.front{let medium=material.medium.ok_or("E_TYPE: dielectric interior requires its actual spectral medium")?;stack.push((triangle.object,medium));}
            else{let(object,_)=stack.pop().ok_or("E_INCONSISTENT: exiting an unentered dielectric boundary")?;if object!=triangle.object{return Err("E_INCONSISTENT: overlapping or nonnested medium boundary".into());}}}
        let direction=to_world(scattered.direction,hit.normal)?;previous_pdf=scattered.pdf;previous_delta=scattered.delta;previous=hit.point;
        ray=Ray{origin:hit.point.add(direction.scale(epsilon)),direction};
        if throughput==0.{return Ok(Trace{radiance,terminated:true,bounces:bounce+1});}
        if bounce>=roulette{let survival=throughput.abs().clamp(0.05,0.95);if rng.next(b,c)?>survival{return Ok(Trace{radiance,terminated:true,bounces:bounce+1});}throughput/=survival;}
    }Ok(Trace{radiance,terminated:false,bounces:maximum_bounces})
}

fn camera_ray(camera:&Value,x:usize,y:usize,width:usize,height:usize,rng:&mut Rng,b:&mut Budget,c:&AtomicBool)->Result<Ray>{
    if camera["lengthUnit"]!="m"||camera["projection"]!="thin-lens"{return Err("E_TYPE: calibrated native thin-lens camera in metres".into());}
    let position=vec3(&camera["position"])?;let forward=vec3(&camera["target"])?.sub(position).unit()?;let right=forward.cross(vec3(&camera["up"])?.unit()?).unit()?;let up=right.cross(forward).unit()?;
    let focal=real(&camera["focalLength"])?;let sensor_w=real(&camera["sensorWidth"])?;let sensor_h=real(&camera["sensorHeight"])?;let focus=real(&camera["focusDistance"])?;let aperture=real(&camera["apertureRadius"])?;
    if focal<=0.||sensor_w<=0.||sensor_h<=0.||focus<=0.||aperture<0.{return Err("E_TYPE: physical camera dimensions".into());}
    let principal=camera["principalPoint"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual normalized camera principal point")?;
    let sx=((x as f64+rng.next(b,c)?)/width as f64-real(&principal[0])?)*sensor_w/focal;
    let sy=(real(&principal[1])?-(y as f64+rng.next(b,c)?)/height as f64)*sensor_h/focal;
    let radial=camera["radialDistortion"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual calibrated radial lens coefficients")?;
    let tangent=camera["tangentialDistortion"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual calibrated tangential lens coefficients")?;
    let k=[real(&radial[0])?,real(&radial[1])?,real(&radial[2])?];let p=[real(&tangent[0])?,real(&tangent[1])?];
    let tolerance=real(&camera["inverseDistortionTolerance"])?;let iterations=count(&camera["inverseDistortionIterations"])?;if tolerance<=0.||iterations==0{return Err("E_TYPE: calibrated inverse lens solve policy".into());}
    let(mut xx,mut yy)=(sx,sy);let mut converged=false;
    for _ in 0..iterations{b.charge(1,c)?;let r2=xx*xx+yy*yy;let radial=1.+r2*(k[0]+r2*(k[1]+r2*k[2]));let derivative=2.*(k[0]+r2*(2.*k[1]+3.*r2*k[2]));
        let ex=xx*radial+2.*p[0]*xx*yy+p[1]*(r2+2.*xx*xx)-sx;
        let ey=yy*radial+p[0]*(r2+2.*yy*yy)+2.*p[1]*xx*yy-sy;
        if ex.abs().max(ey.abs())<=tolerance{converged=true;break;}
        let a=radial+xx*xx*derivative+2.*p[0]*yy+6.*p[1]*xx;let d=radial+yy*yy*derivative+6.*p[0]*yy+2.*p[1]*xx;let off=xx*yy*derivative+2.*p[0]*xx+2.*p[1]*yy;let determinant=a*d-off*off;
        if !determinant.is_finite()||determinant<=0.{return Err("E_UNACCEPTED: calibrated lens inverse has no admitted local orientation".into());}
        xx-=(d*ex-off*ey)/determinant;yy-=(a*ey-off*ex)/determinant;
    }
    if !converged{return Err("E_UNACCEPTED: calibrated optical inverse residual exceeded its bound".into());}
    let focus_point=position.add(forward.add(right.scale(xx)).add(up.scale(yy)).scale(focus));
    let r=aperture*libm::sqrt(rng.next(b,c)?);let angle=2.*PI*rng.next(b,c)?;let origin=position.add(right.scale(r*libm::cos(angle))).add(up.scale(r*libm::sin(angle)));
    Ok(Ray{origin,direction:focus_point.sub(origin).unit()?})
}

pub fn execute(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;if program["schema"]!="asterion.transport/1"||program["numericPolicy"]!="strict-reference-v1"{return Err("E_TYPE: actual owned spectral transport program".into());}
    let wavelengths=program["wavelengthsNm"].as_array().filter(|a|a.len()>=2).ok_or("E_TYPE: owned independent spectral quadrature")?;let n=wavelengths.len();
    let quadrature=spectrum(&program["quadratureWeightsNm"],n,None,b)?;let responses=program["sensorResponse"].as_array().filter(|a|a.len()==n).ok_or("E_TYPE: actual calibrated three-channel sensor response")?;
    reserve(b,n,24)?;let response=responses.iter().map(vec3).collect::<Result<Vec<_>>>()?;let mut previous=0.;for value in wavelengths{let value=real(value)?;if value<=previous{return Err("E_TYPE: strictly ordered positive wavelengths".into());}previous=value;}
    let native=&inputs[program["sceneInput"].as_str().ok_or("E_TYPE: owned native scene role")?];if native["lengthUnit"]!="m"||native["spectralUnit"]!="per-nm"{return Err("E_TYPE: actual spatial and spectral source units".into());}
    let extent=inputs[program["extentInput"].as_str().ok_or("E_TYPE: actual extent role")?].as_array().filter(|a|a.len()==2).ok_or("E_TYPE: actual transport extent")?;
    let width=count(&extent[0])?;let height=count(&extent[1])?;if width==0||height==0||width>count(&program["maximumExtent"][0])?||height>count(&program["maximumExtent"][1])?{return Err("E_BUDGET: spectral output extent".into());}
    let samples=count(&program["samplesPerPixel"])?;let maximum_bounces=count(&program["maximumBounces"])?;let roulette=count(&program["rouletteStart"])?;let leaf=count(&program["leafTriangles"])?;let epsilon=real(&program["rayEpsilonMeters"])?;
    if samples<2||maximum_bounces==0||roulette>=maximum_bounces||leaf==0||epsilon<=0.{return Err("E_TYPE: explicit owned transport sampling/precision policy".into());}
    let triangles=native["triangles"].as_array().filter(|a|!a.is_empty()).ok_or("E_TYPE: actual native scene triangles")?;if triangles.len()>count(&program["maximumTriangles"])?{return Err("E_BUDGET: actual triangle admission".into());}
    reserve(b,triangles.len(),std::mem::size_of::<Triangle>()+96)?;
    let mut scene=Scene{triangles:Vec::new(),materials:Vec::new(),media:Vec::new(),points:Vec::new(),environment:spectrum(&native["environmentRadiance"],n,None,b)?,nodes:vec![],root:0,emitters:vec![]};
    for(field,limit,width)in[("media","maximumMedia",std::mem::size_of::<Medium>()),("materials","maximumMaterials",std::mem::size_of::<Material>()),("pointLights","maximumPointLights",std::mem::size_of::<Point>())]{
        let length=native[field].as_array().ok_or("E_TYPE: actual optical record list")?.len();if length>count(&program[limit])?{return Err("E_BUDGET: actual optical record admission".into());}reserve(b,length,width)?;
    }
    for medium in native["media"].as_array().ok_or("E_TYPE: actual native medium list")?{
        reserve(b,n,8)?;let g=medium["anisotropy"].as_array().filter(|a|a.len()==n).ok_or("E_TYPE: spectral scattering phase")?.iter().map(real).collect::<Result<Vec<_>>>()?;
        if g.iter().any(|g|g.abs()>=1.){return Err("E_TYPE: finite nonsingular phase anisotropy".into());}
        let eta=spectrum(&medium["refractiveIndex"],n,None,b)?;if eta.iter().any(|eta|*eta<=0.){return Err("E_TYPE: positive actual refractive index".into());}
        scene.media.push(Medium{absorption:spectrum(&medium["absorptionPerMeter"],n,None,b)?,scattering:spectrum(&medium["scatteringPerMeter"],n,None,b)?,g,eta});
    }
    for material in native["materials"].as_array().filter(|a|!a.is_empty()).ok_or("E_TYPE: actual native material list")?{
        let kind=material["kind"].as_str().ok_or("E_TYPE: physical scattering law")?;if !matches!(kind,"diffuse"|"conductor"|"dielectric"){return Err("E_UNSUPPORTED: declared physical scattering law".into());}
        let roughness=real(&material["roughness"])?;if !(0. ..=1.).contains(&roughness){return Err("E_TYPE: actual microfacet roughness".into());}
        let eta=spectrum(&material["refractiveIndex"],n,None,b)?;if eta.iter().any(|eta|*eta<=0.){return Err("E_TYPE: actual material refractive index".into());}
        let medium=if material["interiorMedium"].is_null(){None}else{Some(count(&material["interiorMedium"])?) };if medium.is_some_and(|id|id>=scene.media.len()){return Err("E_TYPE: material references an absent actual medium".into());}
        if kind=="dielectric"&&medium.map(|id|scene.media[id].eta.as_slice()!=eta.as_slice()).unwrap_or(true){return Err("E_INCONSISTENT: dielectric surface and volume optical indices differ".into());}
        scene.materials.push(Material{kind:kind.into(),reflectance:spectrum(&material["albedo"],n,Some(1.),b)?,eta,
            k:spectrum(&material["extinctionCoefficient"],n,None,b)?,emission:spectrum(&material["emissionRadiance"],n,None,b)?,roughness,
            two_sided:material["twoSidedEmission"].as_bool().ok_or("E_TYPE: actual emitter sidedness")?,medium});
    }
    for source in triangles{b.charge(1,c)?;let rows=source["vertices"].as_array().filter(|a|a.len()==3).ok_or("E_TYPE: triangle native vertices")?;let points=[vec3(&rows[0])?,vec3(&rows[1])?,vec3(&rows[2])?];let cross=points[1].sub(points[0]).cross(points[2].sub(points[0]));let area=cross.norm()*0.5;let normal=cross.unit()?;
        let material=count(&source["material"])?;if material>=scene.materials.len(){return Err("E_TYPE: triangle references an absent material".into());}let object=count(&source["object"])?;
        if scene.materials[material].emission.iter().any(|x|*x>0.){scene.emitters.push(scene.triangles.len());}scene.triangles.push(Triangle{points,normal,area,material,object});}
    for point in native["pointLights"].as_array().ok_or("E_TYPE: actual point light list")?{scene.points.push(Point{position:vec3(&point["position"])?,intensity:spectrum(&point["spectralIntensity"],n,None,b)?});}
    scene.root=scene.build((0..scene.triangles.len()).collect(),leaf,b,c)?;
    let camera=&inputs[program["cameraInput"].as_str().ok_or("E_TYPE: actual camera role")?];let mut initial_media=Vec::new();for entry in camera["containingMedia"].as_array().ok_or("E_TYPE: explicit camera medium nesting")?{let medium=count(&entry["medium"])?;if medium>=scene.media.len(){return Err("E_TYPE: camera medium is absent".into());}initial_media.push((count(&entry["object"])?,medium));}
    let seed=inputs["seed"].as_array().filter(|a|a.len()==32).ok_or("E_TYPE: recorded native 32-byte transport seed")?;let mut seed_bytes=[0u8;32];for(index,value)in seed.iter().enumerate(){seed_bytes[index]=u8::try_from(value.as_u64().ok_or("E_TYPE: transport seed octet")?)?;}
    let pixels=width.checked_mul(height).ok_or("E_LIMIT: transport output extent")?;reserve(b,pixels,6*64+64)?;let mut average=vec![0.;pixels*3];let mut variance=vec![0.;pixels*3];let mut incomplete=0u64;let mut paths=0u64;let mut bounces=0u64;
    for y in 0..height{for x in 0..width{let pixel=y*width+x;let mut h=Sha256::new();h.update(seed_bytes);h.update((pixel as u64).to_le_bytes());let mut rng=Rng{seed:h.finalize().into(),counter:0};
        for sample in 0..samples{b.charge(1,c)?;let wavelength=(rng.next(b,c)?*n as f64)as usize;let ray=camera_ray(camera,x,y,width,height,&mut rng,b,c)?;let result=trace(&scene,ray,wavelength,&initial_media,maximum_bounces,roulette,epsilon,&mut rng,b,c)?;paths+=1;bounces+=result.bounces as u64;if !result.terminated{incomplete+=1;}
            for channel in 0..3{let value=result.radiance*response[wavelength].0[channel]*quadrature[wavelength]*n as f64;if !value.is_finite(){return Err("E_NUMERIC: actual sensor radiance overflow".into());}
                let index=channel*pixels+pixel;let delta=value-average[index];average[index]+=delta/(sample+1)as f64;variance[index]+=delta*(value-average[index]);}
        }
    }}
    for value in &mut variance{*value/=(samples-1)as f64*samples as f64;}
    Ok(json!({"radiance":{"shape":[1,3,height,width],"values":average},"varianceOfMean":{"shape":[1,3,height,width],"values":variance},
        "clock":{"samplesPerPixel":samples,"seed":seed},"transport":{"paths":paths,"bounces":bounces,"depthLimitedPaths":incomplete,
            "complete":incomplete==0,"estimator":"hero-wavelength-path-transport-with-multiple-importance-sampling","finiteDepthBiasPresent":incomplete!=0,
            "spectralQuadrature":{"wavelengthsNm":wavelengths,"weightsNm":quadrature},"materialUnits":"native-spectral-per-nm","geometry":"actual-triangles",
            "nativeRepresentationRetained":true,"empiricalAcceptance":"pending"}}))
}
