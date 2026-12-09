//! Independently observe a persistent single contact point on two
//! different, non-collinear moving triangle edges. The contact is bounded
//! by opposite open face halfspaces; equality of sampled anchors alone
//! never excludes further intersection.
use super::{all_defined,cross,dot,plane_terms,subtract,BoundaryLaw,Budget,Point,Range,Result,Triangle,Value};
use crate::native_geometry::exact_affine_enclosure;
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy)]
pub(super) struct Anchors{
    pub first:[usize;2],pub second:[usize;2],unused:[usize;2],pub weights:[[f64;3];2],
}
pub(super) fn anchors(law:BoundaryLaw<'_>,b:&mut Budget,c:&AtomicBool)->Result<Option<Anchors>>{
    let Some(rows)=law.anchor_rows else{return Ok(None);};
    let mut support=[[0usize;2];2];let mut unused=[0usize;2];
    for (row,w) in rows.iter().enumerate(){
        if w.iter().any(|v|!v.is_finite()||*v<0.||*v>=1.)||
            exact_affine_enclosure(&[1.;3],w,-1.,b,c)?!=[0.,0.]{return Ok(None);}
        let mut count=0usize;
        for (i,&w) in w.iter().enumerate(){
            if w==0.{unused[row]=i;}
            else if count<2{support[row][count]=i;count+=1;}
            else{return Ok(None);}
        }
        if count!=2{return Ok(None);}
    }
    Ok(Some(Anchors{first:support[0],second:support[1],unused,weights:rows}))
}
pub(super) fn invariant(first:&Triangle,second:&Triangle,anchors:Anchors,sources:&[Value],maximum_depth:usize,
    b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let baseline=b.live_bytes;
    let result=(||->Result<bool>{
        let mut base=[[0.;3];6];let mut basis=Vec::new();
        let indices=first.vertices.into_iter().chain(second.vertices);
        for (row,id) in indices.enumerate(){
            for axis in 0..3{
                if !plane_terms(&sources[id]["position"][axis],1.,row,axis,0,maximum_depth,&mut base,&mut basis,b,c)?{
                    return Ok(false);
                }
            }
        }
        let [a,z]=anchors.weights;
        let coefficients=[a[0],a[1],a[2],-z[0],-z[1],-z[2]];
        for v in std::iter::once(base).chain(basis.into_iter().map(|(_,v,_)|v)){
            for axis in 0..3{
                let values=v.map(|p|p[axis]);
                if exact_affine_enclosure(&coefficients,&values,0.,b,c)?!=[0.,0.]{return Ok(false);}
            }
        }
        Ok(true)
    })();
    b.live_bytes=baseline;result
}
pub(super) fn opposing_plane(first:[Point;3],second:[Point;3],anchors:Anchors,b:&mut Budget,c:&AtomicBool)->Result<Option<[Range;2]>>{
    b.charge(192,c)?;
    if !all_defined(&first)||!all_defined(&second){return Ok(None);}
    let [a,z]=anchors.first;let [p,q]=anchors.second;
    let normal=cross(subtract(first[z],first[a]),subtract(second[q],second[p]));
    // Exact anchor coincidence makes both edge lines lie in this plane. A
    // strict scalar triple-product witness both proves the lines nonparallel
    // and excludes either finite region outside its named boundary edge.
    let first_side=dot(normal,subtract(first[anchors.unused[0]],first[a]));
    let second_side=dot(normal,subtract(second[anchors.unused[1]],second[p]));
    if first_side.defined&&second_side.defined&&
        (first_side.low>0.&&second_side.high<0.||first_side.high<0.&&second_side.low>0.){
        Ok(Some([first_side,second_side]))
    }else{Ok(None)}
}

/// The named material edges may slide relative to each other only for an
/// independently bound zero-offset, zero-friction normal gap. Exact
/// equality of the signed normal projections of their four endpoints
/// is checked for every actual source basis, not fitted at frame times.
pub(super) fn normal_plane(first:&Triangle,second:&Triangle,anchors:Anchors,normal:[f64;3],
    sources:&[Value],maximum_depth:usize,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    if normal.iter().any(|v|!v.is_finite())||normal==[0.;3]{return Ok(false);}
    b.with_live_scope(|b|{
        let mut base=[[0.;3];6];let mut basis=Vec::new();
        let a=anchors.first.map(|v|first.vertices[v]);
        let z=anchors.second.map(|v|second.vertices[v]);
        for (row,id) in a.into_iter().chain(z).enumerate(){
            for axis in 0..3{
                if !plane_terms(&sources[id]["position"][axis],1.,row,axis,0,maximum_depth,&mut base,&mut basis,b,c)?{
                    return Ok(false);
                }
            }
        }
        let coefficient=[normal[0],normal[1],normal[2],-normal[0],-normal[1],-normal[2]];
        for points in std::iter::once(base).chain(basis.into_iter().map(|(_,values,_)|values)){
            for point in &points[1..4]{
                let origin=points[0];
                let pair=[point[0],point[1],point[2],origin[0],origin[1],origin[2]];
                if exact_affine_enclosure(&coefficient,&pair,0.,b,c)?!=[0.,0.]{return Ok(false);}
            }
        }
        Ok(true)
    })
}

pub(super) fn sliding_contact(first:[Point;3],second:[Point;3],anchors:Anchors,
    b:&mut Budget,c:&AtomicBool)->Result<Option<([Range;2],[Range;2])>>{
    // With exact coplanarity certified separately, the nonzero cross
    // determinant has one line intersection. A strict interior
    // parameter on each edge and opposite face signs make it the only
    // geometric contact. Neither original material anchor is redefined.
    let Some(sides)=opposing_plane(first,second,anchors,b,c)?else{return Ok(None);};
    b.charge(192,c)?;
    let [a,z]=anchors.first;let [p,q]=anchors.second;
    let e=subtract(first[z],first[a]);let f=subtract(second[q],second[p]);
    let r=subtract(second[p],first[a]);let normal=cross(e,f);
    let denominator=normal.into_iter().fold(Range::exact(0.),|sum,x|sum.add(x.square()));
    if !denominator.defined||denominator.low<=0.{return Ok(None);}
    let one=dot(cross(r,f),normal).div(denominator);
    let two=dot(cross(r,e),normal).div(denominator);
    Ok((one.defined&&two.defined&&one.low>0.&&one.high<1.&&two.low>0.&&two.high<1.)
        .then_some(([one,two],sides)))
}
