//! Actual linear-isovalue extraction, manifold incidence, exact intersection
//! checks and complete piecewise-field free-space inspection.
use super::*;
use tree::{Tree,Grid};
use solve::Solution;
fn edge(a:usize,z:usize)->[usize;2]{if a<z{[a,z]}else{[z,a]}}
fn clear_segment(tree:&Tree,grid:&Grid,solution:&Solution,ray:&Ray,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<usize>{
    let leaves=tree.segment_cells(ray.origin,ray.end,p.free_cells,b,c)?;let delta=sub(ray.end,ray.origin);let mut tested=0;
    for cell in leaves{for &index in grid.by_cell.get(&cell).ok_or("E_INVARIANT: actual ray finite elements")?{b.charge(96,c)?;let tet=&grid.tetrahedra[index];
        let origin=sub(ray.origin,grid.points[tet.nodes[0]]);let mut phi=[0.;4];let mut d=[0.;4];for i in 1..4{phi[i]=dot(tet.gradients[i],origin);d[i]=dot(tet.gradients[i],delta);}phi[0]=1.-phi[1]-phi[2]-phi[3];d[0]=-d[1]-d[2]-d[3];
        if phi.iter().chain(d.iter()).any(|v|!v.is_finite()){return Err("E_NUMERIC: finite free-space simplex intersection".into());}
        let(mut lo,mut hi)=(0f64,1f64);let mut outside=false;for i in 0..4{if d[i]==0.{if phi[i]< -p.barycentric{outside=true;break;}}
            else{let crossing=(-p.barycentric-phi[i])/d[i];if d[i]>0.{lo=lo.max(crossing);}else{hi=hi.min(crossing);}}}
        if outside||lo>hi{continue;}tested+=1;for t in [lo,hi]{let potential=(0..4).map(|i|(phi[i]+d[i]*t)*solution.values[tet.nodes[i]]).sum::<f64>();
            if !potential.is_finite()||potential>=p.iso-p.field_separation{return Err("E_UNACCEPTED: actual frozen reconstructed field occupies a source free-space interval".into());}}
    }}Ok(tested)
}

// Cast against emitted triangles, never against the fitted potential.
pub(super) enum DepthHit{Miss,Outside,Unresolved,Exact{hit:crate::native_geometry::Hit,error:f64}}

pub(super) fn checked_depth_hit(h:&crate::native_geometry::Bvh,origin:Point,point:Point,sigma:f64,limit:f64,
    b:&mut Budget,c:&AtomicBool)->Result<DepthHit>{
    use crate::native_geometry::{Interval,Ray};
    b.charge(64,c)?;
    let direction=sub(point,origin);
    let distance=norm(direction);
    if !distance.is_finite()||distance<=0.{return Err("E_CAMERA: unresolved held-out mesh verification ray".into());}
    if !sigma.is_finite()||!limit.is_finite()||sigma<=0.||limit<=0.{
        return Err("E_EVIDENCE: finite positive original depth uncertainty".into());
    }
    let (_,origin_separated)=crate::native_geometry::exact_measured_ray_enclosure(direction,[0.,0.],sigma,limit,b,c)?;
    if !origin_separated{return Ok(DepthHit::Unresolved);}
    let Some(hit)=h.closest(Ray{origin,direction},Interval::open(0.,f64::INFINITY),&[],b,c)?else{return Ok(DepthHit::Miss);};
    if hit.parameter_bounds.iter().any(|v|!v.is_finite()){return Ok(DepthHit::Unresolved);}
    let (within,outside)=crate::native_geometry::exact_measured_ray_enclosure(direction,hit.parameter_bounds,sigma,limit,b,c)?;
    if outside{return Ok(DepthHit::Outside);}
    if !within{return Ok(DepthHit::Unresolved);}
    if !hit.front_facing{
        // At tied edges, index order cannot settle the observed orientation.
        return Ok(if hit.barycentric_bounds.iter().all(|v|v[0]>0.){DepthHit::Outside}else{DepthHit::Unresolved});
    }
    let error=(hit.parameter_bounds[0]-1.).abs().max((hit.parameter_bounds[1]-1.).abs());
    Ok(DepthHit::Exact{hit,error:finite(error*distance/sigma)?})
}

fn depth_hit(h:&crate::native_geometry::Bvh,origin:Point,point:Point,sigma:f64,limit:f64,
    b:&mut Budget,c:&AtomicBool)->Result<f64>{
    match checked_depth_hit(h,origin,point,sigma,limit,b,c)?{
        DepthHit::Miss=>Err("E_UNACCEPTED: extracted surface misses an observed held-out depth pixel".into()),
        DepthHit::Outside=>Err("E_UNACCEPTED: actual first-hit depth or orientation disagrees with a held-out original".into()),
        DepthHit::Unresolved=>Err("E_UNRESOLVED: original first-hit tolerance or orientation not provable".into()),
        DepthHit::Exact{error,..}=>Ok(error),
    }
}

// Cell proximity is not face evidence. Retain a fitted original only on
// the interior of the unique frontmost triangle actually hit by that ray.
// Edge/vertex ties deliberately leave the involved faces unattributed.
fn bind_measured_fit_faces(h:&crate::native_geometry::Bvh,samples:&[Sample],domain:Domain,limit:f64,
    b:&mut Budget,c:&AtomicBool)->Result<(BTreeSet<usize>,Value)>{
    let mut supported=BTreeSet::new();
    let mut hits=Vec::new();
    let mut ambiguous=0usize;
    let mut no_binding=0usize;
    for sample in samples.iter().filter(|s|!s.heldout){
        b.charge(8,c)?;
        let Some(origin)=sample.depth_camera else{continue;};
        let point=domain.world(sample.point)?;
        let sigma=finite(sample.sigma*domain.size)?;
        match checked_depth_hit(h,origin,point,sigma,limit,b,c)?{
            DepthHit::Exact{hit,error} if hit.barycentric_bounds.iter().all(|axis|axis[0]>0.)=>{
                supported.insert(hit.index);
                hits.push(json!({"face":hit.index,"source":sample.source,"pixel":sample.pixel,
                    "barycentric":hit.barycentric,"barycentricEnclosure":hit.barycentric_bounds,
                    "pointMetres":point,"errorSigma":error}));
            }
            DepthHit::Exact{..}|DepthHit::Unresolved=>ambiguous+=1,
            DepthHit::Miss|DepthHit::Outside=>no_binding+=1,
        }
    }
    Ok((supported,json!({"hits":hits,"unattributedBoundaryHits":ambiguous,"incompatibleOrMissedOriginals":no_binding,
        "scope":"measured fitting-ray correspondence only, not held-out evidence or semantic identity"})))
}

fn independent_depth_hits(h:&crate::native_geometry::Bvh,samples:&[Sample],domain:Domain,limit:f64,
    b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{
    let mut worst=0f64;
    let mut rays=Vec::new();
    for sample in samples.iter().filter(|s|s.heldout){
        let origin=sample.depth_camera.ok_or("E_EVIDENCE: missing original held-out camera for actual surface depth")?;
        let point=domain.world(sample.point)?;
        let sigma=finite(sample.sigma*domain.size)?;
        let error=depth_hit(h,origin,point,sigma,limit,b,c)?;
        worst=worst.max(error);
        rays.push(json!({"originalSourceIndex":sample.source,"originalPixel":sample.pixel,
            "cameraMetres":origin,"pointMetres":point,"coordinateSigmaMetres":sigma}));
    }
    if rays.is_empty(){return Err("E_EVIDENCE: actual held-out depth first-hit support is empty".into());}
    Ok((json!({"verifiedHits":rays.len(),"maximumErrorSigma":worst,"allowedErrorSigma":limit,
        "scope":"actual calibrated frontmost hit of the frozen extracted triangles","heldoutUsedForFit":false}),
        json!({"maximumErrorSigma":limit,"originalHeldoutRays":rays})))
}

pub(super) fn observe_reopened_depth(witness:&Value,triangles:&[[Point;3]],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let rays=array(&witness["originalHeldoutRays"])?;
    let free=witness.get("originalFreeSpaceRays").map(array).transpose()?.map_or(&[][..],Vec::as_slice);
    let limit=positive(&witness["maximumErrorSigma"])?;
    if rays.is_empty()||triangles.is_empty(){return Err("E_EVIDENCE: original held-out rays and actual reopened triangles required".into());}
    b.with_live_scope(|b|{
        let all=rays.len().checked_add(free.len()).ok_or("E_LIMIT: reopened original depth and free-space witnesses")?;
        b.reserve(u64::try_from(all)?.checked_mul(128).ok_or("E_LIMIT: decoded depth observation uniqueness")?)?;
        let h=crate::native_geometry::Bvh::build(triangles.len(),8,|i|Ok(triangles[i]),b,c)?;
        let decoded_laminar=if let Some(spec)=witness.get("originalLaminarTopology"){
            let checked=completion::observe_reopened_laminar(spec,triangles,&h,b,c)?;
            b.reserve(crate::native_program::value_bytes(&checked,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            checked
        }else{Value::Null};
        let mut retained=BTreeMap::new();
        let mut worst=0f64;
        for ray in rays{
            b.charge(32,c)?;
            let origin=vector(&ray["cameraMetres"])?;
            if retained.insert((count(&ray["originalSourceIndex"])?,count(&ray["originalPixel"])?),origin).is_some(){
                return Err("E_EVIDENCE: duplicate retained original first-hit ray".into());
            }
            let error=depth_hit(&h,origin,vector(&ray["pointMetres"])?,
                positive(&ray["coordinateSigmaMetres"])?,limit,b,c)?;
            worst=worst.max(error);
        }
        let mut cavity_origins=0usize;let mut island_origins=0usize;
        let mut shell_ids=BTreeSet::new();
        for (key,hit_key,verified) in [
            ("originalCavityInteriorWitnesses","independentOriginalInteriorFirstHits",&mut cavity_origins),
            ("originalNestedIslandExteriorWitnesses","independentOriginalAdjacentVoidFirstHits",&mut island_origins),
        ]{
            use crate::native_geometry::ShellLocation;
            let Some(shells)=witness.get(key) else{continue};
            for shell in array(shells)?{
                b.charge(32,c)?;
                let id=count(&shell["shellIndex"])?;
                let cameras=array(&shell[hit_key])?;
                if cameras.len()!=2||shell_ids.contains(&id)||cameras[0]["source"]==cameras[1]["source"]||
                    cameras[0]["cameraMetres"]==cameras[1]["cameraMetres"]{
                    return Err("E_EVIDENCE: each nested boundary needs distinct retained adjacent-void first-hit originals".into());
                }
                b.reserve(112)?;shell_ids.insert(id);
                for camera in cameras{
                    let key=(count(&camera["source"])?,count(&camera["originalPixel"])?);
                    let origin=vector(&camera["cameraMetres"])?;
                    if retained.get(&key)!=Some(&origin)||
                        h.strict_oriented_shell_location(origin,&completion::SHELL_RAYS,true,b,c)?.0!=ShellLocation::Outside{
                        return Err("E_UNACCEPTED: actual reopened winding does not preserve the original nested-boundary camera's material-free location".into());
                    }
                    *verified+=1;
                }
            }
            if *verified==0{return Err("E_EVIDENCE: a retained nested-boundary proof needs original camera witnesses".into());}
        }
        let mut seen=BTreeSet::new();
        for ray in free{
            b.charge(32,c)?;
            if !seen.insert((count(&ray["originalSourceIndex"])?,count(&ray["originalPixel"])?)){
                return Err("E_EVIDENCE: duplicate retained original free-space interval".into());
            }
            let origin=vector(&ray["cameraMetres"])?;
            let direction=sub(vector(&ray["endMetres"])?,origin);
            if direction==[0.;3]||direction.iter().any(|d|!d.is_finite()){
                return Err("E_EVIDENCE: proper retained original free-space interval".into());
            }
            let query=crate::native_geometry::Ray{origin,direction};
            if h.closest(query,crate::native_geometry::Interval::closed(0.,1.),&[],b,c)?.is_some(){
                return Err("E_UNACCEPTED: actual reopened geometry contradicts an original free-space interval".into());
            }
        }
        Ok(json!({"verifiedHits":rays.len(),"maximumErrorSigma":worst,"allowedErrorSigma":limit,"verifiedFreeSpaceRays":free.len(),
            "verifiedOriginalCavityCameraLocations":cavity_origins,"verifiedOriginalIslandCameraLocations":island_origins,
            "verifiedLaminarTopology":decoded_laminar,"scope":"actual reopened visible triangles compared to original held-out depths"}))
    })
}

pub(super) fn surface(tree:&Tree,grid:&Grid,solution:&Solution,evidence:&Evidence,domain:Domain,original:&Value,role:&str,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let mut vertices=Vec::<Point>::new();let mut coordinates=Vec::<Point>::new();let mut faces=Vec::<[usize;3]>::new();let mut cells=Vec::new();let mut crossings=BTreeMap::<[usize;2],usize>::new();
    fn crossing(a:usize,z:usize,grid:&Grid,solution:&Solution,domain:Domain,p:&Policy,crossings:&mut BTreeMap<[usize;2],usize>,vertices:&mut Vec<Point>,coordinates:&mut Vec<Point>,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        b.charge(24,c)?;let key=edge(a,z);if let Some(&id)=crossings.get(&key){return Ok(id);}let a=key[0];let z=key[1];let low=solution.values[a];let high=solution.values[z];let t=(p.iso-low)/(high-low);
        if !t.is_finite()||t<=0.||t>=1.{return Err("E_NUMERIC: unresolved exact chosen-isovalue crossing".into());}
        let point=add(scale(grid.points[a],1.-t),scale(grid.points[z],t));let id=vertices.len();if id>=p.vertices{return Err("E_LIMIT: complete explicit Poisson vertex set".into());}
        coordinates.push(point);vertices.push(domain.world(point)?);crossings.insert(key,id);Ok(id)
    }
    for tet in &grid.tetrahedra{b.charge(32,c)?;let positive=tet.nodes.into_iter().filter(|i|solution.values[*i]>p.iso).collect::<Vec<_>>();if positive.is_empty()||positive.len()==4{continue;}
        if tet.nodes.iter().any(|i|(solution.values[*i]-p.iso).abs()<=p.field_separation){return Err("E_UNRESOLVED: chosen isovalue intersects an unresolved finite-element vertex; retain the hypothesis rather than silently move the isovalue".into());}
        let negative=tet.nodes.into_iter().filter(|i|solution.values[*i]<p.iso).collect::<Vec<_>>();
        let edges:Vec<[usize;2]>=match positive.len(){1=>negative.iter().map(|z|[positive[0],*z]).collect(),3=>positive.iter().map(|a|[*a,negative[0]]).collect(),
            2=>vec![[positive[0],negative[0]],[positive[0],negative[1]],[positive[1],negative[1]],[positive[1],negative[0]]],_=>return Err("E_INVARIANT: actual tetrahedron sign partition".into())};
        let mut polygon=Vec::new();for e in edges{polygon.push(crossing(e[0],e[1],grid,solution,domain,p,&mut crossings,&mut vertices,&mut coordinates,b,c)?);}
        let gradient=(0..4).fold([0.;3],|a,i|add(a,scale(tet.gradients[i],solution.values[tet.nodes[i]])));
        for i in 1..polygon.len()-1{b.charge(32,c)?;if faces.len()>=p.faces{return Err("E_LIMIT: complete explicit Poisson face set".into());}let mut triangle=[polygon[0],polygon[i],polygon[i+1]];let point=triangle.map(|v|coordinates[v]);let n=cross(sub(point[1],point[0]),sub(point[2],point[0]));
            let area=norm(n);if !area.is_finite()||area<=p.min_area{return Err("E_RESOLUTION: extracted actual surface has a degenerate or unresolved face".into());}
            let orientation=dot(n,gradient);if !orientation.is_finite()||orientation==0.{return Err("E_NUMERIC: actual extracted field orientation".into());}if orientation>0.{triangle.swap(1,2);}faces.push(triangle);cells.push(tet.cell);
        }
    }
    if vertices.is_empty()||faces.is_empty(){return Err("E_UNACCEPTED: fitted potential has no actual explicit surface at the chosen isovalue".into());}
    // Independently derive link topology and Euler genus from the actual
    // extracted face indices before reporting a native solid candidate.
    let topology=crate::owned_surface_edit::inspect_closed_topology(&faces,b,c)?;
    let mut normals=vec![[0.;3];vertices.len()];let mut volume=0.;
    for face in &faces{b.charge(48,c)?;let points=face.map(|v|coordinates[v]);let n=cross(sub(points[1],points[0]),sub(points[2],points[0]));volume=finite(volume+dot(points[0],cross(points[1],points[2]))/6.)?;
        for &index in face{normals[index]=add(normals[index],n);}
    }
    if volume<p.minimum_component_volume{return Err("E_UNACCEPTED: unresolved or inverted reconstructed solid volume".into());}
    for n in &mut normals{b.charge(8,c)?;let length=norm(*n);if !length.is_finite()||length==0.{return Err("E_GEOMETRY: extracted smooth normal is unresolved".into());}*n=scale(*n,1./length);}
    let hierarchy=crate::native_geometry::Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|v|vertices[v])),b,c)?;
    let inspect=(||->Result<(usize,Vec<Value>,Value,Value,Option<(BTreeSet<usize>,Value)>)>{let(tested,findings)=hierarchy.surface_intersections(&faces,p.pairs,1,b,c)?;if !findings.is_empty(){return Err("E_GEOMETRY: actual extracted world surface intersects itself".into());}
        let mut checks=Vec::new();for ray in &evidence.rays{let elements=clear_segment(tree,grid,solution,ray,p,b,c)?;let origin=domain.world(ray.origin)?;let end=domain.world(ray.end)?;
            let direction=sub(end,origin);if direction.iter().all(|v|*v==0.){return Err("E_NUMERIC: unresolved actual source free-space interval".into());}
            let hit=hierarchy.closest(crate::native_geometry::Ray{origin,direction},crate::native_geometry::Interval::closed(0.,1.),&[],b,c)?;
            if hit.is_some(){return Err("E_UNACCEPTED: actual extracted surface intersects source free space".into());}
            checks.push(json!({"source":ray.source,"pixel":ray.pixel,"partition":if ray.heldout{"heldout"}else{"fit"},"elements":elements,
                "piecewisePotentialClear":true,"actualTransverseMeshIntersection":false}));
        }
        let (depth_hits,depth_witness)=match p.closed_heldout_first_hit_sigma{
            Some(limit)=>independent_depth_hits(&hierarchy,&evidence.samples,domain,limit,b,c)?,
            None=>(Value::Null,Value::Null),
        };
        let fit_faces=match p.closed_heldout_first_hit_sigma{
            Some(limit)=>Some(bind_measured_fit_faces(&hierarchy,&evidence.samples,domain,limit,b,c)?),
            None=>None,
        };
        Ok((tested,checks,depth_hits,depth_witness,fit_faces))
    })();b.release(hierarchy.resident_bytes());let(tested,free,depth_hits,depth_witness,fit_faces)=inspect?;
    let mut support=BTreeMap::<usize,Vec<Value>>::new();for sample in evidence.samples.iter().filter(|s|!s.heldout){let cell=tree.locate(sample.point,b,c)?;
        support.entry(cell).or_default().push(json!({"source":sample.source,"pixel":sample.pixel,"point":sample.point,"normal":sample.normal,"sigma":sample.sigma,"confidence":sample.weight}));}
    let (status,fit_correspondence) = match fit_faces{
        Some((faces,proof))=>(cells.iter().enumerate().map(|(face,_)|
            if faces.contains(&face){"measured-first-hit-fit"}else{"constructed-completion"}).collect::<Vec<_>>(),proof),
        None=>(cells.iter().map(|cell|if support.contains_key(cell){"sample-supported-fit"}else{"constructed-completion"}).collect::<Vec<_>>(),Value::Null),
    };
    let completion=status.iter().filter(|v|**v=="constructed-completion").count();
    Ok(json!({"component":{"id":original["id"],"vertices":vertices,"triangles":faces,"normals":normals,"uv":vec![[0.;2];coordinates.len()],
            "material":original["material"],"weights":[],"joint_indices":[],"faceLabels":vec![role;cells.len()],
            "reconstructionEvidence":{"faceIndexSpace":"original extracted faces; later retopology uses the actual sourceFaces ancestry map","faceCells":cells,"faceState":status,"measuredFitFaceCorrespondence":fit_correspondence,"samplesByCell":support.iter().map(|(cell,samples)|json!({"cell":cell,"samples":samples})).collect::<Vec<_>>(),
                "canonicalFact":false,"unobservedRegionAuthority":"constructed completion, not recovered observation"}},
        "closedDepthWitness":depth_witness,
        "report":{"vertices":coordinates.len(),"faces":cells.len(),"normalizedSignedVolume":volume,"worldVolume":finite(volume*domain.size.powi(3))?,
            "chosenIsovalue":p.iso,"sharedCrossingEdges":crossings.len(),"exactSelfIntersectionPairChecks":tested,"closedOrientedEdgeIncidence":true,
            "freeSpace":free,"independentOriginalFirstHitDepth":depth_hits,"constructedCompletionFaces":completion,"sourceSupportedFitFaces":cells.len()-completion,
            "closedVertexLinkTopology":true,"connectedComponents":topology[0],"boundaryLoops":topology[1],"genusSum":topology[2],
            "uvAcceptance":"requires separately authored actual surface preparation","independentAcceptance":"pending"}}))
}

#[cfg(test)]
mod future_independent_first_hit_fixtures{
    use super::*;

    #[test]
    fn exact_boundary_rounding_is_neither_a_match_nor_a_contradiction()->Result<()>{
        use crate::native_geometry::{Bvh,exact_measured_ray_enclosure};
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<27,1<<28);
        let unit=[0.,0.,1.];
        assert_eq!(exact_measured_ray_enclosure(unit,[1.,1.25],0.25,1.,&mut b,&c)?,(true,false));
        assert_eq!(exact_measured_ray_enclosure(unit,[1.25,1.5],0.25,1.,&mut b,&c)?,(false,false));
        assert_eq!(exact_measured_ray_enclosure(unit,[1.5,1.625],0.25,1.,&mut b,&c)?,(false,true));
        let origin=[0.25,0.25,0.];let observed=[0.25,0.25,0.75];
        for (z,state) in [(0.875,"match"),(1.,"unresolved"),(1.125,"outside")]{
            let surface=Bvh::build(1,8,|_|Ok([[0.,0.,z],[0.,1.,z],[1.,0.,z]]),&mut b,&c)?;
            let hit=checked_depth_hit(&surface,origin,observed,0.25,1.,&mut b,&c)?;
            let actual=match hit{DepthHit::Exact{..}=>"match",DepthHit::Unresolved=>"unresolved",DepthHit::Outside=>"outside",DepthHit::Miss=>"miss"};
            assert_eq!(actual,state);
            b.release(surface.resident_bytes());
        }
        Ok(())
    }

    #[test]
    fn measured_surface_depth_rejects_an_earlier_surface_at_the_same_pixel()->Result<()>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<27,1<<28);
        let domain=Domain{origin:[0.;3],size:1.};
        let sheet=|z|[[0.,0.,z],[0.,1.,z],[1.,0.,z]];
        let observed=Sample{point:[0.25,0.25,0.75],depth_camera:Some([0.25,0.25,-0.25]),
            normal:[0.,0.,-1.],sigma:0.001,area:1.,weight:1.,source:9,pixel:7,heldout:true};
        let isolated=crate::native_geometry::Bvh::build(1,8,|_|Ok(sheet(0.75)),&mut b,&c)?;
        let (supported,witness)=independent_depth_hits(&isolated,std::slice::from_ref(&observed),domain,2.,&mut b,&c)?;
        assert_eq!(supported["verifiedHits"],1);
        assert_eq!(supported["maximumErrorSigma"],0.);
        assert_eq!(observe_reopened_depth(&witness,&[sheet(0.75)],&mut b,&c)?["verifiedHits"],1);
        assert!(observe_reopened_depth(&witness,&[sheet(0.753)],&mut b,&c).is_err());
        assert!(observe_reopened_depth(&witness,&[sheet(0.75),sheet(0.25)],&mut b,&c).is_err());
        let mut fitting=observed.clone();fitting.heldout=false;
        let (linked,proof)=bind_measured_fit_faces(&isolated,std::slice::from_ref(&fitting),domain,2.,&mut b,&c)?;
        assert_eq!(linked,BTreeSet::from([0]));
        assert_eq!(proof["hits"][0]["pixel"],7);
        fitting.depth_camera=Some([0.5,0.5,-0.25]);fitting.point=[0.5,0.5,0.75];
        let (unattributed,tied)=bind_measured_fit_faces(&isolated,&[fitting],domain,2.,&mut b,&c)?;
        assert!(unattributed.is_empty());
        assert_eq!(tied["unattributedBoundaryHits"],1);
        let obscured=crate::native_geometry::Bvh::build(2,8,|i|Ok(sheet(if i==0{0.75}else{0.25})),&mut b,&c)?;
        let error=independent_depth_hits(&obscured,std::slice::from_ref(&observed),domain,2.,&mut b,&c).unwrap_err();
        assert!(error.to_string().contains("disagrees"));
        let missing=crate::native_geometry::Bvh::build(1,8,|_|Ok(sheet(0.75).map(|p|[p[0]+2.,p[1],p[2]])),&mut b,&c)?;
        assert!(independent_depth_hits(&missing,&[observed],domain,2.,&mut b,&c).unwrap_err().to_string().contains("misses"));
        Ok(())
    }
}
