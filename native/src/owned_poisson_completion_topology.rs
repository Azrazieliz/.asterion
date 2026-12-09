//! Compare complete alternate hidden patch topologies at an exact fitted shell.
//! Measured triangles keep their actual positions and source-face correspondence.
use super::*;
use crate::native_geometry::ShellLocation;

struct Shell{faces:Vec<usize>,minimum:Point,maximum:Point,normalized_volume:f64}
struct Mesh{
    vertices:Vec<Point>, faces:Vec<[usize;3]>, face_sources:Vec<Option<usize>>,
    normals:Vec<Point>, topology:[usize;3], pairs:usize, volume:f64,normalized_volume:f64,
    shells:Vec<Shell>,face_shells:Vec<usize>,
}

fn request_digest(component:&Value,frame:&Value,b:&mut Budget,c:&AtomicBool)->Result<String>{
    b.with_live_scope(|b|{
        let available=b.max_bytes.saturating_sub(b.live_bytes);
        let extent=crate::native_program::value_bytes(&component["vertices"],available,0)?
            .checked_add(crate::native_program::value_bytes(&component["triangles"],available,0)?)
            .ok_or("E_LIMIT: topology reference digest")?;
        b.reserve(extent.checked_add(1024).ok_or("E_LIMIT: topology reference digest")?)?;
        let geometry=json!({"frame":frame,"units":"m","components":[{"id":component["id"],
            "vertices":component["vertices"],"triangles":component["triangles"]}]});
        let (_,encoded)=crate::native_program::canonical_extent(&geometry,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.charge(encoded.checked_mul(2).ok_or("E_LIMIT: exact topology reference digest work")?,c)?;
        crate::operative::digest("K01-measured-body-bind-geometry/v1",&geometry)
    })
}

fn indices(row:&Value,n:usize)->Result<[usize;3]>{
    let f=array(row)?;
    if f.len()!=3{return Err("E_TOPOLOGY: actual hidden patch triangle".into());}
    let id=[count(&f[0])?,count(&f[1])?,count(&f[2])?];
    if id.iter().any(|i|*i>=n)||id[0]==id[1]||id[0]==id[2]||id[1]==id[2]{
        return Err("E_TOPOLOGY: distinct exact hidden patch vertex incidence".into());
    }
    Ok(id)
}

fn boundary(faces:impl Iterator<Item=[usize;3]>,b:&mut Budget,c:&AtomicBool)->Result<BTreeMap<[usize;2],i8>>{
    b.with_live_scope(|b|{
        let mut edges=BTreeMap::<[usize;2],(i8,u8)>::new();
        for [a,z,q] in faces{
            b.charge(96,c)?;
            for [from,to] in [[a,z],[z,q],[q,a]]{
                let key=[from.min(to),from.max(to)];
                let direction=if from<to{1}else{-1};
                if !edges.contains_key(&key){b.reserve(128)?;}
                let edge=edges.entry(key).or_default();
                if edge.1==2||edge.1==1&&edge.0==direction{return Err("E_TOPOLOGY: hidden patch orientation or edge multiplicity".into());}
                edge.0+=direction;edge.1+=1;
            }
        }
        let count=edges.values().filter(|row|row.1==1).count();
        b.reserve(u64::try_from(count)?.checked_mul(112).ok_or("E_LIMIT: exact patch boundary")?)?;
        Ok(edges.into_iter().filter_map(|(edge,(direction,n))|(n==1).then_some((edge,direction))).collect())
    })
}

fn connected_shells(points:&[Point],faces:&[[usize;3]],domain:Domain,expected:usize,p:&Policy,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<(Vec<Shell>,Vec<usize>)>>{
    let capacity=u64::try_from(points.len())?.checked_mul(32)
        .and_then(|v|v.checked_add(u64::try_from(faces.len()).ok()?.checked_mul(96)?))
        .ok_or("E_LIMIT: separate solid incidence workspace")?;
    b.reserve(capacity)?;
    let mut parent=(0..points.len()).collect::<Vec<_>>();
    let mut rank=vec![0u8;points.len()];
    fn root(parent:&mut [usize],mut i:usize,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        while parent[i]!=i{b.charge(4,c)?;parent[i]=parent[parent[i]];i=parent[i];}
        Ok(i)
    }
    for &[a,z,q] in faces{
        b.charge(16,c)?;
        for other in [z,q]{
            let mut r=root(&mut parent,a,b,c)?;let mut s=root(&mut parent,other,b,c)?;
            if r==s{continue;}
            if rank[r]<rank[s]{std::mem::swap(&mut r,&mut s);}
            parent[s]=r;
            if rank[r]==rank[s]{rank[r]=rank[r].checked_add(1).ok_or("E_LIMIT: solid incidence rank")?;}
        }
    }
    let mut roots=BTreeMap::new();let mut shells=Vec::<Shell>::new();let mut face_shells=Vec::with_capacity(faces.len());
    for (i,&f) in faces.iter().enumerate(){
        b.charge(48,c)?;
        let r=root(&mut parent,f[0],b,c)?;
        let shell=*roots.entry(r).or_insert_with(||{
            let id=shells.len();
            shells.push(Shell{faces:vec![],minimum:points[f[0]],maximum:points[f[0]],normalized_volume:0.});
            id
        });
        let s=&mut shells[shell];
        // Tetrahedral volume from a point belonging to this exact closed shell
        // avoids cancellation with unrelated exterior coordinates or shell size.
        let anchor=points[faces[s.faces.first().copied().unwrap_or(i)][0]];
        let v=f.map(|index|scale(sub(points[index],anchor),1./domain.size));
        s.normalized_volume=finite(s.normalized_volume+dot(v[0],cross(v[1],v[2]))/6.)?;
        for vertex in f{
            for axis in 0..3{
                s.minimum[axis]=s.minimum[axis].min(points[vertex][axis]);
                s.maximum[axis]=s.maximum[axis].max(points[vertex][axis]);
            }
        }
        s.faces.push(i);face_shells.push(shell);
    }
    if shells.len()!=expected{return Err("E_TOPOLOGY: independently derived separate solid count differs".into());}
    if shells.iter().any(|s|s.normalized_volume<p.minimum_component_volume){return Ok(None);}
    // The full BVH already ruled out inter-shell contact/crossing. One
    // certified outside point per pair then rules out nested material shells.
    // Box separations are exact comparisons of copied original coordinates.
    const RAYS:[Point;6]=[[1.,0.4375,0.3125],[0.25,1.,-0.1875],[-0.625,0.375,1.],
        [-1.,0.1875,-0.3125],[0.3125,-1.,0.5625],[0.1875,0.625,-1.]];
    for (i,s) in shells.iter().enumerate(){
        let mut hierarchy=None;
        for (j,other) in shells.iter().enumerate(){
            b.charge(24,c)?;
            if j==i||(0..3).any(|axis|s.maximum[axis]<other.minimum[axis]||other.maximum[axis]<s.minimum[axis]){continue;}
            if hierarchy.is_none(){
                hierarchy=Some(Bvh::build(s.faces.len(),8,|f|Ok(faces[s.faces[f]].map(|v|points[v])),b,c)?);
            }
            let h=hierarchy.as_ref().ok_or("E_INVARIANT: independent shell nesting hierarchy")?;
            if h.strict_shell_location(points[faces[other.faces[0]][0]],&RAYS,b,c)?.0!=ShellLocation::Outside{
                return Ok(None);
            }
        }
        if let Some(h)=hierarchy{b.release(h.resident_bytes());}
    }
    Ok(Some((shells,face_shells)))
}

fn shell_capture_sources(h:&Bvh,mesh:&Mesh,base:&Evidence,domain:Domain,limit:f64,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<Vec<(BTreeSet<usize>,BTreeSet<usize>)>>>{
    b.reserve(u64::try_from(mesh.shells.len())?.checked_mul(160).ok_or("E_LIMIT: separate shell evidence banks")?)?;
    let mut sources=vec![(BTreeSet::new(),BTreeSet::new());mesh.shells.len()];
    for sample in &base.samples{
        b.charge(16,c)?;
        let Some(camera)=sample.depth_camera else{continue};
        let point=domain.world(sample.point)?;
        let sigma=finite(sample.sigma*domain.size)?;
        if let DepthHit::Exact{hit,..}=checked_depth_hit(h,camera,point,sigma,limit,b,c)?{
            if !hit.barycentric_bounds.iter().all(|axis|axis[0]>0.)||mesh.face_sources[hit.index].is_none(){continue;}
            let shell=mesh.face_shells[hit.index];
            let entry=if sample.heldout{&mut sources[shell].1}else{&mut sources[shell].0};
            if !entry.contains(&sample.source){b.reserve(112)?;entry.insert(sample.source);}
        }
    }
    if sources.iter().any(|(fit,heldout)|fit.is_empty()||heldout.is_empty()){Ok(None)}else{Ok(Some(sources))}
}

fn proposed(row:&Value,base_points:&[Point],base_faces:&[[usize;3]],replacement:&BTreeSet<usize>,permitted:&BTreeSet<usize>,
    seam:&BTreeMap<[usize;2],i8>,domain:Domain,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Option<Mesh>>{
    let extra=array(&row["newVerticesMetres"])?;
    let new_faces=array(&row["triangles"])?;
    let vertices=base_points.len().checked_add(extra.len()).ok_or("E_LIMIT: exact hidden patch vertices")?;
    let faces=base_faces.len().checked_sub(replacement.len()).and_then(|n|n.checked_add(new_faces.len())).ok_or("E_LIMIT: exact hidden patch faces")?;
    if vertices>p.vertices||faces>p.faces{return Err("E_LIMIT: hidden topology family exceeds the admitted mesh domain".into());}
    let layout=u64::try_from(vertices)?.checked_mul(176).and_then(|x|x.checked_add(u64::try_from(faces).ok()?.checked_mul(144)?))
        .ok_or("E_LIMIT: topology candidate workspace")?;
    b.reserve(layout)?;
    let mut points=base_points.to_vec();
    for x in extra{
        b.charge(24,c)?;
        let pt=vector(x)?;
        if domain.local(pt).iter().any(|v|!v.is_finite()||*v<0.||*v>1.){return Ok(None);}
        points.push(pt);
    }
    let mut incidence=Vec::with_capacity(faces);
    let mut origin=Vec::with_capacity(faces);
    for (i,&face) in base_faces.iter().enumerate(){
        b.charge(16,c)?;
        if replacement.contains(&i){continue;}
        incidence.push(face);origin.push(Some(i));
    }
    let patch_start=incidence.len();
    for row in new_faces{
        b.charge(24,c)?;
        let face=indices(row,vertices)?;
        if face.iter().any(|i|*i<base_points.len()&&!permitted.contains(i)){
            return Err("E_SCOPE: patch cannot reach an unrelated native vertex".into());
        }
        incidence.push(face);origin.push(None);
    }
    let edge=match boundary(incidence[patch_start..].iter().copied(),b,c){
        Ok(x)=>x,Err(e) if e.to_string().starts_with("E_TOPOLOGY:")=>return Ok(None),Err(e)=>return Err(e)
    };
    b.reserve(u64::try_from(edge.len())?.checked_mul(112).ok_or("E_LIMIT: topology patch comparison")?)?;
    if &edge!=seam{return Ok(None);}
    let topology=match crate::owned_surface_edit::inspect_closed_topology(&incidence,b,c){
        Ok(x)=>x,Err(e) if e.to_string().starts_with("E_TOPOLOGY:")=>return Ok(None),Err(e)=>return Err(e)
    };
    if topology[0]==0||topology[1]!=0{return Ok(None);}
    let mut occupied=vec![false;vertices];
    for face in &incidence{b.charge(12,c)?;for &v in face{occupied[v]=true;}}
    if occupied[base_points.len()..].iter().any(|used|!*used){return Ok(None);}
    let mut remap=vec![0;vertices];
    let mut compact=Vec::new();
    for (i,(&pt,&used)) in points.iter().zip(&occupied).enumerate(){
        b.charge(16,c)?;
        if used{remap[i]=compact.len();compact.push(pt);}
    }
    for f in &mut incidence{b.charge(12,c)?;*f=f.map(|i|remap[i]);}
    let mut normals=vec![[0.;3];compact.len()];
    for f in &incidence{
        b.charge(64,c)?;
        let corners=f.map(|i|domain.local(compact[i]));
        let n=cross(sub(corners[1],corners[0]),sub(corners[2],corners[0]));
        if finite(norm(n))?<=p.min_area{return Ok(None);}
        for &i in f{normals[i]=add(normals[i],n);}
    }
    for n in &mut normals{
        b.charge(16,c)?;
        let length=finite(norm(*n))?;
        if length==0.{return Ok(None);}*n=scale(*n,1./length);
    }
    let mesh=Bvh::build(incidence.len(),8,|i|Ok(incidence[i].map(|v|compact[v])),b,c)?;
    let (pairs,hits)=mesh.surface_intersections(&incidence,p.pairs,1,b,c)?;
    b.release(mesh.resident_bytes());drop(mesh);
    if !hits.is_empty(){return Ok(None);}
    let Some((shells,face_shells))=connected_shells(&compact,&incidence,domain,topology[0],p,b,c)? else{return Ok(None);};
    let volume=shells.iter().map(|s|s.normalized_volume).sum::<f64>();
    Ok(Some(Mesh{vertices:compact,faces:incidence,face_sources:origin,normals,topology,pairs,shells,face_shells,
        volume:finite(volume*domain.size*domain.size*domain.size)?,normalized_volume:volume}))
}

pub(super) fn apply(extracted:&mut Value,spec:&Value,base:&Evidence,selection:&Evidence,domain:Domain,frame:&Value,
    p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        if spec.as_object().is_none_or(|x|x.len()!=5){return Err("E_SCOPE: exact source-bound hidden topology family".into());}
        let component=&extracted["component"];
        let baseline=request_digest(component,frame,b,c)?;
        if digest(&spec["baseBindingGeometryDigest"])?!=baseline{return Err("E_BINDING: signed hidden topology must target the exact freshly fitted geometry".into());}
        let states=array(&component["reconstructionEvidence"]["faceState"])?;
        let old_vertices=array(&component["vertices"])?;
        let old_faces=array(&component["triangles"])?;
        if states.len()!=old_faces.len(){return Err("E_INVARIANT: actual native hidden face evidence".into());}
        let count=array(&spec["replaceFaces"])?;
        let variants=array(&spec["alternatives"])?;
        if count.is_empty()||variants.len()<2{return Err("E_SCOPE: enumerate actual hidden patches and alternative topologies".into());}
        b.reserve(u64::try_from(old_vertices.len())?.checked_mul(48)
            .and_then(|n|n.checked_add(u64::try_from(old_faces.len()).ok()?.checked_mul(192)?))
            .ok_or("E_LIMIT: exact reference topology data")?)?;
        let mut replacement=BTreeSet::new();
        let mut permitted=BTreeSet::new();
        let mut base_points=Vec::with_capacity(old_vertices.len());
        let mut base_faces=Vec::with_capacity(old_faces.len());
        for v in old_vertices{b.charge(16,c)?;base_points.push(vector(v)?);}
        for f in old_faces{b.charge(24,c)?;base_faces.push(indices(f,base_points.len())?);}
        for id in count{
            b.charge(32,c)?;
            let id=super::count(id)?;
            if states.get(id).is_none_or(|s|s!="constructed-completion")||!replacement.insert(id){
                return Err("E_SCOPE: replace only separately named unobserved fit faces".into());
            }
            permitted.extend(base_faces[id]);
        }
        let seam=boundary(replacement.iter().map(|&i|base_faces[i]),b,c)?;
        b.reserve(u64::try_from(seam.len())?.checked_mul(112).ok_or("E_LIMIT: retained hidden boundary")?)?;
        if seam.is_empty(){return Err("E_SCOPE: a hidden edit needs an unchanged fitted boundary collar".into());}
        let reference=Bvh::build(base_faces.len(),8,|i|Ok(base_faces[i].map(|v|base_points[v])),b,c)?;
        let limit=p.closed_heldout_first_hit_sigma.ok_or("E_EVIDENCE: exact original first-hit support")?;
        let mut seen=BTreeSet::new();let mut outcomes=Vec::new();let mut valid_topologies=BTreeSet::new();
        let mut rejected_topologies=BTreeSet::new();
        let mut accepted=0usize;let mut winner=None;
        for row in variants{
            b.charge(48,c)?;
            if row.as_object().is_none_or(|r|r.len()!=3){return Err("E_SCOPE: exact topology candidate wire shape".into());}
            let id=label(&row["id"],p)?;
            b.reserve(u64::try_from(id.len())?.checked_mul(4).and_then(|n|n.checked_add(768)).ok_or("E_LIMIT: retained topology outcome")?)?;
            if !seen.insert(id.clone()){return Err("E_SCOPE: duplicate topology candidate identity".into());}
            let prior=b.live_bytes;
            let candidate=(||->Result<Option<(Mesh,Value,Value,Value)>>{
                let Some(mesh)=proposed(row,&base_points,&base_faces,&replacement,&permitted,&seam,domain,p,b,c)? else{return Ok(None);};
                let h=Bvh::build(mesh.faces.len(),8,|i|Ok(mesh.faces[i].map(|v|mesh.vertices[v])),b,c)?;
                let Some(common)=original_checks(&h,Some(&reference),Some(&mesh.face_sources),base,domain,limit,b,c)? else{return Ok(None);};
                let support=if mesh.shells.len()>1{
                    let Some(sources)=shell_capture_sources(&h,&mesh,base,domain,limit,b,c)?else{return Ok(None);};
                    json!(sources.into_iter().map(|(fit,heldout)|json!({"fitOriginalSourceIndices":fit,
                        "heldoutOriginalSourceIndices":heldout})).collect::<Vec<_>>())
                }else{Value::Null};
                let extra=original_checks(&h,None,None,selection,domain,limit,b,c)?.unwrap_or(Value::Null);
                Ok(Some((mesh,common,extra,support)))
            })();
            b.live_bytes=prior;
            let Some((mesh,common,extra,support))=candidate? else{
                outcomes.push(json!({"id":id,"state":"incompatible-topology-or-base-originals"}));continue;};
            let topology=mesh.topology;
            valid_topologies.insert(topology);
            let compatible=!extra.is_null();
            outcomes.push(json!({"id":id,"state":if compatible{"compatible"}else{"incompatible-selection-originals"},
                "topology":topology,"checkedPairCount":mesh.pairs,"worldSignedVolume":mesh.volume}));
            if compatible{
                accepted+=1;
                if accepted==1{
                    let n=u64::try_from(mesh.vertices.len())?.checked_mul(64)
                        .and_then(|x|x.checked_add(u64::try_from(mesh.faces.len()).ok()?.checked_mul(96)?))
                        .and_then(|x|x.checked_add(u64::try_from(mesh.shells.len()).ok()?.checked_mul(144)?))
                        .ok_or("E_LIMIT: retained exact topology candidate")?;
                    let available=b.max_bytes.saturating_sub(b.live_bytes);
                    let original_bytes=crate::native_program::value_bytes(&common,available,0)?
                        .checked_add(crate::native_program::value_bytes(&extra,available,0)?)
                        .and_then(|n|n.checked_add(crate::native_program::value_bytes(&support,available,0).ok()?))
                        .ok_or("E_LIMIT: retained original witness")?;
                    let residency=n.checked_add(original_bytes).ok_or("E_LIMIT: retained topology winner")?;
                    b.reserve(residency)?;winner=Some((id,mesh,common,extra,support,residency));
                }else if let Some((_,_,_,_,_,bytes))=winner.take(){b.release(bytes);}
            }else{rejected_topologies.insert(topology);}
        }
        let distinguish=winner.as_ref().is_some_and(|(_,mesh,_,_,_,_)|rejected_topologies.iter().any(|z|*z!=mesh.topology));
        let selected=if distinguish{
            let (id,mesh,mut common,mut extra,support,_)=winner.ok_or("E_INVARIANT: directly distinguished hidden topology")?;
            install(extracted,mesh,&id,&baseline,support,b,c)?;
            let rays=array(&extra["originalHeldoutRays"])?.len();
            common["originalHeldoutRays"].as_array_mut().ok_or("E_INVARIANT: actual base depth witnesses")?
                .append(extra["originalHeldoutRays"].as_array_mut().ok_or("E_INVARIANT: actual selecting depth witnesses")?);
            retain_selection_free_space(&mut common,&mut extra)?;
            extracted["closedDepthWitness"]=common;
            extracted["report"]["selectedMeshOriginalEvidence"]=json!({"actualFirstHitRays":extracted["closedDepthWitness"]["originalHeldoutRays"].as_array().map(Vec::len),
                "selectingOriginalFirstHitRays":rays,"heldoutUsedForFieldFit":false,"selectionWasRestrictedToDeclaredFamily":true,
                "baseFieldObservationsDescribeBaseline":true});
            Some(id)
        }else{None};
        let selected_by_original=selected.is_some();
        Ok(json!({"mode":"local-hidden-topology-patches-with-fixed-measured-faces","selectedCandidate":selected,
            "compatibleCount":accepted,"comparedDistinctBaseTopologies":valid_topologies.len(),
            "selectionCaptures":selection.reports,"candidateAlternatives":outcomes,"recipe":spec,
            "selectionAuthority":if selected_by_original{"bounded-original-selection-comparison"}else{"unresolved"},
            "comparisonScope":"finite independently compared hidden patch topologies; never a canonical fact","canonicalFact":false}))
    })
}

fn install(extracted:&mut Value,mesh:Mesh,id:&str,baseline:&str,support:Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let component=&mut extracted["component"];
    let v=u64::try_from(mesh.vertices.len())?;let f=u64::try_from(mesh.faces.len())?;
    b.reserve(v.checked_mul(512).and_then(|n|n.checked_add(f.checked_mul(448)?))
        .ok_or("E_LIMIT: emitted hidden topology buffers and face evidence")?)?;
    let evidence=&mut component["reconstructionEvidence"];
    let old_cells=array(&evidence["faceCells"])?;
    let old_states=array(&evidence["faceState"])?;
    let hits=array(&evidence["measuredFitFaceCorrespondence"]["hits"])?;
    b.reserve(u64::try_from(old_states.len())?.checked_mul(24).ok_or("E_LIMIT: fitted triangle ancestry map")?)?;
    let mut reverse=vec![None;old_states.len()];
    let mut states=Vec::with_capacity(mesh.faces.len());let mut cells=Vec::with_capacity(mesh.faces.len());
    let mut hidden_count=0usize;
    for (i,source) in mesh.face_sources.iter().enumerate(){
        b.charge(24,c)?;
        if let Some(s)=source{reverse[*s]=Some(i);cells.push(old_cells[*s].clone());states.push(old_states[*s].clone());}
        else{cells.push(Value::Null);states.push(json!("constructed-completion"));}
        if states.last().is_some_and(|x|x=="constructed-completion"){hidden_count+=1;}
    }
    let mut remapped=Vec::new();
    for hit in hits{
        b.charge(32,c)?;
        let i=count(&hit["face"])?;
        let actual=reverse.get(i).copied().flatten().ok_or("E_INTEGRITY: fitted first-hit anchor omitted by topology patch")?;
        let bytes=crate::native_program::value_bytes(hit,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(bytes.checked_add(64).ok_or("E_LIMIT: retained mapped original fit ray")?)?;
        let mut hit=hit.clone();hit["face"]=json!(actual);remapped.push(hit);
    }
    evidence["measuredFitFaceCorrespondence"]["hits"]=json!(remapped);
    evidence["faceCells"]=json!(cells);evidence["faceState"]=json!(states);
    evidence["originalFittedFaceAncestry"]=json!(mesh.face_sources);
    evidence["faceIndexSpace"]=json!("selected explicit surface faces; baseline finite-element samples retain original cell scope");
    evidence["unobservedRegionAuthority"]=json!("selected bounded topology hypothesis; not canonical anatomy");
    if mesh.shells.len()>1{
        let mut separated=Vec::new();
        for (ordinal,shell) in mesh.shells.iter().enumerate(){
            b.charge(64,c)?;
            let workspace=u64::try_from(shell.faces.len())?.checked_mul(864).ok_or("E_LIMIT: separately usable native shell layout")?;
            b.reserve(workspace)?;
            let mut lookup=BTreeMap::new();let mut vertices=Vec::new();
            let mut triangles=Vec::new();let mut fitted=Vec::new();
            for &f in &shell.faces{
                b.charge(48,c)?;
                let mut local=[0;3];
                for (i,&v) in mesh.faces[f].iter().enumerate(){
                    local[i]=*lookup.entry(v).or_insert_with(||{let at=vertices.len();vertices.push(v);at});
                }
                triangles.push(local);
                if evidence["faceState"][f]=="measured-first-hit-fit"{
                    let prior=mesh.face_sources[f].ok_or("E_INTEGRITY: each measured shell anchor must retain exact earlier incidence")?;
                    fitted.push(prior);
                }
            }
            if fitted.is_empty(){return Err("E_EVIDENCE: a separate shell has no retained measured fitting anchors".into());}
            let anchor=json!({"baseBindingGeometryDigest":baseline,"retainedSourceFaces":fitted});
            let shell_id=crate::operative::digest("K01-measured-solid-component-ancestry/v1",&anchor)?;
            separated.push(json!({"shellBindingDigest":shell_id,"ancestry":anchor,"vertexIndices":vertices,
                "faceIndices":shell.faces,"localTriangles":triangles,"originalPartitions":support[ordinal],
                "canonicalMutation":false,"independentlyCheckedDisjoint":true}));
        }
        evidence["separateMeasuredShells"]=json!(separated);
    }
    let scope=component["faceLabels"].as_array().and_then(|rows|rows.first()).and_then(Value::as_str)
        .ok_or("E_INVARIANT: signed solid component role")?.to_owned();
    component["faceLabels"]=json!(vec![scope;mesh.faces.len()]);
    component["uv"]=json!(vec![[0.;2];mesh.vertices.len()]);
    component["vertices"]=json!(mesh.vertices);component["triangles"]=json!(mesh.faces);component["normals"]=json!(mesh.normals);
    component["hiddenCompletionCandidate"]=json!(id);
    let report=&mut extracted["report"];
    report["vertices"]=json!(v);report["faces"]=json!(f);
    report["connectedComponents"]=json!(mesh.topology[0]);report["boundaryLoops"]=json!(mesh.topology[1]);report["genusSum"]=json!(mesh.topology[2]);
    report["worldVolume"]=json!(mesh.volume);report["exactSelfIntersectionPairChecks"]=json!(mesh.pairs);
    report["constructedCompletionFaces"]=json!(hidden_count);report["sourceSupportedFitFaces"]=json!(f-u64::try_from(hidden_count)?);
    report["normalizedSignedVolume"]=json!(mesh.normalized_volume);
    Ok(())
}

#[cfg(test)]
mod future_distinct_topology_fixtures{
    use super::*;
    #[test]
    fn separate_positive_shells_need_separate_original_partitions_and_cannot_hide_nesting()->Result<()>{
        fn tetra(origin:Point,size:f64)->[Point;4]{
            [origin,add(origin,[size,0.,0.]),add(origin,[0.,size,0.]),add(origin,[0.,0.,size])]
        }
        let mut points=tetra([0.1,0.1,0.2],0.25).to_vec();
        points.extend(tetra([0.55,0.1,0.2],0.25));
        let faces=vec![[0,2,1],[0,1,3],[0,3,2],[1,2,3],[4,6,5],[4,5,7],[4,7,6],[5,6,7]];
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let mut p=Policy::read(&tests::policy())?;p.minimum_component_volume=1e-8;
        let domain=Domain{origin:[0.;3],size:1.};
        let (shells,face_shells)=connected_shells(&points,&faces,domain,2,&p,&mut b,&c)?
            .ok_or("E_FIXTURE: two independently separated shells")?;
        assert_eq!(face_shells,[0,0,0,0,1,1,1,1]);
        let mesh=Mesh{vertices:points,faces:faces.clone(),face_sources:(0..8).map(Some).collect(),
            normals:vec![],topology:[2,0,0],pairs:0,volume:0.,normalized_volume:0.,shells,face_shells};
        let h=Bvh::build(faces.len(),8,|f|Ok(faces[f].map(|i|mesh.vertices[i])),&mut b,&c)?;
        let ray=|x,source,heldout|Sample{source,heldout,pixel:7,point:[x,0.14,0.2],
            depth_camera:Some([x,0.14,-1.]),sigma:0.0001,normal:[0.,0.,-1.],area:1.,weight:1.};
        let mut base=Evidence{samples:vec![ray(0.13,0,false),ray(0.13,1,true),ray(0.58,2,false)],rays:vec![],reports:vec![]};
        assert!(shell_capture_sources(&h,&mesh,&base,domain,3.,&mut b,&c)?.is_none());
        base.samples.push(ray(0.58,3,true));
        let sources=shell_capture_sources(&h,&mesh,&base,domain,3.,&mut b,&c)?
            .ok_or("E_FIXTURE: shell-wise independent original support")?;
        assert_eq!(sources[0],(BTreeSet::from([0]),BTreeSet::from([1])));
        assert_eq!(sources[1],(BTreeSet::from([2]),BTreeSet::from([3])));
        let mut nested=tetra([0.1,0.1,0.1],0.7).to_vec();
        nested.extend(tetra([0.24,0.23,0.22],0.09));
        assert!(connected_shells(&nested,&faces,domain,2,&p,&mut b,&c)?.is_none());
        Ok(())
    }

    #[test]
    fn original_visible_clearance_can_distinguish_tunnel_from_closed_alternative()->Result<()>{
        let points=[[0.2,0.2,0.2],[0.8,0.2,0.2],[0.8,0.8,0.2],[0.2,0.8,0.2],
                    [0.2,0.2,0.8],[0.8,0.2,0.8],[0.8,0.8,0.8],[0.2,0.8,0.8]];
        let faces=[[0,2,1],[0,3,2],[4,5,6],[4,6,7],[0,1,5],[0,5,4],
                   [1,2,6],[1,6,5],[2,3,7],[2,7,6],[3,0,4],[3,4,7]];
        let original=json!({"component":{"id":"fixture","vertices":points,"triangles":faces,"faceLabels":vec!["body";12],
            "reconstructionEvidence":{"faceState":(0..12).map(|i|if i<2{"measured-first-hit-fit"}else{"constructed-completion"}).collect::<Vec<_>>(),
                "faceCells":(0..12).collect::<Vec<_>>(),"measuredFitFaceCorrespondence":{"hits":[{"face":0,"source":0,"pixel":7}]}}},"report":{}});
        let mut tunnel=Vec::<[usize;3]>::new();
        for (outer,inner) in [([0,1,5,4],[8,9,10,11]),([2,3,7,6],[13,12,15,14])]{
            for i in 0..4{
                let z=(i+1)%4;
                tunnel.push([outer[i],outer[z],inner[z]]);
                tunnel.push([outer[i],inner[z],inner[i]]);
            }
        }
        for i in 0..4{
            let z=(i+1)%4;
            tunnel.push([8+i,8+z,12+z]);tunnel.push([8+i,12+z,12+i]);
        }
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<25,1<<27);
        let frame=json!("registered");
        let pin=request_digest(&original["component"],&frame,&mut b,&c)?;
        let spec=json!({"schema":HIDDEN_TOPOLOGY_FAMILY,"baseBindingGeometryDigest":pin,"replaceFaces":[4,5,8,9],
            "selectionDepthSources":[],"alternatives":[
                {"id":"closed","newVerticesMetres":[],"triangles":[faces[4],faces[5],faces[8],faces[9]]},
                {"id":"tunnel","newVerticesMetres":[[0.4,0.2,0.4],[0.6,0.2,0.4],[0.6,0.2,0.6],[0.4,0.2,0.6],
                    [0.4,0.8,0.4],[0.6,0.8,0.4],[0.6,0.8,0.6],[0.4,0.8,0.6]],"triangles":tunnel}]});
        let depth=|source,heldout,origin,point|Sample{source,heldout,pixel:7,point,depth_camera:Some(origin),
            sigma:0.0001,normal:[0.,0.,1.],area:1.,weight:1.};
        let base=Evidence{samples:vec![depth(0,false,[0.58,0.43,-1.],[0.58,0.43,0.2]),
            depth(1,true,[0.58,0.43,-1.],[0.58,0.43,0.2])],rays:vec![],reports:vec![]};
        let mut selecting=Evidence{samples:vec![],rays:vec![],reports:vec![]};
        let mut p=Policy::read(&tests::policy())?;p.closed_heldout_first_hit_sigma=Some(3.);
        p.vertices=100;p.faces=100;p.pairs=10000;
        let domain=Domain{origin:[0.;3],size:1.};
        let mut actual=original.clone();
        let no_observations=apply(&mut actual,&spec,&base,&selecting,domain,&frame,&p,&mut b,&c)?;
        assert_eq!(no_observations["compatibleCount"],2);assert_eq!(no_observations["comparedDistinctBaseTopologies"],2);
        assert!(no_observations["selectedCandidate"].is_null());assert_eq!(actual,original);
        // Independent camera at the lower end of the opening. The retained
        // fit ray strikes a known exterior wall, while the independent clear
        // interval traverses the actual bore without an inferred depth value.
        selecting.samples.push(depth(2,true,[0.31,-1.,0.36],[0.31,0.2,0.36]));
        selecting.rays.push(Ray{origin:[0.5,0.,0.5],end:[0.5,1.,0.5],source:2,pixel:8,heldout:true});
        let choice=apply(&mut actual,&spec,&base,&selecting,domain,&frame,&p,&mut b,&c)?;
        assert_eq!(choice["selectedCandidate"],"tunnel");
        assert_eq!(actual["report"]["genusSum"],1);
        assert_eq!(actual["component"]["triangles"][0],json!(faces[0]));
        assert_eq!(actual["component"]["reconstructionEvidence"]["measuredFitFaceCorrespondence"]["hits"][0]["face"],0);
        let wrong=faces.iter().map(|f|f.map(|i|points[i])).collect::<Vec<_>>();
        let read_points=array(&actual["component"]["vertices"])?;
        let idx=array(&actual["component"]["triangles"])?;
        let parsed=idx.iter().map(|v|->Result<[Point;3]>{
            let i=indices(v,read_points.len())?;
            Ok([vector(&read_points[i[0]])?,vector(&read_points[i[1]])?,vector(&read_points[i[2]])?])
        }).collect::<Result<Vec<_>>>()?;
        let witness=&actual["closedDepthWitness"];
        assert_eq!(extract::observe_reopened_depth(witness,&parsed,&mut b,&c)?["verifiedFreeSpaceRays"],1);
        assert!(extract::observe_reopened_depth(witness,&wrong,&mut b,&c).is_err());
        let mut tampered=spec.clone();tampered["baseBindingGeometryDigest"]=json!("0".repeat(64));
        assert!(apply(&mut original.clone(),&tampered,&base,&selecting,domain,&frame,&p,&mut b,&c).is_err());
        Ok(())
    }
}
