//! Reconstruct one connected observed local material sheet across nonmatching
//! calibrated rasters. Geometry, not nominal image pixel correspondence,
//! controls the common metric chart. Unobserved cells are never filled.
use super::{count,positive,size,extract,measured_bounds,observe,Backprojected,BareRays,ExactPatch,Face,FitCheck,
    Mesh,Pair,Point,RegionMap,Settings};
use crate::{native_geometry::{orientation_2d,Bvh,Interval as RayInterval,Ray},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

#[path="owned_character_bare_overlap_certificate.rs"]mod compatibility;
const MAX_VIEWS:usize=8;
pub(super) struct Limits{step:f64,overlap:f64,nodes:usize,pub(super) views:usize}
impl Limits {
    pub(super) fn worst_local_motion(&self)->f64{self.overlap}
    pub(super) fn folded_qualification(&self)->(usize,usize){(8,self.nodes)}
    pub(super) fn read(scope:&Value)->Result<Option<Self>>{
        if scope.is_null(){return Ok(None);}
        if scope["schema"]!="asterion.character-depth-surface-fusion/1"{
            return Err("E_SCOPE: signed local metric Character surface fusion grant".into());
        }
        let out=Self{step:positive(&scope["gridSpacingMetres"])?,overlap:positive(&scope["maximumOverlapThicknessMetres"])?,
            nodes:size(&scope["maximumGridNodes"])?,views:scope.get("maximumFitViews").map(size).transpose()?.unwrap_or(2)};
        if !(4..=262_144).contains(&out.nodes)||out.step>0.1||out.overlap>0.05||!(2..=MAX_VIEWS).contains(&out.views){
            return Err("E_LIMIT: admitted local Character metric surface grid and overlap thickness".into());
        }
        Ok(Some(out))
    }
}
#[derive(Clone,Copy)]
struct Sample{point:Point,low:f64,high:f64,mask:u16,source:[Option<usize>;MAX_VIEWS],originals:[Option<Point>;MAX_VIEWS]}

fn metric_triangles(proof:&ExactPatch<'_>,b:&mut Budget,c:&AtomicBool)->Result<Vec<[Point;3]>>{
    b.reserve(u64::try_from(proof.oriented.len())?.checked_mul(96).ok_or("E_LIMIT: co-resident metric source layers")?)?;
    proof.oriented.iter().map(|tri|{
        b.charge(96,c)?;Ok(tri.map(|p|p.map(f64::from_bits)))
    }).collect()
}
fn direction(banks:&[Vec<[Point;3]>],b:&mut Budget,c:&AtomicBool)->Result<Option<(usize,bool)>>{
    let mut scores=[0f64;3];let mut signs=[0i8;3];let mut rejected=[false;3];
    for bank in banks{for points in bank{
        for axis in 0..3{
            if rejected[axis]{continue;}
            b.charge(52,c)?;
            let (u,v)=((axis+1)%3,(axis+2)%3);
            // A globally small projected area is not a disambiguator. Every
            // individual measured face must preserve one directed chart.
            let ord=orientation_2d(points.map(|p|[p[u],p[v]]),b,c)?;
            let sign=match ord{Ordering::Less=>-1,Ordering::Greater=>1,Ordering::Equal=>0};
            if sign==0||signs[axis]!=0&&signs[axis]!=sign{rejected[axis]=true;continue;}
            signs[axis]=sign;
            let x=points[1][u]-points[0][u];let y=points[1][v]-points[0][v];
            let a=points[2][u]-points[0][u];let z=points[2][v]-points[0][v];
            scores[axis]+=(x*z-y*a).abs();
        }
    }}
    Ok((0..3).filter(|&i|!rejected[i]&&signs[i]!=0&&scores[i].is_finite())
        .max_by(|&a,&z|scores[a].total_cmp(&scores[z]).then_with(||z.cmp(&a)))
        .map(|axis|(axis,signs[axis]>0)))
}
type ChartEdge=[[f64;2];2];
/// Establish an injective projected simplicial support and retain every
/// actual boundary edge, including hole boundaries. This lets a bounded
/// enclosed-footprint proof reject a tiny gap even between sample rays.
fn projected_boundary(bank:&[[Point;3]],axis:usize,forward:bool,maximum:usize,
    b:&mut Budget,c:&AtomicBool)->Result<Option<(Vec<ChartEdge>,usize)>>{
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
    let (tested,issues)=tree.surface_intersections(&faces,maximum,1,b,c)?;
    let held=tree.resident_bytes();drop(tree);b.release(held);
    if !issues.is_empty(){return Ok(None);}
    Ok(Some((edge_counts.into_iter().filter_map(|(edge,n)|(n==1).then(||edge.map(|i|points[i]))).collect(),tested)))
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
fn sample(ray:Ray,support:&[Bvh],axis:usize,limit:f64,conflict:&mut bool,b:&mut Budget,c:&AtomicBool)->Result<Option<Sample>>{
    let mut source=[None;MAX_VIEWS];let mut originals=[None;MAX_VIEWS];let mut mask=0u16;
    let mut low=f64::INFINITY;let mut high=f64::NEG_INFINITY;
    let mut singleton=0.;
    for (i,tree) in support.iter().enumerate(){
        let Some(hit)=tree.closest(ray,RayInterval::open(0.,f64::INFINITY),&[],b,c)? else{continue;};
        // Reject this sample and keep its conflict in the local footprint
        // ledger. A contradictory original cannot become a hidden bridge.
        if !hit.front_facing||tree.closest(ray,RayInterval::open(hit.parameter_bounds[1],f64::INFINITY),&[],b,c)?.is_some(){
            *conflict=true;return Ok(None);
        }
        low=low.min(hit.position_bounds[axis][0]);high=high.max(hit.position_bounds[axis][1]);singleton=hit.position[axis];
        mask|=1<<i;source[i]=Some(hit.index);originals[i]=Some(hit.position);
    }
    if mask==0{return Ok(None);}
    if high-low>limit{*conflict=true;return Ok(None);}
    let mut point=ray.origin;point[axis]=if mask.count_ones()==1{singleton}else{low+(high-low)*0.5};
    Ok(Some(Sample{point,low,high,mask,source,originals}))
}

pub(super) fn fuse_bank(proofs:&[ExactPatch<'_>],originals:&[&Value],fit:&[usize],pairs:&[Pair<'_>],
    clouds:&[BareRays],regions:&RegionMap,s:&Settings,limits:&Limits,near:f64,band:usize,frame:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let answer=b.with_live_scope(|b|->Result<Option<Value>>{
        let views=proofs.len();
        if views<2||views>limits.views||views!=fit.len()||views!=originals.len(){return Ok(None);}
        let first=&proofs[0];
        let mut media=BTreeSet::new();let mut roots=BTreeSet::new();let mut fit_ids=BTreeSet::new();
        let mut banks=Vec::new();
        for ((proof,original),&ordinal) in proofs.iter().zip(originals).zip(fit){
            let Some(pair)=pairs.get(ordinal)else{return Ok(None);};
            if proof.frame!=first.frame||proof.region!=first.region||proof.region_seed!=first.region_seed||
                pair.heldout||pair.root!=proof.root||pair.record["bare"]["nativeDepth"]["sha256"]!=proof.media||
                original["sourceFitBareSha256"]!=proof.media||!media.insert(proof.media)||!roots.insert(proof.root)||!fit_ids.insert(ordinal){
                return Ok(None);
            }
            b.reserve(384)?;banks.push(metric_triangles(proof,b,c)?);
        }
        // These fit cameras have already passed Pair::admit, which binds the
        // same signed form, registered pose/configuration and frame, and
        // independently checks each calibrated projection and source record.
        let Some((axis,forward))=direction(&banks,b,c)?else{return Ok(None);};
        let mut boundaries=Vec::new();let mut trees=Vec::new();
        let mut tested_pairs=0usize;
        for bank in &banks{
            let Some(remaining)=s.max_pairs.checked_sub(tested_pairs).filter(|n|*n>0)else{return Ok(None);};
            let Some((boundary,tested))=projected_boundary(bank,axis,forward,remaining,b,c)?else{return Ok(None);};
            tested_pairs=tested_pairs.checked_add(tested).ok_or("E_LIMIT: entire original projection proof pair count")?;
            boundaries.push(boundary);
            trees.push(Bvh::build(bank.len(),8,|i|Ok(bank[i]),b,c)?);
        }
        let (u,v)=((axis+1)%3,(axis+2)%3);
        let mut lo3=[f64::INFINITY;3];let mut hi3=[f64::NEG_INFINITY;3];
        for original in originals{
            let extent=measured_bounds(original,b,c)?;
            for i in 0..3{lo3[i]=lo3[i].min(extent[i].lo);hi3[i]=hi3[i].max(extent[i].hi);}
        }
        let lo=[lo3[u],lo3[v]];let hi=[hi3[u],hi3[v]];
        let start=if forward{hi3[axis]+s.max_edge}else{lo3[axis]-s.max_edge};
        let shape=std::array::from_fn::<_,2,_>(|i|libm::floor((hi[i]-lo[i])/limits.step));
        if !start.is_finite()||shape.iter().any(|&n|!n.is_finite()||n<1.||n>=limits.nodes as f64){return Ok(None);}
        let (width,height)=(shape[0] as usize+1,shape[1] as usize+1);
        let n=width.checked_mul(height).filter(|n|*n<=limits.nodes).ok_or("E_LIMIT: sparse captured Character chart grid")?;
        let compatibility=compatibility::Index::build(&banks,axis,lo,limits.step,[width-1,height-1],b,c)?;
        b.reserve(u64::try_from(n)?.checked_mul(u64::try_from(std::mem::size_of::<Option<Sample>>())?+48).ok_or("E_LIMIT: simultaneously live original lateral samples")?)?;
        let ray=|x:f64,y:f64|{
            let mut origin=[0.;3];let mut direction=[0.;3];
            origin[u]=lo[0]+x*limits.step;origin[v]=lo[1]+y*limits.step;origin[axis]=start;direction[axis]=if forward{-1.}else{1.};
            Ray{origin,direction}
        };
        let mut samples=Vec::new();samples.try_reserve_exact(n)?;let mut conflicting_nodes=vec![false;n];
        for y in 0..height{for x in 0..width{
            b.charge(24,c)?;
            samples.push(sample(ray(x as f64,y as f64),&trees,axis,limits.overlap,&mut conflicting_nodes[y*width+x],b,c)?);
        }}
        let mut excluded=BTreeMap::new();let mut compared_original_domains=0usize;
        let mut mesh=Mesh{vertices:Vec::new(),faces:Vec::new()};let mut fitted=Vec::new();
        let mut remapped=vec![None;n];
        for y in 0..height-1{for x in 0..width-1{
            let cells=[y*width+x,y*width+x+1,(y+1)*width+x+1,(y+1)*width+x];
            for (side,tri) in [[0,1,2],[0,2,3]].into_iter().enumerate(){
                b.charge(64,c)?;
                let ids=tri.map(|k|cells[k]);
                let exclude=|excluded:&mut BTreeMap<(usize,usize,usize),&'static str>,reason,b:&mut Budget|->Result<()>{
                    b.reserve(128)?;excluded.insert((x,y,side),reason);Ok(())
                };
                if ids.iter().any(|&i|conflicting_nodes[i]){
                    exclude(&mut excluded,"conflicting-original-depth-at-grid-boundary",b)?;continue;
                }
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
                let mut interior=true;let mut conflict=false;
                for weights in [[1./3.,1./3.,1./3.],[0.6,0.2,0.2],[0.2,0.6,0.2],[0.2,0.2,0.6]]{
                    let coord=std::array::from_fn::<_,2,_>(|k|(0..3).map(|i|weights[i]*positions[i][k]).sum());
                    let check=sample(ray(coord[0],coord[1]),&trees,axis,limits.overlap,&mut conflict,b,c)?;
                    if conflict{
                        exclude(&mut excluded,"conflicting-original-depth-at-interior",b)?;interior=false;break;
                    }
                    let Some(check)=check else{interior=false;break;};
                    mask&=check.mask;
                    let predicted=weights[0]*a.point[axis]+weights[1]*z.point[axis]+weights[2]*u.point[axis];
                    if mask==0||(predicted-check.low).abs().max((predicted-check.high).abs())>limits.overlap{interior=false;break;}
                }
                if !interior{continue;}
                let footprint=[a,z,u].map(|p|[p.point[(axis+1)%3],p.point[(axis+2)%3]]);
                for (i,boundary) in boundaries.iter().enumerate(){
                    if mask&(1<<i)!=0&&!covered_footprint(footprint,boundary,b,c)?{mask&=!(1<<i);}
                }
                if mask==0{continue;}
                let (compatible,compared)=compatibility.check(x,y,[a.point,z.point,u.point],&banks,limits.overlap,b,c)?;
                compared_original_domains=compared_original_domains.checked_add(compared)
                    .ok_or("E_LIMIT: complete intersecting original depth facets")?;
                if !compatible{exclude(&mut excluded,"unresolved-complete-affine-original-depth-comparison",b)?;continue;}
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
        let mut shared=0usize;let mut extension=vec![0usize;views];let mut edges=vec![0u16;views];
        for row in patch["actualFaceEvidence"].as_array_mut().ok_or("E_INTEGRITY: actual fused topology support")?{
            let mask=fitted[count(&row["sourceCandidateFace"])?];
            if mask.count_ones()>1{
                shared+=1;
                for (i,neighbors) in edges.iter_mut().enumerate(){if mask&(1<<i)!=0{*neighbors|=mask;}}
            }else{extension[mask.trailing_zeros() as usize]+=1;}
            row["sourceSupportMask"]=json!(mask);
            row["completeFitCellAxialDisagreementBoundMetres"]=Value::Null;
        }
        if shared==0||extension.iter().all(|n|*n==0){return Ok(None);}
        let all=(1u16<<views)-1;let mut reached=1u16;
        loop{
            let next=edges.iter().enumerate().filter(|(i,_)|reached&(1u16<<*i)!=0)
                .fold(reached,|union,(_,neighbors)|union|*neighbors);
            if next==reached{break;}
            reached=next;
        }
        if reached!=all{return Ok(None);}
        let geometry_values=patch["geometry"]["vertices"].as_array().map(Vec::len).unwrap_or(0)+
            patch["geometry"]["triangles"].as_array().map(Vec::len).unwrap_or(0);
        b.reserve(u64::try_from(geometry_values)?.checked_mul(96).ok_or("E_LIMIT: independently re-opened Character surface")?)?;
        let positions=patch["geometry"]["vertices"].as_array().ok_or("E_INTEGRITY: retained fusion positions")?
            .iter().map(super::super::super::tuple::<3>).collect::<Result<Vec<_>>>()?;
        let triangles=patch["geometry"]["triangles"].as_array().ok_or("E_INTEGRITY: retained fusion face incidence")?
            .iter().map(|row|Ok([count(&row[0])?,count(&row[1])?,count(&row[2])?])).collect::<Result<Vec<_>>>()?;
        let tree=Bvh::build(triangles.len(),8,|i|Ok(triangles[i].map(|j|positions[j])),b,c)?;
        let Some(remaining)=s.max_pairs.checked_sub(tested_pairs).filter(|n|*n>0)else{return Ok(None);};
        let (tested,issues)=tree.surface_intersections(&triangles,remaining,1,b,c)?;
        if !issues.is_empty(){return Ok(None);}
        let mut point_authority=Vec::new();
        for row in patch["actualSourceVertexRays"].as_array().ok_or("E_INTEGRITY: actual retained support addresses")?{
            let ordinal=count(&row["pixelIndex"])?;
            let p=samples[ordinal].ok_or("E_INTEGRITY: original continuous material surface projection")?;
            b.reserve(256+u64::try_from(views)?*192)?;
            point_authority.push(json!({"metricGridNode":ordinal,"sourceTriangleOrdinals":&p.source[..views],
                "originalSurfacePositionsMetres":&p.originals[..views],"sharedAxisEnvelopeMetres":[p.low,p.high]}));
        }
        patch.as_object_mut().ok_or("E_INTEGRITY: actual editable patch proof")?.remove("actualSourceVertexRays");
        patch["priorEquippedRegionSeedFace"]=json!(first.region_seed);patch["priorEquippedRegionKey"]=json!(first.region);
        if let Some(subregion)=originals[0].get("priorEquippedMeasuredSubregion"){patch["priorEquippedMeasuredSubregion"]=subregion.clone();}
        patch["sourceFitPair"]=json!(first.root);patch["sourceFitBareSha256"]=json!(first.media);
        b.reserve(u64::try_from(excluded.len())?.checked_mul(320).ok_or("E_LIMIT: explicit unresolved original overlap receipt")?)?;
        let unresolved=excluded.into_iter().map(|((x,y,side),reason)|json!({"gridCell":[x,y],"triangleInCell":side,
            "reason":reason,"state":"unresolved-original-overlap"})).collect::<Vec<_>>();
        let sources=proofs.iter().map(|proof|json!({"pair":proof.root,"originalSha256":proof.media})).collect::<Vec<_>>();
        patch["checkedSurfaceFusion"]=json!({"schema":"asterion.character-checked-metric-surface-fusion/1","originalFits":sources,
            "coobservedFitAdjacencyMasks":edges,"coobservedFitBankConnected":true,"independentlyCheckedSourceProjectionPairs":tested_pairs,
            "metricChartAxis":axis,"gridSpacingMetres":limits.step,"maximumOverlapThicknessMetres":limits.overlap,
            "completeOriginalProjectedDepthDomainsCompared":compared_original_domains,
            "subsampleOriginalDisagreementCannotAuthorizeGeometry":true,
            "excludedUnresolvedOverlap":unresolved,"excludedUnresolvedGeometryFilled":false,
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
        let cameras=[
            [[40.,0.,0.,0.],[0.,40.,0.,0.],[0.,0.,1.,0.]],
            [[40.,0.,4.,1.],[0.,40.,3.,0.5],[0.12,0.,1.,0.08]],
            [[40.,0.,6.,-1.],[0.,40.,3.,0.2],[-0.09,0.,1.,0.11]],
        ];
        let pairs=std::array::from_fn::<_,3,_>(|i|Pair{root:ids[i].0,record:&records[i],width:80,height:80,
            matrix:cameras[i],radius:1e-6,heldout:i==2});
        let clouds=|bad:bool|std::array::from_fn::<_,3,_>(|view|{
            let z=match view{0=>1.,1=>1.0003,_ if bad=>1.02,_=>1.00015};
            let matrix=cameras[view];let oblique=matrix[2][0];
            (0..6400).map(|p|(
                p,{
                    let u=(p%80) as f64+0.5;
                    let world_x=(u*(z+matrix[2][3])-z*matrix[0][2]-matrix[0][3])/(matrix[0][0]-oblique*u);
                    let depth=z+matrix[2][3]+oblique*world_x;
                    BareRay{source_face:0,source_subcell:None,bare:[depth-0.00001,depth+0.00001]}
                }
            )).collect::<BareRays>()
        });
        let s=Settings{primary:"fit-a".into(),alternates:vec!["fit-z".into()],near_support:None,exact_partial_support:false,
            exact_planar_overlay_steps:0,exact_planar_projection_tolerance:0.,supplemental_checks:128,supplemental_triangles:4096,
            supplemental_gap:0.0001,stride:8,max_rays:6400,max_vertices:256,max_faces:256,max_pairs:4096,
            min_fit_pixels:2,min_check_pixels:2,min_check_pairs:1,max_span:0.02,max_edge:1.,
            max_vertex_error:0.01,max_disagreement:0.002};
        let limits=Limits{step:0.1,overlap:0.001,nodes:256,views:2};
        let mapping=RegionMap{whole:vec![Some(0)],partial:BTreeMap::new(),partial_groups:BTreeMap::new()};
        let mut budget=Budget::new(1<<32,1<<30);let c=AtomicBool::new(false);
        let first=exact_patch(&a,&mut budget,&c).unwrap().unwrap();let second=exact_patch(&z,&mut budget,&c).unwrap().unwrap();
        let proofs=[first,second];
        let run=|bad,b:&mut Budget|fuse_bank(&proofs,&[&a,&z],&[0,1],&pairs,&clouds(bad),&mapping,&s,&limits,0.001,8,&json!("body"),b,&c).unwrap();
        let fused=run(false,&mut budget).unwrap();
        let proof=&fused["checkedSurfaceFusion"];
        assert!(proof["overlapFaces"].as_u64().unwrap()>0);
        assert!(proof["extensionFacesByFit"].as_array().unwrap().iter().all(|v|v.as_u64().unwrap()>0));
        assert_eq!(proof["completeProjectedOriginalFootprints"],true);
        assert_eq!(proof["unobservedFilled"],false);
        assert!(run(true,&mut budget).is_none());
    }
    #[test]
    fn signed_three_view_bank_fuses_a_measured_chain_and_rejects_an_incompatible_middle_layer(){
        let rows=[sheet(0.2,1.,false,"fit-a","a"),sheet(0.7,1.0003,true,"fit-b","b"),
            sheet(1.2,1.0006,false,"fit-c","c")];
        let ids=[("fit-a","a"),("fit-b","b"),("fit-c","c"),("check","d")];
        let records=ids.map(|(root,hash)|json!({"bare":{"nativeDepth":{"sha256":hash.repeat(64),"sourceRoot":root}}}));
        let pairs=std::array::from_fn::<_,4,_>(|i|Pair{root:ids[i].0,record:&records[i],width:112,height:80,
            matrix:[[40.,0.,0.,0.],[0.,40.,0.,0.],[0.,0.,1.,0.]],radius:1e-6,heldout:i==3});
        let cloud=std::array::from_fn::<_,4,_>(|view|{
            let depth=[1.,1.0003,1.0006,1.0003][view];
            (0..8960).map(|p|(p,BareRay{source_face:0,source_subcell:None,bare:[depth-0.00001,depth+0.00001]})).collect::<BareRays>()
        });
        let s=Settings{primary:"fit-a".into(),alternates:vec!["fit-b".into(),"fit-c".into()],near_support:None,exact_partial_support:false,
            exact_planar_overlay_steps:0,exact_planar_projection_tolerance:0.,supplemental_checks:128,supplemental_triangles:16384,
            supplemental_gap:0.0001,stride:8,max_rays:8960,max_vertices:512,max_faces:512,max_pairs:16384,
            min_fit_pixels:2,min_check_pixels:2,min_check_pairs:1,max_span:0.02,max_edge:1.,
            max_vertex_error:0.01,max_disagreement:0.002};
        let mapping=RegionMap{whole:vec![Some(0)],partial:BTreeMap::new(),partial_groups:BTreeMap::new()};
        let limits=Limits{step:0.08,overlap:0.001,nodes:512,views:3};
        let mut b=Budget::new(1<<33,1<<30);let c=AtomicBool::new(false);
        let mut run=|rows:&[Value]|->Option<Value>{
            let proofs=rows.iter().map(|p|exact_patch(p,&mut b,&c).unwrap().unwrap()).collect::<Vec<_>>();
            let refs=rows.iter().collect::<Vec<_>>();
            fuse_bank(&proofs,&refs,&[0,1,2],&pairs,&cloud,&mapping,&s,&limits,0.001,8,&json!("body"),&mut b,&c).unwrap()
        };
        let fused=run(&rows).unwrap();
        let proof=&fused["checkedSurfaceFusion"];
        assert_eq!(proof["originalFits"].as_array().unwrap().len(),3);
        assert_eq!(proof["coobservedFitAdjacencyMasks"],json!([3,7,6]));
        assert!(run(&[rows[0].clone(),sheet(0.7,1.02,true,"fit-b","b"),rows[2].clone()]).is_none());
        assert!(run(&[rows[0].clone(),rows[1].clone(),sheet(2.2,1.0006,false,"fit-c","c")]).is_none());
    }

    #[test]
    fn world_projection_uses_a_common_lateral_axis_when_primary_dominant_axis_inverts(){
        let banks=vec![vec![[[0.,0.,1.],[1.,0.,-1.],[0.,1.,1.]]],
            vec![[[0.,0.,1.],[1.,0.,3.],[0.,1.,1.]]]];
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<28);
        assert_eq!(direction(&banks,&mut b,&c).unwrap(),Some((2,true)));
        let inverted=vec![banks[0].clone(),vec![[[0.,0.,1.],[0.,1.,1.],[1.,0.,-1.]]]];
        assert_eq!(direction(&inverted,&mut b,&c).unwrap(),None);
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
