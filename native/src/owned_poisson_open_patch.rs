//! Reconstruct an explicit open depth sheet without a closed isosurface or
//! hidden back face. Connectivity comes from the actual source raster, and
//! first-hit, free-space and mesh checks run on the resulting world surface.
use super::*;
use crate::native_geometry::{Bvh,Interval,Ray as GeometricRay};

fn camera_center(source:&Value,p:&Policy)->Result<Point>{
    let rows=array(&source["value"]["projection"])?;
    if rows.len()!=3{return Err("E_CAMERA: actual depth projection rows".into());}
    let matrix=[vector::<4>(&rows[0])?,vector::<4>(&rows[1])?,vector::<4>(&rows[2])?];
    let inv=inverse(matrix.map(|r|[r[0],r[1],r[2]]),p)?;
    Ok(scale(mul(inv,matrix.map(|r|r[3])),-1.))
}
fn edge(a:usize,z:usize)->[usize;2]{if a<z{[a,z]}else{[z,a]}}

pub(super) fn surface(evidence:&Evidence,sources:&Value,domain:Domain,original:&Value,request:&Value,
    role:&str,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let primary=count(&request["topologySource"])?;
    let maximum_edge=positive(&request["maximumPatchEdgeMetres"])?;
    let max_sigma=positive(&request["maximumHeldoutRayErrorSigma"])?;
    if count(&request["boundaryLoops"])?==0{return Err("E_TYPE: open depth reconstruction requires an admitted boundary".into());}
    let selected=evidence.reports.iter().find(|r|r["source"].as_u64()==Some(primary as u64)&&r["partition"]=="fit")
        .ok_or("E_EVIDENCE: exact primary fitting view for a native open depth patch")?;
    let width=count(&selected["width"])?;let height=count(&selected["height"])?;
    let sources=array(sources)?;
    let mut holding=BTreeMap::new();
    for report in evidence.reports.iter().filter(|v|v["partition"]=="heldout"){
        b.charge(128,c)?;
        let index=count(&report["source"])?;
        if report["state"]!="source-asserted-measured"{
            return Err("E_EVIDENCE: inferred depth is not independent measured open-surface support".into());
        }
        let source=sources.get(index).ok_or("E_EVIDENCE: actual independent patch capture")?;
        holding.insert(index,camera_center(source,p)?);
    }
    if holding.is_empty(){return Err("E_EVIDENCE: an independent calibrated open-surface view is required".into());}
    let by_pixel=evidence.samples.iter().filter(|v|v.source==primary&&!v.heldout).map(|s|(s.pixel,s)).collect::<BTreeMap<_,_>>();
    let mut mapped=BTreeMap::<usize,usize>::new();
    let mut vertices=Vec::<Point>::new();let mut fit_pixels=Vec::new();let mut normals=Vec::<Point>::new();
    let mut faces=Vec::<[usize;3]>::new();
    let mut counter=0usize;
    for y in 0..height.saturating_sub(1){for x in 0..width.saturating_sub(1){
        b.charge(56,c)?;
        let a=y.checked_mul(width).and_then(|v|v.checked_add(x)).ok_or("E_LIMIT: open depth cell incidence")?;
        let ids=[a,a+1,a+width+1,a+width];
        let [Some(a),Some(z),Some(u),Some(v)]=ids.map(|i|by_pixel.get(&i).copied())else{continue;};
        let samples=[a,z,u,v];
        let mut world=[[0.;3];4];
        for i in 0..4{
            let original=domain.world(samples[i].point)?;
            world[i]=original.map(|value|f64::from(value as f32));
            let displacement=norm(sub(original,world[i]));
            if !displacement.is_finite()||displacement>samples[i].sigma*domain.size{
                return Err("E_RANGE: conventional precision exceeds actual measured open patch uncertainty".into());
            }
        }
        let score=|pair:[[usize;3];2]| -> Option<f64>{
            let mut max=0f64;
            for face in pair{
                let [a,z,u]=face.map(|i|world[i]);
                let cross=cross(sub(z,a),sub(u,a));let length=norm(cross);
                if !length.is_finite()||length<=p.min_area*domain.size*domain.size{return None;}
                let normal=scale(cross,1./length);let reference=dot(normal,samples[face[0]].normal);
                if (0..3).any(|k|dot(normal,samples[face[k]].normal)*reference.signum()<p.min_normal){return None;}
                for e in [[a,z],[z,u],[u,a]]{let length=norm(sub(e[0],e[1]));
                    if !length.is_finite()||length>maximum_edge{return None;}max=max.max(length);}
            }
            Some(max)
        };
        let alternatives=[[[0,1,2],[0,2,3]],[[0,1,3],[1,2,3]]];
        let scores=alternatives.map(score);
        let selected=match scores{
            [Some(a),Some(z)]=>if a<=z{alternatives[0]}else{alternatives[1]},
            [Some(_),None]=>alternatives[0],[None,Some(_)]=>alternatives[1],[None,None]=>continue,
        };
        for face in selected{
            b.charge(64,c)?;
            if faces.len()>=p.faces{return Err("E_LIMIT: complete explicit open patch triangle extent".into());}
            let [a,z,u]=face.map(|i|world[i]);
            let normal=cross(sub(z,a),sub(u,a));
            let mut face=face;
            if dot(normal,samples[face[0]].normal)<0.{face.swap(1,2);}
            let mut actual=[0;3];
            for (slot,i) in face.into_iter().enumerate(){
                let pix=ids[i];
                let index=if let Some(value)=mapped.get(&pix){*value}else{
                    let index=vertices.len();
                    if index>=p.vertices{return Err("E_LIMIT: complete explicit open patch vertex extent".into());}
                    mapped.insert(pix,index);vertices.push(world[i]);fit_pixels.push(pix);normals.push([0.;3]);index
                };
                actual[slot]=index;
            }
            let oriented=cross(sub(vertices[actual[1]],vertices[actual[0]]),sub(vertices[actual[2]],vertices[actual[0]]));
            for i in actual{normals[i]=add(normals[i],oriented);}
            faces.push(actual);
        }
        counter+=1;
    }}
    if faces.is_empty(){return Err("E_UNACCEPTED: actual fitting depth contains no supported open patch cells".into());}
    let mut edges=BTreeMap::<[usize;2],(usize,Option<(usize,usize)>)>::new();
    for face in &faces{for k in 0..3{
        b.charge(8,c)?;
        let a=face[k];let z=face[(k+1)%3];let entry=edges.entry(edge(a,z)).or_insert((0,None));
        if entry.0>=2||entry.1==Some((a,z)){return Err("E_TOPOLOGY: actual open patch has incoherent shared edge incidence".into());}
        entry.0+=1;entry.1=Some((a,z));
    }}
    let boundary_edges=edges.values().filter(|(count,_)|*count==1).count();
    if boundary_edges==0{return Err("E_TOPOLOGY: independent open depth patch may not manufacture a closed surface".into());}
    for normal in &mut normals{
        b.charge(8,c)?;let length=norm(*normal);
        if !length.is_finite()||length==0.{return Err("E_TOPOLOGY: open patch shading orientation is unresolved".into());}
        *normal=scale(*normal,1./length);
    }
    let bvh=Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|v|vertices[v])),b,c)?;
    let verdict=(||->Result<_>{
        let (pairs,hits)=bvh.surface_intersections(&faces,p.pairs,1,b,c)?;
        if !hits.is_empty(){return Err("E_UNACCEPTED: actual open depth triangles self-intersect".into());}
        let mut checks=vec![0usize;faces.len()];let mut no_coverage=0usize;let mut max_error=0f64;
        for sample in evidence.samples.iter().filter(|s|s.heldout){
            b.charge(128,c)?;
            let origin=*holding.get(&sample.source).ok_or("E_EVIDENCE: actual independent open surface viewing ray")?;
            let direction=sub(domain.world(sample.point)?,origin);let length=norm(direction);
            let sigma=sample.sigma*domain.size/length;
            if !sigma.is_finite()||sigma<=0.{return Err("E_EVIDENCE: actual independent ray uncertainty".into());}
            let Some(hit)=bvh.closest(GeometricRay{origin,direction},Interval::open(0.,f64::INFINITY),&[],b,c)?else{no_coverage+=1;continue;};
            let as_sigma=|t:f64|->Result<f64>{finite((t-1.).abs()/sigma)};
            let error=as_sigma(hit.parameter_bounds[0])?.max(as_sigma(hit.parameter_bounds[1])?);
            if error>max_sigma{return Err("E_UNACCEPTED: independently reopened open-surface first hit violates its depth uncertainty".into());}
            let [a,z,u]=faces[hit.index].map(|i|vertices[i]);let normal=cross(sub(z,a),sub(u,a));
            let aligned=dot(normal,sample.normal).abs()/norm(normal);
            if !aligned.is_finite()||aligned<p.min_normal{
                return Err("E_UNACCEPTED: actual first-hit tangent plane disagrees with independent normal observation".into());
            }
            max_error=max_error.max(error);
            checks[hit.index]=checks[hit.index].checked_add(1).ok_or("E_LIMIT: actual open surface support count")?;
        }
        if checks.iter().any(|v|*v==0){
            return Err("E_UNACCEPTED: not every explicit open triangle is independently visible and verified".into());
        }
        for ray in &evidence.rays{
            b.charge(64,c)?;
            let origin=domain.world(ray.origin)?;let end=domain.world(ray.end)?;
            let direction=sub(end,origin);
            if direction.iter().all(|v|*v==0.){return Err("E_EVIDENCE: open-surface free-space ray has no extent".into());}
            if bvh.closest(GeometricRay{origin,direction},Interval::closed(0.,1.),&[],b,c)?.is_some(){
                return Err("E_UNACCEPTED: actual open surface intrudes into measured free space".into());
            }
        }
        Ok((pairs,checks,no_coverage,max_error))
    })();
    let held=bvh.resident_bytes();drop(bvh);b.release(held);
    let(pairs,checks,no_coverage,max_error)=verdict?;
    let uv=fit_pixels.iter().map(|pixel|[(*pixel%width)as f64/(width-1)as f64,(*pixel/width)as f64/(height-1)as f64]).collect::<Vec<_>>();
    let component=json!({"id":original["id"],"vertices":vertices,"triangles":faces,"normals":normals,"uv":uv,
        "material":original["material"],"weights":[],"joint_indices":[],"faceLabels":vec![role;checks.len()],
        "reconstructionEvidence":{"schema":"asterion.open-depth-sheet-kept-observations/1","fittingView":primary,
            "fitPixels":fit_pixels,"heldoutHitsPerFace":checks,"maximumHeldoutRaySigma":max_error,
            "faceIndexSpace":"original world patch; subsequent sourceFaces preserve lineage",
            "canonicalFact":false,"unobservedRegionAuthority":"not constructed by this open depth operation"}});
    Ok(json!({"component":component,"report":{"kind":"registered-open-depth-patch","supportedCells":counter,"boundaryEdges":boundary_edges,
        "actualSelfIntersectionPairChecks":pairs,"outsideHoldoutRays":no_coverage,
        "eachTriangleIndependentlyObserved":true,"freeSpaceRayChecks":evidence.rays.len(),
        "maximumHeldoutRayErrorSigma":max_error,"independentAcceptance":"pending"}}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_thin_native_surface_has_no_closed_back_and_requires_independent_first_hits(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<22);
        let sample=|point,pixel,source,heldout|Sample{point,pixel,source,heldout,normal:[0.,0.,-1.],area:0.01,sigma:0.01,weight:1.};
        let mut evidence=Evidence{samples:vec![
            sample([0.2,0.2,0.5],0,0,false),sample([0.4,0.2,0.5],1,0,false),
            sample([0.2,0.4,0.5],3,0,false),sample([0.4,0.4,0.5],4,0,false),
            sample([0.32,0.23,0.5],0,1,true),sample([0.23,0.32,0.5],1,1,true),
            sample([0.36,0.33,0.5],2,1,true),sample([0.26,0.37,0.5],3,1,true),
        ],rays:vec![Ray{origin:[0.,0.,0.],end:[0.24,0.23,0.44],source:1,pixel:2,heldout:true}],
            reports:vec![json!({"source":0,"partition":"fit","width":3,"height":3}),
                json!({"source":1,"partition":"heldout","width":3,"height":3,"state":"source-asserted-measured"})]};
        let sources=json!([{},{"value":{"projection":[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.]]}}]);
        let request=json!({"topologySource":0,"maximumPatchEdgeMetres":0.5,"maximumHeldoutRayErrorSigma":2.,"boundaryLoops":1});
        let p=Policy::read(&super::super::tests::policy()).unwrap();
        let domain=Domain{origin:[0.,0.,0.],size:1.};let prior=json!({"id":"cloth","material":null});
        let result=surface(&evidence,&sources,domain,&prior,&request,"fabric",&p,&mut b,&c).unwrap();
        assert_eq!(result["report"]["boundaryEdges"],4);
        assert_eq!(result["component"]["triangles"].as_array().unwrap().len(),2);
        assert_eq!(result["report"]["eachTriangleIndependentlyObserved"],true);
        evidence.samples[4].point[2]=0.58;
        assert!(surface(&evidence,&sources,domain,&prior,&request,"fabric",&p,&mut b,&c).is_err());
    }
}
