//! Learn an orientation-preserving change of proportions in the supplied
//! XYZ frame. Only corresponding vertices contribute. Never interpret a
//! perspective drawing as a metric shape, or infer missing surfaces.
use crate::{operative::Budget,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::collections::BTreeSet;

type Point=[f64;3];
struct Mesh{vertices:Vec<Point>,faces:Vec<Vec<usize>>}
fn mesh(row:&Value,b:&mut Budget<'_>)->Result<Mesh>{
    let text=row["text"].as_str().filter(|s|!s.is_empty()&&s.len()<=32768).ok_or("E_LIMIT: bounded UTF-8 OBJ")?;
    b.charge(text.len() as u64*256,0)?;
    if row["sha256"]!=format!("{:x}",Sha256::digest(text.as_bytes())){return Err("E_EVIDENCE: altered OBJ".into())}
    let mut vertices=Vec::new();let mut faces=Vec::new();
    for line in text.lines(){
        let mut words=line.split('#').next().unwrap_or_default().split_whitespace();
        match words.next(){
            Some("v")=>{
                let mut p=[0.;3];
                for x in &mut p{
                    *x=words.next().ok_or("E_SHAPE: XYZ position")?.parse::<f64>()?;
                    if !x.is_finite()||x.abs()>1e8{return Err("E_RANGE: OBJ coordinate".into())}
                }
                if words.next().is_some()||vertices.len()>=1024{return Err("E_LIMIT: up to 1024 XYZ positions".into())}
                vertices.push(p);
            }
            Some("f")=>{
                let mut face=Vec::new();
                for token in words{
                    let i=token.split('/').next().unwrap_or_default().parse::<usize>()?;
                    if i==0||i>vertices.len()||face.contains(&i)||face.len()>=16{
                        return Err("E_TOPOLOGY: positive, distinct OBJ vertex indices required".into())
                    }
                    face.push(i);
                }
                if face.len()<3{return Err("E_TOPOLOGY: incomplete face".into())}
                faces.push(face);
            }
            Some("vt"|"vn"|"o"|"g"|"s"|"usemtl"|"mtllib")|None=>{},
            _=>return Err("E_TYPE: unsupported OBJ record".into())
        }
    }
    let used=faces.iter().flatten().copied().collect::<BTreeSet<_>>();
    if vertices.len()<4||used.len()!=vertices.len(){return Err("E_INCOMPLETE: require a connected face at every position".into())}
    for c in 0..3{
        let mean=vertices.iter().map(|p|p[c]).sum::<f64>()/vertices.len() as f64;
        for v in &mut vertices{v[c]-=mean;}
    }
    Ok(Mesh{vertices,faces})
}
// A centered quadratic with linear tails has derivative bounded by
// four in standard-deviation units. Bound its coefficient against the
// linear term so coordinates remain strictly ordered on each axis.
fn basis(u:f64)->f64{
    if u.abs()<2.{u*u}else{4.*u.abs()-4.}
}
struct Pair{xx:Point,xy:Point,yy:Point,xq:Point,qq:Point,qy:Point}
impl Pair{
    fn curved(&self,k:usize,g:f64,q:f64)->f64{
        ((self.xx[k]*g*g+self.qq[k]*q*q+2.*self.xq[k]*g*q-2.*self.xy[k]*g-
            2.*self.qy[k]*q+self.yy[k])/self.yy[k]).max(0.)
    }
    fn fit(&self,k:usize)->Option<(f64,f64)>{
        let d=self.xx[k]*self.qq[k]-self.xq[k]*self.xq[k];
        if d<=self.xx[k]*self.xx[k]*1e-5{return None}
        let g=(self.xy[k]*self.qq[k]-self.qy[k]*self.xq[k])/d;
        let q=(self.qy[k]*self.xx[k]-self.xy[k]*self.xq[k])/d;
        ((0.25..=4.).contains(&g)&&q.abs()<=0.12*g).then_some((g,q))
    }
    fn residual(&self,gain:Point)->Point{
        std::array::from_fn(|c|((self.xx[c]*gain[c]*gain[c]-2.*self.xy[c]*gain[c]+self.yy[c])/self.yy[c]).max(0.))
    }
}
pub(crate) fn discover(raw:&Value,b:&mut Budget<'_>)->Result<(Value,Value)>{
    let rows=raw.as_array().filter(|v|(6..=12).contains(&v.len())&&v.len()%2==0)
        .ok_or("E_INCOMPLETE: need 3–6 ordered corresponding OBJ pairs")?;
    let mut seen=BTreeSet::new();let mut pairs=Vec::new();
    for pair in rows.chunks_exact(2){
        b.check()?;
        let a=mesh(&pair[0],b)?;let z=mesh(&pair[1],b)?;
        if a.faces!=z.faces||a.vertices.len()!=z.vertices.len(){return Err("E_TOPOLOGY: inconsistent paired vertex incidence".into())}
        let mut p=Pair{xx:[0.;3],xy:[0.;3],yy:[0.;3],xq:[0.;3],qq:[0.;3],qy:[0.;3]};
        for (x,y) in a.vertices.iter().zip(&z.vertices){
            for k in 0..3{p.xx[k]+=x[k]*x[k];p.xy[k]+=x[k]*y[k];p.yy[k]+=y[k]*y[k];}
        }
        if p.xx.iter().chain(&p.yy).any(|&v|v<=1e-12)||p.xy.iter().any(|&v|v<=0.){
            return Err("E_FRAME: aligned non-flat meshes with positive axis correspondence required".into())
        }
        // Reject equivalent observations even when names or comments differ.
        for vertices in [&a.vertices,&z.vertices]{
            let mut h=Sha256::new();
            for v in vertices.iter().flatten(){h.update(v.to_le_bytes());}
            if !seen.insert(h.finalize()){return Err("E_EVIDENCE: repeated centered geometry".into())}
        }
        let n=a.vertices.len()as f64;
        b.charge(a.vertices.len()as u64*256,0)?;
        for k in 0..3{
            let sigma=libm::sqrt(p.xx[k]/n);
            let mean=a.vertices.iter().map(|x|basis(x[k]/sigma)).sum::<f64>()/n;
            for (x,y) in a.vertices.iter().zip(&z.vertices){
                let q=sigma*(basis(x[k]/sigma)-mean);
                p.xq[k]+=x[k]*q;p.qq[k]+=q*q;p.qy[k]+=q*y[k];
            }
        }
        pairs.push(p);
    }
    let selection=pairs.pop().ok_or("E_INCOMPLETE: comparison mesh")?;
    let mut axis=[1.;3];
    for k in 0..3{
        let mut estimates=pairs.iter().map(|p|p.xy[k]/p.xx[k]).collect::<Vec<_>>();
        estimates.sort_by(f64::total_cmp);
        let s=0.5*(estimates[estimates.len()/2]+estimates[(estimates.len()-1)/2]);
        if (0.25..=4.).contains(&s)&&estimates.iter().all(|v|(v-1.)*(s-1.)>0.){
            axis[k]=s;
        }
    }
    let uniform=[(axis.iter().sum::<f64>())/3.;3];
    let variants=[[1.;3],uniform,axis];
    let errors=variants.map(|g|selection.residual(g));
    let total=|v:Point|v.iter().sum::<f64>();
    let mut best=0;
    for i in 1..3{
        if total(errors[i])+1e-10>=total(errors[best])||(0..3).any(|c|errors[i][c]>errors[0][c]+1e-10){continue}
        if pairs.iter().all(|p|total(p.residual(variants[i]))<total(p.residual(variants[0]))){best=i;}
    }
    let mut gain=variants[best];let mut bend=[0.;3];let mut final_error=errors[best];
    // Estimate a robust coefficient pair without the comparison mesh.
    // Require improvement on every training work and the untouched pair,
    // separately for each axis. A single dissenting pair leaves it linear.
    for k in 0..3{
        let Some(fits)=pairs.iter().map(|p|p.fit(k)).collect::<Option<Vec<_>>>()else{continue};
        let median=|mut v:Vec<f64>|{
            v.sort_by(f64::total_cmp);(v[v.len()/2]+v[(v.len()-1)/2])*0.5
        };
        let g=median(fits.iter().map(|v|v.0).collect());
        let q=median(fits.iter().map(|v|v.1).collect());
        if q.abs()>0.12*g||fits.iter().any(|v|v.1*q<=0.){continue}
        let supported=|p:&Pair|{
            let old=p.curved(k,gain[k],0.).min(p.curved(k,1.,0.));
            p.curved(k,g,q)+1e-9<0.92*old
        };
        if pairs.iter().all(supported)&&supported(&selection){
            gain[k]=g;bend[k]=q;final_error[k]=selection.curved(k,g,q);
        }
    }
    let curved=bend.iter().any(|v|*v!=0.);
    if best==0&&!curved{return Err("E_INCONCLUSIVE: no consistent 3D correction improved the comparison geometry".into())}
    let mut law=json!({"schema":"asterion.centered-proportions/1","scale":gain,"frame":"aligned-xyz"});
    if curved{
        law["schema"]=json!("asterion.centered-proportions/2");law["bend"]=json!(bend);
    }
    Ok((law,json!({"scale":gain,"bend":bend,"linearSelection":best,
        "relativeSquaredErrors":[errors[0],errors[1],errors[2],final_error],"selected":if curved{3}else{best},
        "pairCount":rows.len()/2,"unresolved":["anatomical correspondence","articulation limits","material response"]})))
}

// Apply one common transform to both rest vertices and joint centers.
// Downstream ownership, incidence, skin weights and inverse bind matrices
// are resolved by the original E03 controller in the transformed frame.
pub(crate) fn apply(mut proposal:Value,models:&Value,op:&Value,b:&mut Budget<'_>)->Result<Value>{
    if models.is_null(){return Ok(proposal)}
    let ops=models.as_array().filter(|r|r.len()<=3).ok_or("E_TYPE: surface Knowledge")?;
    let mut applied=false;
    for row in ops{
        let Some(law)=row.get("proportions")else{continue};
        let bend:Point=match law["schema"].as_str(){
            Some("asterion.centered-proportions/1") if law.get("bend").is_none()=>[0.;3],
            Some("asterion.centered-proportions/2")=>serde_json::from_value(law["bend"].clone())?,
            _=>return Err("E_TYPE: unknown surface deformation".into())
        };
        if applied||row["model"]["kind"]!="Affine"||law["frame"]!="aligned-xyz"{
            return Err("E_FRAME: incompatible surface procedure".into())
        }
        applied=true;
        let strength=row["strength"].as_f64().filter(|v|(0.0..=1.).contains(v)).ok_or("E_RANGE: proportion strength")?;
        let scales=law["scale"].as_array().filter(|v|v.len()==3).ok_or("E_SHAPE: XYZ factors")?;
        let mut factors=[1.;3];let mut center=[0.;3];
        for i in 0..3{
            let g=scales[i].as_f64().filter(|v|(0.25..=4.).contains(v)).ok_or("E_RANGE: positive bounded axis factor")?;
            if !bend[i].is_finite()||bend[i].abs()>0.12*g{return Err("E_RANGE: non-monotone rest deformation".into())}
            factors[i]+=strength*(g-1.);
        }
        // The acquired tensor is token-padded. Padding never contributes to
        // the pivot or deformation and retains its exact original values.
        let mut sigma=[0f64;3];let mut offset=[0f64;3];
        for (name,width,slot) in [("coordinates",3,"vertices"),("joint",16,"joints")]{
            let count=op[slot].as_u64().filter(|n|(2..=64).contains(n)).ok_or("E_SHAPE: active E03 rows")? as usize;
            let values=proposal[name]["values"].as_array_mut().filter(|a|a.len()%width==0)
                .and_then(|a|a.get_mut(..count*width)).ok_or("E_SHAPE: E03 rest positions")?;
            b.charge(values.len() as u64*192,0)?;
            if name=="coordinates"{
                for v in values.chunks_exact(width){
                    for i in 0..3{center[i]+=v[i].as_f64().ok_or("E_TYPE: vertex")?/(values.len()/width) as f64;}
                }
                for v in values.chunks_exact(width){
                    for i in 0..3{
                        sigma[i]+=(v[i].as_f64().ok_or("E_TYPE: vertex")?-center[i]).powi(2)/count as f64;
                    }
                }
                for i in 0..3{sigma[i]=libm::sqrt(sigma[i]);}
                for v in values.chunks_exact(width){
                    for i in 0..3{
                        if sigma[i]>1e-10{
                            let x=v[i].as_f64().ok_or("E_TYPE: vertex")?;
                            offset[i]+=basis((x-center[i])/sigma[i])/count as f64;
                        }
                    }
                }
            }
            for v in values.chunks_exact_mut(width){
                for i in 0..3{
                    let x=v[i].as_f64().ok_or("E_TYPE: rest position")?;
                    let q=if sigma[i]>1e-10{
                        sigma[i]*(basis((x-center[i])/sigma[i])-offset[i])
                    }else{0.};
                    let y=(center[i]+factors[i]*(x-center[i])+strength*bend[i]*q) as f32;
                    if !y.is_finite(){return Err("E_NUMERIC: deformed position".into())}
                    v[i]=json!(y);
                }
            }
        }
    }
    Ok(proposal)
}
