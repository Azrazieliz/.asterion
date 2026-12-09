//! Bounded editable-surface operations. The invoking file supplies every
//! geometric target, semantic boundary, tolerance and requested topology.
//! No shape library, canonical body or learned behavior is hidden here.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet,VecDeque},sync::atomic::AtomicBool};
#[path="owned_surface_remesh.rs"]mod remesh;
#[path="owned_surface_uv.rs"]mod uv;
#[path="owned_surface_export.rs"]mod export;
#[path="owned_surface_radial_interface.rs"]mod radial_interface;
#[path="owned_surface_solid_nesting.rs"]mod solid_nesting;
#[path="owned_surface_retained.rs"]mod retained;
pub(crate) use retained::prepare_retained;

pub(crate) fn verify_radial_interfaces(asset:&Value,requirements:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    radial_interface::native(asset,requirements,policy,b,c)
}
pub use export::verify_export;

type Point=[f64;3];
type Edge=[usize;2];
fn edge(a:usize,z:usize)->Edge{if a<z{[a,z]}else{[z,a]}}
fn number(value:&Value)->Result<f64>{let v=value.as_f64().filter(|v|v.is_finite()).ok_or("E_TYPE: finite editable surface scalar")?;
    if value.as_i64().is_some_and(|i|v as i128!=i as i128)||value.as_u64().is_some_and(|i|v as i128!=i as i128){return Err("E_NUMERIC: surface integer is not exactly binary64".into());}Ok(v)}
fn count(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: actual bounded surface extent")?)?)}
fn positive(value:&Value)->Result<f64>{let v=number(value)?;if v<=0.{return Err("E_TYPE: positive surface scale".into());}Ok(v)}
fn array(value:&Value)->Result<&Vec<Value>>{value.as_array().ok_or_else(||"E_TYPE: actual surface array".into())}
fn vector<const N:usize>(value:&Value)->Result<[f64;N]>{let row=array(value)?;if row.len()!=N{return Err("E_TYPE: surface coordinate extent".into());}
    let mut result=[0.;N];for(i,v)in row.iter().enumerate(){result[i]=number(v)?;}Ok(result)}
fn add(a:Point,z:Point)->Point{std::array::from_fn(|i|a[i]+z[i])}
fn sub(a:Point,z:Point)->Point{std::array::from_fn(|i|a[i]-z[i])}
fn scale(a:Point,s:f64)->Point{a.map(|v|v*s)}
fn dot(a:Point,z:Point)->f64{(0..3).map(|i|a[i]*z[i]).sum()}
fn cross(a:Point,z:Point)->Point{[a[1]*z[2]-a[2]*z[1],a[2]*z[0]-a[0]*z[2],a[0]*z[1]-a[1]*z[0]]}
fn length(a:Point)->f64{a[0].hypot(a[1]).hypot(a[2])}
fn finite(v:f64)->Result<f64>{if v.is_finite(){Ok(v)}else{Err("E_NUMERIC: editable surface arithmetic overflow".into())}}
fn normal(mesh:&Mesh,face:&Face)->Point{let p=face.vertices.map(|i|mesh.vertices[i].position);cross(sub(p[1],p[0]),sub(p[2],p[0]))}
fn bytes(n:usize,width:usize)->Result<u64>{Ok(u64::try_from(n.checked_mul(width).ok_or("E_LIMIT: editable surface allocation")?)?)}

#[derive(Clone)]struct Policy{
    vertices:usize,faces:usize,components:usize,operations:usize,sweeps:usize,charts:usize,chart_faces:usize,
    pairs:usize,constraint_edges:usize,origins:usize,face_sources:usize,influences:usize,iterations:usize,output_vertices:usize,label_bytes:usize,
    area:f64,split:f64,collapse:f64,deviation:f64,normal_cosine:f64,crease_cosine:f64,skin_change:f64,flip_gain:f64,
    uv_tolerance:f64,solve_tolerance:f64,stretch:f64,area_ratio:f64,seam_length:f64,seam_edges:usize,padding:f64,
    require_target:bool,unique_uv:bool,positive_uv:bool,
}
impl Policy{
    fn read(value:&Value)->Result<Self>{let p=Self{
        vertices:count(&value["maximumVertices"])?,faces:count(&value["maximumFaces"])?,components:count(&value["maximumComponents"])?,
        operations:count(&value["maximumOperations"])?,sweeps:count(&value["maximumSweeps"])?,charts:count(&value["maximumCharts"])?,
        chart_faces:count(&value["maximumChartFaces"])?,pairs:count(&value["maximumPairChecks"])?,constraint_edges:count(&value["maximumConstraintEdges"])?,
        origins:count(&value["maximumVertexSources"])?,face_sources:count(&value["maximumFaceSources"])?,influences:count(&value["maximumSkinInfluences"])?,
        iterations:count(&value["maximumSolverIterations"])?,output_vertices:count(&value["maximumOutputVertices"])?,label_bytes:count(&value["maximumLabelBytes"])?,
        area:positive(&value["minimumDoubleArea"])?,split:positive(&value["splitRatio"])?,collapse:positive(&value["collapseRatio"])?,
        deviation:number(&value["maximumSurfaceDeviation"])?,normal_cosine:number(&value["minimumFaceNormalCosine"])?,crease_cosine:number(&value["creaseCosine"])?,
        skin_change:number(&value["maximumSkinWeightChange"])?,flip_gain:number(&value["minimumFlipImprovement"])?,
        uv_tolerance:positive(&value["uvTolerance"])?,solve_tolerance:positive(&value["uvSolverTolerance"])?,stretch:positive(&value["maximumConformalStretch"])?,
        area_ratio:positive(&value["maximumAreaRatio"])?,seam_length:number(&value["maximumSeamLength"])?,seam_edges:count(&value["maximumSeamEdges"])?,padding:number(&value["atlasPadding"])?,
        require_target:value["requireTargetBand"].as_bool().ok_or("E_TYPE: actual remeshing target policy")?,
        unique_uv:value["requireUniqueUV"].as_bool().ok_or("E_TYPE: actual UV overlap policy")?,positive_uv:value["requirePositiveUV"].as_bool().ok_or("E_TYPE: actual UV orientation policy")?};
        if [p.vertices,p.faces,p.components,p.operations,p.sweeps,p.charts,p.chart_faces,p.pairs,p.constraint_edges,p.origins,p.face_sources,p.influences,p.iterations,p.output_vertices,p.label_bytes].contains(&0)
            ||p.split<=1.||p.collapse>=1.||p.deviation<0.||!(0. ..=1.).contains(&p.normal_cosine)||!(-1. ..=1.).contains(&p.crease_cosine)
            ||p.skin_change<0.||p.skin_change>2.||p.flip_gain<0.||p.stretch<1.||p.area_ratio<1.||p.seam_length<0.||!(0. ..0.25).contains(&p.padding){
            return Err("E_TYPE: complete finite surface construction and atlas bounds".into());}Ok(p)
    }
    fn workspace(&self,source_bytes:u64)->Result<u64>{
        let vertex=256usize.checked_add(self.origins.checked_mul(32).ok_or("E_LIMIT: source stencil")?).and_then(|n|n.checked_add(self.influences.checked_mul(48)?)).ok_or("E_LIMIT: vertex workspace")?;
        let face=768usize.checked_add(self.face_sources.checked_mul(16).ok_or("E_LIMIT: face lineage")?).and_then(|n|n.checked_add(self.label_bytes)).ok_or("E_LIMIT: face workspace")?;
        let output_vertex=vertex.checked_add(512).ok_or("E_LIMIT: output vertex workspace")?;
        let operation=256usize.checked_add(self.face_sources.checked_mul(16).ok_or("E_LIMIT: operation lineage")?).ok_or("E_LIMIT: operation workspace")?;
        bytes(self.vertices,vertex)?.checked_mul(5).and_then(|n|n.checked_add(bytes(self.faces,face).ok()?.checked_mul(6)?))
            .and_then(|n|n.checked_add(bytes(self.output_vertices,output_vertex).ok()?.checked_mul(3)?))
            .and_then(|n|n.checked_add(bytes(self.operations,operation).ok()?.checked_mul(4)?))
            .and_then(|n|n.checked_add(source_bytes.checked_mul(4)?)).and_then(|n|n.checked_add(65536)).ok_or_else(||"E_LIMIT: total surface workspace".into())
    }
}
#[derive(Clone)]struct Vertex{position:Point,uv:[f64;2],weights:BTreeMap<usize,f64>,sources:Vec<(usize,f64)>,active:bool}
#[derive(Clone)]struct Face{vertices:[usize;3],label:String,sources:Vec<usize>}
#[derive(Clone)]struct Mesh{vertices:Vec<Vertex>,faces:Vec<Face>,fixed:BTreeSet<usize>,features:BTreeMap<Edge,BTreeSet<String>>,
    target:f64,expected_components:usize,expected_boundaries:Option<usize>,expected_genus:Option<usize>,recover_uv:bool,history:Vec<Value>,deviation:f64}
#[derive(Clone,Copy)]struct Use{face:usize,from:usize,to:usize,opposite:usize}
struct Topology{edges:BTreeMap<Edge,Vec<Use>>,neighbors:Vec<BTreeSet<usize>>,incident:Vec<Vec<usize>>,boundaries:Vec<Vec<usize>>,components:usize,genus:usize}

fn topology(mesh:&Mesh,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Topology>{
    if mesh.vertices.len()>p.vertices||mesh.faces.len()>p.faces||mesh.faces.is_empty(){return Err("E_LIMIT: actual editable surface extent".into());}
    let mut edges=BTreeMap::<Edge,Vec<Use>>::new();let mut unique=BTreeSet::new();let mut neighbors=vec![BTreeSet::new();mesh.vertices.len()];let mut incident=vec![Vec::new();mesh.vertices.len()];
    for(index,face)in mesh.faces.iter().enumerate(){b.charge(96,c)?;let mut key=face.vertices;key.sort_unstable();
        if key[0]==key[1]||key[1]==key[2]||key[2]>=mesh.vertices.len()||key.iter().any(|i|!mesh.vertices[*i].active)||!unique.insert(key){return Err("E_TOPOLOGY: unique actual triangle incidence".into());}
        if finite(length(normal(mesh,face)))?<=p.area{return Err("E_TOPOLOGY: unresolved actual face area".into());}
        for i in 0..3{let from=face.vertices[i];let to=face.vertices[(i+1)%3];edges.entry(edge(from,to)).or_default().push(Use{face:index,from,to,opposite:face.vertices[(i+2)%3]});
            neighbors[from].insert(to);neighbors[to].insert(from);incident[from].push(index);}
    }
    let mut outgoing=BTreeMap::new();let mut incoming=BTreeMap::new();
    for uses in edges.values(){b.charge(1,c)?;if uses.len()>2||uses.len()==2&&(uses[0].from!=uses[1].to||uses[0].to!=uses[1].from){return Err("E_TOPOLOGY: actual oriented two-manifold edge incidence".into());}
        if uses.len()==1{let u=uses[0];if outgoing.insert(u.from,u.to).is_some()||incoming.insert(u.to,u.from).is_some(){return Err("E_TOPOLOGY: actual simple oriented boundary".into());}}
    }
    // Edge incidence alone admits pinched vertices. Each actual vertex link
    // must be one connected cycle or one boundary chain.
    for(vertex,faces)in incident.iter().enumerate(){b.charge(1,c)?;if !mesh.vertices[vertex].active{continue;}if faces.is_empty(){return Err("E_TOPOLOGY: isolated active surface vertex".into());}
        let mut link=BTreeMap::<usize,BTreeSet<usize>>::new();for &i in faces{let f=&mesh.faces[i];let other=f.vertices.into_iter().filter(|v|*v!=vertex).collect::<Vec<_>>();link.entry(other[0]).or_default().insert(other[1]);link.entry(other[1]).or_default().insert(other[0]);}
        let endpoints=link.values().filter(|v|v.len()==1).count();if link.values().any(|v|v.is_empty()||v.len()>2)||!matches!(endpoints,0|2){return Err("E_TOPOLOGY: surface vertex link is not a disk or half-disk".into());}
        let root=*link.keys().next().ok_or("E_TOPOLOGY: empty actual vertex link")?;let mut queue=vec![root];let mut visited=BTreeSet::new();
        while let Some(i)=queue.pop(){b.charge(1,c)?;if visited.insert(i){queue.extend(link[&i].iter().copied());}}
        if visited.len()!=link.len()||(outgoing.contains_key(&vertex))!=(endpoints==2){return Err("E_TOPOLOGY: disconnected or inconsistent boundary vertex link".into());}
    }
    let mut boundary_visited=BTreeSet::new();let mut boundaries=Vec::new();
    for &root in outgoing.keys(){if boundary_visited.contains(&root){continue;}let mut row=Vec::new();let mut at=root;
        loop{b.charge(1,c)?;if !boundary_visited.insert(at){if at!=root{return Err("E_TOPOLOGY: boundaries merge".into());}break;}row.push(at);at=*outgoing.get(&at).ok_or("E_TOPOLOGY: open boundary chain")?;}boundaries.push(row);
    }
    let mut visited=vec![false;mesh.vertices.len()];let mut components=0usize;let mut active=0usize;
    for root in 0..mesh.vertices.len(){if !mesh.vertices[root].active{continue;}active+=1;if visited[root]{continue;}components+=1;let mut queue=vec![root];
        while let Some(i)=queue.pop(){b.charge(1,c)?;if !visited[i]{visited[i]=true;queue.extend(neighbors[i].iter().copied());}}
    }
    let chi=active as i128-edges.len()as i128+mesh.faces.len()as i128;
    let twice=2*components as i128-boundaries.len()as i128-chi;if twice<0||twice%2!=0{return Err("E_TOPOLOGY: orientable surface Euler characteristic".into());}
    Ok(Topology{edges,neighbors,incident,boundaries,components,genus:usize::try_from(twice/2)?})
}
fn intersections(mesh:&Mesh,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let hierarchy=crate::native_geometry::Bvh::build(mesh.faces.len(),8,|i|Ok(mesh.faces[i].vertices.map(|v|mesh.vertices[v].position)),b,c)?;
    let ids=mesh.faces.iter().map(|f|f.vertices).collect::<Vec<_>>();let result=hierarchy.surface_intersections(&ids,p.pairs,1,b,c);
    b.release(hierarchy.resident_bytes());let(tested,findings)=result?;
    Ok(json!({"complete":findings.is_empty(),"testedPairs":tested,"intersections":findings,"numericPolicy":"exact-binary64-input-predicates","allowedContact":"actual shared vertex or edge only"}))
}
fn declared_topology(mesh:&Mesh,t:&Topology)->Result<()>{
    if mesh.expected_components!=t.components||mesh.expected_boundaries.is_some_and(|n|n!=t.boundaries.len())||mesh.expected_genus.is_some_and(|n|n!=t.genus){
        return Err("E_CONFLICT: actual connected components, open boundaries or genus violate the owned topology requirement".into());}Ok(())
}
fn topology_value(t:&Topology)->Value{json!({"connectedComponents":t.components,"boundaryLoops":t.boundaries,"genusSum":t.genus,"edges":t.edges.len(),"orientedTwoManifold":true,"vertexLinksChecked":true})}
fn admit(component:&Value,requirements:&Value,joints:usize,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Mesh>{
    admit_internal(component,requirements,joints,p,false,b,c)
}
fn admit_internal(component:&Value,requirements:&Value,joints:usize,p:&Policy,derive_topology:bool,b:&mut Budget,c:&AtomicBool)->Result<Mesh>{
    let positions=array(&component["vertices"])?;let faces=array(&component["triangles"])?;let uv=array(&component["uv"])?;
    let weights=array(&component["weights"])?;let indices=array(&component["joint_indices"])?;let labels=array(&requirements["faceLabels"])?;
    if positions.len()>p.vertices||faces.len()>p.faces||positions.len()<3||uv.len()!=positions.len()||labels.len()!=faces.len()
        ||(!weights.is_empty()&&(weights.len()!=positions.len()||indices.len()!=positions.len()))||weights.is_empty()!=indices.is_empty(){return Err("E_TYPE: complete actual geometry, UV, labels and skin correspondence".into());}
    for field in ["tangents","morphTargets","texcoords","colors","jointSets","weightSets"]{if component.get(field).is_some_and(|v|!v.is_null()&&v.as_array().is_none_or(|v|!v.is_empty())){
        return Err(format!("E_UNSUPPORTED: explicit {field} transfer contract is required before topology editing").into());}}
    let mut vertices=Vec::new();vertices.try_reserve_exact(positions.len())?;
    for(i,position)in positions.iter().enumerate(){b.charge(8,c)?;let mut skin=BTreeMap::new();
        if !weights.is_empty(){let w=array(&weights[i])?;let j=array(&indices[i])?;if w.len()!=j.len()||w.is_empty()||w.len()>p.influences{return Err("E_TYPE: complete retained skin influences".into());}
            let mut sum=0.;for(weight,joint)in w.iter().zip(j){b.charge(2,c)?;let weight=number(weight)?;let joint=count(joint)?;
                if weight<0.||joint>=joints||skin.insert(joint,weight).is_some(){return Err("E_TYPE: unique actual nonnegative skin support".into());}sum+=weight;}
            if !sum.is_finite()||(sum-1.).abs()>p.solve_tolerance{return Err("E_TYPE: original skin weights must already form a partition of unity".into());}}
        vertices.push(Vertex{position:vector(position)?,uv:vector(&uv[i])?,weights:skin,sources:vec![(i,1.)],active:true});
    }
    let mut triangles=Vec::new();for(i,face)in faces.iter().enumerate(){b.charge(4,c)?;let f=array(face)?;if f.len()!=3{return Err("E_TYPE: explicit editable triangle".into());}
        triangles.push(Face{vertices:[count(&f[0])?,count(&f[1])?,count(&f[2])?],label:labels[i].as_str().filter(|v|!v.is_empty()&&v.len()<=p.label_bytes).ok_or("E_TYPE: actual bounded native face role")?.into(),sources:vec![i]});}
    let mode=requirements["uvMode"].as_str().ok_or("E_TYPE: explicit UV recovery or preservation request")?;if !matches!(mode,"recover"|"preserve"){return Err("E_TYPE: actual UV operation".into());}
    let mut mesh=Mesh{vertices,faces:triangles,fixed:BTreeSet::new(),features:BTreeMap::new(),target:positive(&requirements["targetEdgeLength"])?,
        expected_components:if derive_topology{0}else{count(&requirements["connectedComponents"])?},
        expected_boundaries:requirements.get("boundaryLoops").filter(|v|!v.is_null()).map(count).transpose()?,
        expected_genus:requirements.get("genusSum").filter(|v|!v.is_null()).map(count).transpose()?,recover_uv:mode=="recover",history:vec![],deviation:0.};
    let actual=topology(&mesh,p,b,c)?;
    if derive_topology{
        mesh.expected_components=actual.components;mesh.expected_boundaries=Some(actual.boundaries.len());mesh.expected_genus=Some(actual.genus);
    }
    declared_topology(&mesh,&actual)?;
    for vertex in array(&requirements["protectedVertices"])?{let i=count(vertex)?;if i>=mesh.vertices.len(){return Err("E_SCOPE: protected vertex outside actual component".into());}mesh.fixed.insert(i);}
    let source_edges=array(&requirements["featureEdges"])?;if source_edges.len()>p.constraint_edges{return Err("E_LIMIT: actual labeled feature edges".into());}
    for feature in source_edges{b.charge(2,c)?;let ids=array(&feature["vertices"])?;if ids.len()!=2{return Err("E_TYPE: native feature edge endpoints".into());}let e=edge(count(&ids[0])?,count(&ids[1])?);
        if !actual.edges.contains_key(&e){return Err("E_SCOPE: preserved feature edge is absent from actual topology".into());}
        let role=feature["kind"].as_str().filter(|v|matches!(*v,"seam"|"joint-loop"|"label-boundary"|"hard-edge"|"attachment")).ok_or("E_TYPE: native edge preservation role")?;
        mesh.features.entry(e).or_default().insert(role.into());
    }
    for(e,uses)in &actual.edges{b.charge(32,c)?;
        if uses.len()==1{mesh.features.entry(*e).or_default().insert("open-boundary".into());continue;}
        let a=&mesh.faces[uses[0].face];let z=&mesh.faces[uses[1].face];let n=normal(&mesh,a);let m=normal(&mesh,z);
        if a.label!=z.label{mesh.features.entry(*e).or_default().insert("label-boundary".into());}
        if dot(scale(n,1./length(n)),scale(m,1./length(m)))<p.crease_cosine{mesh.features.entry(*e).or_default().insert("hard-edge".into());}
    }
    if mesh.features.len()>p.constraint_edges{return Err("E_LIMIT: measured and declared edge constraints exceed actual profile".into());}
    let collision=intersections(&mesh,p,b,c)?;if collision["complete"]!=true{return Err(format!("E_GEOMETRY: original surface intersects itself: {collision}").into());}Ok(mesh)
}
fn normals(mesh:&Mesh,t:&Topology,vertex:usize,face:usize,b:&mut Budget,c:&AtomicBool)->Result<(Point,usize)>{
    let mut queue=vec![face];let mut visited=BTreeSet::new();let mut sum=[0.;3];
    while let Some(i)=queue.pop(){b.charge(32,c)?;if !visited.insert(i){continue;}let f=&mesh.faces[i];sum=add(sum,normal(mesh,f));
        for &neighbor in &f.vertices{if neighbor==vertex{continue;}let e=edge(vertex,neighbor);
            if mesh.features.get(&e).is_some_and(|roles|roles.contains("hard-edge")||roles.contains("label-boundary")){continue;}
            if let Some(uses)=t.edges.get(&e){for u in uses{queue.push(u.face);}}
        }
    }let norm=finite(length(sum))?;if norm==0.{return Err("E_GEOMETRY: unresolved smooth normal fan".into());}
    Ok((scale(sum,1./norm),*visited.iter().next().ok_or("E_INVARIANT: actual smoothing fan")?))
}

pub fn prepare(asset:&Value,requirements:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;let p=Policy::read(policy)?;let components=array(&asset["components"])?;let wanted=array(&requirements["components"])?;
    if asset["lengthUnit"]!="m"||components.is_empty()||components.len()>p.components||wanted.len()!=components.len(){return Err("E_TYPE: exact metric component construction requirements".into());}
    let source_bytes=crate::native_program::value_bytes(asset,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.charge(source_bytes.checked_add(1).ok_or("E_LIMIT: actual source surface scan")?,c)?;
    let mut remaining_vertices=0usize;let mut remaining_faces=0usize;
    for component in components{remaining_vertices=remaining_vertices.checked_add(array(&component["vertices"])?.len()).ok_or("E_LIMIT: asset vertex total")?;
        remaining_faces=remaining_faces.checked_add(array(&component["triangles"])?.len()).ok_or("E_LIMIT: asset face total")?;}
    if remaining_vertices>p.vertices||remaining_faces>p.faces{return Err("E_LIMIT: complete asset exceeds its actual surface workspace".into());}
    let scope=b.live_bytes;b.reserve(p.workspace(source_bytes)?)?;
    let result=(||->Result<Value>{let mut output=asset.clone();let mut prepared=Vec::new();let mut reports=Vec::new();let mut ids=BTreeSet::new();
        let mut completed_vertices=0usize;let mut completed_faces=0usize;let mut emitted_vertices=0usize;let mut operations=0usize;
        for component in components{b.charge(1,c)?;let id=component["id"].as_str().ok_or("E_TYPE: stable actual component identity")?;if !ids.insert(id){return Err("E_IDENTITY: duplicate actual component".into());}
            remaining_vertices-=array(&component["vertices"])?.len();remaining_faces-=array(&component["triangles"])?.len();
            let mut local=p.clone();local.vertices=p.vertices.checked_sub(completed_vertices+remaining_vertices).ok_or("E_LIMIT: retained component vertex budget")?;
            local.faces=p.faces.checked_sub(completed_faces+remaining_faces).ok_or("E_LIMIT: retained component face budget")?;
            local.output_vertices=p.output_vertices.checked_sub(emitted_vertices).ok_or("E_LIMIT: retained atlas vertex budget")?;
            local.operations=p.operations.checked_sub(operations).ok_or("E_LIMIT: retained topology operation budget")?;
            let matching=wanted.iter().filter(|row|row["component"].as_str()==Some(id)).collect::<Vec<_>>();if matching.len()!=1{return Err("E_SCOPE: one actual complete construction requirement per component".into());}
            let mut mesh=admit(component,matching[0],array(&asset["joints"])?.len(),&local,b,c)?;
            if mesh.recover_uv{let material=count(&component["material"])?;let materials=array(&asset["materials"])?;let source=materials.get(material).ok_or("E_SCOPE: native material index")?;
                if source.get("texture_rgba").is_some()||source.get("gltf").is_some_and(|v|has_texture(v)){
                    return Err("E_UNAVAILABLE: recovering authored textured UVs requires actual texture rebaking; preserve mode retains the source atlas".into());}}
            let before=topology(&mesh,&local,b,c)?;let before=topology_value(&before);let remeshing=remesh::execute(&mut mesh,&local,b,c)?;
            let actual=topology(&mesh,&local,b,c)?;declared_topology(&mesh,&actual)?;let collision=intersections(&mesh,&local,b,c)?;
            if collision["complete"]!=true{return Err(format!("E_GEOMETRY: retopology introduced actual self-intersection: {collision}").into());}
            let solid_observation=solid_nesting::observe(&mesh,&actual,matching[0],local.pairs,b,c)?;
            let(mut part,atlas)=uv::construct(component,&mesh,&actual,&local,b,c)?;
            part["surfaceFeatures"]=json!(mesh.features.iter().map(|(edge,kinds)|json!({"vertices":edge,"kinds":kinds})).collect::<Vec<_>>());
            reports.push(json!({"component":id,"before":before,"after":topology_value(&actual),"remeshing":remeshing,"atlas":atlas,"selfIntersection":collision,"nestedMaterialBoundary":solid_observation,
                "surfaceDeviationBound":mesh.deviation,"sourceVertexCount":array(&component["vertices"])?.len(),"sourceFaceCount":array(&component["triangles"])?.len(),
                "protectedVertices":matching[0]["protectedVertices"],"operations":mesh.history,"independentEmpiricalAcceptance":"pending"}));
            completed_vertices+=mesh.vertices.len();completed_faces+=mesh.faces.len();operations+=mesh.history.len();emitted_vertices+=array(&part["vertices"])?.len();prepared.push(part);
        }
        output["components"]=json!(prepared);
        // These are actual index correspondences, retained as optional GLB
        // extras as well as native state. They do not replace editable data.
        if output["extras"].is_null(){output["extras"]=json!({});}
        if !output["extras"].is_object(){return Err("E_TYPE: retainable native asset extras".into());}
        output["extras"]["asterionSurfaceCorrespondence"]=json!({"schema":"asterion.editable-surface-correspondence/1",
            "components":output["components"].as_array().ok_or("E_INVARIANT: prepared components")?.iter().map(|component|json!({"id":component["id"],
                "topologyVertices":component["topologyVertices"],"uvVertices":component["uvVertices"],"sourceVertexWeights":component["sourceVertexWeights"],"sourceFaces":component["sourceFaces"],"charts":component["uvCharts"]})).collect::<Vec<_>>()});
        Ok(json!({"state":"prepared","asset":output,"components":reports,"representation":"editable-explicit-mesh",
            "canonicalWrite":false,"independentAcceptance":"pending","scope":"actual topology, bounded source deviation, complete skin transfer and computed UVs; appearance and held-out deformation require independent acceptance"}))
    })();b.live_bytes=scope;if let Ok(value)=&result{let size=crate::native_program::value_bytes(value,b.max_bytes.saturating_sub(b.live_bytes),0)?;b.charge(size.div_ceil(16)+1,c)?;b.reserve(size)?;}result
}

pub(crate) fn verify_export_with_evidence(expected:&Value,decoded:&Value,requirements:&Value,policy:&Value,open_depth:&Value,closed_depth:&Value,trim:&Value,decoded_cap:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    export::verify_export_with_evidence(expected,decoded,requirements,policy,open_depth,closed_depth,trim,decoded_cap,b,c)
}

pub(crate) fn verify_export_materials(expected:&Value,decoded:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    export::verify_materials(expected,decoded,b,c)
}
pub(crate) fn verify_export_materials_with_uv(expected:&Value,decoded:&Value,uv:&dyn Fn(usize,u32,&mut Budget,&AtomicBool)->Result<()>,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    export::verify_materials_with_uv(expected,decoded,uv,b,c)
}


fn has_texture(value:&Value)->bool{match value{Value::Object(fields)=>fields.iter().any(|(key,value)|key.ends_with("Texture")||has_texture(value)),
    Value::Array(values)=>values.iter().any(has_texture),_=>false}}
