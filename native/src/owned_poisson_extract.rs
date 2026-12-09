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

// Cast against the emitted triangles, not the producer's fitted potential.
fn independent_depth_hits(h:&crate::native_geometry::Bvh,samples:&[Sample],domain:Domain,limit:f64,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    use crate::native_geometry::{Interval,Ray};
    let mut tested=0usize;
    let mut worst=0f64;
    for sample in samples.iter().filter(|s|s.heldout){
        b.charge(64,c)?;
        let origin=sample.depth_camera.ok_or("E_EVIDENCE: missing original held-out camera for actual surface depth")?;
        let direction=sub(domain.world(sample.point)?,origin);
        let distance=norm(direction);
        if !distance.is_finite()||distance<=0.{return Err("E_CAMERA: unresolved held-out mesh verification ray".into());}
        let world_sigma=finite(sample.sigma*domain.size)?;
        let radius=finite(limit*world_sigma/distance)?;
        if radius<=0.||radius>=1.{return Err("E_EVIDENCE: held-out depth interval cannot exclude the camera".into());}
        let inner_radius=f64::from_bits(radius.to_bits()-1);
        let lo=f64::from_bits((1.-inner_radius).to_bits()+1);
        let hi=f64::from_bits((1.+inner_radius).to_bits()-1);
        let hit=h.closest(Ray{origin,direction},Interval::open(0.,f64::INFINITY),&[],b,c)?
            .ok_or("E_UNACCEPTED: extracted surface misses an observed held-out depth pixel")?;
        if !hit.front_facing||hit.parameter_bounds[0]<lo||hit.parameter_bounds[1]>hi{
            return Err(format!("E_UNACCEPTED: extracted first-hit depth or orientation disagrees with held-out source {} pixel {}",sample.source,sample.pixel).into());
        }
        let error=(hit.parameter_bounds[0]-1.).abs().max((hit.parameter_bounds[1]-1.).abs());
        worst=worst.max(finite(error*distance/world_sigma)?);
        tested=tested.checked_add(1).ok_or("E_LIMIT: independent depth hit count")?;
    }
    if tested==0{return Err("E_EVIDENCE: actual held-out depth first-hit support is empty".into());}
    Ok(json!({"verifiedHits":tested,"maximumErrorSigma":worst,"allowedErrorSigma":limit,
        "scope":"actual calibrated frontmost hit of the frozen extracted triangles",
        "heldoutUsedForFit":false}))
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
    let mut incidence=BTreeMap::<[usize;2],Vec<(usize,usize)>>::new();let mut normals=vec![[0.;3];vertices.len()];let mut volume=0.;
    for face in &faces{b.charge(48,c)?;let points=face.map(|v|coordinates[v]);let n=cross(sub(points[1],points[0]),sub(points[2],points[0]));volume=finite(volume+dot(points[0],cross(points[1],points[2]))/6.)?;
        for i in 0..3{incidence.entry(edge(face[i],face[(i+1)%3])).or_default().push((face[i],face[(i+1)%3]));normals[face[i]]=add(normals[face[i]],n);}}
    if incidence.values().any(|uses|uses.len()!=2||uses[0].0!=uses[1].1||uses[0].1!=uses[1].0){return Err("E_TOPOLOGY: extracted solid must have actual closed oriented two-face edge incidence".into());}
    if volume<p.minimum_component_volume{return Err("E_UNACCEPTED: unresolved or inverted reconstructed solid volume".into());}
    for n in &mut normals{b.charge(8,c)?;let length=norm(*n);if !length.is_finite()||length==0.{return Err("E_GEOMETRY: extracted smooth normal is unresolved".into());}*n=scale(*n,1./length);}
    let hierarchy=crate::native_geometry::Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|v|vertices[v])),b,c)?;
    let inspect=(||->Result<(usize,Vec<Value>,Value)>{let(tested,findings)=hierarchy.surface_intersections(&faces,p.pairs,1,b,c)?;if !findings.is_empty(){return Err("E_GEOMETRY: actual extracted world surface intersects itself".into());}
        let mut checks=Vec::new();for ray in &evidence.rays{let elements=clear_segment(tree,grid,solution,ray,p,b,c)?;let origin=domain.world(ray.origin)?;let end=domain.world(ray.end)?;
            let direction=sub(end,origin);if direction.iter().all(|v|*v==0.){return Err("E_NUMERIC: unresolved actual source free-space interval".into());}
            let hit=hierarchy.closest(crate::native_geometry::Ray{origin,direction},crate::native_geometry::Interval::closed(0.,1.),&[],b,c)?;
            if hit.is_some(){return Err("E_UNACCEPTED: actual extracted surface intersects source free space".into());}
            checks.push(json!({"source":ray.source,"pixel":ray.pixel,"partition":if ray.heldout{"heldout"}else{"fit"},"elements":elements,
                "piecewisePotentialClear":true,"actualTransverseMeshIntersection":false}));
        }
        let depth_hits=match p.closed_heldout_first_hit_sigma{
            Some(limit)=>independent_depth_hits(&hierarchy,&evidence.samples,domain,limit,b,c)?,
            None=>Value::Null,
        };
        Ok((tested,checks,depth_hits))
    })();b.release(hierarchy.resident_bytes());let(tested,free,depth_hits)=inspect?;
    let mut support=BTreeMap::<usize,Vec<Value>>::new();for sample in evidence.samples.iter().filter(|s|!s.heldout){let cell=tree.locate(sample.point,b,c)?;
        support.entry(cell).or_default().push(json!({"source":sample.source,"pixel":sample.pixel,"point":sample.point,"normal":sample.normal,"sigma":sample.sigma,"confidence":sample.weight}));}
    let status=cells.iter().map(|cell|if support.contains_key(cell){"sample-supported-fit"}else{"constructed-completion"}).collect::<Vec<_>>();let completion=status.iter().filter(|v|**v=="constructed-completion").count();
    Ok(json!({"component":{"id":original["id"],"vertices":vertices,"triangles":faces,"normals":normals,"uv":vec![[0.;2];coordinates.len()],
            "material":original["material"],"weights":[],"joint_indices":[],"faceLabels":vec![role;cells.len()],
            "reconstructionEvidence":{"faceIndexSpace":"original extracted faces; later retopology uses the actual sourceFaces ancestry map","faceCells":cells,"faceState":status,"samplesByCell":support.iter().map(|(cell,samples)|json!({"cell":cell,"samples":samples})).collect::<Vec<_>>(),
                "canonicalFact":false,"unobservedRegionAuthority":"constructed completion, not recovered observation"}},
        "report":{"vertices":coordinates.len(),"faces":cells.len(),"normalizedSignedVolume":volume,"worldVolume":finite(volume*domain.size.powi(3))?,
            "chosenIsovalue":p.iso,"sharedCrossingEdges":crossings.len(),"exactSelfIntersectionPairChecks":tested,"closedOrientedEdgeIncidence":true,
            "freeSpace":free,"independentOriginalFirstHitDepth":depth_hits,"constructedCompletionFaces":completion,"sourceSupportedFitFaces":cells.len()-completion,
            "fullVertexLinkTopologyAndUVAcceptance":"subsequent mandatory surface preparation","independentAcceptance":"pending"}}))
}

#[cfg(test)]
mod future_independent_first_hit_fixtures{
    use super::*;

    #[test]
    fn measured_surface_depth_rejects_an_earlier_surface_at_the_same_pixel()->Result<()>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<27,1<<28);
        let domain=Domain{origin:[0.;3],size:1.};
        let sheet=|z|[[0.,0.,z],[0.,1.,z],[1.,0.,z]];
        let observed=Sample{point:[0.25,0.25,0.75],depth_camera:Some([0.25,0.25,-0.25]),
            normal:[0.,0.,-1.],sigma:0.001,area:1.,weight:1.,source:9,pixel:7,heldout:true};
        let isolated=crate::native_geometry::Bvh::build(1,8,|_|Ok(sheet(0.75)),&mut b,&c)?;
        let supported=independent_depth_hits(&isolated,std::slice::from_ref(&observed),domain,2.,&mut b,&c)?;
        assert_eq!(supported["verifiedHits"],1);
        assert_eq!(supported["maximumErrorSigma"],0.);
        let obscured=crate::native_geometry::Bvh::build(2,8,|i|Ok(sheet(if i==0{0.75}else{0.25})),&mut b,&c)?;
        let error=independent_depth_hits(&obscured,std::slice::from_ref(&observed),domain,2.,&mut b,&c).unwrap_err();
        assert!(error.to_string().contains("source 9 pixel 7"));
        let missing=crate::native_geometry::Bvh::build(1,8,|_|Ok(sheet(0.75).map(|p|[p[0]+2.,p[1],p[2]])),&mut b,&c)?;
        assert!(independent_depth_hits(&missing,&[observed],domain,2.,&mut b,&c).unwrap_err().to_string().contains("misses"));
        Ok(())
    }
}
