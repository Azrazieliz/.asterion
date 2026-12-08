//! Measured open bare-body counterpart behind independently identified
//! equipment. Fit rays create only actually covered cells. Separate held-out
//! paired originals are re-observed against the emitted first-hit triangles.
use super::{count,positive,size,BareRays,Pair};
use super::super::{camera_sign,project,trace_with_uncertainty,Interval,Matrix,Pixel,Point};
use crate::{native_geometry::{exact_triangle_envelopes,orientation_2d,Bvh},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

pub(super) struct Settings{
    primary:String,alternates:Vec<String>,supplemental_checks:usize,supplemental_triangles:usize,supplemental_gap:f64,stride:usize,max_rays:usize,max_vertices:usize,max_faces:usize,max_pairs:usize,min_fit_pixels:usize,
    min_check_pixels:usize,min_check_pairs:usize,max_span:f64,max_edge:f64,max_vertex_error:f64,max_disagreement:f64,
}
impl Settings {
    pub(super) fn read(scope:&Value,pairs:&[Pair<'_>])->Result<Self>{
        if scope["schema"]!="asterion.character-measured-bare-counterpart-policy/1"{
            return Err("E_SCOPE: actual enrolled bare counterpart reconstruction on equipped-pair witnesses".into());
        }
        let primary=scope["primaryFitPair"].as_str().filter(|v|pairs.iter().any(|pair|pair.root==*v&&!pair.heldout))
            .ok_or("E_EVIDENCE: exact primary fit original must not be a heldout pair")?;
        let mut alternates=Vec::new();
        if let Some(rows)=scope.get("alternateFitPairs"){
            let rows=rows.as_array().filter(|v|(1..=4).contains(&v.len())).ok_or("E_LIMIT: admitted alternate bare-body fit source count")?;
            for row in rows{
                let root=row.as_str().filter(|v|*v!=primary&&pairs.iter().any(|pair|pair.root==*v&&!pair.heldout))
                    .ok_or("E_EVIDENCE: exact alternate bare-body source must be a different fit original")?;
                if alternates.iter().any(|v|v==root){return Err("E_EVIDENCE: do not repeat alternate bare-body fit originals".into());}
                alternates.push(root.to_string());
            }
        }
        let supplemental_checks=if alternates.is_empty(){0}else{size(&scope["maximumSupplementalPatchComparisons"])?};
        let supplemental_gap=if alternates.is_empty(){0.}else{positive(&scope["minimumSupplementalSeparationMetres"])?};
        let supplemental_triangles=if scope["maximumSupplementalTrianglePairs"].is_null(){0}else{size(&scope["maximumSupplementalTrianglePairs"])?};
        if supplemental_checks>1048576||supplemental_gap>0.1||supplemental_triangles>4194304||(alternates.is_empty()&&supplemental_triangles>0){return Err("E_LIMIT: admitted disjoint bare-body supplemental work and separation".into());}
        let out=Self{primary:primary.into(),alternates,supplemental_checks,supplemental_triangles,supplemental_gap,stride:size(&scope["sampleStridePixels"])?,max_rays:size(&scope["maximumWitnessRaysPerView"])?,
            max_vertices:size(&scope["maximumCandidateVertices"])?,max_faces:size(&scope["maximumCandidateFaces"])?,
            max_pairs:size(&scope["maximumIntersectionPairs"])?,min_fit_pixels:size(&scope["minimumFitPixelsPerFace"])?,
            min_check_pixels:size(&scope["minimumHeldoutPixelsPerFace"])?,min_check_pairs:size(&scope["minimumHeldoutPairs"])?,
            max_span:positive(&scope["maximumCellAxialSpanMetres"])?,max_edge:positive(&scope["maximumEdgeMetres"])?,
            max_vertex_error:positive(&scope["maximumVertexUncertaintyMetres"])?,
            max_disagreement:positive(&scope["maximumFirstHitDisagreementMetres"])?};
        if !(2..=32).contains(&out.stride)||out.max_rays>500000||out.max_vertices>262144||out.max_faces>524288
            ||out.min_check_pairs>pairs.iter().filter(|v|v.heldout).count()||out.max_pairs>16_777_216
            ||out.min_fit_pixels>1024||out.min_check_pixels>1024||out.max_span>0.5||out.max_edge>1.
            ||out.max_vertex_error>0.05||out.max_disagreement>0.05{
            return Err("E_LIMIT: conservative covered-cell and actual reprojection limits for bare-body counterpart".into());
        }
        Ok(out)
    }
    pub(super) fn retention_for(&self,pair:&Pair<'_>)->Option<usize>{
        (pair.heldout||pair.root==self.primary||self.alternates.iter().any(|root|root.as_str()==pair.root)).then_some(self.max_rays)
    }
}
#[derive(Clone,Copy)]
struct Backprojected{xyz:Point,uncertainty:f64,pixel:usize,depth:[f64;2]}
fn inverse_camera(matrix:&Matrix)->Option<[[Interval;3];3]>{
    let a=matrix.map(|row|[row[0],row[1],row[2]].map(Interval::exact));
    let cofactors=a.map(|_|[Interval::exact(0.);3]);
    let mut cofactors=cofactors;
    for i in 0..3{for j in 0..3{
        let (r,s)=((i+1)%3,(i+2)%3);let (k,l)=((j+1)%3,(j+2)%3);
        cofactors[i][j]=a[r][k].mul(a[s][l]).sub(a[r][l].mul(a[s][k]));
    }}
    let det=(0..3).fold(Interval::exact(0.),|value,k|value.add(a[0][k].mul(cofactors[0][k])));
    if det.sign()==0{return None;}
    let inverse=std::array::from_fn(|i|std::array::from_fn(|j|cofactors[j][i].div(det)));
    inverse.iter().flatten().all(|cell|cell.finite()).then_some(inverse)
}
fn unproject(pair:&Pair<'_>,inverse:&[[Interval;3];3],pixel:usize,depth:[f64;2],limit:f64)->Option<Backprojected>{
    let x=(pixel%pair.width) as f64+0.5;let y=(pixel/pair.width) as f64+0.5;
    let z=Interval::enclosing(depth[0],depth[1]);
    let rhs=[Interval::enclosing(x-pair.radius,x+pair.radius).mul(z),Interval::enclosing(y-pair.radius,y+pair.radius).mul(z),z];
    let translate=std::array::from_fn::<_,3,_>(|k|rhs[k].sub(Interval::exact(pair.matrix[k][3])));
    let intervals=inverse.map(|row|(0..3).fold(Interval::exact(0.),|a,k|a.add(row[k].mul(translate[k]))));
    if intervals.iter().any(|iv|!iv.finite()){return None;}
    let xyz=intervals.map(|r|r.lo*0.5+r.hi*0.5);
    let extent=intervals.iter().zip(xyz).map(|(r,v)|r.sub(Interval::exact(v))).fold(Interval::exact(0.),|a,z|
        a.add(Interval::exact(z.lo.abs().max(z.hi.abs()))));
    (extent.finite()&&extent.hi<=limit).then_some(Backprojected{xyz,uncertainty:extent.hi,pixel,depth})
}
#[derive(Clone,Copy)]
struct Face{vertices:[usize;3],region:usize,complete_fit_cell_depth_bound:f64}
struct Mesh{vertices:Vec<Backprojected>,faces:Vec<Face>}
fn candidates(spec:&Settings,pair:&Pair<'_>,cloud:&BareRays,regions:&[Option<usize>],b:&mut Budget,c:&AtomicBool)->Result<Mesh>{
    let Some(inverse)=inverse_camera(&pair.matrix)else{return Ok(Mesh{vertices:Vec::new(),faces:Vec::new()});};
    let stride=spec.stride;let mut mesh=Mesh{vertices:Vec::new(),faces:Vec::new()};
    let mut index=BTreeMap::<(usize,usize),usize>::new();
    let radii_good=|a:Backprojected,z:Backprojected|{
        let pull=(0..3).fold(Interval::exact(0.),|total,k|{
            let d=Interval::exact(a.xyz[k]).sub(Interval::exact(z.xyz[k]));
            total.add(Interval::exact(d.lo.abs().max(d.hi.abs())))
        });
        let risk=pull.add(Interval::exact(a.uncertainty)).add(Interval::exact(z.uncertainty));
        risk.finite()&&risk.hi<=spec.max_edge
    };
    for (&pixel,first) in cloud{
        b.charge(32,c)?;
        let x=pixel%pair.width;let y=pixel/pair.width;
        let Some(region)=regions[first.source_face]else{continue;};
        if x%stride!=0||y%stride!=0||x+stride>=pair.width||y+stride>=pair.height{continue;}
        let mut complete=true;let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
        // A coarser triangle is only proposed if every original pixel in
        // its cell is actually observed at the same independent region. No
        // interpolation across no-return holes, different limbs or unknowns.
        for j in y..=y+stride{for i in x..=x+stride{
            b.charge(32,c)?;
            if let Some(row)=cloud.get(&(j*pair.width+i)).filter(|r|regions[r.source_face]==Some(region)){
                lo=lo.min(row.bare[0]);hi=hi.max(row.bare[1]);
            }else{complete=false;break;}
        }if !complete{break;}}
        if !complete||Interval::exact(hi).sub(Interval::exact(lo)).hi>spec.max_span{continue;}
        let corners=[pixel,pixel+stride,pixel+stride+stride*pair.width,pixel+stride*pair.width];
        let [Some(a),Some(z),Some(u),Some(v)]=corners.map(|p|cloud.get(&p).and_then(|row|unproject(pair,&inverse,p,row.bare,spec.max_vertex_error)))else{continue;};
        let candidate=[a,z,u,v];
        if [[0,1],[1,2],[2,3],[3,0],[0,2]].iter().any(|e|!radii_good(candidate[e[0]],candidate[e[1]])){continue;}
        // The entire independently measured fitting cell also bounds every
        // emitted point's first-hit axial deviation, even if a particular
        // raster ray exactly touches an internal diagonal (and therefore
        // cannot be assigned a strictly interior face during tracing).
        let [Some(a),Some(z),Some(u),Some(v)]=candidate.map(|p|project(&pair.matrix,p.xyz,0.))else{continue;};
        let projected_corners=[a,z,u,v];
        let axial_lo=projected_corners.iter().map(|p|p.axial.lo).fold(f64::INFINITY,f64::min);
        let axial_hi=projected_corners.iter().map(|p|p.axial.hi).fold(f64::NEG_INFINITY,f64::max);
        let error=Interval::enclosing(axial_lo,axial_hi).sub(Interval::enclosing(lo,hi));
        let full_cell_fit=error.lo.abs().max(error.hi.abs());
        if !error.finite()||full_cell_fit>spec.max_disagreement{continue;}
        let mut valid_cell=true;
        for tri in [[0,1,2],[0,2,3]]{
            let points=tri.map(|k|candidate[k].xyz);let mut valid=false;
            for k in 0..3{
                if orientation_2d(points.map(|v|[v[(k+1)%3],v[(k+2)%3]]),b,c)?!=Ordering::Equal{valid=true;break;}
            }
            valid_cell&=valid;
        }
        if !valid_cell{continue;}
        if mesh.faces.len().checked_add(2).is_none_or(|n|n>spec.max_faces){return Err("E_LIMIT: actual editable bare counterpart faces".into());}
        let mut actual=[0;4];
        for i in 0..4{
            let point=candidate[i];
            actual[i]=if let Some(&known)=index.get(&(region,point.pixel)){known}else{
                if mesh.vertices.len()>=spec.max_vertices{return Err("E_LIMIT: actual editable bare counterpart vertices".into());}
                b.reserve(384)?;let id=mesh.vertices.len();mesh.vertices.push(point);index.insert((region,point.pixel),id);id
            };
        }
        for tri in [[0,1,2],[0,2,3]]{
            let mut ids=tri.map(|i|actual[i]);
            if camera_sign(&pair.matrix)>0{ids.swap(1,2);}
            b.reserve(192)?;mesh.faces.push(Face{vertices:ids,region,complete_fit_cell_depth_bound:full_cell_fit});
        }
    }
    Ok(mesh)
}
#[derive(Default)]
struct FitCheck{fit_count:usize,heldout_pairs:usize,contradicted:bool,max_fit:f64,max_check:f64}
fn observe(mesh:&Mesh,incidence:&[[usize;3]],pair:&Pair<'_>,cloud:&BareRays,regions:&[Option<usize>],counts:&mut[FitCheck],
    spec:&Settings,near:f64,band:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let result=b.with_live_scope(|b|->Result<Value>{
        b.reserve(u64::try_from(mesh.vertices.len())?.checked_mul(96).and_then(|v|v.checked_add(u64::try_from(mesh.faces.len()).ok()?.checked_mul(64)?))
            .ok_or("E_LIMIT: actual bare reconstruction projection and face coverage")?)?;
        let mut projected=Vec::new();projected.try_reserve_exact(mesh.vertices.len())?;
        for vertex in &mesh.vertices{
            b.charge(96,c)?;
            let Some(point)=project(&pair.matrix,vertex.xyz,near)else{
                return Ok(json!({"root":pair.root,"state":"unresolved-emitted-bare-surface-outside-camera-domain"}));
            };
            projected.push(point);
        }
        let mut seen=vec![0usize;mesh.faces.len()];let mut residual=vec![0f64;mesh.faces.len()];let mut conflicts=vec![false;mesh.faces.len()];
        let pixel_bytes=u64::try_from(std::mem::size_of::<Pixel<'_>>())?.checked_mul(3).and_then(|v|v.checked_add(64))
            .ok_or("E_LIMIT: actual heldout paired-source ray bytes")?;
        let mut ray_count=0usize;
        for start in (0..pair.height).step_by(band){
            let end=(start+band).min(pair.height);
            let mut rows=BTreeMap::<usize,Vec<Pixel<'_>>>::new();
            let baseline=b.live_bytes;
            for (&pixel,row) in cloud.range(start*pair.width..end*pair.width){
                b.charge(24,c)?;
                if regions[row.source_face].is_none(){continue;}
                let x=pixel%pair.width;let y=pixel/pair.width;
                if !rows.contains_key(&y){b.reserve(384)?;}
                b.reserve(pixel_bytes)?;
                rows.entry(y).or_default().push(Pixel{x,depth:row.bare,rgb:None,semantic:None,nearest:None,other_lower:f64::INFINITY});
            }
            trace_with_uncertainty(&projected,incidence,camera_sign(&pair.matrix),&mut rows,pair.width,pair.height,pair.radius,b,c)?;
            for (&y,row) in &rows{for ray in row{
                b.charge(64,c)?;
                let Some(hit)=ray.nearest else{continue;};
                if !hit.outward||hit.axial.hi>=ray.other_lower{continue;}
                let original=&cloud[&(y*pair.width+ray.x)];
                if Some(mesh.faces[hit.face].region)!=regions[original.source_face]{continue;}
                let observed=Interval::enclosing(ray.depth[0],ray.depth[1]);
                let difference=hit.axial.sub(observed);
                if !difference.finite(){continue;}
                let error=difference.lo.abs().max(difference.hi.abs());
                // Both the reconstructed patch and actual measurement must
                // fit one bound. A crossing uncertainty interval can neither
                // establish a match nor invent a contradiction.
                if error<=spec.max_disagreement{
                    seen[hit.face]+=1;residual[hit.face]=residual[hit.face].max(error);ray_count+=1;
                }else if difference.lo>spec.max_disagreement||difference.hi< -spec.max_disagreement{
                    conflicts[hit.face]=true;
                }
            }}
            drop(rows);b.live_bytes=baseline;
        }
        let minimum=if pair.heldout{spec.min_check_pixels}else{spec.min_fit_pixels};
        let mut supported=0usize;let mut contradicted=0usize;
        for (face,data) in counts.iter_mut().enumerate(){
            b.charge(16,c)?;
            data.contradicted|=conflicts[face];contradicted+=usize::from(conflicts[face]);
            if seen[face]>=minimum&&!conflicts[face]{
                supported+=1;
                if pair.heldout{data.heldout_pairs+=1;data.max_check=data.max_check.max(residual[face]);}
                else{data.fit_count=seen[face];data.max_fit=data.max_fit.max(residual[face]);}
            }
        }
        Ok(json!({"root":pair.root,"partition":if pair.heldout{"heldout"}else{"fit"},
            "state":"actually-compared-bare-counterpart-first-hits","supportedFaces":supported,"contradictedFaces":contradicted,
            "definiteMeasurementMatches":ray_count,"sourceBareRoot":pair.record["bare"]["nativeDepth"]["sourceRoot"],
            "sourceBareSha256":pair.record["bare"]["nativeDepth"]["sha256"]}))
    })?;
    let retained=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(retained)?;Ok(result)
}

fn extract(mesh:&Mesh,counts:&[FitCheck],s:&Settings,frame:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.reserve(u64::try_from(mesh.faces.len())?.checked_mul(1536).ok_or("E_LIMIT: admitted actual reconstructed open-region topology")?)?;
    let mut edges=BTreeMap::<(usize,[usize;2]),(usize,Option<usize>)>::new();
    let mut links=vec![[None;3];mesh.faces.len()];
    let accepted=|i:usize|!counts[i].contradicted&&counts[i].fit_count>=s.min_fit_pixels&&counts[i].heldout_pairs>=s.min_check_pairs;
    for (i,face) in mesh.faces.iter().enumerate().filter(|(i,_)|accepted(*i)){
        for k in 0..3{
            b.charge(48,c)?;
            let mut edge=[face.vertices[k],face.vertices[(k+1)%3]];edge.sort_unstable();
            let key=(face.region,edge);
            if let Some((peer,second))=edges.get_mut(&key){
                if second.replace(i).is_some(){return Err("E_GEOMETRY: nonmanifold actual bare counterpart edge".into());}
                let adjacent=mesh.faces[*peer].vertices;
                let other=(0..3).find(|j|adjacent[*j]==face.vertices[(k+1)%3]&&adjacent[(*j+1)%3]==face.vertices[k])
                    .ok_or("E_GEOMETRY: actual opposite open-surface edge directions")?;
                links[i][k]=Some(*peer);links[*peer][other]=Some(i);
            }else{edges.insert(key,(i,None));}
        }
    }
    let mut patches=Vec::new();let mut visited=vec![false;mesh.faces.len()];
    for seed in 0..mesh.faces.len(){
        b.charge(12,c)?;
        if visited[seed]||!accepted(seed){continue;}
        let mut queue=vec![seed];let mut component=Vec::new();visited[seed]=true;
        while let Some(face)=queue.pop(){
            b.charge(32,c)?;component.push(face);
            for &peer in links[face].iter().flatten(){
                if !visited[peer]{visited[peer]=true;queue.push(peer);}
            }
        }
        let mut local=BTreeMap::new();let mut vertices=Vec::new();let mut triangles=Vec::new();let mut pixels=Vec::new();let mut proof=Vec::new();
        let mut boundary=BTreeMap::new();let mut arrivals=BTreeSet::new();let mut coherent=true;
        for face in component{
            let mut row=[0;3];
            for (i,&id) in mesh.faces[face].vertices.iter().enumerate(){
                b.charge(64,c)?;
                row[i]=*local.entry(id).or_insert_with(||{
                    let ordinal=vertices.len();let source=mesh.vertices[id];vertices.push(source.xyz);
                    pixels.push(json!({"pixelIndex":source.pixel,"bareFirstHitAxialMetres":source.depth,
                        "worldCoordinateL1UncertaintyMetres":source.uncertainty}));ordinal
                });
            }
            for (side,peer) in links[face].iter().enumerate(){
                if peer.is_none(){
                    let from=row[side];let to=row[(side+1)%3];
                    if boundary.insert(from,to).is_some()||!arrivals.insert(to){coherent=false;}
                }
            }
            triangles.push(row);
            proof.push(json!({"sourceCandidateFace":face,"independentHeldoutPairs":counts[face].heldout_pairs,
                "fitRayComparisons":counts[face].fit_count,"worstFitAxialDisagreementMetres":counts[face].max_fit,
                "completeFitCellAxialDisagreementBoundMetres":mesh.faces[face].complete_fit_cell_depth_bound,
                "worstHeldoutAxialDisagreementMetres":counts[face].max_check}));
        }
        if !coherent||boundary.is_empty()||boundary.keys().copied().collect::<BTreeSet<_>>()!=arrivals{continue;}
        let mut loops=Vec::new();
        while let Some(&start)=boundary.keys().next(){
            let mut ring=vec![start];let mut next=start;
            loop{
                b.charge(16,c)?;
                next=boundary.remove(&next).ok_or("E_GEOMETRY: ordered actual open-region boundary")?;
                if next==start{break;}
                ring.push(next);
            }
            if ring.len()<3{return Err("E_GEOMETRY: degenerate actual open counterpart boundary".into());}
            loops.push(ring);
        }
        patches.push(json!({"priorEquippedRegionSeedFace":mesh.faces[seed].region,"geometry":{"vertices":vertices,"triangles":triangles,
            "frame":frame,"units":"m","closed":false},"actualSourceVertexRays":pixels,"actualFaceEvidence":proof,"orientedBoundaryLoops":loops,
            "inventedBoundaryCaps":false,"intrinsicAnatomicalPartInferred":false,"rigRestored":false}));
    }
    Ok(Value::Array(patches))
}

pub(super) fn construct(s:&Settings,pairs:&[Pair<'_>],clouds:&[BareRays],regions:&Value,faces:usize,near:f64,band:usize,frame:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let result=b.with_live_scope(|b|->Result<Value>{
        if pairs.len()!=clouds.len(){return Err("E_INTEGRITY: actual paired capture records and measured rays correspond".into());}
        let primary=pairs.iter().position(|v|!v.heldout&&v.root==s.primary).ok_or("E_EVIDENCE: exact fit source for reconstructed bare body")?;
        b.reserve(u64::try_from(faces)?.checked_mul(64).ok_or("E_LIMIT: actual accepted equipment-face domain")?)?;
        let mut mapping=vec![None;faces];
        for region in regions.as_array().ok_or("E_INTEGRITY: actual verified equipment region incidence")?{
            if region["hypothesis"]!="separable-equipment"{continue;}
            let key=count(&region["regionSeedSourceFace"])?;
            for face in region["sourceFaceIndices"].as_array().ok_or("E_INTEGRITY: original equipped face indices")?{
                b.charge(16,c)?;
                let slot=mapping.get_mut(count(face)?).ok_or("E_INTEGRITY: retained equipment geometry source face")?;
                if slot.replace(key).is_some(){return Err("E_INTEGRITY: conflicting actual classified equipment regions".into());}
            }
        }
        let mut output=construct_chart(s,pairs,clouds,primary,&mapping,near,band,frame,b,c)?;
        if !s.alternates.is_empty(){
            let mut charts=Vec::new();
            for root in &s.alternates{
                b.charge(0,c)?;
                let i=pairs.iter().position(|v|!v.heldout&&v.root==root.as_str()).ok_or("E_EVIDENCE: exact alternate bare-body fit pair")?;
                let chart=construct_chart(s,pairs,clouds,i,&mapping,near,band,frame,b,c)?;
                b.reserve(256)?;
                charts.push(chart);
            }
            let supplemental=select_disjoint(&output["patches"],&charts,s.supplemental_checks,s.supplemental_triangles,s.supplemental_gap,b,c)?;
            output["alternateFitCharts"]=Value::Array(charts);
            output["multiViewSupplement"]=supplemental;
            if output["multiViewSupplement"]["patches"].as_array().is_some_and(|v|!v.is_empty()){
                output["state"]=json!("independently-supported-editable-open-bare-body-counterpart");
            }
        }
        Ok(output)
    })?;
    let retained=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(retained)?;Ok(result)
}

fn construct_chart(s:&Settings,pairs:&[Pair<'_>],clouds:&[BareRays],primary:usize,mapping:&[Option<usize>],near:f64,band:usize,frame:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let result=b.with_live_scope(|b|->Result<Value>{
        let fit=&pairs[primary];let mesh=candidates(s,fit,&clouds[primary],mapping,b,c)?;
        if mesh.faces.is_empty(){
            return Ok(json!({"state":"unresolved-no-observed-continuous-bare-counterpart-cells","patches":[],"sourceFitPair":fit.root,
                "canonicalMutation":false,"filledUnknownRegions":false}));
        }
        b.reserve(u64::try_from(mesh.faces.len())?.checked_mul(128).ok_or("E_LIMIT: actual bare candidate mesh and comparison incidence")?)?;
        let incidence=mesh.faces.iter().map(|f|f.vertices).collect::<Vec<_>>();
        let tree=Bvh::build(incidence.len(),4,|i|Ok(incidence[i].map(|v|mesh.vertices[v].xyz)),b,c)?;
        let (tested,overlap)=tree.surface_intersections(&incidence,s.max_pairs,1,b,c)?;
        let resident=tree.resident_bytes();drop(tree);b.release(resident);
        if !overlap.is_empty(){
            return Ok(json!({"state":"unresolved-actual-bare-counterpart-self-intersection","patches":[],"sourceFitPair":fit.root,
                "surfacePair":overlap[0],"canonicalMutation":false,"filledUnknownRegions":false}));
        }
        let mut counts=(0..mesh.faces.len()).map(|_|FitCheck::default()).collect::<Vec<_>>();
        let mut independent=Vec::new();
        for (id,pair) in pairs.iter().enumerate().filter(|(i,p)|*i==primary||p.heldout){
            let receipt=observe(&mesh,&incidence,pair,&clouds[id],mapping,&mut counts,s,near,band,b,c)?;
            b.reserve(256)?;independent.push(receipt);
        }
        let mut patches=extract(&mesh,&counts,s,frame,b,c)?;
        for patch in patches.as_array_mut().ok_or("E_INTEGRITY: actual independently checked bare-body patches")?{
            b.charge(24,c)?;b.reserve(768)?;
            patch["sourceFitPair"]=json!(fit.root);
            patch["sourceFitBareSha256"]=fit.record["bare"]["nativeDepth"]["sha256"].clone();
        }
        let mut receipt=json!({"schema":"asterion.character-measured-bare-body-counterpart/1",
            "state":if patches.as_array().is_some_and(|p|!p.is_empty()){"independently-supported-editable-open-bare-body-counterpart"}else{"unresolved-insufficient-independent-bare-first-hits-or-open-topology"},
            "actualCandidateFaces":mesh.faces.len(),"actualSelfIntersectionPairsChecked":tested,"sourceFitPair":fit.root,
            "sourceFitPixelExtent":[fit.width,fit.height],"sourceFitBareSha256":fit.record["bare"]["nativeDepth"]["sha256"],
            "sourcePartition":"fit-only-chart-construction","maximumFirstHitDisagreementMetres":s.max_disagreement,
            "minimumIndependentHeldoutPairsPerFace":s.min_check_pairs,
            "scope":"Real measured bare-body first hits behind named or anonymous equipped regions at this registered pose. Unknown geometry and anatomical identity are not synthesized.",
            "filledUnknownRegions":false,"canonicalMutation":false});
        receipt["patches"]=patches;receipt["observations"]=Value::Array(independent);Ok(receipt)
    })?;
    let retained=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(retained)?;Ok(result)
}

/// Conservative whole-patch spatial separation includes every measured
/// vertex's signed-camera/RGB-D reconstruction uncertainty. No surface
/// matching or selected winner is inferred from spatially conflicting charts.
fn measured_bounds(patch:&Value,b:&mut Budget,c:&AtomicBool)->Result<[Interval;3]>{
    let positions=patch["geometry"]["vertices"].as_array().filter(|v|!v.is_empty())
        .ok_or("E_INTEGRITY: actual independently measured supplemental positions")?;
    let rays=patch["actualSourceVertexRays"].as_array().filter(|v|v.len()==positions.len())
        .ok_or("E_INTEGRITY: measured positional uncertainty for every supplemental vertex")?;
    let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
    for (p,ray) in positions.iter().zip(rays){
        b.charge(42,c)?;
        let p=super::super::tuple::<3>(p)?;
        let error=ray["worldCoordinateL1UncertaintyMetres"].as_f64().filter(|v|v.is_finite()&&*v>=0.)
            .ok_or("E_INTEGRITY: actual measured positional uncertainty")?;
        for i in 0..3{
            lo[i]=lo[i].min(Interval::exact(p[i]).sub(Interval::exact(error)).lo);
            hi[i]=hi[i].max(Interval::exact(p[i]).add(Interval::exact(error)).hi);
        }
    }
    let out=std::array::from_fn(|i|Interval::enclosing(lo[i],hi[i]));
    if out.iter().any(|v|!v.finite()){return Err("E_INTEGRITY: finite reconstructed position enclosures".into());}
    Ok(out)
}

fn separated_axis(a:[Interval;3],z:[Interval;3],gap:f64)->bool{
    (0..3).any(|axis|Interval::exact(a[axis].lo).sub(Interval::exact(z[axis].hi)).lo>gap
        ||Interval::exact(z[axis].lo).sub(Interval::exact(a[axis].hi)).lo>gap)
}
type MeasuredFace=([Point;3],f64,[Interval;3]);
fn measured_triangles(patch:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<MeasuredFace>>{
    let p=patch["geometry"]["vertices"].as_array().ok_or("E_INTEGRITY: measured supplemental triangle positions")?;
    let rays=patch["actualSourceVertexRays"].as_array().filter(|v|v.len()==p.len())
        .ok_or("E_INTEGRITY: every actual supplemental vertex must retain its uncertainty")?;
    let faces=patch["geometry"]["triangles"].as_array().filter(|v|!v.is_empty())
        .ok_or("E_INTEGRITY: actual measured supplemental triangle incidence")?;
    b.reserve(u64::try_from(faces.len())?.checked_mul(192).ok_or("E_LIMIT: actual supplemental triangle proof workspace")?)?;
    let mut result=Vec::new();result.try_reserve_exact(faces.len())?;
    for row in faces{
        b.charge(72,c)?;
        let corners=row.as_array().filter(|v|v.len()==3).ok_or("E_INTEGRITY: measured three-corner face")?;
        let mut points=[[0.;3];3];let mut error=0f64;
        for i in 0..3{
            let index=count(&corners[i])?;
            points[i]=super::super::tuple::<3>(p.get(index).ok_or("E_INTEGRITY: measured native supplemental face index")?)?;
            let uncertainty=rays[index]["worldCoordinateL1UncertaintyMetres"].as_f64().filter(|v|v.is_finite()&&*v>=0.)
                .ok_or("E_INTEGRITY: admitted metric supplemental uncertainty")?;
            error=error.max(uncertainty);
        }
        let bounds=std::array::from_fn(|axis|{
            let lo=points.iter().map(|p|p[axis]).fold(f64::INFINITY,f64::min);
            let hi=points.iter().map(|p|p[axis]).fold(f64::NEG_INFINITY,f64::max);
            Interval::enclosing(lo,hi).add(Interval::enclosing(-error,error))
        });
        if bounds.iter().any(|v|!v.finite()){return Err("E_INTEGRITY: finite actual supplemental triangle envelope".into());}
        result.push((points,error,bounds));
    }
    Ok(result)
}
enum Separation{Strict,Competing,Exhausted}
fn triangle_separation(a:&Value,z:&Value,gap:f64,triangles:&mut usize,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<Separation>{
    b.with_live_scope(|b|{
        let first=measured_triangles(a,b,c)?;
        let second=measured_triangles(z,b,c)?;
        for &(one,ra,ab) in &first{for &(two,rz,zb) in &second{
            b.charge(24,c)?;
            if *triangles==maximum{return Ok(Separation::Exhausted);}
            *triangles+=1;
            if separated_axis(ab,zb,gap){continue;}
            // Barycentric deformation can move any point at most the
            // maximum enrolled vertex uncertainty. Testing against the
            // outward sum proves disjoint whole patches without aligning
            // views, identifying a seam, or welding conflicting geometry.
            let enlarged=Interval::exact(ra).add(Interval::exact(gap));
            if !enlarged.finite(){return Ok(Separation::Competing);}
            if exact_triangle_envelopes(one,two,[enlarged.hi,rz],None,None,b,c)?.thickness!=Ordering::Greater{
                return Ok(Separation::Competing);
            }
        }}
        Ok(Separation::Strict)
    })
}
fn select_disjoint(primary:&Value,alternate:&[Value],maximum:usize,maximum_triangles:usize,gap:f64,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        let mut candidates=Vec::new();
        let mut envelope=Vec::new();
        for patch in primary.as_array().ok_or("E_INTEGRITY: primary exact bare-body patches")?{
            b.reserve(128)?;envelope.push((patch,measured_bounds(patch,b,c)?));
        }
        let fixed=envelope.len();
        for (i,chart) in alternate.iter().enumerate(){
            let patches=chart["patches"].as_array().ok_or("E_INTEGRITY: alternate measured fit chart patches")?;
            for (p,patch) in patches.iter().enumerate(){
                b.reserve(256)?;
                candidates.push((i,p));
                envelope.push((patch,measured_bounds(patch,b,c)?));
            }
        }
        let mut retained=Vec::new();let mut rejected=Vec::new();let mut comparisons=0usize;let mut triangles=0usize;
        let exhausted=|comparisons:usize,triangles:usize|json!({"state":"unresolved-incomplete-supplemental-spatial-verification",
            "patches":[],"comparisons":comparisons,"trianglePairsInspected":triangles,
            "allAlternateChartsRetained":true,"overlappingGeometryMerged":false});
        for (i,&(chart,patch)) in candidates.iter().enumerate(){
            let full=fixed+i;
            let mut witness=None;
            for (other,&(geometry,z)) in envelope.iter().enumerate(){
                if full==other{continue;}
                if comparisons==maximum{return Ok(exhausted(comparisons,triangles));}
                comparisons+=1;b.charge(64,c)?;
                let (candidate,a)=envelope[full];
                if separated_axis(a,z,gap){continue;}
                if maximum_triangles>0{
                    match triangle_separation(candidate,geometry,gap,&mut triangles,maximum_triangles,b,c)?{
                        Separation::Strict=>continue,
                        Separation::Exhausted=>return Ok(exhausted(comparisons,triangles)),
                        Separation::Competing=>{}
                    }
                }
                witness=Some(other);break;
            }
            b.reserve(1536)?;
            let locator=json!({"chart":chart,"patch":patch,"sourceFitPair":alternate[chart]["sourceFitPair"],
                "sourceFitBareSha256":alternate[chart]["sourceFitBareSha256"]});
            if let Some(other)=witness{
                let competing=if other<fixed{json!({"primaryPatch":other})}else{
                    let (chart,patch)=candidates[other-fixed];json!({"chart":chart,"patch":patch})
                };
                rejected.push(json!({"candidate":locator,"competesWithinUncertaintyWith":competing}));
            }else{retained.push(locator);}
        }
        let accepted=retained.len();
        Ok(json!({"state":if accepted>0{"independent-disjoint-supplemental-bare-body-available"}else{"unresolved-no-independently-separated-extra-patches"},
            "patches":retained,"overlappingAlternatives":rejected,"minimumSeparationMetres":gap,"comparisons":comparisons,
            "trianglePairsInspected":triangles,"allAlternateChartsRetained":true,"overlappingGeometryMerged":false}))
    }).and_then(|result|{
        let bytes=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(bytes)?;Ok(result)
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    fn patch(x:f64)->Value{
        json!({"geometry":{"vertices":[[x,0.,1.],[x+0.5,0.,1.],[x,1.,1.]]},
            "actualSourceVertexRays":[{"worldCoordinateL1UncertaintyMetres":0.001},
                {"worldCoordinateL1UncertaintyMetres":0.001},{"worldCoordinateL1UncertaintyMetres":0.001}]})
    }
    #[test]
    fn supplemental_adds_only_disjoint_measured_extent_and_preserves_a_near_alternative(){
        let primary=json!([patch(0.)]);
        let charts=[json!({"sourceFitPair":"alternate-measured-native-view","sourceFitBareSha256":"a".repeat(64),
            "patches":[patch(0.5025),patch(2.)]})];
        let result=select_disjoint(&primary,&charts,64,0,0.001,&mut Budget::new(1<<24,1<<18),&AtomicBool::new(false)).unwrap();
        assert_eq!(result["patches"][0]["patch"],1);
        assert_eq!(result["overlappingAlternatives"][0]["candidate"]["patch"],0);
        assert_eq!(result["overlappingAlternatives"][0]["competesWithinUncertaintyWith"]["primaryPatch"],0);
        assert_eq!(result["overlappingGeometryMerged"],false);
    }
    #[test]
    fn exact_triangle_extent_separates_overlapping_broad_bounds_without_merging_charts(){
        let patch=|vertices:[[f64;3];3],error:f64|json!({
            "geometry":{"vertices":vertices,"triangles":[[0,1,2]]},
            "actualSourceVertexRays":vec![json!({"worldCoordinateL1UncertaintyMetres":error});3]
        });
        let primary=json!([patch([[0.,0.,1.],[2.,0.,1.],[0.,2.,1.]],0.001)]);
        let alternate=[[2.,2.,1.],[0.5,2.,1.],[2.,0.5,1.]];
        let chart=|error|[json!({"sourceFitPair":"other-exact-camera", "patches":[patch(alternate,error)]})];
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<23);
        let broad=select_disjoint(&primary,&chart(0.001),64,0,0.01,&mut b,&c).unwrap();
        assert_eq!(broad["patches"],json!([]));
        let exact=select_disjoint(&primary,&chart(0.001),64,1,0.01,&mut b,&c).unwrap();
        assert_eq!(exact["patches"][0]["patch"],0);
        assert_eq!(exact["trianglePairsInspected"],1);
        assert_eq!(exact["overlappingGeometryMerged"],false);
        let with_large_uncertainty=select_disjoint(&primary,&chart(0.4),64,1,0.01,&mut b,&c).unwrap();
        assert_eq!(with_large_uncertainty["patches"],json!([]));
    }

    #[test]
    fn bounded_supplement_never_uses_an_incomplete_disjoint_proof(){
        let primary=json!([patch(0.)]);
        let charts=[json!({"sourceFitPair":"fresh","patches":[patch(2.),patch(4.)]})];
        let result=select_disjoint(&primary,&charts,1,0,0.001,&mut Budget::new(1<<24,1<<18),&AtomicBool::new(false)).unwrap();
        assert_eq!(result["state"],"unresolved-incomplete-supplemental-spatial-verification");
        assert!(result["patches"].as_array().unwrap().is_empty());
    }
}
