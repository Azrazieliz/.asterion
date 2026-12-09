//! Reconstruct one connected observed local material sheet across nonmatching
//! calibrated rasters. Geometry, not nominal image pixel correspondence,
//! controls the common metric chart. Unobserved cells are never filled.
use super::{count,positive,size,extract,measured_bounds,observe,Backprojected,BareRays,ExactPatch,Face,FitCheck,
    Mesh,Pair,Point,RegionMap,Settings};
use crate::{native_geometry::{orientation_2d,Bvh,Interval as RayInterval,Ray},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,collections::BTreeMap,sync::atomic::AtomicBool};

pub(super) struct Limits{step:f64,overlap:f64,nodes:usize}
impl Limits {
    pub(super) fn read(scope:&Value)->Result<Option<Self>>{
        if scope.is_null(){return Ok(None);}
        if scope["schema"]!="asterion.character-depth-surface-fusion/1"{
            return Err("E_SCOPE: signed local metric Character surface fusion grant".into());
        }
        let out=Self{step:positive(&scope["gridSpacingMetres"])?,overlap:positive(&scope["maximumOverlapThicknessMetres"])?,
            nodes:size(&scope["maximumGridNodes"])?};
        if !(4..=262_144).contains(&out.nodes)||out.step>0.1||out.overlap>0.05{
            return Err("E_LIMIT: admitted local Character metric surface grid and overlap thickness".into());
        }
        Ok(Some(out))
    }
}
#[derive(Clone,Copy)]
struct Sample{point:Point,low:f64,high:f64,mask:u8,source:[Option<usize>;2],originals:[Option<Point>;2]}

fn metric_triangles(proof:&ExactPatch<'_>,b:&mut Budget,c:&AtomicBool)->Result<Vec<[Point;3]>>{
    b.reserve(u64::try_from(proof.oriented.len())?.checked_mul(96).ok_or("E_LIMIT: co-resident metric source layers")?)?;
    proof.oriented.iter().map(|tri|{
        b.charge(96,c)?;Ok(tri.map(|p|p.map(f64::from_bits)))
    }).collect()
}
fn direction(triangles:&[[Point;3]],b:&mut Budget,c:&AtomicBool)->Result<Option<(usize,bool)>>{
    let mut total=[0f64;3];
    for points in triangles{
        b.charge(64,c)?;
        let a:[f64;3]=std::array::from_fn(|i|points[1][i]-points[0][i]);
        let z:[f64;3]=std::array::from_fn(|i|points[2][i]-points[0][i]);
        for i in 0..3{total[i]+=a[(i+1)%3]*z[(i+2)%3]-a[(i+2)%3]*z[(i+1)%3];}
    }
    let i=(1..3).fold(0,|i,j|if total[i].abs()<total[j].abs(){j}else{i});
    Ok((total[i].is_finite()&&total[i]!=0.).then_some((i,total[i]>0.)))
}
type ChartEdge=[[f64;2];2];
/// Establish an injective projected simplicial support and retain every
/// actual boundary edge, including hole boundaries. This lets a bounded
/// enclosed-footprint proof reject a tiny gap even between sample rays.
fn projected_boundary(bank:&[[Point;3]],axis:usize,forward:bool,maximum:usize,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<ChartEdge>>>{
    let (u,v)=((axis+1)%3,(axis+2)%3);
    b.reserve(u64::try_from(bank.len())?.checked_mul(880).ok_or("E_LIMIT: exact projected source incidence")?)?;
    let mut ids=BTreeMap::new();let mut points=Vec::new();let mut edge_counts=BTreeMap::new();let mut faces=Vec::new();
    for triangle in bank{
        let p=triangle.map(|p|[p[u],p[v]]);
        if orientation_2d(p,b,c)?!=if forward{Ordering::Greater}else{Ordering::Less}{return Ok(None);}
        let mut indices=[0;3];
        for i in 0..3{
            let q=p[i];let key=q.map(|f|if f==0.{0}else{f.to_bits()});
            if let Some(&(index,world_depth))=ids.get(&key){
                if world_depth!=triangle[i][axis]{return Ok(None);}
                indices[i]=index;
            }else{
                indices[i]=points.len();points.push(q);ids.insert(key,(indices[i],triangle[i][axis]));
            }
        }
        for i in 0..3{
            let mut k=[indices[i],indices[(i+1)%3]];k.sort_unstable();
            let entry=edge_counts.entry(k).or_insert(0usize);*entry+=1;
            if *entry>2{return Ok(None);}
        }
        faces.push(indices);
    }
    let tree=Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|j|[points[j][0],points[j][1],0.])),b,c)?;
    let (_,issues)=tree.surface_intersections(&faces,maximum,1,b,c)?;
    let held=tree.resident_bytes();drop(tree);b.release(held);
    if !issues.is_empty(){return Ok(None);}
    Ok(Some(edge_counts.into_iter().filter_map(|(edge,n)|(n==1).then(||edge.map(|i|points[i]))).collect()))
}

fn covered_footprint(tri:[[f64;2];3],edge_bank:&[ChartEdge],b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let bounds=|i:usize|[tri.iter().map(|p|p[i]).fold(f64::INFINITY,f64::min),
        tri.iter().map(|p|p[i]).fold(f64::NEG_INFINITY,f64::max)];
    let [x,y]=[bounds(0),bounds(1)];
    for edge in edge_bank{
        b.charge(32,c)?;
        if edge[0][0].max(edge[1][0])<x[0]||edge[0][0].min(edge[1][0])>x[1]||
            edge[0][1].max(edge[1][1])<y[0]||edge[0][1].min(edge[1][1])>y[1]{continue;}
        // Separating-axis theorem for a segment and the convex triangle.
        // Exact signs are needed; a possible touch is not coverage proof.
        let mut separate=false;
        for i in 0..3{
            let a=tri[i];let z=tri[(i+1)%3];let interior=orientation_2d([a,z,tri[(i+2)%3]],b,c)?;
            if interior==Ordering::Equal{return Ok(false);}
            let side_a=orientation_2d([a,z,edge[0]],b,c)?;let side_z=orientation_2d([a,z,edge[1]],b,c)?;
            if side_a==side_z&&side_a==interior.reverse(){separate=true;break;}
        }
        if !separate{
            let signs=[orientation_2d([edge[0],edge[1],tri[0]],b,c)?,
                orientation_2d([edge[0],edge[1],tri[1]],b,c)?,
                orientation_2d([edge[0],edge[1],tri[2]],b,c)?];
            separate=signs[0]!=Ordering::Equal&&signs[1]==signs[0]&&signs[2]==signs[0];
        }
        if !separate{return Ok(false);}
    }
    Ok(true)
}
fn sample(ray:Ray,support:[&Bvh;2],axis:usize,limit:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<Sample>>{
    let mut hits=[None,None];
    for k in 0..2{
        let Some(hit)=support[k].closest(ray,RayInterval::open(0.,f64::INFINITY),&[],b,c)? else{continue;};
        if !hit.front_facing{return Ok(None);}
        // More than one physical sheet cannot enter this material chart.
        // An adjacent face co-owning the exact same edge is the same hit.
        if support[k].closest(ray,RayInterval::open(hit.parameter_bounds[1],f64::INFINITY),&[],b,c)?.is_some(){return Ok(None);}
        hits[k]=Some(hit);
    }
    let result=match hits{
        [None,None]=>None,
        [Some(a),Some(z)]=>{
            let low=a.position_bounds[axis][0].min(z.position_bounds[axis][0]);
            let high=a.position_bounds[axis][1].max(z.position_bounds[axis][1]);
            if high-low>limit{return Ok(None);}
            let mut point=ray.origin;
            point[axis]=low+(high-low)*0.5;
            Some(Sample{point,low,high,mask:3,source:[Some(a.index),Some(z.index)],originals:[Some(a.position),Some(z.position)]})
        }
        [Some(a),None]|[None,Some(a)]=>{
            let first=hits[0].is_some();
            let mut point=ray.origin;point[axis]=a.position[axis];
            Some(Sample{point,low:a.position_bounds[axis][0],high:a.position_bounds[axis][1],
                mask:if first{1}else{2},source:hits.map(|v|v.map(|hit|hit.index)),originals:hits.map(|v|v.map(|hit|hit.position))})
        }
    };
    Ok(result)
}

pub(super) fn fuse(first:&ExactPatch<'_>,second:&ExactPatch<'_>,originals:[&Value;2],fit:[usize;2],pairs:&[Pair<'_>],
    clouds:&[BareRays],regions:&RegionMap,s:&Settings,limits:&Limits,near:f64,band:usize,frame:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let answer=b.with_live_scope(|b|->Result<Option<Value>>{
        if first.frame!=second.frame||first.region!=second.region||first.region_seed!=second.region_seed||
            first.media==second.media||first.root==second.root||fit[0]==fit[1]||fit.iter().any(|&i|pairs[i].heldout){
            return Ok(None);
        }
        let first_bank=metric_triangles(first,b,c)?;let second_bank=metric_triangles(second,b,c)?;
        let Some((axis,forward))=direction(&first_bank,b,c)?else{return Ok(None);};
        if direction(&second_bank,b,c)?!=Some((axis,forward)){return Ok(None);}
        let Some(boundary_a)=projected_boundary(&first_bank,axis,forward,s.max_pairs,b,c)?else{return Ok(None);};
        let Some(boundary_z)=projected_boundary(&second_bank,axis,forward,s.max_pairs,b,c)?else{return Ok(None);};
        let tree_a=Bvh::build(first_bank.len(),8,|i|Ok(first_bank[i]),b,c)?;
        let tree_z=Bvh::build(second_bank.len(),8,|i|Ok(second_bank[i]),b,c)?;
        let (u,v)=((axis+1)%3,(axis+2)%3);
        let [a,z]=[measured_bounds(originals[0],b,c)?,measured_bounds(originals[1],b,c)?];
        let lo=[a[u].lo.min(z[u].lo),a[v].lo.min(z[v].lo)];
        let hi=[a[u].hi.max(z[u].hi),a[v].hi.max(z[v].hi)];
        // Subtract below / add above the entire outward original envelope.
        let start=if forward{a[axis].hi.max(z[axis].hi)+s.max_edge}else{a[axis].lo.min(z[axis].lo)-s.max_edge};
        let shape=std::array::from_fn::<_,2,_>(|i|libm::floor((hi[i]-lo[i])/limits.step));
        if !start.is_finite()||shape.iter().any(|&n|!n.is_finite()||n<1.||n>=limits.nodes as f64){return Ok(None);}
        let (width,height)=(shape[0] as usize+1,shape[1] as usize+1);
        let n=width.checked_mul(height).filter(|n|*n<=limits.nodes).ok_or("E_LIMIT: sparse captured Character chart grid")?;
        b.reserve(u64::try_from(n)?.checked_mul(256).ok_or("E_LIMIT: simultaneously live original lateral samples")?)?;
        let ray=|x:f64,y:f64|{
            let mut origin=[0.;3];let mut direction=[0.;3];
            origin[u]=lo[0]+x*limits.step;origin[v]=lo[1]+y*limits.step;origin[axis]=start;direction[axis]=if forward{-1.}else{1.};
            Ray{origin,direction}
        };
        let mut samples=Vec::new();samples.try_reserve_exact(n)?;
        for y in 0..height{for x in 0..width{
            b.charge(24,c)?;
            samples.push(sample(ray(x as f64,y as f64),[&tree_a,&tree_z],axis,limits.overlap,b,c)?);
        }}
        let mut mesh=Mesh{vertices:Vec::new(),faces:Vec::new()};let mut fitted=Vec::new();
        let mut remapped=vec![None;n];
        for y in 0..height-1{for x in 0..width-1{
            let cells=[y*width+x,y*width+x+1,(y+1)*width+x+1,(y+1)*width+x];
            for tri in [[0,1,2],[0,2,3]]{
                b.charge(64,c)?;
                let ids=tri.map(|k|cells[k]);
                let [Some(a),Some(z),Some(u)]=ids.map(|i|samples[i])else{continue;};
                // At least one actual sheet remains continuous under every
                // retained triangle; never bridge between disjoint returns.
                let mut mask=a.mask&z.mask&u.mask;
                if mask==0{continue;}
                let edge_ok=[(a,z),(z,u),(u,a)].iter().all(|(p,q)|{
                    let error=(p.high-p.low)+(q.high-q.low);
                    p.point.iter().zip(q.point).map(|(x,y)|(x-y).abs()).sum::<f64>()+error<=s.max_edge
                });
                if !edge_ok{continue;}
                let positions=ids.map(|i|[(i%width) as f64,(i/width) as f64]);
                let mut interior=true;
                for weights in [[1./3.,1./3.,1./3.],[0.6,0.2,0.2],[0.2,0.6,0.2],[0.2,0.2,0.6]]{
                    let coord=std::array::from_fn::<_,2,_>(|k|(0..3).map(|i|weights[i]*positions[i][k]).sum());
                    let Some(check)=sample(ray(coord[0],coord[1]),[&tree_a,&tree_z],axis,limits.overlap,b,c)?else{interior=false;break;};
                    mask&=check.mask;
                    let predicted=weights[0]*a.point[axis]+weights[1]*z.point[axis]+weights[2]*u.point[axis];
                    if mask==0||(predicted-check.low).abs().max((predicted-check.high).abs())>limits.overlap{interior=false;break;}
                }
                if !interior{continue;}
                let footprint=[a,z,u].map(|p|[p.point[(axis+1)%3],p.point[(axis+2)%3]]);
                for (i,boundary) in [&boundary_a,&boundary_z].into_iter().enumerate(){
                    if mask&(1<<i)!=0&&!covered_footprint(footprint,boundary,b,c)?{mask&=!(1<<i);}
                }
                if mask==0{continue;}
                if mesh.faces.len()==s.max_faces{return Err("E_LIMIT: actual connected Character surface faces".into());}
                let mut corners=[0;3];
                for (k,i) in ids.into_iter().enumerate(){
                    corners[k]=if let Some(index)=remapped[i]{index}else{
                        if mesh.vertices.len()==s.max_vertices{return Err("E_LIMIT: actual connected Character surface points".into());}
                        let source=samples[i].ok_or("E_INTEGRITY: actual fused original support")?;
                        b.reserve(144)?;let index=mesh.vertices.len();remapped[i]=Some(index);
                        mesh.vertices.push(Backprojected{xyz:source.point,uncertainty:source.high-source.low,pixel:i,depth:[source.low,source.high]});
                        index
                    };
                }
                if !forward{corners.swap(1,2);}
                b.reserve(256)?;
                fitted.push(mask);mesh.faces.push(Face{vertices:corners,region:first.region,complete_fit_cell_depth_bound:0.});
            }
        }}
        if mesh.faces.is_empty(){return Ok(None);}
        b.reserve(u64::try_from(mesh.faces.len())?.checked_mul(144).ok_or("E_LIMIT: concurrent fused and independent coverage")?)?;
        let incidence=mesh.faces.iter().map(|f|f.vertices).collect::<Vec<_>>();
        let mut counts=(0..mesh.faces.len()).map(|_|FitCheck::default()).collect::<Vec<_>>();
        let mut originals_observed=Vec::new();
        for (role,&i) in fit.iter().enumerate(){
            let mut observed=(0..mesh.faces.len()).map(|_|FitCheck::default()).collect::<Vec<_>>();
            originals_observed.push(observe(&mesh,&incidence,&pairs[i],&clouds[i],regions,&mut observed,s,near,band,false,b,c)?);
            for (j,observation) in observed.iter().enumerate(){
                b.charge(32,c)?;
                if fitted[j]&(1<<role)!=0{
                    counts[j].contradicted|=observation.fit_count<s.min_fit_pixels;
                    counts[j].fit_count=counts[j].fit_count.max(observation.fit_count);
                    counts[j].max_fit=counts[j].max_fit.max(observation.max_fit);
                }
                counts[j].contradicted|=observation.contradicted;
            }
        }
        let mut withheld=Vec::new();
        for (i,pair) in pairs.iter().enumerate().filter(|(_,pair)|pair.heldout){
            withheld.push(observe(&mesh,&incidence,pair,&clouds[i],regions,&mut counts,s,near,band,false,b,c)?);
        }
        let patches=extract(&mesh,&counts,s,frame,b,c)?;
        let Some(patches)=patches.as_array().filter(|rows|rows.len()==1)else{return Ok(None);};
        b.reserve(crate::native_program::value_bytes(&patches[0],b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        let mut patch=patches[0].clone();
        let mut shared=0usize;let mut extension=[0usize;2];
        for row in patch["actualFaceEvidence"].as_array_mut().ok_or("E_INTEGRITY: actual fused topology support")?{
            let mask=fitted[count(&row["sourceCandidateFace"])?];
            if mask==3{shared+=1;}else{extension[usize::from(mask==2)]+=1;}
            row["sourceSupportMask"]=json!(mask);
            row["completeFitCellAxialDisagreementBoundMetres"]=Value::Null;
        }
        if shared==0||extension==[0,0]{return Ok(None);}
        let geometry_values=patch["geometry"]["vertices"].as_array().map(Vec::len).unwrap_or(0)+
            patch["geometry"]["triangles"].as_array().map(Vec::len).unwrap_or(0);
        b.reserve(u64::try_from(geometry_values)?.checked_mul(96).ok_or("E_LIMIT: independently re-opened Character surface")?)?;
        let positions=patch["geometry"]["vertices"].as_array().ok_or("E_INTEGRITY: retained fusion positions")?
            .iter().map(super::super::super::tuple::<3>).collect::<Result<Vec<_>>>()?;
        let triangles=patch["geometry"]["triangles"].as_array().ok_or("E_INTEGRITY: retained fusion face incidence")?
            .iter().map(|row|Ok([count(&row[0])?,count(&row[1])?,count(&row[2])?])).collect::<Result<Vec<_>>>()?;
        let tree=Bvh::build(triangles.len(),8,|i|Ok(triangles[i].map(|j|positions[j])),b,c)?;
        let (tested,issues)=tree.surface_intersections(&triangles,s.max_pairs,1,b,c)?;
        if !issues.is_empty(){return Ok(None);}
        let mut point_authority=Vec::new();
        for row in patch["actualSourceVertexRays"].as_array().ok_or("E_INTEGRITY: actual retained support addresses")?{
            let ordinal=count(&row["pixelIndex"])?;
            let p=samples[ordinal].ok_or("E_INTEGRITY: original continuous material surface projection")?;
            b.reserve(512)?;
            point_authority.push(json!({"metricGridNode":ordinal,"sourceTriangleOrdinals":p.source,
                "originalSurfacePositionsMetres":p.originals,"sharedAxisEnvelopeMetres":[p.low,p.high]}));
        }
        patch.as_object_mut().ok_or("E_INTEGRITY: actual editable patch proof")?.remove("actualSourceVertexRays");
        patch["priorEquippedRegionSeedFace"]=json!(first.region_seed);patch["priorEquippedRegionKey"]=json!(first.region);
        if let Some(subregion)=originals[0].get("priorEquippedMeasuredSubregion"){patch["priorEquippedMeasuredSubregion"]=subregion.clone();}
        patch["sourceFitPair"]=json!(first.root);patch["sourceFitBareSha256"]=json!(first.media);
        patch["checkedSurfaceFusion"]=json!({"schema":"asterion.character-checked-metric-surface-fusion/1","originalFits":[
            {"pair":first.root,"originalSha256":first.media},{"pair":second.root,"originalSha256":second.media}],
            "metricChartAxis":axis,"gridSpacingMetres":limits.step,"maximumOverlapThicknessMetres":limits.overlap,
            "originalFitFirstHitChecks":originals_observed,"independentHeldoutFirstHitChecks":withheld,
            "overlapFaces":shared,"extensionFacesByFit":extension,"independentlyReopenedSurfacePairs":tested,
            "actualOriginalTrianglePointAuthority":point_authority,
            "observedSurfaceDerived":true,"unobservedFilled":false,"completeProjectedOriginalFootprints":true,"heldoutUsedForProposals":false,"identityAuthorityChanged":false});
        Ok(Some(patch))
    })?;
    if let Some(ref out)=answer{b.reserve(crate::native_program::value_bytes(out,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;}
    Ok(answer)
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::{exact_patch,BareRay};

    fn sheet(x:f64,z:f64,other_diagonal:bool,root:&str,hash:&str)->Value{
        let tris=if other_diagonal{[[0,3,1],[1,3,2]]}else{[[0,2,1],[0,3,2]]};
        json!({"geometry":{"vertices":[[x,0.2,z],[x+0.8,0.2,z],[x+0.8,1.,z],[x,1.,z]],
            "triangles":tris,"units":"m","frame":"body","closed":false},
            "sourceFitPair":root,"sourceFitBareSha256":hash.repeat(64),"priorEquippedRegionSeedFace":0,
            "actualSourceVertexRays":vec![json!({"worldCoordinateL1UncertaintyMetres":0.00005});4],
            "actualFaceEvidence":vec![json!({"fitRayComparisons":24,"independentHeldoutPairs":1});2]})
    }

    #[test]
    fn fused_originals_replace_nonmatching_overlap_without_filling_unobserved_areas(){
        let a=sheet(0.2,1.,false,"fit-a","a");let z=sheet(0.6,1.0003,true,"fit-z","b");
        let ids=[("fit-a","a"),("fit-z","b"),("check","c")];
        let records=ids.map(|(root,hash)|json!({"bare":{"nativeDepth":{"sha256":hash.repeat(64),"sourceRoot":root}}}));
        let pairs=std::array::from_fn::<_,3,_>(|i|Pair{root:ids[i].0,record:&records[i],width:80,height:80,
            matrix:[[40.,0.,0.,0.],[0.,40.,0.,0.],[0.,0.,1.,0.]],radius:1e-6,heldout:i==2});
        let clouds=|bad:bool|std::array::from_fn::<_,3,_>(|view|{
            let depth=match view{0=>1.,1=>1.0003,_ if bad=>1.02,_=>1.00015};
            (0..6400).map(|p|(p,BareRay{source_face:0,source_subcell:None,bare:[depth-0.00001,depth+0.00001]})).collect::<BareRays>()
        });
        let s=Settings{primary:"fit-a".into(),alternates:vec!["fit-z".into()],near_support:None,exact_partial_support:false,
            exact_planar_overlay_steps:0,exact_planar_projection_tolerance:0.,supplemental_checks:128,supplemental_triangles:4096,
            supplemental_gap:0.0001,stride:8,max_rays:6400,max_vertices:256,max_faces:256,max_pairs:4096,
            min_fit_pixels:2,min_check_pixels:2,min_check_pairs:1,max_span:0.02,max_edge:1.,
            max_vertex_error:0.01,max_disagreement:0.002};
        let limits=Limits{step:0.1,overlap:0.001,nodes:256};
        let mapping=RegionMap{whole:vec![Some(0)],partial:BTreeMap::new(),partial_groups:BTreeMap::new()};
        let mut budget=Budget::new(1<<32,1<<30);let c=AtomicBool::new(false);
        let first=exact_patch(&a,&mut budget,&c).unwrap().unwrap();let second=exact_patch(&z,&mut budget,&c).unwrap().unwrap();
        let run=|bad,b:&mut Budget|fuse(&first,&second,[&a,&z],[0,1],&pairs,&clouds(bad),&mapping,&s,&limits,0.001,8,&json!("body"),b,&c).unwrap();
        let fused=run(false,&mut budget).unwrap();
        let proof=&fused["checkedSurfaceFusion"];
        assert!(proof["overlapFaces"].as_u64().unwrap()>0);
        assert!(proof["extensionFacesByFit"].as_array().unwrap().iter().all(|v|v.as_u64().unwrap()>0));
        assert_eq!(proof["completeProjectedOriginalFootprints"],true);
        assert_eq!(proof["unobservedFilled"],false);
        assert!(run(true,&mut budget).is_none());
    }
    #[test]
    fn projected_hole_between_sample_rays_blocks_the_full_footprint(){
        let cell=[[0.,0.],[2.,0.],[1.,2.]];
        let tiny=[[[0.51,0.41],[0.52,0.41]],[[0.52,0.41],[0.52,0.42]]];
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<25);
        assert!(!covered_footprint(cell,&tiny,&mut b,&c).unwrap());
        assert!(covered_footprint(cell,&[[[-1.,-1.],[-1.,1.]]],&mut b,&c).unwrap());
    }
}
