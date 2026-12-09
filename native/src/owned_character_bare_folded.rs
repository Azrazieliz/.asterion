//! Compare displaced, independently triangulated original 3D folded charts
//! without a height-field projection, deformation, meshing, or vertex weld.
//! A certified result selects one unchanged source as an equivalent bounded
//! working representation, with all original alternatives retained.
use super::{count,observe,near_support,partial_support,BareRays,ExactPatch,FitCheck,Interval,Mesh,Pair,Point,RegionMap,Settings};
use crate::{native_geometry::RationalVertex,owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

type Triangle=[Point;3];
const TARGET_GRID:u32=1<<24;

fn project_weights(p:Point,t:Triangle)->Vec<[f64;3]>{
    let sub=|a:Point,b:Point|std::array::from_fn(|i|a[i]-b[i]);
    let dot=|a:Point,b:Point|a.into_iter().zip(b).map(|(s,t)|s*t).sum::<f64>();
    let quantize=|weights:[f64;3]|{
        let scale=f64::from(TARGET_GRID);
        let a=(weights[0].clamp(0.,1.)*scale).floor() as u32;
        let z=((weights[1].clamp(0.,1.)*scale).floor() as u32).min(TARGET_GRID-a);
        [a,z,TARGET_GRID-a-z].map(|v|f64::from(v)/scale)
    };
    let mut proposals=Vec::with_capacity(4);
    let u=sub(t[1],t[0]);let v=sub(t[2],t[0]);let r=sub(p,t[0]);
    let (a,z,w)=(dot(u,u),dot(u,v),dot(v,v));let denominator=a*w-z*z;
    if denominator.is_finite()&&denominator>0.{
        let (x,y)=(dot(r,u),dot(r,v));let j=(w*x-z*y)/denominator;let k=(a*y-z*x)/denominator;
        if j.is_finite()&&k.is_finite()&&j>=0.&&k>=0.&&j+k<=1.{proposals.push(quantize([1.-j-k,j,k]));}
    }
    for i in 0..3{
        let j=(i+1)%3;let edge=sub(t[j],t[i]);let length=dot(edge,edge);
        if length>0.&&length.is_finite(){
            let q=(dot(sub(p,t[i]),edge)/length).clamp(0.,1.);
            if q.is_finite(){let mut w=[0.;3];w[i]=1.-q;w[j]=q;proposals.push(quantize(w));}
        }
    }
    proposals
}

fn normal(t:Triangle)->[Interval;3]{
    let vertices=t.map(|p|p.map(Interval::exact));
    let a:[Interval;3]=std::array::from_fn(|i|vertices[1][i].sub(vertices[0][i]));
    let z:[Interval;3]=std::array::from_fn(|i|vertices[2][i].sub(vertices[0][i]));
    std::array::from_fn(|i|a[(i+1)%3].mul(z[(i+2)%3]).sub(a[(i+2)%3].mul(z[(i+1)%3])))
}
fn similarly_oriented(a:[Interval;3],z:[Interval;3])->bool{
    let dot=(0..3).fold(Interval::exact(0.),|sum,k|sum.add(a[k].mul(z[k])));
    let l1=|n:[Interval;3]|n.into_iter().fold(Interval::exact(0.),
        |sum,v|sum.add(Interval::exact(v.lo.abs().max(v.hi.abs()))));
    // An acute, definitely nonorthogonal orientation is required;
    // an anti-parallel return across a narrow fold cannot substitute.
    dot.finite()&&dot.lo>l1(a).mul(l1(z)).mul(Interval::exact(0.125)).hi
}
fn bbox(t:Triangle)->[[f64;2];3]{
    std::array::from_fn(|i|[t.iter().map(|p|p[i]).fold(f64::INFINITY,f64::min),
        t.iter().map(|p|p[i]).fold(f64::NEG_INFINITY,f64::max)])
}
fn topology(mesh:&Mesh,triangles:&[[usize;3]],b:&mut Budget,c:&AtomicBool)->Result<Option<(i64,usize)>>{
    if partial_support::shell(triangles,mesh.vertices.len(),b,c)?.is_none(){return Ok(None);}
    b.reserve(u64::try_from(triangles.len())?.checked_mul(448).ok_or("E_LIMIT: exact folded original topology census")?)?;
    let mut edges=BTreeMap::new();let mut boundary=BTreeMap::new();let mut visited=BTreeSet::new();
    for row in triangles{for i in 0..3{
        b.charge(48,c)?;
        let from=row[i];let to=row[(i+1)%3];
        edges.entry([from.min(to),from.max(to)]).and_modify(|(_,_,n)|*n+=1).or_insert((from,to,1usize));
    }}
    for &(a,z,n) in edges.values(){if n==1{boundary.insert(a,z);}}
    let mut loops=0;
    for &a in boundary.keys(){
        if visited.contains(&a){continue;}
        loops+=1;let mut p=a;
        loop{
            b.charge(48,c)?;
            if !visited.insert(p){if p!=a{return Ok(None);}break;}
            let Some(&next)=boundary.get(&p)else{return Ok(None);};p=next;
        }
    }
    Ok(Some((i64::try_from(mesh.vertices.len())?-i64::try_from(edges.len())?+i64::try_from(triangles.len())?,loops)))
}

fn cover(
    original:Triangle,opposite:&[(Triangle,[[f64;2];3],[Interval;3])],radius:f64,
    grid:u32,maximum_depth:usize,remaining:&mut usize,b:&mut Budget,c:&AtomicBool,
)->Result<Option<Vec<Value>>>{
    b.with_live_scope(|b|->Result<Option<Vec<Value>>>{
        let outward=normal(original);
        let mut active=vec![([[grid,0,0],[0,grid,0],[0,0,grid]],0usize)];
        let mut certified=Vec::new();
        while let Some((cell,depth))=active.pop(){
            if *remaining==0{return Ok(None);}
            *remaining-=1;b.charge(64,c)?;
            let true_points=cell.map(|p|RationalVertex::from_binary64_barycentric(original,
                p.map(|q|f64::from(q)/f64::from(grid)),b,c)).into_iter().collect::<Result<Vec<_>>>()?;
            let approximations=true_points.iter().map(|p|p.presentation(b,c).map(|v|v.0)).collect::<Result<Vec<_>>>()?;
            let approx=[approximations[0],approximations[1],approximations[2]];
            let envelope=bbox(approx);
            let mut hit=None;
            for (face,(target,bounds,direction)) in opposite.iter().enumerate(){
                b.charge(48,c)?;
                if (0..3).any(|i|Interval::exact(envelope[i][0]).sub(Interval::exact(radius*2.)).lo>bounds[i][1]||
                    Interval::exact(envelope[i][1]).add(Interval::exact(radius*2.)).hi<bounds[i][0])||
                    !similarly_oriented(outward,*direction){continue;}
                let mut witnesses=Vec::new();
                for (corner,p) in approx.into_iter().enumerate(){
                    let mut found=None;
                    for candidate in project_weights(p,*target){
                        let material=RationalVertex::from_binary64_barycentric(*target,candidate,b,c)?;
                        if material.within_coordinate_error(&true_points[corner],radius,b,c)?{found=Some(candidate);break;}
                    }
                    let Some(found)=found else{break;};witnesses.push(found);
                }
                if witnesses.len()==3{hit=Some((face,witnesses));break;}
            }
            if let Some((face,witnesses))=hit{
                b.reserve(1152)?;
                certified.push(json!({"sourceCellBarycentricNumerators":cell,"targetFace":face,"targetCornerWeights":witnesses}));
            }else{
                if depth>=maximum_depth{return Ok(None);}
                let [a,z,q]=cell;
                let mid=|a:[u32;3],z:[u32;3]|std::array::from_fn(|i|(a[i]+z[i])/2);
                let [az,zq,qa]=[mid(a,z),mid(z,q),mid(q,a)];
                b.reserve(4*96)?;
                active.extend([([a,az,qa],depth+1),([az,z,zq],depth+1),([qa,zq,q],depth+1),([az,zq,qa],depth+1)]);
            }
        }
        Ok(Some(certified))
    }).and_then(|value|{
        if let Some(ref value)=value{
            for row in value{
                b.reserve(crate::native_program::value_bytes(row,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            }
        }
        Ok(value)
    })
}

pub(super) fn retain(
    proofs:&[ExactPatch<'_>],originals:&[&Value],fit:&[usize],pairs:&[Pair<'_>],clouds:&[BareRays],mapping:&RegionMap,s:&Settings,
    half_tolerance:f64,maximum_depth:usize,maximum_cells:usize,near:f64,band:usize,b:&mut Budget,c:&AtomicBool,
)->Result<Option<Value>>{
    let answer=b.with_live_scope(|b|->Result<Option<Value>>{
        if proofs.len()<2||proofs.len()!=originals.len()||proofs.len()!=fit.len(){return Ok(None);}
        let original=&proofs[0];
        let mut meshes=Vec::new();let mut surfaces=Vec::new();let mut incidences=Vec::new();
        let mut expected_topology=None;
        for ((proof,raw),&ordinal) in proofs.iter().zip(originals).zip(fit){
            if proof.region!=original.region||proof.region_seed!=original.region_seed||proof.frame!=original.frame||
                pairs[ordinal].heldout||pairs[ordinal].root!=proof.root{ return Ok(None);}
            let Some(mesh)=near_support::mesh(proof,raw,&pairs[ordinal],&clouds[ordinal],mapping,s,b,c)?else{return Ok(None);};
            b.reserve(u64::try_from(mesh.faces.len())?.checked_mul(384).ok_or("E_LIMIT: multiview native orientable folded surfaces")?)?;
            let incidence=mesh.faces.iter().map(|face|face.vertices).collect::<Vec<_>>();
            let Some(signature)=topology(&mesh,&incidence,b,c)?else{return Ok(None);};
            if expected_topology.is_some_and(|previous|previous!=signature){return Ok(None);}
            expected_topology=Some(signature);
            surfaces.push(incidence.iter().map(|face|{
                let points=face.map(|v|mesh.vertices[v].xyz);
                (points,bbox(points),normal(points))
            }).collect::<Vec<_>>());
            incidences.push(incidence);meshes.push(mesh);
        }
        let mut evidence=Vec::new();let mut remaining=maximum_cells;
        let carrier=1u32<<maximum_depth;
        // Every source pair must agree in both directions. No transitive
        // chain may hide a thin opposing fold when combining >2 originals.
        let uncertainty=meshes.iter().map(|mesh|mesh.vertices.iter().map(|p|p.uncertainty).fold(0f64,f64::max)).collect::<Vec<_>>();
        for a in 0..meshes.len(){for z in a+1..meshes.len(){
            let effective=Interval::exact(half_tolerance).sub(Interval::exact(uncertainty[a])).sub(Interval::exact(uncertainty[z]));
            if !effective.finite()||effective.lo<=0.{return Ok(None);}
            for (from,to) in [(a,z),(z,a)]{
                let mut continuous=Vec::new();
                for (face,(triangle,_,_)) in surfaces[from].iter().enumerate(){
                    b.charge(32,c)?;
                    let Some(support)=cover(*triangle,&surfaces[to],effective.lo,carrier,maximum_depth,&mut remaining,b,c)?
                        else{return Ok(None);};
                    b.reserve(192)?;continuous.push(json!({"sourceFace":face,"partition":support}));
                }
                b.reserve(u64::try_from(meshes[from].faces.len())?.checked_mul(128).ok_or("E_LIMIT: original folded first-hit coverage")?)?;
                let mut counts=(0..meshes[from].faces.len()).map(|_|FitCheck::default()).collect::<Vec<_>>();
                let receipt=observe(&meshes[from],&incidences[from],&pairs[fit[to]],&clouds[fit[to]],mapping,
                    &mut counts,s,near,band,true,b,c)?;
                if count(&receipt["supportedFaces"])?!=meshes[from].faces.len()||receipt["contradictedFaces"]!=0{return Ok(None);}
                for (i,pair) in pairs.iter().enumerate().filter(|(_,pair)|pair.heldout){
                    let _=observe(&meshes[from],&incidences[from],pair,&clouds[i],mapping,&mut counts,s,near,band,false,b,c)?;
                }
                if counts.iter().any(|v|v.contradicted||v.heldout_pairs<s.min_check_pairs){return Ok(None);}
                b.reserve(1024)?;
                evidence.push(json!({"sourceFitOrdinal":from,"targetFitOrdinal":to,"continuousOrientedSurfaceCells":continuous,
                    "reciprocalOriginalFitDepth":receipt,"independentHeldoutReobservedEveryFace":true,
                    "maximumSourceMeasurementUncertaintyMetres":uncertainty[from],
                    "maximumTargetMeasurementUncertaintyMetres":uncertainty[to],
                    "remainingDirectedCoordinateAllowanceMetres":effective.lo}));
            }
        }}
        let size=crate::native_program::value_bytes(originals[0],b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(size.checked_add(8192).ok_or("E_LIMIT: unchanged native folded representative and original proof")?)?;
        let mut out=originals[0].clone();
        out["checkedSurfaceFusion"]=json!({"schema":"asterion.character-checked-nonprojective-surface-agreement/1",
            "originalFits":proofs.iter().map(|p|json!({"pair":p.root,"originalSha256":p.media})).collect::<Vec<_>>(),
            "originalRepresentativeGeometryUnchanged":true,"completeOrientedBothDirections":true,
            "coobservedFitBankConnected":true,"dyadicSourceCellDenominator":carrier,"coordinateToleranceMetres":half_tolerance,
            "actualCellWork":maximum_cells-remaining,"compatibleOpenSurfaceTopology":expected_topology,
            "actualReciprocalContinuousAndOriginalDepthWitnesses":evidence,
            "unobservedFilled":false,"heldoutUsedForProposals":false,"canonicalMutation":false});
        Ok(Some(out))
    })?;
    if let Some(ref proof)=answer{b.reserve(crate::native_program::value_bytes(proof,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;}
    Ok(answer)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn orthogonal_fold_is_certifiable_without_selecting_a_world_projection_or_welding(){
        let a=[0.,0.,1.];let z=[1.,0.,1.];
        let left=[0.,1.,1.];let right=[0.,0.,2.];
        // Two mutually orthogonal faces have no positive-area shared
        // Cartesian chart. The independently retessellated half cannot be
        // recovered by a same-count near-vertex path either.
        let source=[[a,z,left],[z,a,right]];
        let midpoint=|a:Point,z:Point|std::array::from_fn(|i|(a[i]+z[i])*0.5);
        let target=source.into_iter().flat_map(|[a,z,q]|{
            let [az,zq,qa]=[midpoint(a,z),midpoint(z,q),midpoint(q,a)];
            [[a,az,qa],[az,z,zq],[qa,zq,q],[az,zq,qa]]
        }).collect::<Vec<_>>();
        let bank=|rows:&[Triangle]|rows.iter().map(|&tri|(tri,bbox(tri),normal(tri))).collect::<Vec<_>>();
        let (native,other)=(bank(&source),bank(&target));
        let mut b=Budget::new(1<<32,1<<30);let c=AtomicBool::new(false);let mut cells=128;
        for tri in source{let receipt=cover(tri,&other,0.0001,16,4,&mut cells,&mut b,&c).unwrap().unwrap();
            assert!(receipt.len()>1);}
        for tri in target{let receipt=cover(tri,&native,0.0001,16,4,&mut cells,&mut b,&c).unwrap().unwrap();
            assert_eq!(receipt.len(),1);}
        let flipped=bank(&[[z,a,left],[a,z,right]]);
        assert!(cover(source[0],&flipped,0.0001,4,2,&mut cells,&mut b,&c).unwrap().is_none());
    }
}
