//! Exact thickness support for two independently deforming faces whose
//! actual signed material anchors retain a constant relative gap vector.
//! Tangential shape motion is allowed; a separate plane bound must keep
//! all non-anchored vertices on the outward side throughout the cell.
use super::{all_defined,dot,plane_terms,subtract,Budget,Point,Range,Result,Triangle,Value};
use crate::native_geometry::{exact_affine_enclosure,exact_radius_distance_order};
use std::{cmp::Ordering,sync::atomic::AtomicBool};
type Plain=[f64;3];

#[derive(Clone,Copy)]
pub(super) struct Support{
    pub direction:Plain,pub relation:Ordering,pub metric_threshold:Option<Ordering>,
    pub anchored:[usize;2],pub exact_outward_plane_vertices:[[bool;3];2],
}
fn anchor_difference(values:[[f64;3];6],weights:[[f64;3];2],b:&mut Budget,c:&AtomicBool)->Result<Option<Plain>>{
    let [a,z]=weights;let scaled=[-a[0],-a[1],-a[2],z[0],z[1],z[2]];
    let mut result=[0.;3];
    for axis in 0..3{
        let coordinates=values.map(|v|v[axis]);
        let [lo,hi]=exact_affine_enclosure(&scaled,&coordinates,0.,b,c)?;
        if lo!=hi{return Ok(None);}result[axis]=lo;
    }
    Ok(Some(result))
}
fn projected_identity(values:[[f64;3];6],reference:[usize;2],side:usize,vertex:usize,direction:Plain,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let p=values[3*side+vertex];let z=values[3*side+reference[side]];
    let [x,y,t]=direction;
    let [lo,hi]=exact_affine_enclosure(&[x,y,t,-x,-y,-t],&[p[0],p[1],p[2],z[0],z[1],z[2]],0.,b,c)?;
    Ok(lo==0.&&hi==0.)
}
pub(super) fn derive(a:&Triangle,z:&Triangle,weights:[[f64;3];2],sources:&[Value],maximum_depth:usize,
    observation:Option<f64>,b:&mut Budget,c:&AtomicBool)->Result<Option<Support>>{
    if weights.iter().flatten().any(|v|!v.is_finite()||*v<0.){return Ok(None);}
    for w in weights{if exact_affine_enclosure(&[1.;3],&w,-1.,b,c)?!=[0.,0.]{return Ok(None);}}
    let Some(left)=weights[0].iter().position(|v|*v>0.)else{return Ok(None);};
    let Some(right)=weights[1].iter().position(|v|*v>0.)else{return Ok(None);};
    let anchored=[left,right];
    let baseline=b.live_bytes;
    let result=(||->Result<_>{
        let mut base=[[0.;3];6];let mut basis=Vec::new();
        for (row,id) in a.vertices.into_iter().chain(z.vertices).enumerate(){
            for axis in 0..3{
                if !plane_terms(&sources[id]["position"][axis],1.,row,axis,0,maximum_depth,&mut base,&mut basis,b,c)?{return Ok(None);}
            }
        }
        let Some(direction)=anchor_difference(base,weights,b,c)?else{return Ok(None);};
        if direction==[0.;3]{return Ok(None);}
        let mut same_plane=[[true;3];2];
        for (term,positions) in std::iter::once((0usize,base)).chain(basis.into_iter().enumerate().map(|(i,(_,v,_))|(i+1,v))){
            if term>0&&anchor_difference(positions,weights,b,c)?!=Some([0.;3]){return Ok(None);}
            for side in 0..2{for vertex in 0..3{
                if same_plane[side][vertex]&&!projected_identity(positions,anchored,side,vertex,direction,b,c)?{
                    if weights[side][vertex]>0.{return Ok(None);}
                    same_plane[side][vertex]=false;
                }
            }}
        }
        let relation=exact_radius_distance_order(direction,[a.radius,z.radius],b,c)?;
        let metric_threshold=observation.map(|threshold|exact_radius_distance_order(direction,[threshold,0.],b,c)).transpose()?;
        Ok(Some(Support{direction,relation,metric_threshold,anchored,exact_outward_plane_vertices:same_plane}))
    })();
    b.live_bytes=baseline;result
}
pub(super) fn proves(scope:Support,a:[Point;3],z:[Point;3],b:&mut Budget,c:&AtomicBool)->Result<bool>{
    b.charge(96,c)?;
    if !all_defined(&a)||!all_defined(&z){return Ok(false);}
    let direction=scope.direction.map(Range::exact);
    for (side,vertices) in [a,z].into_iter().enumerate(){
        let anchor=vertices[scope.anchored[side]];
        for (index,point) in vertices.into_iter().enumerate(){
            if scope.exact_outward_plane_vertices[side][index]{continue;}
            let delta=dot(direction,subtract(point,anchor));
            if !delta.defined||side==0&&delta.high>0.||side==1&&delta.low<0.{return Ok(false);}
        }
    }
    Ok(true)
}
