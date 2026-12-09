//! Materialize an actual open measured Character seam from compatible
//! original subfacets and their directly adjacent whole faces.
use super::{count,tuple,Point};
use crate::{native_geometry::{exact_affine_enclosure,Bvh},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

fn rows(value:&Value)->Result<&[Value]>{
    value.as_array().map(Vec::as_slice).ok_or_else(||"E_BINDING: actual measured Character attachment collection".into())
}
fn ids<const N:usize>(value:&Value)->Result<[usize;N]>{
    let row=rows(value)?;
    if row.len()!=N{return Err("E_BINDING: exact Character attachment incidence arity".into());}
    let mut result=[0;N];for (dst,src) in result.iter_mut().zip(row){*dst=count(src)?;}
    Ok(result)
}
type EdgeSamples=BTreeMap<usize,usize>;
struct Patch{
    vertices:Vec<Point>,faces:Vec<[usize;3]>,authority:Vec<Value>,
}
impl Patch{
    fn vertex(&mut self,q:Point,b:&mut Budget)->Result<usize>{
        b.reserve(128)?;
        let id=self.vertices.len();self.vertices.push(q);Ok(id)
    }
    fn face(&mut self,ids:[usize;3],authority:Value,b:&mut Budget)->Result<()>{
        b.reserve(768)?;
        self.faces.push(ids);self.authority.push(authority);Ok(())
    }
}
fn place_vertex(global:&mut BTreeMap<usize,usize>,patch:&mut Patch,source:usize,point:Point,b:&mut Budget)->Result<usize>{
    if let Some(&id)=global.get(&source){
        return if patch.vertices[id]==point{Ok(id)}else{Err("E_BINDING: one measured original Character vertex has two positions".into())};
    }
    let id=patch.vertex(point,b)?;b.reserve(128)?;global.insert(source,id);Ok(id)
}
fn splice(group:&Value,whole:&[Value],n:usize,pair_limit:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let links=rows(&group["exactSameRoleWholeBoundaryLinks"])?;
    if links.is_empty(){return Ok(Value::Null);}
    let native=&group["nativeIndependentSurface"];
    let mixed_points=rows(&native["vertices"])?;let authored=rows(&native["weightedOriginalVertexKeys"])?;
    if authored.len()!=mixed_points.len(){return Err("E_BINDING: actual retained weighted mixed vertex identities".into());}
    b.reserve(u64::try_from(mixed_points.len())?.checked_mul(64).ok_or("E_LIMIT: measured Character vertex remap")?)?;
    let mut patch=Patch{vertices:Vec::new(),faces:Vec::new(),authority:Vec::new()};
    let mut global=BTreeMap::new();let mut mixed=Vec::with_capacity(mixed_points.len());
    for (point,source) in mixed_points.iter().zip(authored){
        b.charge(64,c)?;
        let point=tuple(point)?;
        let sources=rows(source)?;
        let id=if sources.len()==1{
            let [id,w]=ids(&sources[0])?;
            if w!=n{return Err("E_BINDING: mixed Character original vertex coefficient".into());}
            place_vertex(&mut global,&mut patch,id,point,b)?
        }else{patch.vertex(point,b)?};
        mixed.push(id);
    }
    let mut source_faces=BTreeSet::new();
    let native_faces=rows(&native["triangles"])?;
    let parents=rows(&native["sourceFaces"])?;
    let cells=rows(&native["sourceSubcells"])?;
    if parents.len()!=native_faces.len()||cells.len()!=native_faces.len(){return Err("E_BINDING: actual mixed Character face ancestry".into());}
    for ((tri,parent),cell) in native_faces.iter().zip(parents).zip(cells){
        b.charge(64,c)?;
        let [a,z,u]=ids(tri)?;
        if [a,z,u].iter().any(|p|*p>=mixed.len()){return Err("E_BINDING: actual measured Character face vertex".into());}
        patch.face([mixed[a],mixed[z],mixed[u]],json!({"kind":"measured-child","face":parent,"subcell":cell}),b)?;
    }

    let boundary=rows(&group["boundary"])?;
    let mut touched=BTreeMap::<(usize,usize),BTreeMap<[usize;2],EdgeSamples>>::new();
    let mut paired=Vec::new();
    for link in links{
        b.charge(128,c)?;b.reserve(1024)?;
        let region_id=count(&link["wholeRegionIndex"])?;
        let region=whole.get(region_id).ok_or("E_BINDING: actual retained whole Character region")?;
        let edge=rows(&region["surfaceBoundary"])?.get(count(&link["wholeBoundaryIndex"])?)
            .ok_or("E_BINDING: actual retained whole Character oriented boundary")?;
        let whole_face=count(&edge["sourceFace"])?;
        let oriented=ids(&link["wholeDirectedOriginalVertices"])?;
        let loc=boundary.get(count(&link["mixedBoundaryIndex"])?).ok_or("E_BINDING: actual measured mixed Character boundary")?;
        let [a,z]=ids(&loc["edge"])?;
        if a>=mixed.len()||z>=mixed.len()||region["hypothesis"]!=group["role"]||count(&link["wholeParameterDenominator"])?!=n{
            return Err("E_BINDING: stable original role and vertex frame for Character splice".into());
        }
        let [start,end]=ids(&link["wholeParameterNumerators"])?;
        if end>=start||start>n{return Err("E_BINDING: oppositely oriented exact partial Character seam".into());}
        let target=touched.entry((region_id,whole_face)).or_default().entry(oriented).or_default();
        for (t,vertex) in [(start,mixed[a]),(end,mixed[z])]{
            if target.insert(t,vertex).is_some_and(|prior|prior!=vertex){
                return Err("E_BINDING: contradictory original Character edge samples".into());
            }
        }
        paired.push([mixed[a],mixed[z]]);
    }
    // Index each retained whole region once. Source order does not choose
    // between different geometric authorities: each source face is unique.
    let mut remaining=touched.len();
    for (region_id,region) in whole.iter().enumerate(){
        if remaining==0{break;}
        if touched.range((region_id,0)..=(region_id,usize::MAX)).next().is_none(){continue;}
        let native=&region["native"];
        let vertices=rows(&native["vertices"])?;let original_vertices=rows(&region["sourceVertexIndices"])?;
        let triangles=rows(&native["triangles"])?;let original_faces=rows(&region["sourceFaceIndices"])?;
        if vertices.len()!=original_vertices.len()||triangles.len()!=original_faces.len(){
            return Err("E_BINDING: actual whole Character chart source correspondence".into());
        }
        for (triangle,index) in triangles.iter().zip(original_faces){
            b.charge(32,c)?;
            let original_face=count(index)?;
            let Some(mut edges)=touched.remove(&(region_id,original_face))else{continue;};
            if !source_faces.insert(original_face){return Err("E_BINDING: repeated actual whole face in measured splice".into());}
            remaining-=1;b.reserve(1024)?;
            let which=ids::<3>(triangle)?;
            let mut points=[[0.;3];3];let mut source=[0;3];let mut corners=[0;3];
            for i in 0..3{
                let at=which[i];
                points[i]=tuple(vertices.get(at).ok_or("E_BINDING: retained whole Character face vertex")?)?;
                source[i]=count(original_vertices.get(at).ok_or("E_BINDING: original whole Character vertex incidence")?)?;
                corners[i]=place_vertex(&mut global,&mut patch,source[i],points[i],b)?;
            }
            b.reserve(u64::try_from(edges.values().map(BTreeMap::len).sum::<usize>())?.checked_mul(32)
                .ok_or("E_LIMIT: measured Character refined outer ring")?)?;
            let mut ring=Vec::new();
            for k in 0..3{
                let j=(k+1)%3;ring.push(corners[k]);
                if let Some(samples)=edges.remove(&[source[k],source[j]]){
                    for (part,id) in samples{
                        b.charge(32,c)?;
                        if part==0||part==n{
                            if id!=corners[if part==0{k}else{j}]{return Err("E_BINDING: measured Character seam endpoint changed original vertex".into());}
                        }else{ring.push(id);}
                    }
                }
            }
            if !edges.is_empty(){return Err("E_BINDING: a measured Character link does not lie on an actual oriented whole face edge".into());}
            if ring.len()==3{
                patch.face(corners,json!({"kind":"whole-face","face":original_face,"region":region_id}),b)?;
                continue;
            }
            // Try each of the three strict dyadic interior pivots. If the
            // exact affine image is not representable, retain the two raw
            // alternatives rather than introducing a rounded native seam.
            let mut pivot=None;
            for dominant in 0..3{
                let mut w=[0.25;3];w[dominant]=0.5;let mut point=[0.;3];let mut exact=true;
                for k in 0..3{
                    let [lo,hi]=exact_affine_enclosure(&points.map(|p|p[k]),&w,0.,b,c)?;
                    if lo!=hi{exact=false;break;}point[k]=lo;
                }
                if exact{pivot=Some((point,w));break;}
            }
            let Some((point,weights))=pivot else{return Ok(json!({"state":"unresolved-no-exact-native-interior-pivot"}));};
            let centre=patch.vertex(point,b)?;
            for i in 0..ring.len(){
                b.charge(48,c)?;
                patch.face([ring[i],ring[(i+1)%ring.len()],centre],json!({"kind":"exact-whole-face-refinement",
                    "face":original_face,"region":region_id,"originalInteriorWeights":weights}),b)?;
            }
        }
    }
    if remaining!=0{return Err("E_BINDING: the retained Character attachment references an absent whole face".into());}

    let Some(boundary)=super::independent_body::verify_attachment_topology(&patch.faces,&patch.vertices,b,c)? else{
        return Ok(json!({"state":"unresolved-measured-Character-splice-is-not-a-manifold-surface"}));
    };
    let remaining_edges=boundary.iter().flat_map(|[a,z]|[[*a,*z],[*z,*a]]).collect::<BTreeSet<_>>();
    b.reserve(u64::try_from(remaining_edges.len())?.checked_mul(96).ok_or("E_LIMIT: final Character seam edge verification")?)?;
    if paired.iter().any(|edge|remaining_edges.contains(edge)){
        return Ok(json!({"state":"unresolved-original-measured-edge-did-not-become-internal"}));
    }
    let tree=Bvh::build(patch.faces.len(),4,|i|Ok(patch.faces[i].map(|v|patch.vertices[v])),b,c)?;
    let (pairs,hits)=tree.surface_intersections(&patch.faces,pair_limit,1,b,c)?;
    if !hits.is_empty(){return Ok(json!({"state":"unresolved-actual-character-attachment-intersection",
        "first":hits[0],"independentIntersectionPairs":pairs}));}
    Ok(json!({"state":"independently-verified-local-attached-surface",
        "role":group["role"],"native":{"frame":native["frame"],"units":"m","vertices":patch.vertices,"triangles":patch.faces},
        "sourceFaceAuthority":patch.authority,"wholeSourceFacesReplacedInLocalView":source_faces,
        "attachedDirectedEdges":paired,"remainingOpenBoundary":boundary,"independentIntersectionPairs":pairs,
        "wholeCharacterCoverageCertified":false,"unobservedCapsAdded":false}))
}

pub(super) fn materialize(mixed:&Value,whole:&Value,n:usize,mut pairs:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if mixed.is_null(){return Ok(Value::Null);}
    let originals=rows(whole)?;
    let mut out=Vec::new();
    for (i,group) in rows(&mixed["nativeConnectedSubregions"])?.iter().enumerate(){
        b.charge(48,c)?;
        // Only callers with independent body composition authority receive
        // these reconstructed views. Retained standalone subregion reads
        // never widen to independently enrolled whole regions.
        if group["role"]!="body"||rows(&group["exactSameRoleWholeBoundaryLinks"])?.is_empty(){continue;}
        let value=if pairs==0{json!({"state":"unresolved-remaining-independent-geometry-pair-grant"})}
            else{b.with_live_scope(|b|splice(group,originals,n,pairs,b,c))?};
        if value.is_null(){continue;}
        if let Some(tested)=value.get("independentIntersectionPairs"){
            pairs=pairs.checked_sub(count(tested)?).ok_or("E_LIMIT: actual cumulative Character attachment pair grant")?;
        }
        b.reserve(crate::native_program::value_bytes(&value,b.max_bytes.saturating_sub(b.live_bytes),0)?.checked_add(384)
            .ok_or("E_LIMIT: actual retained assembled body attachment")?)?;
        out.push(json!({"mixedRegionIndex":i,"attachment":value}));
    }
    Ok(json!({"schema":"asterion.character-locally-attached-measured-body-surfaces/1","patches":out}))
}

#[cfg(test)]
mod future_fixtures{
    use super::*;

    #[test]
    fn partial_common_boundary_builds_real_crack_free_local_mesh_without_inventing_unobserved_caps(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);
        let whole=json!([{"hypothesis":"body","sourceVertexIndices":[0,2,3],"sourceFaceIndices":[2],
            "surfaceBoundary":[{"localEdge":[0,1],"sourceFace":2,"adjacentSourceFace":1}],
            "native":{"vertices":[[0.,0.,0.],[0.,2.,0.],[-1.,1.,0.]],"triangles":[[0,1,2]]}}]);
        let mixed=json!({"nativeConnectedSubregions":[{"role":"body",
            "nativeIndependentSurface":{"frame":"part","vertices":[[0.,2.,0.],[0.,1.,0.],[1.,1.,0.]],
                "triangles":[[0,1,2]],"sourceFaces":[1],"sourceSubcells":[0],
                "weightedOriginalVertexKeys":[[[2,2]],[[0,1],[2,1]],[[1,1],[2,1]]]},
            "boundary":[{"edge":[0,1],"sourceFace":1,"sourceSubcell":0}],
            "exactSameRoleWholeBoundaryLinks":[{"mixedBoundaryIndex":0,"wholeRegionIndex":0,"wholeBoundaryIndex":0,
                "wholeDirectedOriginalVertices":[0,2],"wholeParameterNumerators":[2,1],"wholeParameterDenominator":2}]}]});
        let result=materialize(&mixed,&whole,2,128,&mut b,&c).unwrap();
        let product=&result["patches"][0]["attachment"];
        assert_eq!(product["state"],"independently-verified-local-attached-surface");
        assert_eq!(product["native"]["triangles"].as_array().unwrap().len(),5);
        assert_eq!(product["remainingOpenBoundary"].as_array().unwrap().len(),5);
        assert_eq!(product["wholeSourceFacesReplacedInLocalView"],json!([2]));
        assert_eq!(product["unobservedCapsAdded"],false);
        let mut changed=mixed;
        changed["nativeConnectedSubregions"][0]["exactSameRoleWholeBoundaryLinks"][0]["wholeDirectedOriginalVertices"]=json!([2,0]);
        assert!(materialize(&changed,&whole,2,128,&mut b,&c).is_err());
    }
}
