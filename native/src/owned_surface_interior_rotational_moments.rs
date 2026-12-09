//! Exact preservation of the old skinned triangle's positional field at an
//! interior split. Positional moments in the common bind transform may vary
//! along a true rotation axis, but must cancel independently perpendicular
//! to it. This is not a guarantee of lit-normal interpolation equivalence.
use super::{BTreeSet,Joint,Palette,Rig,Vec3,common_interior_partition,common_linear,coords,rotating,rows};
use crate::{native_geometry::{exact_affine_enclosure,orientation_3d},owned_inference::Budget,Result};
use serde_json::Value;
use std::{cmp::Ordering,sync::atomic::AtomicBool};

fn exact_scalar(c0:&[f64],state:&[f64],b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let [lo,hi]=exact_affine_enclosure(c0,state,0.,b,c)?;
    if lo==hi&&lo.is_finite(){Ok(lo)}else{
        Err("E_UNIDENTIFIED: exact rotating interior moment operand is not representable".into())
    }
}
fn source_points(bank:&Value,ids:[usize;4])->Result<[Vec3;4]>{
    let bank=rows(bank)?;let mut points=[[0.;3];4];
    for (out,id) in points.iter_mut().zip(ids){
        *out=coords(bank.get(id).ok_or("E_BINDING: actual rotational interior field incidence")?)?;
    }
    Ok(points)
}
fn verify_position_field(field:&Value,ids:[usize;4],bary:Vec3,palette:&Palette,representative:&Joint<'_>,
    axis:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let [a,z,q,m]=source_points(field,ids)?;
    let actual_center:[f64;3]=if ids[3]==ids[0]{
        // Native authoring checks the exact new material point before
        // allocating it; the conventional branch uses its actual accessor.
        let mut center=[0.;3];
        for i in 0..3{center[i]=exact_scalar(&bary,&[a[i],z[i],q[i]],b,c)?;}
        center
    }else{m};
    let inverse=representative.inverse.ok_or("E_INVARIANT: actual rotating interior inverse bind")?;
    let inverse_linear=inverse.map(|row|[row[0],row[1],row[2]]);
    for k in 0..3{
        if k==axis{continue;}
        let mut delta=[0.;3];
        for (i,p) in [a,z,q].into_iter().enumerate(){
            let displacement=[exact_scalar(&[1.,-1.],&[p[0],actual_center[0]],b,c)?,
                exact_scalar(&[1.,-1.],&[p[1],actual_center[1]],b,c)?,
                exact_scalar(&[1.,-1.],&[p[2],actual_center[2]],b,c)?];
            let local=exact_scalar(&inverse_linear[k],&displacement,b,c)?;
            delta[i]=exact_scalar(&[representative.scale[k]],&[local],b,c)?;
        }
        let mut joints=BTreeSet::new();
        for row in &palette[..3]{
            b.reserve(u64::try_from(row.len())?.checked_mul(64).ok_or("E_LIMIT: actual rotational moment support")?)?;
            joints.extend(row.keys().copied());
        }
        for joint in joints{
            b.charge(32,c)?;
            let mut coefficient=[0.;3];
            for i in 0..3{
                coefficient[i]=exact_scalar(&[bary[i]],&[palette[i].get(&joint).copied().unwrap_or(0.)],b,c)?;
            }
            if exact_affine_enclosure(&coefficient,&delta,0.,b,c)?!=[0.,0.]{
                return Err("E_UNIDENTIFIED: an actual varying joint influence changes the original off-axis interior positional moment".into());
            }
        }
    }
    Ok(())
}

pub(super) fn certify(rig:Rig<'_>,part:&Value,ids:[usize;4],bary:Vec3,palette:&Palette,b:&mut Budget,c:&AtomicBool)->Result<usize>{
    common_interior_partition(palette,b,c)?;
    let mut support=BTreeSet::new();
    for row in palette{
        b.reserve(u64::try_from(row.len())?.checked_mul(64).ok_or("E_LIMIT: authored rotational interior support")?)?;
        support.extend(row.keys().copied());
    }
    b.reserve(u64::try_from(support.len())?.checked_mul(1024).ok_or("E_LIMIT: actual rotational interior controls")?)?;
    let mut joints=Vec::new();joints.try_reserve_exact(support.len())?;
    for id in support{
        let joint=rig.read_joint(id,true,true,b,c)?;
        if let Some(first)=joints.first(){common_linear(first,&joint,b,c)?;}
        joints.push(joint);
    }
    let first=joints.first().ok_or("E_BINDING: actual rotational interior joints")?;
    let a=first.inverse.ok_or("E_BINDING: actual rotational interior representative inverse bind")?
        .map(|r|[r[0],r[1],r[2]]);
    if orientation_3d([[0.;3],a[0],a[1],a[2]],b,c)?==Ordering::Equal{
        return Err("E_UNIDENTIFIED: actual rotational interior bind map is singular".into());
    }
    let mut parent=first.parent;
    while let Some(p)=parent{b.charge(64,c)?;parent=rig.joint(p,false,b,c)?.parent;}
    // Continuous positive cosine ensures that each normalized mixed
    // vertex direction map remains nonsingular despite variable weights.
    // It does not certify deformation noncollapse of the whole old face.
    let axis=rotating::open_rotation_cone(&joints,b,c)?;
    b.with_live_scope(|b|verify_position_field(&part["vertices"],ids,bary,palette,first,axis,b,c))?;
    let targets=part.get("morphTargets").or_else(||part.get("morph_targets")).filter(|v|!v.is_null());
    if let Some(targets)=targets{
        for target in rows(targets)?{
            b.charge(8,c)?;
            if !target["positions"].is_null(){
                b.with_live_scope(|b|verify_position_field(&target["positions"],ids,bary,palette,first,axis,b,c))?;
            }
        }
    }
    Ok(axis)
}
