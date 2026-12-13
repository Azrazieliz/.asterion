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
struct Pair{xx:Point,xy:Point,yy:Point}
impl Pair{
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
        let mut p=Pair{xx:[0.;3],xy:[0.;3],yy:[0.;3]};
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
    if best==0{return Err("E_INCONCLUSIVE: no consistent 3D correction improved the comparison geometry".into())}
    let law=json!({"schema":"asterion.centered-proportions/1","scale":variants[best],"frame":"aligned-xyz"});
    Ok((law,json!({"scale":variants[best],"relativeSquaredErrors":errors,"selected":best,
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
        if applied||row["model"]["kind"]!="Affine"||law["schema"]!="asterion.centered-proportions/1"||law["frame"]!="aligned-xyz"{
            return Err("E_FRAME: incompatible surface procedure".into())
        }
        applied=true;
        let strength=row["strength"].as_f64().filter(|v|(0.0..=1.).contains(v)).ok_or("E_RANGE: proportion strength")?;
        let scales=law["scale"].as_array().filter(|v|v.len()==3).ok_or("E_SHAPE: XYZ factors")?;
        let mut factors=[1.;3];let mut center=[0.;3];
        for i in 0..3{
            let g=scales[i].as_f64().filter(|v|(0.25..=4.).contains(v)).ok_or("E_RANGE: positive bounded axis factor")?;
            factors[i]+=strength*(g-1.);
        }
        // The acquired tensor is token-padded. Padding never contributes to
        // the pivot or deformation and retains its exact original values.
        for (name,width,slot) in [("coordinates",3,"vertices"),("joint",16,"joints")]{
            let count=op[slot].as_u64().filter(|n|(2..=64).contains(n)).ok_or("E_SHAPE: active E03 rows")? as usize;
            let values=proposal[name]["values"].as_array_mut().filter(|a|a.len()%width==0)
                .and_then(|a|a.get_mut(..count*width)).ok_or("E_SHAPE: E03 rest positions")?;
            b.charge(values.len() as u64*64,0)?;
            if name=="coordinates"{
                for v in values.chunks_exact(width){
                    for i in 0..3{center[i]+=v[i].as_f64().ok_or("E_TYPE: vertex")?/(values.len()/width) as f64;}
                }
            }
            for v in values.chunks_exact_mut(width){
                for i in 0..3{
                    let x=v[i].as_f64().ok_or("E_TYPE: rest position")?;
                    let y=(center[i]+factors[i]*(x-center[i])) as f32;
                    if !y.is_finite(){return Err("E_NUMERIC: deformed position".into())}
                    v[i]=json!(y);
                }
            }
        }
    }
    Ok(proposal)
}
