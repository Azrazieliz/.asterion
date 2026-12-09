//! Actual bounded chart cutting, positive weighted harmonic maps and measured
//! distortion. Chart coordinates replace no geometry, skin or source identity.
//! Bad charts are split only while the explicit seam and chart budgets allow.
use super::*;

struct Chart{vertices:Vec<usize>,faces:Vec<usize>,triangles:Vec<[usize;3]>,uv:Vec<[f64;2]>,boundary:Vec<usize>,iterations:usize,residual:f64,
    stretch:f64,area_ratio:f64}
fn connected_groups(mesh:&Mesh,t:&Topology,limit:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Vec<usize>>>{
    let mut adjacency=vec![Vec::new();mesh.faces.len()];for(e,uses)in &t.edges{b.charge(1,c)?;if uses.len()==2&&!mesh.features.contains_key(e){adjacency[uses[0].face].push(uses[1].face);adjacency[uses[1].face].push(uses[0].face);}}
    let mut seen=vec![false;mesh.faces.len()];let mut groups=Vec::new();
    for root in 0..mesh.faces.len(){if seen[root]{continue;}let mut queue=VecDeque::from([root]);let mut group=Vec::new();
        while let Some(i)=queue.pop_front(){b.charge(1,c)?;if seen[i]{continue;}seen[i]=true;group.push(i);
            if group.len()==limit{break;}for &next in &adjacency[i]{if !seen[next]{queue.push_back(next);}}}
        groups.push(group);
    }Ok(groups)
}
fn multiply(diagonal:&[f64],edges:&[(usize,usize,f64)],value:&[[f64;2]],b:&mut Budget,c:&AtomicBool)->Result<Vec<[f64;2]>>{
    b.charge((diagonal.len()*4+edges.len()*4)as u64,c)?;let mut result=diagonal.iter().zip(value).map(|(d,v)|[d*v[0],d*v[1]]).collect::<Vec<_>>();
    for &(a,z,w)in edges{for axis in 0..2{result[a][axis]-=w*value[z][axis];}}
    if result.iter().flatten().any(|v|!v.is_finite()){return Err("E_NUMERIC: harmonic atlas operator overflow".into());}Ok(result)
}
fn scalar_product(a:&[[f64;2]],z:&[[f64;2]])->Result<f64>{finite(a.iter().zip(z).map(|(a,z)|a[0]*z[0]+a[1]*z[1]).sum())}
fn solve(diagonal:&[f64],edges:&[(usize,usize,f64)],rhs:&[[f64;2]],p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Option<(Vec<[f64;2]>,usize,f64)>>{
    let mut value=vec![[0.;2];rhs.len()];let mut residual=rhs.to_vec();let mut direction=residual.clone();let mut square=scalar_product(&residual,&residual)?;
    let target=p.solve_tolerance*libm::sqrt(square).max(1.);let mut iterations=0;
    while libm::sqrt(square)>target&&iterations<p.iterations{iterations+=1;b.charge((rhs.len()*24)as u64,c)?;
        let projected=multiply(diagonal,edges,&direction,b,c)?;let denominator=scalar_product(&direction,&projected)?;
        if denominator<=0.{return Ok(None);}let step=square/denominator;
        for i in 0..value.len(){for axis in 0..2{value[i][axis]=finite(value[i][axis]+step*direction[i][axis])?;residual[i][axis]=finite(residual[i][axis]-step*projected[i][axis])?;}}
        let next=scalar_product(&residual,&residual)?;let beta=next/square;
        for i in 0..direction.len(){for axis in 0..2{direction[i][axis]=finite(residual[i][axis]+beta*direction[i][axis])?;}}square=next;
    }
    // Admission uses the actual final matrix residual, not the recursive CG
    // residual, whose floating-point drift is not proof of convergence.
    let projected=multiply(diagonal,edges,&value,b,c)?;let actual=libm::sqrt(projected.iter().zip(rhs).map(|(a,z)|(a[0]-z[0]).powi(2)+(a[1]-z[1]).powi(2)).sum::<f64>());
    if !actual.is_finite()||actual>target{return Ok(None);}Ok(Some((value,iterations,actual)))
}
fn metrics(mesh:&Mesh,vertices:&[usize],faces:&[[usize;3]],uv:&[[f64;2]],p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Option<(f64,f64)>>{
    let mut stretch=1f64;let mut scales=Vec::new();let mut source_area=0.;let mut target_area=0.;
    for face in faces{b.charge(128,c)?;let v=face.map(|i|mesh.vertices[vertices[i]].position);let q=face.map(|i|uv[i]);
        if crate::native_geometry::orientation_2d(q,b,c)?!=std::cmp::Ordering::Greater{return Ok(None);}
        let x=sub(v[1],v[0]);let y=sub(v[2],v[0]);let length_=length(x);let area=length(cross(x,y));
        if !length_.is_finite()||!area.is_finite()||length_==0.||area<=p.area{return Ok(None);}
        let horizontal=dot(scale(x,1./length_),y);let height=area/length_;
        let first=[(q[1][0]-q[0][0])/length_,(q[1][1]-q[0][1])/length_];
        let second=[((q[2][0]-q[0][0])-first[0]*horizontal)/height,((q[2][1]-q[0][1])-first[1]*horizontal)/height];
        let det=first[0]*second[1]-first[1]*second[0];let a=first[0]*first[0]+first[1]*first[1];let d=second[0]*second[0]+second[1]*second[1];let off=first[0]*second[0]+first[1]*second[1];
        let discriminant=(a-d).hypot(2.*off);let largest=0.5*(a+d+discriminant);
        let uv_area=(q[1][0]-q[0][0])*(q[2][1]-q[0][1])-(q[1][1]-q[0][1])*(q[2][0]-q[0][0]);
        if !det.is_finite()||det<=0.||!largest.is_finite()||uv_area<=p.uv_tolerance{return Ok(None);}
        stretch=stretch.max(largest/det);source_area+=area;target_area+=uv_area;scales.push(uv_area/area);
    }
    let average=target_area/source_area;let mut ratio=1f64;for value in scales{let relative=value/average;ratio=ratio.max(relative).max(1./relative);}
    if !stretch.is_finite()||!ratio.is_finite(){return Ok(None);}Ok(Some((stretch,ratio)))
}
fn map_chart(mesh:&Mesh,t:&Topology,faces:Vec<usize>,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Option<Chart>>{
    let chosen=faces.iter().copied().collect::<BTreeSet<_>>();
    // A named seam must actually cut the parameterization; it may not be
    // traversed indirectly and disappear merely because both sides are in
    // the same graph component.
    for e in mesh.features.keys(){if t.edges[e].iter().filter(|u|chosen.contains(&u.face)).count()==2{return Ok(None);}}
    let vertices=faces.iter().flat_map(|i|mesh.faces[*i].vertices).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    let local=vertices.iter().enumerate().map(|(i,v)|(*v,i)).collect::<BTreeMap<_,_>>();
    let triangles=faces.iter().map(|i|mesh.faces[*i].vertices.map(|v|local[&v])).collect::<Vec<_>>();
    let mut uses=BTreeMap::<Edge,Vec<(usize,usize)>>::new();let mut neighbors=vec![BTreeSet::new();vertices.len()];
    for face in &triangles{b.charge(12,c)?;for i in 0..3{let(a,z)=(face[i],face[(i+1)%3]);uses.entry(edge(a,z)).or_default().push((a,z));neighbors[a].insert(z);neighbors[z].insert(a);}}
    let mut outgoing=BTreeMap::new();let mut incoming=BTreeMap::new();
    for u in uses.values(){if u.len()==1{if outgoing.insert(u[0].0,u[0].1).is_some()||incoming.insert(u[0].1,u[0].0).is_some(){return Ok(None);}}}
    if outgoing.is_empty()||vertices.len()as i128-uses.len()as i128+faces.len()as i128!=1{return Ok(None);}
    let mut boundary=Vec::new();let root=*outgoing.keys().next().ok_or("E_INVARIANT: chart boundary")?;let mut cursor=root;let mut visited=BTreeSet::new();
    loop{b.charge(1,c)?;if !visited.insert(cursor){break;}boundary.push(cursor);let Some(next)=outgoing.get(&cursor)else{return Ok(None)};cursor=*next;}
    if cursor!=root||boundary.len()!=outgoing.len(){return Ok(None);}
    let mut uv=vec![[0.;2];vertices.len()];let mut iterations=0;let mut residual=0.;
    if faces.len()==1{
        let f=triangles[0];let points=f.map(|i|mesh.vertices[vertices[i]].position);let x=sub(points[1],points[0]);let y=sub(points[2],points[0]);let length_=length(x);
        let px=dot(scale(x,1./length_),y);let py=length(cross(x,y))/length_;let low=0f64.min(px);let high=length_.max(px);let side=(high-low).max(py);
        if !side.is_finite()||side<=0.{return Ok(None);}uv[f[0]]=[-low/side,0.];uv[f[1]]=[(length_-low)/side,0.];uv[f[2]]=[(px-low)/side,py/side];
    }else{
        let lengths=(0..boundary.len()).map(|i|length(sub(mesh.vertices[vertices[boundary[i]]].position,mesh.vertices[vertices[boundary[(i+1)%boundary.len()]]].position))).collect::<Vec<_>>();
        let perimeter=lengths.iter().sum::<f64>();if !perimeter.is_finite()||perimeter<=0.{return Ok(None);}let mut walked=0.;
        for(i,&v)in boundary.iter().enumerate(){b.charge(8,c)?;let phase=2.*std::f64::consts::PI*walked/perimeter;uv[v]=[0.5+0.5*libm::cos(phase),0.5+0.5*libm::sin(phase)];walked+=lengths[i];}
        let fixed=boundary.iter().copied().collect::<BTreeSet<_>>();let interior=(0..vertices.len()).filter(|i|!fixed.contains(i)).collect::<Vec<_>>();
        let index=interior.iter().enumerate().map(|(i,v)|(*v,i)).collect::<BTreeMap<_,_>>();
        if !interior.is_empty(){let mut diagonal=vec![0.;interior.len()];let mut rhs=vec![[0.;2];interior.len()];let mut edges=Vec::new();
            for(&vertex,&i)in &index{for &neighbor in &neighbors[vertex]{b.charge(16,c)?;
                let distance=length(sub(mesh.vertices[vertices[vertex]].position,mesh.vertices[vertices[neighbor]].position));let weight=1./distance;
                if !weight.is_finite()||weight<=0.{return Ok(None);}diagonal[i]+=weight;
                if let Some(&j)=index.get(&neighbor){edges.push((i,j,weight));}else{for axis in 0..2{rhs[i][axis]+=weight*uv[neighbor][axis];}}
            }}
            let Some((solved,steps,error))=solve(&diagonal,&edges,&rhs,p,b,c)?else{return Ok(None)};iterations=steps;residual=error;
            for(&vertex,value)in interior.iter().zip(solved){uv[vertex]=value;}
        }
    }
    let Some((stretch,area_ratio))=metrics(mesh,&vertices,&triangles,&uv,p,b,c)?else{return Ok(None)};
    if stretch>p.stretch||area_ratio>p.area_ratio{return Ok(None);}
    let hierarchy=crate::native_geometry::Bvh::build(triangles.len(),8,|i|Ok(triangles[i].map(|v|[uv[v][0],uv[v][1],0.])),b,c)?;
    let proof=hierarchy.surface_intersections(&triangles,p.pairs,1,b,c);b.release(hierarchy.resident_bytes());if !proof?.1.is_empty(){return Ok(None);}
    Ok(Some(Chart{vertices,faces,triangles,uv,boundary,iterations,residual,stretch,area_ratio}))
}
fn recover(mesh:&Mesh,t:&Topology,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Chart>,Value)>{
    let mut pending=VecDeque::from(connected_groups(mesh,t,p.chart_faces,b,c)?);let mut charts=Vec::new();let mut cuts=0usize;
    if pending.len()>p.charts{return Err("E_INCOMPLETE: actual semantic charts exceed the owned chart budget".into());}
    while let Some(group)=pending.pop_front(){b.charge(group.len()as u64,c)?;
        if let Some(chart)=map_chart(mesh,t,group.clone(),p,b,c)?{charts.push(chart);}
        else{
            if group.len()==1{return Err("E_NUMERIC: even the actual intrinsic triangle chart cannot meet the declared UV tolerance".into());}
            if charts.len()+pending.len()+2>p.charts{return Err("E_INCOMPLETE: no valid low-distortion atlas within the actual chart budget".into());}
            let middle=group.len()/2;pending.push_back(group[..middle].to_vec());pending.push_back(group[middle..].to_vec());cuts+=1;
        }
    }
    let mut assignment=vec![usize::MAX;mesh.faces.len()];for(i,chart)in charts.iter().enumerate(){for &face in &chart.faces{assignment[face]=i;}}
    let mut seams=Vec::new();let mut seam_length=0.;
    for(e,uses)in &t.edges{b.charge(1,c)?;if uses.len()==2&&assignment[uses[0].face]!=assignment[uses[1].face]{
        seams.push(*e);seam_length=crate::native_geometry::distance_upper_add(seam_length,mesh.vertices[e[0]].position,mesh.vertices[e[1]].position)?;
    }}
    if seams.len()>p.seam_edges||seam_length>p.seam_length{return Err("E_INCOMPLETE: actual atlas cuts exceed the declared seam count or metric length".into());}
    Ok((charts,json!({"mode":"recovered","cuts":cuts,"seamEdges":seams,"seamLengthUpperBound":seam_length,"actualOverlapCheck":"exact finite-coordinate triangle predicates",
        "solver":"positive inverse-edge-length harmonic energy with exact source incidence; low-distortion chart splitting"})))
}
fn preserved(mesh:&Mesh,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Chart>,Value)>{
    let vertices=mesh.vertices.iter().enumerate().filter(|(_,v)|v.active).map(|(i,_)|i).collect::<Vec<_>>();let local=vertices.iter().enumerate().map(|(i,v)|(*v,i)).collect::<BTreeMap<_,_>>();
    let triangles=mesh.faces.iter().map(|f|f.vertices.map(|v|local[&v])).collect::<Vec<_>>();let uv=vertices.iter().map(|i|mesh.vertices[*i].uv).collect::<Vec<_>>();
    for face in &triangles{let orientation=crate::native_geometry::orientation_2d(face.map(|i|uv[i]),b,c)?;
        if orientation==std::cmp::Ordering::Equal||p.positive_uv&&orientation!=std::cmp::Ordering::Greater{return Err("E_UV: actual preserved chart has forbidden orientation or a singular triangle".into());}}
    let mut pairs=0;if p.unique_uv{let hierarchy=crate::native_geometry::Bvh::build(triangles.len(),8,|i|Ok(triangles[i].map(|v|[uv[v][0],uv[v][1],0.])),b,c)?;
        let result=hierarchy.surface_intersections(&triangles,p.pairs,1,b,c);b.release(hierarchy.resident_bytes());let(tested,overlap)=result?;pairs=tested;
        if !overlap.is_empty(){return Err("E_UV: actual authored chart overlap violates the target contract".into());}}
    Ok((vec![Chart{vertices,faces:(0..mesh.faces.len()).collect(),triangles,uv,boundary:vec![],iterations:0,residual:0.,stretch:0.,area_ratio:0.}],
        json!({"mode":"preserved","coordinates":"actual authored UVs with source-weighted split interpolation","positiveOrientationRequired":p.positive_uv,
            "nonoverlapRequired":p.unique_uv,"testedPairs":pairs,"distortionFitPerformed":false})))
}
pub(super) fn authored_fields(source:&Value)->Result<Option<&serde_json::Map<String,Value>>>{
    let primary=source.get("uvSets").filter(|v|!v.is_null());
    let alternate=source.get("texcoords").filter(|v|!v.is_null());
    if primary.zip(alternate).is_some_and(|(a,z)|a!=z){
        return Err("E_CONFLICT: prepared original alternate UV-set aliases disagree".into());
    }
    primary.or(alternate).map(|v|v.as_object().ok_or_else(||"E_SHAPE: canonical source UV set map".into())).transpose()
}

fn preserve_fields(source:&Value,coordinates:&[[f64;2]],origins:&[Vec<(usize,f64)>],b:&mut Budget,c:&AtomicBool)
    ->Result<Option<Value>>{
    let Some(fields)=authored_fields(source)?else{return Ok(None);};
    let count=array(&source["vertices"])?.len();
    let mut result=serde_json::Map::new();
    let uv_memory=bytes(origins.len(),160)?.checked_mul(u64::try_from(fields.len())?)
        .and_then(|n|n.checked_add(bytes(fields.len(),192).ok()?)).ok_or("E_LIMIT: retained transferred UV lanes")?;
    // The map becomes part of the retained preparation result; a per-lane
    // parsed source buffer is temporary even when rebasing the primary atlas.
    b.reserve(uv_memory)?;
    for (name,field) in fields{
        let id=name.parse::<u32>()?;
        if id.to_string()!=*name{return Err("E_BINDING: canonical prepared UV-set identifier".into());}
        let field=array(field)?;
        if field.len()!=count{return Err("E_SHAPE: complete alternate source UV lane".into());}
        if id==0{
            b.charge(u64::try_from(coordinates.len())?,c)?;
            result.insert(name.clone(),json!(coordinates));continue;
        }
        let rows=b.with_live_scope(|b|->Result<Value>{
            b.reserve(bytes(count,16)?)?;
            let mut original=Vec::new();original.try_reserve_exact(count)?;
            for row in field{b.charge(16,c)?;original.push(vector::<2>(row)?);}
            let mut rows=Vec::new();rows.try_reserve_exact(origins.len())?;
            for stencil in origins{
                if let [(vertex,weight)]=stencil.as_slice(){
                    if *weight==1.{
                        b.charge(12,c)?;
                        rows.push(*original.get(*vertex).ok_or("E_BINDING: exact UV source index")?);
                        continue;
                    }
                }
                let mut uv=[0.;2];
                for &(vertex,coefficient) in stencil{
                    b.charge(24,c)?;
                    let value=original.get(vertex).ok_or("E_BINDING: UV source stencil refers outside the authored lane")?;
                    for axis in 0..2{uv[axis]=finite(uv[axis]+value[axis]*coefficient)?;}
                }
                rows.push(uv);
            }
            Ok(json!(rows))
        })?;
        result.insert(name.clone(),rows);
    }
    Ok(Some(Value::Object(result)))
}

pub(super) fn construct(source:&Value,mesh:&Mesh,t:&Topology,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{
    let(charts,mut report)=if mesh.recover_uv{recover(mesh,t,p,b,c)?}else{preserved(mesh,p,b,c)?};
    let mut side=1usize;while side.checked_mul(side).ok_or("E_LIMIT: atlas grid extent")?<charts.len(){side+=1;}
    let mut positions=Vec::new();let mut faces=Vec::new();let mut coordinates=Vec::new();let mut normals_=Vec::new();let mut weights=Vec::new();let mut joints=Vec::new();
    let mut topology_vertices=Vec::new();let mut uv_vertices=Vec::new();let mut uv_vertex_ids=BTreeMap::new();let mut origins=Vec::new();let mut ancestry=Vec::new();let mut labels=Vec::new();let mut face_materials=Vec::new();let mut chart_records=Vec::new();
    for(i,chart)in charts.iter().enumerate(){let mut mapped=BTreeMap::new();let mut face_ids=Vec::new();let first_face=faces.len();
        for(&source_face,local_face)in chart.faces.iter().zip(&chart.triangles){let mut face=[0usize;3];
            for corner in 0..3{b.charge((p.origins+p.influences+16)as u64,c)?;let local=local_face[corner];let vertex=chart.vertices[local];
                let(normal,fan)=super::normals(mesh,t,vertex,source_face,b,c)?;let key=(vertex,fan);
                let index=if let Some(&index)=mapped.get(&key){index}else{
                    if positions.len()==p.output_vertices{return Err("E_LIMIT: actual UV/normal seam vertex duplication exceeds the output profile".into());}
                    let index=positions.len();let source=&mesh.vertices[vertex];let uv=chart.uv[local];
                    let packed=if mesh.recover_uv{[(uv[0]*(1.-2.*p.padding)+p.padding+(i%side)as f64)/side as f64,
                        (uv[1]*(1.-2.*p.padding)+p.padding+(i/side)as f64)/side as f64]}else{uv};
                    positions.push(source.position);coordinates.push(packed);normals_.push(normal);topology_vertices.push(vertex);origins.push(source.sources.clone());
                    let next=uv_vertex_ids.len();uv_vertices.push(*uv_vertex_ids.entry((i,vertex)).or_insert(next));
                    if !source.weights.is_empty(){joints.push(source.weights.keys().copied().collect::<Vec<_>>());weights.push(source.weights.values().copied().collect::<Vec<_>>());}
                    mapped.insert(key,index);index
                };face[corner]=index;
            }
            faces.push(face);face_ids.push(source_face);ancestry.push(mesh.faces[source_face].sources.clone());labels.push(mesh.faces[source_face].label.clone());face_materials.push(mesh.faces[source_face].material);
        }
        chart_records.push(json!({"index":i,"firstFace":first_face,"faceCount":face_ids.len(),"sourceFaces":face_ids,"sourceVertices":chart.vertices,
            "sourceBoundary":chart.boundary.iter().map(|j|chart.vertices[*j]).collect::<Vec<_>>(),"solverIterations":chart.iterations,"actualSolverResidual":chart.residual,
            "maximumConformalStretch":if mesh.recover_uv{json!(chart.stretch)}else{Value::Null},"maximumAreaRatio":if mesh.recover_uv{json!(chart.area_ratio)}else{Value::Null}}));
    }
    // Packing itself changes actual finite coordinates. Recheck all emitted
    // triangles rather than treating an earlier chart check as sufficient.
    let packed_ids=faces.iter().map(|f|f.map(|v|topology_vertices[v])).collect::<Vec<_>>();
    if mesh.recover_uv||p.unique_uv{let hierarchy=crate::native_geometry::Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|v|[coordinates[v][0],coordinates[v][1],0.])),b,c)?;
        // A normal-only split retains the same explicit UV vertex. Separate
        // charts have different UV identities even at one geometric vertex.
        let ids=faces.iter().map(|f|f.map(|v|uv_vertices[v])).collect::<Vec<_>>();
        let proof=hierarchy.surface_intersections(&ids,p.pairs,1,b,c);b.release(hierarchy.resident_bytes());let(tested,overlaps)=proof?;
        if !overlaps.is_empty(){return Err("E_UV: actual packed atlas overlaps".into());}report["packedPairChecks"]=json!(tested);}
    for face in &faces{let points=face.map(|v|coordinates[v]);let direction=crate::native_geometry::orientation_2d(points,b,c)?;
        if direction==std::cmp::Ordering::Equal||(mesh.recover_uv||p.positive_uv)&&direction!=std::cmp::Ordering::Greater{return Err("E_UV: actual packed triangle orientation".into());}}
    let transferred=preserve_fields(source,&coordinates,&origins,b,c)?;
    let mut result=source.clone();
    if let Some(fields)=transferred{
        let map=result.as_object_mut().ok_or("E_TYPE: editable surface object")?;
        map.remove("uvSets");
        map.insert("texcoords".into(),fields);
    }
    if !source["uvs"].is_null(){result.as_object_mut().ok_or("E_TYPE: editable surface object")?.remove("uvs");}
    if !source["faceMaterials"].is_null(){result["faceMaterials"]=json!(face_materials);}
    result["vertices"]=json!(positions);result["triangles"]=json!(faces);result["uv"]=json!(coordinates);result["normals"]=json!(normals_);
    result["weights"]=json!(weights);result["joint_indices"]=json!(joints);result["topologyVertices"]=json!(topology_vertices);result["topologyFaces"]=json!(packed_ids);result["uvVertices"]=json!(uv_vertices);
    result["sourceVertexWeights"]=json!(origins);result["sourceFaces"]=json!(ancestry);result["faceLabels"]=json!(labels);result["uvCharts"]=json!(chart_records);
    result["uvMode"]=json!(if mesh.recover_uv{"recovered"}else{"preserved"});
    result["surfaceFeatureIndexSpace"]=json!("topologyVertices values; UV/normal seams are explicit duplicated vertices");
    report["charts"]=json!(chart_records);report["outputVertices"]=json!(positions.len());report["complete"]=json!(true);Ok((result,report))
}
