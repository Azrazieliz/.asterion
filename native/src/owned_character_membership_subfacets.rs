//! Exact independently supported child domains of an otherwise unresolved
//! mixed body/equipment facet. This never completes or caps the parent.
use super::{all_subcells,FaceDecision,Pair,Point,Settings,BODY,EQUIPMENT};
use crate::{native_geometry::{exact_affine_enclosure,exact_barycentric_point},owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy,Default)]
pub(super) struct CellWitness{pub observed:[u16;2],pub qualified:[[u16;2];2]}
impl CellWitness{
    fn classify(self,s:&Settings)->Option<usize>{
        if self.observed[BODY]!=0&&self.observed[EQUIPMENT]!=0{return None;}
        [BODY,EQUIPMENT].into_iter().find(|&role|
            self.qualified[role][0].count_ones()as usize>=s.min_fit&&self.qualified[role][1].count_ones()as usize>=s.min_check)
    }
}
// An observation that straddles a child boundary is never positive
// evidence for either child. It can, however, contradict a role
// assignment to any child it could have hit. Use a conservative
// enclosing prism in the parent chart rather than choose a side.
pub(super) fn guard_possible_opposite_cells(weights:Point,uncertainty:f64,n:usize,role:usize,cells:&mut [[bool;2]],
    b:&mut Budget,c:&AtomicBool)->Result<()>{
    let scale=n as f64;
    let [u,v,_]=weights.map(|w|w*scale);
    let error=uncertainty*scale+scale*64.*f64::EPSILON;
    let sum=u+v;
    if !u.is_finite()||!v.is_finite()||!error.is_finite()||error<0.{return Err("E_EVIDENCE: finite original subfacet localization".into());}
    let span=|x:f64|{
        let lo=x-error;let hi=x+error;
        if lo>scale||hi<0.{None}else{
            Some(((lo.ceil()-1.).clamp(0.,scale-1.)as usize)..=(hi.floor().clamp(0.,scale-1.)as usize))
        }
    };
    let (Some(x),Some(y))=(span(u),span(v))else{return Ok(());};
    for i in x{for j in y.clone(){
        b.charge(48,c)?;
        if i+j>=n{continue;}
        let at=2*(i*n+j);let diagonal=(i+j+1)as f64;
        if sum-2.*error<=diagonal{cells[at][role]=true;}
        if i+j+1<n&&sum+2.*error>=diagonal{cells[at+1][role]=true;}
    }}
    Ok(())
}
fn corners(id:usize,n:usize)->[Point;3]{
    let i=(id/2)/n;let j=(id/2)%n;
    let lattice=if id%2==0{[[i,j],[i+1,j],[i,j+1]]}
        else{[[i+1,j+1],[i,j+1],[i+1,j]]};
    lattice.map(|[i,j]|[i as f64/n as f64,j as f64/n as f64,(n-i-j)as f64/n as f64])
}
fn measured_child(original:[Point;3],weights:[Point;3],b:&mut Budget,c:&AtomicBool)->Result<Option<[Point;3]>>{
    let mut child=[[0.;3];3];
    for j in 0..3{
        for k in 0..3{
            let source=original.map(|p|p[k]);
            let [lo,hi]=exact_affine_enclosure(&source,&weights[j],0.,b,c)?;
            if lo!=hi{return Ok(None);}
            child[j][k]=lo;
        }
        if !exact_barycentric_point(child[j],original,weights[j],b,c)?{return Ok(None);}
    }
    if child[0]==child[1]||child[0]==child[2]||child[1]==child[2]{return Ok(None);}
    Ok(Some(child))
}

pub(super) fn construct(votes:&[FaceDecision],s:&Settings,pairs:&[Pair<'_>],vertices:&[Point],triangles:&[[usize;3]],
    policy:&Value,frame:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let Some(maximum)=s.partial_subfacets else{return Ok(Value::Null)};
    let sources=|mask:u16,heldout:bool,b:&mut Budget|->Result<Vec<Value>>{
        let mut values=Vec::new();
        for (i,pair) in pairs.iter().enumerate(){
            b.charge(16,c)?;
            if mask&(1u16<<i)==0{continue;}
            if pair.heldout!=heldout{return Err("E_BINDING: native subfacet source was placed in the wrong evidence partition".into());}
            b.reserve(1024)?;
            values.push(json!({"root":pair.root,"bare":pair.record["bare"]["nativeDepth"]["sha256"],
                "equipped":pair.record["equipped"]["nativeDepth"]["sha256"]}));
        }
        Ok(values)
    };
    if votes.len()!=triangles.len(){return Err("E_BINDING: actual native mixed-facet source coverage".into());}
    let mut output=Vec::new();let mut mixed=0usize;let mut unresolved=0usize;
    for (face,vote) in votes.iter().enumerate(){
        b.charge(24,c)?;
        if vote.contradicted||!vote.observed[BODY]||!vote.observed[EQUIPMENT]{continue;}
        mixed+=1;
        let ledger=vote.partial.as_ref().ok_or("E_BINDING: actual mixed-facet subcell calibration")?;
        let original=triangles[face].map(|i|vertices[i]);
        for index in all_subcells(s.cells){
            b.charge(32,c)?;
            let Some(role)=ledger[index].classify(s) else{unresolved+=1;continue;};
            let weights=corners(index,s.cells);
            let Some(child)=measured_child(original,weights,b,c)?else{unresolved+=1;continue;};
            if output.len()>=maximum{return Err("E_LIMIT: additional independently measured Character subfacets exceed admission".into());}
            b.reserve(4096)?;
            let [fit,heldout]=ledger[index].qualified[role];
            let owner=&policy["existingEquipment"]["elementIdentity"];
            let mut native=json!({"frame":frame,"units":"m","vertices":child,"triangles":[[0,1,2]],
                "sourceFaces":[face]});
            if role==EQUIPMENT&&owner.as_str().is_some_and(|owner|!owner.is_empty()){
                native["faceOwnership"]=json!([[owner]]);
                let isolated=crate::owned_element::isolate(&native,owner,b,c)?;
                if isolated["vertices"]!=native["vertices"]||isolated["triangles"]!=native["triangles"]||
                    isolated["sourceFaces"]!=native["sourceFaces"]||isolated["faceOwnership"]!=native["faceOwnership"]{
                    return Err("E_BINDING: real native element isolation replaced the observed child".into());
                }
                native=isolated;
            }
            output.push(json!({"sourceFace":face,"subcellIndex":index,"parentBarycentricCorners":weights,
                "role":if role==BODY{"body"}else{"separable-equipment"},
                "fit":sources(fit,false,b)?,"heldout":sources(heldout,true,b)?,
                "nativeIndependentSurfacePatch":native}));
        }
    }
    b.reserve(1024)?;
    Ok(json!({"schema":"asterion.character-measured-mixed-facet-subregions/1","mixedSourceFaces":mixed,
        "independentlyWitnessedSubcells":output,"unresolvedSubcells":unresolved,"parentFacetRemainsUnresolved":true,
        "doesNotDefineUnobservedBoundaries":true,"canonicalMutation":false}))
}

#[cfg(test)]
mod future_subfacet_fixtures{
    use super::*;
    #[test]
    fn native_child_is_an_exact_parent_region_and_mixed_support_is_not_fabricated(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<22,1<<24);
        let original=[[0.,0.,0.],[2.,0.,0.],[0.,2.,0.]];
        assert_eq!(measured_child(original,corners(0,2),&mut b,&c).unwrap(),
            Some([[0.,2.,0.],[0.,1.,0.],[1.,1.,0.]]));
        assert_eq!(measured_child(original,corners(1,2),&mut b,&c).unwrap(),
            Some([[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]]));
    }
    #[test]
    fn shared_diagonal_uncertainty_vetoes_both_incident_claims_but_never_adds_support(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<22);
        let mut cells=[[false;2];8];
        guard_possible_opposite_cells([0.25,0.25,0.5],0.001,2,EQUIPMENT,&mut cells,&mut b,&c).unwrap();
        assert!(cells[0][EQUIPMENT]&&cells[1][EQUIPMENT]);
        assert!(!cells[2][EQUIPMENT]&&!cells[4][EQUIPMENT]);
    }

}
