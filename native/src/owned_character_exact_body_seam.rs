//! Exact cross-observation body seam assembly, separate from immutable
//! acquisition inputs and the unstitched body/rig/material representation.
use super::{size,source_receipt,Bvh,Piece,Point,Ref};
use crate::{native_geometry::orientation_2d,owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cmp::Ordering,collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

type Position=[u64;3];
fn position(point:Point)->Position{point.map(|v|if v==0.{0}else{v.to_bits()})}
fn ordered<T:Ord+Copy>(a:T,z:T)->[T;2]{if a<z{[a,z]}else{[z,a]}}

#[derive(Clone,Copy)]
struct Boundary {piece:usize,face:usize,local:[usize;2],positions:[Position;2]}

fn unresolved(state:&str)->Value{
    json!({"state":state,"nativeBody":null,"sourceObservationsRetained":true,"canonicalMutation":false})
}
fn seam_contacts(pieces:&[Piece],maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<[Boundary;2]>>>{
    let mut families=BTreeMap::<[Position;2],Vec<Boundary>>::new();
    for (piece_id,piece) in pieces.iter().enumerate(){
        let mut edges=BTreeMap::<[usize;2],(usize,[usize;2],usize)>::new();
        for (face,ids) in piece.faces.iter().enumerate(){
            for k in 0..3{
                b.charge(32,c)?;
                let a=ids[k];let z=ids[(k+1)%3];
                let key=ordered(a,z);
                if let Some((_,direction,n))=edges.get_mut(&key){
                    if *n!=1||*direction!=[z,a]{return Ok(None);}
                    *n=2;
                }else{b.reserve(128)?;edges.insert(key,(face,[a,z],1));}
            }
        }
        for (_, (face,local,n)) in edges{
            b.charge(24,c)?;
            if n==2{continue;}
            let positions=local.map(|v|position(piece.vertices[v]));
            if positions[0]==positions[1]{return Ok(None);}
            b.reserve(256)?;
            families.entry(ordered(positions[0],positions[1])).or_default().push(Boundary{piece:piece_id,face,local,positions});
        }
    }
    let mut pairs=Vec::new();
    for rows in families.into_values(){
        b.charge(u64::try_from(rows.len())?.checked_mul(16).and_then(|v|v.checked_add(32)).ok_or("E_LIMIT: measured seam owner enumeration")?,c)?;
        let cross=rows.iter().any(|row|pieces[row.piece].family=="visible-shared-body")
            &&rows.iter().any(|row|pieces[row.piece].family=="measured-bare-counterpart");
        if !cross{continue;}
        let [a,z]=rows.as_slice()else{return Ok(None);};
        if a.positions!=[z.positions[1],z.positions[0]]{return Ok(None);}
        if pairs.len()>=maximum{return Err("E_LIMIT: actual measured Character seam edge count".into());}
        b.reserve(256)?;
        pairs.push([*a,*z]);
    }
    Ok(Some(pairs))
}

struct Union {parent:Vec<usize>,depth:Vec<u8>}
impl Union{
    fn with_len(n:usize)->Self{Self{parent:(0..n).collect(),depth:vec![0;n]}}
    fn root(&self,mut i:usize,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        while i!=self.parent[i]{b.charge(6,c)?;i=self.parent[i];}Ok(i)
    }
    fn join(&mut self,a:usize,z:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
        let mut a=self.root(a,b,c)?;let mut z=self.root(z,b,c)?;
        if a==z{return Ok(());}
        if self.depth[a]<self.depth[z]{std::mem::swap(&mut a,&mut z);}
        self.parent[z]=a;if self.depth[a]==self.depth[z]{self.depth[a]+=1;}
        Ok(())
    }
}

fn verify_topology(triangles:&[[usize;3]],vertices:&[Point],b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<[usize;2]>>>{
    let mut edges=BTreeMap::<[usize;2],([usize;2],bool)>::new();
    let mut links=BTreeMap::<usize,Vec<[usize;2]>>::new();
    for ids in triangles{
        if ids[0]==ids[1]||ids[0]==ids[2]||ids[1]==ids[2]{return Ok(None);}
        let mut nondegenerate=false;
        for axis in 0..3{
            let coords=ids.map(|i|[vertices[i][(axis+1)%3],vertices[i][(axis+2)%3]]);
            if orientation_2d(coords,b,c)?!=Ordering::Equal{nondegenerate=true;break;}
        }
        if !nondegenerate{return Ok(None);}
        for i in 0..3{
            b.charge(32,c)?;b.reserve(256)?;
            let a=ids[i];let z=ids[(i+1)%3];let u=ids[(i+2)%3];
            if let Some((direction,paired))=edges.get_mut(&ordered(a,z)){
                if *paired||*direction!=[z,a]{return Ok(None);}
                *paired=true;
            }else{edges.insert(ordered(a,z),([a,z],false));}
            links.entry(a).or_default().push([z,u]);
        }
    }
    // A manifold surface link is a single simple path (boundary) or cycle.
    for link in links.into_values(){
        let mut graph=BTreeMap::<usize,BTreeSet<usize>>::new();
        for [a,z] in link{
            b.charge(32,c)?;b.reserve(256)?;
            if !graph.entry(a).or_default().insert(z)||!graph.entry(z).or_default().insert(a){return Ok(None);}
        }
        let mut endpoints=0usize;
        for neighbors in graph.values(){
            b.charge(16,c)?;
            if neighbors.len()==1{endpoints+=1;}else if neighbors.len()!=2{return Ok(None);}
        }
        if endpoints!=0&&endpoints!=2{return Ok(None);}
        let Some((&seed,_))=graph.first_key_value()else{return Ok(None);};
        let mut reached=BTreeSet::new();let mut queue=vec![seed];
        while let Some(node)=queue.pop(){
            b.charge(16,c)?;b.reserve(96)?;
            if !reached.insert(node){continue;}
            queue.extend(graph[&node].iter().filter(|v|!reached.contains(*v)).copied());
        }
        if reached.len()!=graph.len(){return Ok(None);}
    }
    let mut boundaries=Vec::new();
    for (direction,paired) in edges.into_values(){if !paired{boundaries.push(direction);}}
    Ok(Some(boundaries))
}

pub(super) fn assemble(pieces:&[Piece],frame:&Value,membership:&Value,scope:&Value,maximum_components:usize,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let result=b.with_live_scope(|b|->Result<Value>{
        let edge_limit=size(&scope["maximumSeamEdges"])?;
        let pair_limit=size(&scope["maximumVerificationPairs"])?;
        if edge_limit>262144||pair_limit>16777216{return Err("E_LIMIT: exact independent Character seam grants".into());}
        let Some(pairs)=seam_contacts(pieces,edge_limit,b,c)?else{
            return Ok(unresolved("unresolved-ambiguous-directed-measured-body-seams"));
        };
        if pairs.is_empty(){return Ok(unresolved("unresolved-no-exact-measured-body-seam"));}
        let mut offsets=Vec::new();let mut vertices_count=0usize;let mut face_count=0usize;
        for piece in pieces{
            b.charge(16,c)?;b.reserve(48)?;offsets.push(vertices_count);
            vertices_count=vertices_count.checked_add(piece.vertices.len()).ok_or("E_LIMIT: assembled source vertices")?;
            face_count=face_count.checked_add(piece.faces.len()).ok_or("E_LIMIT: assembled source faces")?;
        }
        let storage=u64::try_from(vertices_count)?.checked_mul(512)
            .and_then(|v|v.checked_add(u64::try_from(face_count).ok()?.checked_mul(1024)?))
            .ok_or("E_LIMIT: simultaneous assembled surface, incidence and original lineage")?;
        b.reserve(storage)?;
        let mut union=Union::with_len(vertices_count);
        let mut components=Union::with_len(pieces.len());
        let index=|piece:usize,vertex:usize|offsets[piece]+vertex;
        let mut seam_faces=Vec::new();
        for [a,z] in &pairs{
            b.charge(32,c)?;b.reserve(960)?;
            components.join(a.piece,z.piece,b,c)?;
            for k in 0..2{
                let u=index(a.piece,a.local[k]);let v=index(z.piece,z.local[1-k]);
                union.join(u,v,b,c)?;
            }
            seam_faces.push(json!({"first":source_receipt(pieces,Ref{domain:a.piece,face:a.face}),
                "second":source_receipt(pieces,Ref{domain:z.piece,face:z.face}),
                "sourceEndpoints":[pieces[a.piece].vertices[a.local[0]],pieces[a.piece].vertices[a.local[1]]]}));
        }
        let mut remap=BTreeMap::<usize,usize>::new();let mut vertices=Vec::new();let mut origins=Vec::<Vec<Value>>::new();
        // An actual multi-chart junction is admissible when its complete link
        // is a manifold. It cannot, however, identify two different vertices
        // inside any single measured source piece.
        let mut local_owners=BTreeSet::<(usize,usize)>::new();
        let mut triangles=Vec::new();let mut face_refs=Vec::new();let mut domains=BTreeMap::<usize,Vec<usize>>::new();
        for (piece_id,piece) in pieces.iter().enumerate(){
            let domain=components.root(piece_id,b,c)?;
            if domains.len()>=maximum_components&&!domains.contains_key(&domain){
                return Err("E_LIMIT: actual independently assembled body component count".into());
            }
            let mut ids=Vec::new();
            for (i,&point) in piece.vertices.iter().enumerate(){
                b.charge(32,c)?;
                let k=union.root(index(piece_id,i),b,c)?;
                if !local_owners.insert((k,piece_id)){
                    return Ok(unresolved("unresolved-measured-seam-aliases-two-indices-in-one-source"));
                }
                let id=*remap.entry(k).or_insert_with(||{let id=vertices.len();vertices.push(point);origins.push(Vec::new());id});
                if vertices[id]!=point{return Err("E_INTEGRITY: proposed seam moves measured Character geometry".into());}
                origins[id].push(json!({"sourceKind":piece.family,"sourcePatchIndex":piece.source_object_index,
                    "sourceRegionSeed":piece.region,"sourceVertex":piece.vertex_source[i]}));
                ids.push(id);
            }
            for (i,tri) in piece.faces.iter().enumerate(){
                b.charge(24,c)?;
                domains.entry(domain).or_default().push(triangles.len());
                triangles.push(tri.map(|v|ids[v]));
                face_refs.push(Ref{domain:piece_id,face:i});
            }
        }
        let Some(boundary)=verify_topology(&triangles,&vertices,b,c)?else{
            return Ok(unresolved("unresolved-exact-body-seam-would-break-surface-topology"));
        };
        let tree=Bvh::build(triangles.len(),4,|i|Ok(triangles[i].map(|v|vertices[v])),b,c)?;
        let (tested,conflicts)=tree.surface_intersections(&triangles,pair_limit,1,b,c)?;
        let resident=tree.resident_bytes();drop(tree);b.release(resident);
        if let Some([a,z])=conflicts.first().copied(){
            let mut result=unresolved("unresolved-measured-body-seam-has-actual-post-stitch-intersection");
            result["firstConflict"]=json!({"first":source_receipt(pieces,face_refs[a]),"second":source_receipt(pieces,face_refs[z])});
            return Ok(result);
        }
        let mut vertex_domain=BTreeMap::<usize,usize>::new();
        for (&domain,faces) in &domains{for &face in faces{
            b.charge(24,c)?;
            for id in triangles[face]{
                if vertex_domain.insert(id,domain).is_some_and(|d|d!=domain){
                    return Err("E_INTEGRITY: exact seam correction has different component ownership for one native vertex".into());
                }
            }
        }}
        let mut retained_boundaries=BTreeMap::<usize,Vec<[usize;2]>>::new();
        for edge in boundary{
            b.charge(12,c)?;
            retained_boundaries.entry(vertex_domain[&edge[0]]).or_default().push(edge);
        }
        let mut output=Vec::new();let mut source_maps=Vec::new();
        for (domain,faces) in domains{
            let mut vertex_local=BTreeMap::new();let mut local_points=Vec::new();let mut local_origins=Vec::new();
            let mut local_tris=Vec::new();let mut sources=Vec::new();
            for face in faces{
                b.charge(32,c)?;
                local_tris.push(triangles[face].map(|v|*vertex_local.entry(v).or_insert_with(||{
                    let n=local_points.len();local_points.push(vertices[v]);local_origins.push(std::mem::take(&mut origins[v]));n
                })));
                sources.push(source_receipt(pieces,face_refs[face]));
            }
            let empty=Vec::new();
            let edges=retained_boundaries.get(&domain).unwrap_or(&empty);
            let name=format!("body-seam-root-{domain}");
            output.push(json!({"id":name,"vertices":local_points,"triangles":local_tris}));
            source_maps.push(json!({"component":name,
                "faceSources":sources,"vertexSources":local_origins,
                "nativeOpenBoundaryEdges":edges.iter().map(|edge|edge.map(|v|vertex_local[&v])).collect::<Vec<_>>()}));
        }
        Ok(json!({"schema":"asterion.character-measured-exact-body-seam-assembly/1","state":"independently-checked-exact-from-measured-body-seams",
            "nativeBody":{"schema":"asterion.character-independent-observed-body-mesh/1","characterForm":membership["characterForm"],
                "frame":frame,"units":"m","space":"world","deformation":"final","registeredPoseSha256":membership["registeredPoseSha256"],
                "bareConfigurationSha256":membership["bareConfigurationSha256"],"materials":[],"components":output},
            "sourceMaps":source_maps,"measuredSeamEdgePairs":seam_faces,"actualPostStitchTrianglePairsTested":tested,"sourceObservationsRetained":true,
            "sourceGeometryMoved":false,"newBoundaryCaps":false,"unobservedAnatomyInferred":false,"newMaterialOrRigBinding":false,
            "canonicalMutation":false,"empiricalAcceptance":"pending"}))
    })?;
    let retained=crate::native_program::value_bytes(&result,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(retained)?;Ok(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn patch(family:&'static str,region:usize,points:[Point;3])->Piece{
        Piece{family,region,source_object_index:region,vertices:points.into(),faces:vec![[0,1,2]],
            vertex_source:vec![0,1,2],face_source:vec![region],bare_patch_incidence:None,partial_face_incidence:None,rational_refinement:None}
    }
    fn check(pieces:&[Piece])->Value{
        assemble(pieces,&json!("world"),&json!({"characterForm":"example"}),&json!({"maximumSeamEdges":16,"maximumVerificationPairs":64}),
            8,&mut Budget::new(1<<26,1<<25),&AtomicBool::new(false)).unwrap()
    }
    #[test]
    fn exact_reversed_measured_edge_stitches_native_topology_and_both_source_vertex_lineages(){
        let a=[0.,0.,1.];let z=[1.,0.,1.];
        let output=check(&[patch("visible-shared-body",4,[a,z,[0.,1.,1.]]),
            patch("measured-bare-counterpart",9,[z,a,[1.,-1.,1.25]])]);
        assert_eq!(output["state"],"independently-checked-exact-from-measured-body-seams");
        assert_eq!(output["nativeBody"]["components"][0]["triangles"],json!([[0,1,2],[1,0,3]]));
        assert_eq!(output["sourceMaps"][0]["vertexSources"][0].as_array().unwrap().len(),2);
        assert_eq!(output["sourceMaps"][0]["nativeOpenBoundaryEdges"].as_array().unwrap().len(),4);
        assert_eq!(output["measuredSeamEdgePairs"][0]["first"]["sourceFace"],4);
        assert_eq!(output["measuredSeamEdgePairs"][0]["second"]["sourceFace"],9);
        assert_eq!(output["sourceGeometryMoved"],false);
    }
    #[test]
    fn four_independent_charts_meet_at_a_complete_observed_manifold_fan(){
        let o=[0.,0.,1.];let e=[1.,0.,1.];let n=[0.,1.,1.];let w=[-1.,0.,1.];let s=[0.,-1.,1.];
        let output=check(&[
            patch("visible-shared-body",0,[o,e,n]),patch("measured-bare-counterpart",1,[o,n,w]),
            patch("visible-shared-body",2,[o,w,s]),patch("measured-bare-counterpart",3,[o,s,e]),
        ]);
        assert_eq!(output["state"],"independently-checked-exact-from-measured-body-seams");
        assert_eq!(output["nativeBody"]["components"][0]["vertices"].as_array().unwrap().len(),5);
        assert_eq!(output["sourceMaps"][0]["vertexSources"][0].as_array().unwrap().len(),4);
        assert_eq!(output["sourceMaps"][0]["nativeOpenBoundaryEdges"].as_array().unwrap().len(),4);
        assert_eq!(output["measuredSeamEdgePairs"].as_array().unwrap().len(),4);
        assert_eq!(output["sourceGeometryMoved"],false);
    }

    #[test]
    fn measured_chart_junction_must_not_alias_two_vertices_from_one_original_piece(){
        let o=[0.,0.,1.];let e=[1.,0.,1.];let n=[0.,1.,1.];let w=[-1.,0.,1.];let s=[0.,-1.,1.];
        let mut visible=patch("visible-shared-body",0,[o,e,n]);
        visible.vertices.extend([o,w,s]);visible.faces.push([3,4,5]);
        visible.vertex_source.extend([3,4,5]);visible.face_source.push(1);
        let output=check(&[visible,patch("measured-bare-counterpart",2,[o,n,w]),
            patch("measured-bare-counterpart",3,[o,s,e])]);
        assert_eq!(output["state"],"unresolved-measured-seam-aliases-two-indices-in-one-source");
        assert!(output["nativeBody"].is_null());
    }

    #[test]
    fn ambiguous_winding_and_inexact_near_seams_do_not_modify_the_source_domains(){
        let a=[0.,0.,1.];let z=[1.,0.,1.];
        let visible=patch("visible-shared-body",4,[a,z,[0.,1.,1.]]);
        let bad=check(&[visible,patch("measured-bare-counterpart",9,[a,z,[1.,-1.,1.]])]);
        assert_eq!(bad["state"],"unresolved-ambiguous-directed-measured-body-seams");
        let near=check(&[patch("visible-shared-body",4,[a,z,[0.,1.,1.]]),
            patch("measured-bare-counterpart",9,[z,[0.,0.,1.+f64::EPSILON],[1.,-1.,1.25]])]);
        assert_eq!(near["state"],"unresolved-no-exact-measured-body-seam");
        assert!(near["nativeBody"].is_null());
    }
    #[test]
    fn nominal_edge_cannot_join_coplanar_overlapping_faces(){
        let a=[0.,0.,1.];let z=[1.,0.,1.];
        let output=check(&[patch("visible-shared-body",4,[a,z,[0.,1.,1.]]),
            patch("measured-bare-counterpart",9,[z,a,[0.,0.5,1.]])]);
        assert_eq!(output["state"],"unresolved-measured-body-seam-has-actual-post-stitch-intersection");
        assert!(output["nativeBody"].is_null());
    }
}
