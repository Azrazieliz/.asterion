//! Independently reconstruct the actual eccentric skinned orbit of one
//! changing leaf joint from an otherwise fixed decoded affine hierarchy.
//! The phase runs along the shortest authored quaternion arc, with linear
//! local translation. Other joints and existing skin remain unchanged.
use super::{add,array,cap_path,count,cross,dot,math,norm,number,scale,sub,vector,Point,Policy};
use crate::{owned_inference::Budget,owned_mechanics::interval::{Range,sine_cosine},Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy)]
struct Arc{
    offset:Point,translation:Point,cosine:Point,sine:Point,
}
fn rotate_fixed(matrix:math::M3,point:Point)->Point{math::transform(matrix,point)}
fn upper(matrix:math::M4)->math::M3{std::array::from_fn(|i|std::array::from_fn(|k|matrix[i][k]))}
fn coordinate(arc:Arc,k:usize,angle:f64)->Value{
    let phase=json!({"op":"mul","args":[angle,{"op":"time"}]});
    json!({"op":"add","args":[arc.offset[k],{"op":"mul","args":[arc.translation[k],{"op":"time"}]},
        {"op":"mul","args":[arc.cosine[k],{"op":"cos","args":[phase]}]},
        {"op":"mul","args":[arc.sine[k],{"op":"sin","args":[phase]}]}]})
}
fn edge(a:Arc,z:Arc,angle:f64,lo:f64,hi:f64,b:&mut Budget,c:&AtomicBool)->Result<cap_path::Vec3>{
    use cap_path::{exact,sub};
    let u=Range::interval(lo,hi);let radians=u.mul(Range::exact(angle));
    let sin=sine_cosine(radians,false,b,c)?;let cos=sine_cosine(radians,true,b,c)?;
    let d0=sub(exact(z.offset),exact(a.offset));
    let dt=sub(exact(z.translation),exact(a.translation));
    let dc=sub(exact(z.cosine),exact(a.cosine));
    let ds=sub(exact(z.sine),exact(a.sine));
    Ok(std::array::from_fn(|k|d0[k].add(dt[k].mul(u)).add(dc[k].mul(cos)).add(ds[k].mul(sin))))
}

pub(super) fn observe(rig:&Value,first_joints:&[Value],last_joints:&[Value],rest:&[Point],first:&[Point],last:&[Point],
    indices:&[Value],weights:&[Value],faces:&[[usize;3]],base_faces:&[[Point;3]],caps:&[usize],limits:&Value,p:&Policy,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let joints=array(&rig["joints"])?;
    if first_joints.len()!=joints.len()||last_joints.len()!=joints.len()||rest.len()!=first.len()||first.len()!=last.len()||
        indices.len()!=rest.len()||weights.len()!=rest.len(){
        return Err("E_BINDING: actual local arc skin and pose extent".into());
    }
    let mut changing=None;
    for (i,(a,z)) in first_joints.iter().zip(last_joints).enumerate(){
        b.charge(40,c)?;
        if a["scale"]!=z["scale"]{return Ok(None);}
        if a["rotation"]!=z["rotation"]||a["translation"]!=z["translation"]{
            if changing.replace(i).is_some(){return Ok(None);}
        }
    }
    let Some(at)=changing else{return Ok(None)};
    if joints.iter().any(|v|v["parent"].as_u64()==Some(at as u64)){return Ok(None);}
    let a=&first_joints[at];let z=&last_joints[at];
    let q0=math::quaternion(&a["rotation"],p.quaternion_tolerance)?;
    let mut q1=math::quaternion(&z["rotation"],p.quaternion_tolerance)?;
    if math::qdot(q0,q1)<0.{q1=q1.map(|v|-v);}
    let d=math::qmul(math::conjugate(q0),q1);
    let imag=[d[0],d[1],d[2]];let sine=norm(imag);
    if sine<1e-8{return Ok(None);}
    let direction=scale(imag,1./sine);
    let angle=2.*libm::atan2(sine,d[3].max(0.));
    if !angle.is_finite()||angle<=0.||angle>std::f64::consts::PI{return Ok(None);}
    let joints_at_a=math::worlds(joints,first_joints,p,b,c)?;
    let parent=if joints[at]["parent"].is_null(){math::identity3()}else{
        let slot=count(&joints[at]["parent"])?;
        upper(*joints_at_a.get(slot).ok_or("E_BINDING: actual analytic leaf parent")?)
    };
    let fixed_rotation=math::m3(parent,math::rotation(q0));
    let leaf_scale=vector::<3>(&a["scale"])?;
    let inverse=math::read_matrix(&rig["inverse_bind_matrices"][at],p)?;
    let local_translation=sub(vector::<3>(&z["translation"])?,vector::<3>(&a["translation"])?);
    let translation=rotate_fixed(parent,local_translation);
    let sin_end=libm::sin(angle);let cos_end=libm::cos(angle);
    let memory=u64::try_from(rest.len())?.checked_mul(6144)
        .and_then(|n|n.checked_add(u64::try_from(faces.len()).ok()?.checked_mul(1024)?))
        .ok_or("E_LIMIT: analytic decoded cap workset")?;
    b.reserve(memory)?;
    let mut arcs=Vec::new();arcs.try_reserve_exact(rest.len())?;
    for (id,point) in rest.iter().enumerate(){
        b.charge(192,c)?;
        let mut weight=0.;
        for (joint,w) in array(&indices[id])?.iter().zip(array(&weights[id])?){
            b.charge(16,c)?;
            if count(joint)?==at{weight+=number(w)?;}
        }
        let local=math::affine(inverse,*point);
        let local=std::array::from_fn(|k|local[k]*leaf_scale[k]);
        let perpendicular=sub(local,scale(direction,dot(direction,local)));
        let cosine=scale(rotate_fixed(fixed_rotation,perpendicular),weight);
        let sine=scale(rotate_fixed(fixed_rotation,cross(direction,local)),weight);
        let coefficients=Arc{offset:sub(first[id],cosine),translation:scale(translation,weight),cosine,sine};
        let endpoint=add(add(coefficients.offset,coefficients.translation),add(scale(sine,sin_end),scale(cosine,cos_end)));
        for k in 0..3{
            let scale=1.+first[id][k].abs().max(last[id][k].abs()).max(coefficients.cosine[k].abs()).max(coefficients.sine[k].abs());
            if !endpoint[k].is_finite()||(endpoint[k]-last[id][k]).abs()>128.*f64::EPSILON*scale{
                return Err("E_UNIDENTIFIED: analytic cap motion does not reproduce the actual independent decoded endpoint".into());
            }
        }
        arcs.push(coefficients);
    }
    let admission=cap_path::proof_limits(limits,p)?;
    let [_,pair_cells,depth,pairs]=admission;
    let (cells,leaves)=cap_path::observe_curve(base_faces,faces,caps,p,admission,|a,z,lo,hi,b|{
        edge(arcs[a],arcs[z],angle,lo,hi,b,c)
    },b,c)?;
    let vertices=arcs.iter().copied().enumerate().map(|(i,arc)|json!({"id":i,
        "position":(0..3).map(|k|coordinate(arc,k,angle)).collect::<Vec<_>>()})).collect::<Vec<_>>();
    let triangles=faces.iter().enumerate().map(|(i,v)|json!({"id":i,
        "source":{"component":"decoded-cap-arc-shell","triangle":i},"vertices":v,"thickness":0.})).collect::<Vec<_>>();
    let geometry=json!({"schema":"asterion.mechanical-collision-geometry/1","frame":"world","positionUnit":"m",
        "vertices":vertices,"triangles":triangles});
    let sweep=crate::owned_mechanics::verify_reopened_analytic_shell(&geometry,pairs,pair_cells,depth,b,c)?;
    if sweep["state"]!="proved"||sweep["coverageComplete"]!=true{
        return Err("E_UNIDENTIFIED: analytic relative leaf rotation has unresolved swept decoded cap shell geometry".into());
    }
    Ok(Some(json!({"state":"independently-checked-decoded-local-arc-cap","joint":joints[at]["id"],"angularExtentRadians":angle,
        "directedGeometryCells":cells,"coveredCapCells":leaves,"sweptShellCoverage":sweep,
        "nativeLaw":"one-local-leaf-shortest-arc-fixed-scale-and-linear-local-translation",
        "independentDecodedEndpointsReproduced":true})))
}

#[cfg(test)]
mod future_source_fixtures{
    use super::*;
    #[test]
    fn independently_encloses_an_eccentric_arc_not_the_endpoint_chord(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<24);
        let anchor=Arc{offset:[0.;3],translation:[0.;3],cosine:[0.;3],sine:[0.;3]};
        let rim=Arc{offset:[0.;3],translation:[0.;3],cosine:[1.,0.,0.],sine:[0.,1.,0.]};
        let actual=edge(anchor,rim,std::f64::consts::FRAC_PI_2,0.5,0.5,&mut b,&c).unwrap();
        let root=std::f64::consts::FRAC_1_SQRT_2;
        assert!(actual[0].low<=root&&actual[0].high>=root&&actual[0].low>0.6);
        assert!(actual[1].low<=root&&actual[1].high>=root&&actual[1].low>0.6);
    }
}
