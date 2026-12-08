//! Swept-cell and endpoint containment over actual declared solid domains. A successful
//! ray is transverse to every possible source triangle in its directed
//! endpoint enclosure; ambiguous edge/plane cases stay unresolved. Pairwise
//! continuous boundary separation is still required by the parent verifier.
use super::{bytes,copy,dot,cross,point,real,size,subtract,Hierarchy,Path,Point,Range,Triangle,Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

struct Domain<'a>{name:&'a str,physical:&'a Value,solid:bool,nonzero:bool,faces:Vec<usize>,vertices:Vec<usize>,shells:Vec<Vec<usize>>,valid:bool}
#[derive(Clone,Copy)]struct Edge{faces:[usize;2],count:usize,orientation:i32}
fn root(parent:&mut[usize],mut value:usize)->usize{let mut result=value;while parent[result]!=result{result=parent[result];}while parent[value]!=value{let next=parent[value];parent[value]=result;value=next;}result}
fn join(parent:&mut[usize],a:usize,z:usize){let a=root(parent,a);let z=root(parent,z);if a!=z{parent[a.max(z)]=a.min(z);}}
fn ray_box(bounds:&super::Bounds,origin:Point,direction:[f64;3])->bool{
    if !bounds.valid||origin.iter().any(|v|!v.defined){return true;}let(mut low,mut high)=(0f64,f64::INFINITY);
    for axis in 0..3{if direction[axis]==0.{if origin[axis].high<bounds.lower[axis]||origin[axis].low>bounds.upper[axis]{return false;}continue;}
        let values=Range::interval(bounds.lower[axis],bounds.upper[axis]).sub(origin[axis]).div(Range::exact(direction[axis]));
        if !values.defined{return true;}low=low.max(values.low);high=high.min(values.high);if low>high{return false;}}
    true
}
#[derive(Clone,Copy)]enum Crossing{Miss,Hit(i64),Unknown}
fn crossing(points:[Point;3],origin:Point,direction:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<Crossing>{
    b.charge(256,c)?;let direction=direction.map(Range::exact);let e1=subtract(points[1],points[0]);let e2=subtract(points[2],points[0]);
    let p=cross(direction,e2);let determinant=dot(e1,p);let s=subtract(origin,points[0]);let q=cross(s,e1);
    let numerator=dot(e2,q);let u=dot(s,p);let v=dot(direction,q);
    if !determinant.defined||!numerator.defined||!u.defined||!v.defined{return Ok(Crossing::Unknown);}
    if determinant.low==0.&&determinant.high==0.{return Ok(if numerator.low>0.||numerator.high<0.{Crossing::Miss}else{Crossing::Unknown});}
    if determinant.low<=0.&&determinant.high>=0.{return Ok(Crossing::Unknown);}
    let(t,u,v)=(numerator.div(determinant),u.div(determinant),v.div(determinant));let w=Range::exact(1.).sub(u).sub(v);
    if [t,u,v,w].iter().any(|v|!v.defined){return Ok(Crossing::Unknown);}
    if t.high<0.||u.high<0.||v.high<0.||w.high<0.||u.low>1.||v.low>1.||w.low>1.{return Ok(Crossing::Miss);}
    if t.low>0.&&u.low>0.&&v.low>0.&&w.low>0.{Ok(Crossing::Hit(if determinant.low>0.{1}else{-1}))}else{Ok(Crossing::Unknown)}
}
fn classify(domain:&Domain<'_>,sample:usize,triangles:&[Triangle],start:&[Point],hierarchy:&Hierarchy,directions:&[[f64;3]],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let baseline=b.live_bytes;
    let result=(||->Result<Value>{
        b.reserve(bytes(triangles.len(),1)?.checked_add(bytes(hierarchy.nodes.len(),std::mem::size_of::<usize>())?).and_then(|v|v.checked_add(bytes(directions.len(),2048).ok()?)).and_then(|v|v.checked_add(8192)).ok_or("E_LIMIT: actual solid containment ray traversal")?)?;
        let mut selected=vec![false;triangles.len()];for index in &domain.faces{b.charge(1,c)?;selected[*index]=true;}
        let mut attempts=Vec::new();attempts.try_reserve_exact(directions.len())?;let mut resolved=None;
        for (index,direction)in directions.iter().enumerate(){b.charge(1,c)?;let mut pending=Vec::new();pending.try_reserve_exact(hierarchy.nodes.len())?;if !hierarchy.nodes.is_empty(){pending.push(0usize);}
            let(mut count,mut winding)=(0usize,0i64);let mut uncertain=false;let mut tested=0usize;
            while let Some(node)=pending.pop(){b.charge(32,c)?;let node=&hierarchy.nodes[node];if !ray_box(&node.bounds,start[sample],*direction){continue;}
                if let Some([a,z])=node.children{pending.push(z);pending.push(a);continue;}
                for order in node.start..node.end{let triangle=hierarchy.order[order];if !selected[triangle]{continue;}tested=tested.checked_add(1).ok_or("E_LIMIT: solid ray test extent")?;
                    let points=triangles[triangle].vertices.map(|vertex|start[vertex]);match crossing(points,start[sample],*direction,b,c)?{
                        Crossing::Miss=>{},Crossing::Unknown=>{uncertain=true;break;},Crossing::Hit(sign)=>{count=count.checked_add(1).ok_or("E_LIMIT: solid ray crossing count")?;winding=winding.checked_add(sign).ok_or("E_LIMIT: oriented solid crossing number")?;},
                    }
                }if uncertain{break;}
            }
            b.reserve(1024)?;attempts.push(json!({"directionIndex":index,"testedTriangles":tested,"state":if uncertain{"ambiguous"}else{"transverse"},"crossings":if uncertain{None}else{Some(count)},"signedCrossings":if uncertain{None}else{Some(winding)}}));
            if !uncertain{resolved=Some(if domain.nonzero{winding!=0}else{count%2!=0});break;}
        }
        b.reserve(8192+domain.name.len()as u64*2)?;let mut value=json!({"target":domain.name,"sampleVertex":sample,"state":match resolved{Some(true)=>"inside",Some(false)=>"outside",None=>"unresolved"},
            "rule":if domain.nonzero{"nonzero"}else{"even-odd"},"semantics":"directed-real-expression-enclosures; no-edge-epsilon-or-jitter"});
        value.as_object_mut().ok_or("E_INVARIANT: actual containment record")?.insert("attempts".into(),Value::Array(attempts));Ok(value)
    })();
    b.live_bytes=baseline;if let Ok(value)=&result{let extent=super::super::held(value,b,c)?;b.reserve(extent)?;}result
}

pub(super) fn verify(source:&Value,triangles:&[Triangle],hierarchy:&Hierarchy,vertices:&[Value],path:&Path<'_>,time:f64,program:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(1,c)?;
    let Some(physical)=source["surfacePhysics"].as_object()else{b.reserve(4096)?;return Ok(json!({"schema":"asterion.mechanical-solid-verification/1","state":"unresolved","reason":"actual-surface-or-solid-domain-declarations-absent"}));};
    let triangle_source=source["triangles"].as_array().ok_or("E_TYPE: actual source solid triangles")?;
    let count=triangles.len();b.reserve(bytes(count,1024)?.checked_add(bytes(vertices.len(),512)?).and_then(|v|v.checked_add(bytes(physical.len(),512).ok()?)).ok_or("E_LIMIT: actual topology and incidence admission")?)?;
    let mut domains=BTreeMap::<&str,Domain<'_>>::new();for(name,value)in physical{b.charge(1,c)?;
        let(solid,nonzero)=match value["domain"].as_str(){Some("surface")=>(false,false),Some("solid")=>(true,match value["solidRule"].as_str(){Some("even-odd")=>false,Some("nonzero")=>true,_=>return Err("E_TYPE: actual solid interior rule must be declared".into())}),_=>return Err("E_TYPE: actual physical domain must declare surface or solid".into())};
        if domains.insert(name,Domain{name,physical:value,solid,nonzero,faces:Vec::new(),vertices:Vec::new(),shells:Vec::new(),valid:true}).is_some(){return Err("E_IDENTITY: duplicate actual physical domain".into());}}
    for(index,vertex)in vertices.iter().enumerate(){b.charge(1,c)?;let name=vertex["source"]["component"].as_str().ok_or("E_TYPE: actual vertex physical component binding")?;
        domains.get_mut(name).ok_or("E_SCOPE: actual vertex lacks its declared physical domain")?.vertices.push(index);}
    let mut parent=(0..count).collect::<Vec<_>>();let mut edges=BTreeMap::<(usize,usize),Edge>::new();let mut incident=vec![Vec::<usize>::new();vertices.len()];let mut neighbors=vec![Vec::<usize>::new();count];
    for(index,triangle)in triangles.iter().enumerate(){b.charge(32,c)?;let name=triangle_source[index]["source"]["component"].as_str().ok_or("E_TYPE: actual face physical component binding")?;
        let domain=domains.get_mut(name).ok_or("E_SCOPE: actual face lacks its declared physical domain")?;domain.faces.push(index);
        for vertex in triangle.vertices{if vertices[vertex]["source"]["component"]!=name{return Err("E_BINDING: triangle crosses undeclared independent component vertex authorities".into());}incident[vertex].push(index);}
        for axis in 0..3{let(a,z)=(triangle.vertices[axis],triangle.vertices[(axis+1)%3]);let key=(a.min(z),a.max(z));let sign=if a<z{1}else{-1};
            let edge=edges.entry(key).or_insert(Edge{faces:[index,index],count:0,orientation:0});
            if edge.count!=0{join(&mut parent,index,edge.faces[0]);neighbors[index].push(edge.faces[0]);neighbors[edge.faces[0]].push(index);}
            if edge.count<2{edge.faces[edge.count]=index;}edge.count=edge.count.checked_add(1).ok_or("E_LIMIT: actual edge incidence")?;edge.orientation=edge.orientation.checked_add(sign).ok_or("E_LIMIT: actual edge orientation")?;
        }
    }
    let mut topology=Vec::new();topology.try_reserve_exact(domains.len())?;let mut all_topology=true;
    for domain in domains.values_mut(){b.charge(1,c)?;let mut boundaries=Vec::new();let mut bad_links=Vec::new();let mut shell_faces=BTreeMap::<usize,Vec<usize>>::new();
        for face in &domain.faces{let key=root(&mut parent,*face);shell_faces.entry(key).or_default().push(*face);}
        for faces in shell_faces.into_values(){domain.shells.push(faces);}
        if domain.solid{for(vertex,_)in domain.vertices.iter().map(|vertex|(*vertex,&incident[*vertex])){
            if incident[vertex].is_empty(){bad_links.push(vertex);continue;}let scratch=bytes(incident[vertex].len(),512)?.checked_add(512).ok_or("E_LIMIT: actual solid vertex link")?;b.reserve(scratch)?;
            let mut queue=Vec::new();queue.try_reserve_exact(incident[vertex].len())?;let mut visited=BTreeSet::new();queue.push(incident[vertex][0]);
            while let Some(face)=queue.pop(){b.charge(8,c)?;if !visited.insert(face){continue;}for next in &neighbors[face]{if triangles[*next].vertices.contains(&vertex)&&!visited.contains(next){queue.push(*next);}}}
            if visited.len()!=incident[vertex].len(){bad_links.push(vertex);}drop(queue);drop(visited);b.release(scratch);
        }
            for((a,z),edge)in &edges{b.charge(1,c)?;if vertices[*a]["source"]["component"]==domain.name&&(edge.count!=2||edge.orientation!=0){b.reserve(1024)?;boundaries.push(json!({"vertices":[a,z],"incidentCount":edge.count,"orientationSum":edge.orientation}));}}
            domain.valid=boundaries.is_empty()&&bad_links.is_empty()&&!domain.faces.is_empty();
        }
        all_topology&=domain.valid;
        b.reserve(bytes(domain.faces.len()+domain.vertices.len(),128)?.checked_add(bytes(boundaries.len()+bad_links.len(),512)?).and_then(|v|v.checked_add(8192+domain.name.len()as u64*4)).ok_or("E_LIMIT: actual topology certificate")?)?;
        let mut record=json!({"component":domain.name,"domain":if domain.solid{"solid"}else{"surface"},"state":if domain.valid{"admitted"}else{"invalid"},
            "faces":domain.faces,"vertices":domain.vertices,"connectedShells":domain.shells,"invalidVertexLinks":bad_links,"invalidEdges":boundaries,
            "solidRule":if domain.solid{Some(if domain.nonzero{"nonzero"}else{"even-odd"})}else{None}});
        record.as_object_mut().ok_or("E_INVARIANT: actual topology record")?.insert("physicalSource".into(),copy(domain.physical,b,c)?);topology.push(record);
    }
    let has_solids=domains.values().any(|domain|domain.solid);let mut classifications=Vec::new();let mut retained_directions=Vec::new();let mut all_outside=true;let mut cell_outside=true;let mut overlap=false;
    if has_solids&&all_topology{
        let direction_source=policy["containmentDirections"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: explicit bounded solid-containment directions")?;
        let maximum=size(&policy["maximumContainmentTests"])?;if maximum==0{return Err("E_TYPE: positive solid containment admission".into());}
        b.reserve(bytes(direction_source.len(),24)?.checked_add(bytes(vertices.len(),std::mem::size_of::<Point>())?).ok_or("E_LIMIT: actual initial solid geometry")?)?;
        retained_directions.try_reserve_exact(direction_source.len())?;for direction in direction_source{b.charge(1,c)?;let v=direction.as_array().filter(|v|v.len()==3).ok_or("E_TYPE: solid containment direction extent")?;
            let direction=[real(&v[0])?,real(&v[1])?,real(&v[2])?];if direction==[0.;3]{return Err("E_TYPE: nonzero solid containment ray".into());}retained_directions.push(direction);}
        let mut evaluated=Vec::new();evaluated.try_reserve_exact(vertices.len())?;
        let count=domains.values().try_fold(0usize,|sum,domain|sum.checked_add(domain.shells.len()).ok_or("E_LIMIT: actual connected source shells"))?
            .checked_mul(domains.values().filter(|domain|domain.solid).count()).ok_or("E_LIMIT: actual solid containment pair bound")?;
        if count>maximum{return Err("E_BUDGET: actual connected-domain containment exceeds its declared per-probe proof admission".into());}
        let records=count.checked_mul(3).ok_or("E_LIMIT: actual endpoint and swept containment receipts")?;
        b.reserve(bytes(records,std::mem::size_of::<Value>())?)?;classifications.try_reserve_exact(records)?;
        // First try to prove containment throughout the enclosing path cell.
        // On an unresolved necessary relation, observe both actual endpoints.
        // Looking only at the start misses end-of-step containment, especially
        // at the terminal pose before a subsequent solver step exists.
        for (u,label) in [(Range::interval(0.,1.),"full-cell"),(Range::exact(0.),"entry"),(Range::exact(1.),"exit")]{
            if label!="full-cell"&&(cell_outside||overlap){break;}
            evaluated.clear();
            for vertex in vertices{evaluated.push(point(vertex,path,time,u,program,b,c)?);}
            let mut probe_outside=true;
            for domain in domains.values(){for(shell,faces)in domain.shells.iter().enumerate(){
                let sample=triangles[*faces.first().ok_or("E_INVARIANT: actual connected surface shell")?].vertices[0];
                for target in domains.values().filter(|target|target.solid&&target.name!=domain.name){
                    let mut result=classify(target,sample,triangles,&evaluated,hierarchy,&retained_directions,b,c)?;
                    overlap|=result["state"]=="inside";probe_outside&=result["state"]=="outside";b.reserve(2048+domain.name.len()as u64*2)?;
                    let record=result.as_object_mut().ok_or("E_INVARIANT: actual solid containment result")?;
                    record.insert("source".into(),json!(domain.name));record.insert("sourceShell".into(),json!(shell));
                    record.insert("temporalProbe".into(),json!(label));record.insert("parameterEnclosure".into(),json!([u.low,u.high]));
                    classifications.push(result);
                }
            }}
            if label=="full-cell"{cell_outside=probe_outside;}
            else{all_outside&=probe_outside;}
        }

    }
    b.reserve(bytes(retained_directions.len(),256)?.checked_add(8192).ok_or("E_LIMIT: actual solid certificate header")?)?;
    let mut result=json!({"schema":"asterion.mechanical-solid-verification/1","state":if !all_topology{"invalid-topology"}else if overlap{"interpenetrating"}else if cell_outside{"proved-outside-throughout-cell"}else if all_outside{"proved-endpoints-outside"}else{"unresolved"},
        "scope":"every-connected-bound-surface-shell-against-every-other-declared-solid",
        "temporalPolicy":"full-cell rays first; entry and exit on unresolved; continuous boundary separation remains independent",
        "directions":retained_directions,
        "requiresContinuousBoundarySeparation":true,"compositeWelds":"independent-component-identities-are-not-implicitly-welded","empiricalAcceptance":"pending"});
    let output=result.as_object_mut().ok_or("E_INVARIANT: actual solid verification")?;output.insert("topology".into(),Value::Array(topology));output.insert("containment".into(),Value::Array(classifications));Ok(result)
}

#[cfg(test)]
mod endpoint_tests{
    use super::*;
    #[test]
    fn terminal_shell_inside_a_solid_is_not_hidden_by_outside_entry(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<23);
        let fixed=[[0.,0.,0.],[4.,0.,0.],[0.,4.,0.],[0.,0.,4.]];
        let mut vertices=fixed.into_iter().map(|p|json!({"source":{"component":"solid"},
            "position":p.map(|v|json!({"op":"constant","value":v}))})).collect::<Vec<_>>();
        let source_cross=[(0.5,0.5),(0.7,0.5),(0.5,0.7)];
        vertices.extend(source_cross.into_iter().enumerate().map(|(i,(y,z))|json!({"source":{"component":"moving"},
            "position":[{"op":"coordinate","index":i},{"op":"constant","value":y},{"op":"constant","value":z}]})));
        let faces=[[0usize,2,1],[0,1,3],[0,3,2],[1,2,3],[4,5,6]];
        let mut triangles=Vec::new();
        for indices in faces{
            let mut bounds=super::super::Bounds::empty();
            for index in indices{
                if index<4{bounds.include(fixed[index].map(Range::exact),0.);}
                else{let(y,z)=source_cross[index-4];bounds.include([Range::interval(0.5,6.2),Range::exact(y),Range::exact(z)],0.);}
            }
            triangles.push(Triangle{vertices:indices,radius:0.,bounds});
        }
        let source=json!({"surfacePhysics":{"solid":{"domain":"solid","solidRule":"even-odd"},"moving":{"domain":"surface"}},
            "triangles":faces.iter().enumerate().map(|(i,_)|json!({"source":{"component":if i<4{"solid"}else{"moving"}}})).collect::<Vec<_>>()});
        let previous=[6.,6.1,6.2];let current=[0.5,0.55,0.6];let velocity=[0.;3];
        let path=Path{previous:&previous,previous_velocity:&velocity,current:&current,current_velocity:&velocity,dt:1.,cubic:false};
        let hierarchy=Hierarchy::build(&triangles,2,&mut b,&cancel).unwrap();
        let program=json!({"maximumExpressionNodes":32,"maximumExpressionDepth":8});
        let policy=json!({"containmentDirections":[[1.,0.,0.]],"maximumContainmentTests":16});
        let observed=verify(&source,&triangles,&hierarchy,&vertices,&path,0.,&program,&policy,&mut b,&cancel).unwrap();
        assert_eq!(observed["state"],"interpenetrating");
        assert!(observed["containment"].as_array().unwrap().iter().any(|row|row["temporalProbe"]=="exit"&&row["state"]=="inside"));
    }
}
