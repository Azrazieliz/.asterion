//! Exact preservation of the old skinned triangle's positional field at an
//! interior split. Positional moments in the common bind transform may vary
//! along a true rotation axis, but must cancel independently perpendicular
//! to it. This is not a guarantee of lit-normal interpolation equivalence.
use super::{BTreeSet,Joint,Palette,Rig,Track,Vec3,common_interior_partition,common_linear,coords,rotating,rows};
use crate::{native_geometry::{exact_affine_enclosure,orientation_3d},owned_inference::Budget,owned_mechanics::interval::Range,Result};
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

fn parallel(a:Vec3,z:Vec3,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    for i in 0..3{
        let j=(i+1)%3;let k=(i+2)%3;
        if exact_affine_enclosure(&[a[j],-a[k]],&[z[k],z[j]],0.,b,c)?!=[0.,0.]{return Ok(false);}
    }
    Ok(true)
}
fn axis(joint:&Joint<'_>,b:&mut Budget,c:&AtomicBool)->Result<Option<Vec3>>{
    let mut current=None;
    let mut observe=|incoming:Vec3,b:&mut Budget|->Result<()>{
        if incoming==[0.;3]{return Ok(());}
        if let Some(axis)=current{
            if !parallel(axis,incoming,b,c)?{
                return Err("E_UNIDENTIFIED: actual supporting rotation changes its own axial moment direction".into());
            }
        }else{current=Some(incoming);}
        Ok(())
    };
    observe([joint.rotation[0],joint.rotation[1],joint.rotation[2]],b)?;
    if let Some(path)=&joint.rotation_path{
        let slots=if path.mode=="CUBICSPLINE"{3}else{1};
        for k in 0..path.clock.len(){for slot in 0..slots{
            b.charge(32,c)?;
            let q=path.sample(k,slot)?;
            observe([super::finite(&q[0])?,super::finite(&q[1])?,super::finite(&q[2])?],b)?;
        }}
    }
    Ok(current)
}
fn verify_independent_moments(field:&Value,ids:[usize;4],bary:Vec3,palette:&Palette,representative:&Joint<'_>,
    joints:&[(usize,Option<Vec3>)],b:&mut Budget,c:&AtomicBool)->Result<()>{
    let [a,z,q,m]=source_points(field,ids)?;
    let mut center=m;
    if ids[3]==ids[0]{for k in 0..3{center[k]=exact_scalar(&bary,&[a[k],z[k],q[k]],b,c)?;}}
    let inverse=representative.inverse.ok_or("E_INVARIANT: actual independent-axis interior inverse bind")?;
    let inverse_linear=inverse.map(|row|[row[0],row[1],row[2]]);
    let mut deltas=[[0.;3];3];
    for (i,p) in [a,z,q].into_iter().enumerate(){
        let mut displacement=[0.;3];
        for k in 0..3{displacement[k]=exact_scalar(&[1.,-1.],&[p[k],center[k]],b,c)?;}
        for k in 0..3{
            let local=exact_scalar(&inverse_linear[k],&displacement,b,c)?;
            deltas[k][i]=exact_scalar(&[representative.scale[k]],&[local],b,c)?;
        }
    }
    for (joint,axis) in joints{
        // A joint with identity rotation at rest and over all controls
        // fixes any residual moment.
        let Some(axis)=axis else{continue;};
        let mut coefficient=[0.;3];
        for i in 0..3{
            coefficient[i]=exact_scalar(&[bary[i]],&[palette[i].get(joint).copied().unwrap_or(0.)],b,c)?;
        }
        let mut moment=[0.;3];
        for k in 0..3{moment[k]=exact_scalar(&coefficient,&deltas[k],b,c)?;}
        if !parallel(moment,*axis,b,c)?{
            return Err("E_UNIDENTIFIED: actual independent joint rotation fails to fix its protected interior positional moment".into());
        }
    }
    Ok(())
}

// A common authored normal can be interpolated across varying rotating weights
// whenever each actual rotation fixes both B*n and B^-T*n, where B is the
// shared scale/inverse-bind block. The second test uses B^T*axis parallel n,
// avoiding a rounded inversion. This covers either direct skinned normals or
// inverse-transpose normals, including the inverse transpose of the blend.
fn certify_axial_normal(part:&Value,ids:[usize;4],matrix:[[f64;3];3],scale:Vec3,
    domains:&[(usize,Option<Vec3>)],track:Option<&Track<'_>>,b:&mut Budget,c:&AtomicBool)->Result<()>{
    if !part["tangents"].is_null(){
        return Err("E_UNIDENTIFIED: lit rotating interior tangent field needs its own invariant proof".into());
    }
    let [base,z,q,m]=source_points(&part["normals"],ids)?;
    if base==[0.;3]||[z,q,m].into_iter().any(|v|v!=base){
        return Err("E_UNIDENTIFIED: lit rotating interior needs a common nonzero actual normal".into());
    }
    let mut effective=[[0.;3];3];
    for i in 0..3{for j in 0..3{
        effective[i][j]=exact_scalar(&[scale[i]],&[matrix[i][j]],b,c)?;
    }}
    let mut direct=[0.;3];
    for i in 0..3{direct[i]=exact_scalar(&effective[i],&base,b,c)?;}
    for (_,axis) in domains{
        b.charge(96,c)?;
        let Some(axis)=axis else{continue;};
        let mut transpose=[0.;3];
        for i in 0..3{
            transpose[i]=exact_scalar(axis,&[effective[0][i],effective[1][i],effective[2][i]],b,c)?;
        }
        if !parallel(direct,*axis,b,c)?||!parallel(transpose,base,b,c)?{
            return Err("E_UNIDENTIFIED: lit rotating interior normal is not fixed by every actual joint direction map".into());
        }
    }
    let Some(targets)=part.get("morphTargets").or_else(||part.get("morph_targets")).filter(|v|!v.is_null()) else{
        if track.is_some(){return Err("E_BINDING: lit rotating interior track lacks morph targets".into());}
        return Ok(());
    };
    let targets=rows(targets)?;
    let coordinate=base.iter().position(|v|*v!=0.).ok_or("E_INVARIANT: actual nonzero normal coordinate")?;
    let polarity=base[coordinate].signum();
    let offset=base[coordinate].abs();
    b.reserve(u64::try_from(targets.len())?.checked_mul(16).ok_or("E_LIMIT: lit rotating normal controls")?)?;
    let mut coefficients=Vec::new();coefficients.try_reserve_exact(targets.len())?;
    for target in targets{
        b.charge(16,c)?;
        if !target["tangents"].is_null(){
            return Err("E_UNIDENTIFIED: lit rotating interior has a tangent morph".into());
        }
        let coefficient=if target["normals"].is_null(){0.}else{
            let [a,z,q,m]=source_points(&target["normals"],ids)?;
            if [z,q,m].into_iter().any(|v|v!=a)||!parallel(base,a,b,c)?{
                return Err("E_UNIDENTIFIED: actual lit rotating interior direction morph is not spatially constant and axial".into());
            }
            polarity*a[coordinate]
        };
        coefficients.push(coefficient);
    }
    let mut scratch=Vec::new();scratch.try_reserve_exact(targets.len())?;
    let pose=|weights:&[Value],initial:f64,scratch:&mut Vec<f64>,b:&mut Budget|->Result<Range>{
        if weights.len()!=coefficients.len(){return Err("E_BINDING: actual lit rotating normal morph weight extent".into());}
        scratch.clear();
        for row in weights{b.charge(8,c)?;scratch.push(super::finite(row)?);}
        let [lo,hi]=exact_affine_enclosure(&coefficients,scratch,initial,b,c)?;
        Ok(Range::interval(lo,hi))
    };
    let positive=|r:Range|->Result<()>{
        if !r.defined||r.low<=0.{return Err("E_UNIDENTIFIED: actual lit rotating normal morph cancels or reverses".into());}
        Ok(())
    };
    if let Some(default)=part.get("morphWeights").or_else(||part.get("morph_weights")).filter(|v|!v.is_null()){
        positive(pose(rows(default)?,offset,&mut scratch,b)?)?;
    }
    let Some(track)=track else{return Ok(());};
    let slot=track.value_slot();
    let mut a=pose(track.sample(0,slot)?,offset,&mut scratch,b)?;
    positive(a)?;
    for key in 1..track.clock.len(){
        let z=pose(track.sample(key,slot)?,offset,&mut scratch,b)?;
        positive(z)?;
        // A LINEAR span is a convex combination of strictly positive keys;
        // STEP uses only the keys. CUBICSPLINE needs actual interval bounds.
        if track.mode=="CUBICSPLINE"{
            let h=track.time(key)?.sub(track.time(key-1)?).div(Range::exact(3.));
            let out=pose(track.sample(key-1,2)?,0.,&mut scratch,b)?;
            let into=pose(track.sample(key,0)?,0.,&mut scratch,b)?;
            let mut controls=[Range::exact(0.);7];
            controls[..4].copy_from_slice(&[a,a.add(h.mul(out)),z.sub(h.mul(into)),z]);
            super::super::morph_path::prove_positive_scalar(controls,3,b,c)?;
        }
        a=z;
    }
    Ok(())
}

pub(super) fn certify_independent_axes(rig:Rig<'_>,part:&Value,ids:[usize;4],bary:Vec3,palette:&Palette,lit:Option<Option<&Track<'_>>>,
    b:&mut Budget,c:&AtomicBool)->Result<usize>{
    common_interior_partition(palette,b,c)?;
    let mut support=BTreeSet::new();
    for row in palette{
        b.reserve(u64::try_from(row.len())?.checked_mul(64).ok_or("E_LIMIT: actual independent-axis interior support")?)?;
        support.extend(row.keys().copied());
    }
    b.reserve(u64::try_from(support.len())?.checked_mul(1280).ok_or("E_LIMIT: independently rotating interior control bank")?)?;
    let mut domains=Vec::new();let mut joints=Vec::new();
    domains.try_reserve_exact(support.len())?;joints.try_reserve_exact(support.len())?;
    for id in support{
        let joint=rig.read_joint(id,true,true,b,c)?;
        if let Some(first)=joints.first(){common_linear(first,&joint,b,c)?;}
        domains.push((id,axis(&joint,b,c)?));joints.push(joint);
    }
    let first=joints.first().ok_or("E_BINDING: actual independent-axis interior joints")?;
    let a=first.inverse.ok_or("E_BINDING: actual independent-axis interior inverse bind")?.map(|r|[r[0],r[1],r[2]]);
    if orientation_3d([[0.;3],a[0],a[1],a[2]],b,c)?==Ordering::Equal{
        return Err("E_UNIDENTIFIED: actual independent-axis interior bind map is singular".into());
    }
    let mut parent=first.parent;
    while let Some(p)=parent{b.charge(64,c)?;parent=rig.joint(p,false,b,c)?.parent;}
    // Joint axes and clocks can be different. Their convex directional
    // maps stay nonsingular by a common quaternion cone, not axis equality.
    rotating::shared_quaternion_cone(&joints,b,c)?;
    if let Some(track)=lit{b.with_live_scope(|b|certify_axial_normal(part,ids,a,first.scale,&domains,track,b,c))?;}
    b.with_live_scope(|b|verify_independent_moments(&part["vertices"],ids,bary,palette,first,&domains,b,c))?;
    let targets=part.get("morphTargets").or_else(||part.get("morph_targets")).filter(|v|!v.is_null());
    if let Some(targets)=targets{
        for target in rows(targets)?{
            b.charge(8,c)?;
            if !target["positions"].is_null(){
                b.with_live_scope(|b|verify_independent_moments(&target["positions"],ids,bary,palette,first,&domains,b,c))?;
            }
        }
    }
    Ok(domains.len())
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;

    #[test]
    fn lit_normal_requires_both_actual_skin_direction_conventions(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<26);
        let part=json!({"normals":vec![[0.,0.,1.];4]});
        let domain=[(0,Some([0.,0.,1.]))];
        let pass=[[2.,0.,0.],[0.25,1.,0.],[0.,0.,1.]];
        assert!(certify_axial_normal(&part,[0,1,2,3],pass,[1.,1.,1.],&domain,None,&mut b,&c).is_ok());
        // Direct B*n stays on z, but the third row shears B^-T*n away.
        let shear=[[1.,0.,0.],[0.,1.,0.],[0.25,0.,1.]];
        assert!(certify_axial_normal(&part,[0,1,2,3],shear,[1.,1.,1.],&domain,None,&mut b,&c).is_err());
        // An arbitrary common axis does not have to be a coordinate axis.
        let diagonal=json!({"normals":vec![[0.6,0.8,0.];4]});
        let same=json!({"normals":vec![[0.5,0.5,0.];4]});
        let axis=[(0,Some([0.25,0.25,0.])),(1,None)];
        let identity=[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
        assert!(certify_axial_normal(&same,[0,1,2,3],identity,[1.,1.,1.],&axis,None,&mut b,&c).is_ok());
        assert!(certify_axial_normal(&diagonal,[0,1,2,3],identity,[1.,1.,1.],&axis,None,&mut b,&c).is_err());
    }
}
