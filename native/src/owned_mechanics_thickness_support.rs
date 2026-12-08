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

/// The finite vertex pair defines a valid common normal when the two
/// complete oriented support cones oppose along its actual relative
/// vector. This is a geometric statement for the entire cell, even
/// while the direction and length vary independently in world space.
#[derive(Clone,Copy)]
pub(super) struct MovingCorner{
    pub anchors:[usize;2],pub direction:[Range;3],pub squared:Range,
    pub thickness:Option<Ordering>,pub metric_threshold:Option<Ordering>,
}
fn strict_compare(squared:Range,radius:Range)->Option<Ordering>{
    let band=radius.square();
    if !squared.defined||!band.defined{return None;}
    if squared.low>band.high{Some(Ordering::Greater)}
    else if squared.high<band.low{Some(Ordering::Less)}
    else{None}
}

pub(super) fn moving_corner(a:[Point;3],z:[Point;3],radii:[f64;2],metric:Option<f64>,
    b:&mut Budget,c:&AtomicBool)->Result<Option<MovingCorner>>{
    if !all_defined(&a)||!all_defined(&z){return Ok(None);}
    let total=Range::exact(radii[0]).add(Range::exact(radii[1]));
    if !total.defined{return Ok(None);}
    for (i,p) in a.into_iter().enumerate(){for (j,q) in z.into_iter().enumerate(){
        b.charge(96,c)?;
        let direction=subtract(q,p);
        let squared=direction.into_iter().fold(Range::exact(0.),|sum,coordinate|sum.add(coordinate.square()));
        if !squared.defined||squared.low<=0.{continue;}
        let thickness=strict_compare(squared,total);
        let metric_threshold=metric.and_then(|threshold|strict_compare(squared,Range::exact(threshold)));
        if thickness.is_none()&&metric_threshold.is_none(){continue;}
        let mut supported=true;
        for (k,point) in a.into_iter().enumerate(){
            if k==i{continue;}
            let delta=dot(direction,subtract(point,p));
            if !delta.defined||delta.high>0.{supported=false;break;}
        }
        if !supported{continue;}
        for (k,point) in z.into_iter().enumerate(){
            if k==j{continue;}
            let delta=dot(direction,subtract(point,q));
            if !delta.defined||delta.low<0.{supported=false;break;}
        }
        if supported{return Ok(Some(MovingCorner{anchors:[i,j],direction,squared,thickness,metric_threshold}));}
    }}
    Ok(None)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_variable_world_distance_has_independent_nearest_support_and_no_boundary_law(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let point=|v:[f64;3]|v.map(Range::exact);
        let first=[point([0.,0.,0.]),point([-0.5,-0.75,0.]),point([-0.5,0.,0.8])];
        let last=[[
            Range::interval(1.,1.05),Range::interval(0.15,0.2),Range::interval(0.1,0.15)],
            point([1.5,0.4,0.]),point([1.6,0.1,0.75])];
        let separated=moving_corner(first,last,[0.25,0.25],Some(1.25),&mut b,&c).unwrap().unwrap();
        assert_eq!(separated.anchors,[0,0]);
        assert_eq!(separated.thickness,Some(Ordering::Greater));
        assert_eq!(separated.metric_threshold,Some(Ordering::Less));
        assert!(separated.direction[0].high>separated.direction[0].low);
        let overlapping=moving_corner(first,last,[0.625,0.625],Some(0.5),&mut b,&c).unwrap().unwrap();
        assert_eq!(overlapping.thickness,Some(Ordering::Less));
        assert_eq!(overlapping.metric_threshold,Some(Ordering::Greater));
        assert!(moving_corner(first,last,[0.5,0.55],None,&mut b,&c).unwrap().is_none());
        let mut shifted=last;shifted[1]=point([0.6,0.,0.]);
        let changed=moving_corner(first,shifted,[0.25,0.25],Some(1.25),&mut b,&c).unwrap();
        assert!(changed.is_none_or(|proof|proof.anchors!=[0,0]));
    }
}
