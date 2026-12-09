//! Continuous relative sibling LBS with differently assigned raw accessors.
//! Group actual identical joint laws. Constant totals per group make the
//! LBS position map affine even while the groups move on different clocks.
//! For any x, a dominant rotation group with weight d>1/2 gives
//! |(sum w_i R_i)x| >= (2d-1)|x|, independently of axis, angle, or phase.
//! No sampled rotation matrix or rounded comparison establishes this bound.
use super::{BTreeMap,BTreeSet,Joint,Palette,Rig,Track,exact,rows};
use crate::{native_geometry::{exact_affine_enclosure,orientation_3d},owned_inference::Budget,Result};
use serde_json::Value;
use std::{cmp::Ordering,sync::atomic::AtomicBool};

fn same_path(a:Option<&Track<'_>>,z:Option<&Track<'_>>,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let (a,z)=match (a,z){
        (None,None)=>return Ok(true),
        (Some(a),Some(z))=>(a,z),
        _=>return Ok(false),
    };
    if a.mode!=z.mode||a.clock.len()!=z.clock.len(){return Ok(false);}
    for k in 0..a.clock.len(){
        b.charge(64,c)?;
        if a.clock[k]!=z.clock[k]{return Ok(false);}
        let slots=if a.mode=="CUBICSPLINE"{3}else{1};
        for slot in 0..slots{
            if a.sample(k,slot)?!=z.sample(k,slot)?{return Ok(false);}
        }
    }
    Ok(true)
}
fn same_motion(a:&Joint<'_>,z:&Joint<'_>,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    Ok(a.scale==z.scale&&a.inverse==z.inverse&&a.translation==z.translation&&a.rotation==z.rotation&&
        same_path(a.path.as_ref(),z.path.as_ref(),b,c)?&&same_path(a.rotation_path.as_ref(),z.rotation_path.as_ref(),b,c)?)
}

pub(super) fn certify(rig:Rig<'_>,part:&Value,quad:[usize;4],palette:&Palette,track:Option<&Track<'_>>,authority:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<usize>{
    let mut support=BTreeSet::new();
    for row in palette{
        b.reserve(u64::try_from(row.len())?.checked_mul(768).ok_or("E_LIMIT: rotating diagonal support and group workspace")?)?;
        let w=row.values().copied().collect::<Vec<_>>();
        if w.is_empty()||exact_affine_enclosure(&vec![1.;w.len()],&w,-1.,b,c)?!=[0.,0.]{
            return Err("E_BINDING: exact actual rotating diagonal unit partition".into());
        }
        support.extend(row.keys().copied());
    }
    let mut groups:Vec<Joint<'_>>=Vec::new();
    groups.try_reserve_exact(support.len())?;
    let mut membership=BTreeMap::new();
    for id in support{
        let joint=rig.read_joint(id,true,true,b,c)?;
        if let Some(first)=groups.first(){
            if first.parent!=joint.parent{return Err("E_SCOPE: rotating diagonal joints must have one actual common parent".into());}
            let a=first.inverse.ok_or("E_INVARIANT: actual rotating diagonal inverse bind")?;
            let z=joint.inverse.ok_or("E_INVARIANT: actual rotating diagonal inverse bind")?;
            for i in 0..3{for j in 0..3{
                if !exact(&[first.scale[i],-joint.scale[i]],&[a[i][j],z[i][j]],b,c)?{
                    return Err("E_SCOPE: rotating diagonal siblings need one exact fixed bind directional map before their rotations".into());
                }
            }}
        }
        let mut group=None;
        for (i,original) in groups.iter().enumerate(){
            b.charge(64,c)?;
            if same_motion(original,&joint,b,c)?{group=Some(i);break;}
        }
        let group=match group{Some(i)=>i,None=>{let i=groups.len();groups.push(joint);i}};
        membership.insert(id,group);
    }
    let first=groups.first().ok_or("E_BINDING: nonempty actual rotating diagonal groups")?;
    let a=first.inverse.ok_or("E_INVARIANT: representative rotating diagonal inverse bind")?.map(|r|[r[0],r[1],r[2]]);
    if orientation_3d([[0.;3],a[0],a[1],a[2]],b,c)?==Ordering::Equal{
        return Err("E_UNIDENTIFIED: actual common rotating diagonal bind map is singular".into());
    }
    let mut parent=first.parent;
    while let Some(i)=parent{b.charge(64,c)?;parent=rig.joint(i,false,b,c)?.parent;}

    let mut dominant=false;
    for group in 0..groups.len(){
        b.with_live_scope(|b|->Result<()>{
            let count=palette.iter().try_fold(0usize,|x,r|x.checked_add(r.len()).ok_or("E_LIMIT: actual rotation group weight count"))?;
            b.reserve(u64::try_from(count)?.checked_mul(32).ok_or("E_LIMIT: exact rotating diagonal totals workspace")?)?;
            let mut first=Vec::new();
            for (id,weight) in &palette[0]{
                b.charge(16,c)?;
                if membership.get(id)==Some(&group){first.push(*weight);}
            }
            if exact_affine_enclosure(&vec![1.;first.len()],&first,-0.5,b,c)?[0]>0.{dominant=true;}
            let mut terms=first.clone();let mut coefficients=vec![1.;first.len()];
            for row in &palette[1..]{
                terms.truncate(first.len());coefficients.truncate(first.len());
                for (id,weight) in row{
                    b.charge(16,c)?;
                    if membership.get(id)==Some(&group){terms.push(*weight);coefficients.push(-1.);}
                }
                if !exact(&coefficients,&terms,b,c)?{
                    return Err("E_UNIDENTIFIED: actual relative rotation group weights vary between diagonal corners".into());
                }
            }
            Ok(())
        })?;
    }
    if !dominant{return Err("E_UNIDENTIFIED: relative rotation bank has no provable strict dominant actual group".into());}

    let targets=part.get("morphTargets").or_else(||part.get("morph_targets")).filter(|v|!v.is_null())
        .map(rows).transpose()?.unwrap_or(&[]);
    let default=part.get("morphWeights").or_else(||part.get("morph_weights")).filter(|v|!v.is_null());
    // The part's position morph rank and affine fields are independently
    // checked by both callers. The actual common nonsingular map acts
    // after that field at every t; direction morphs still need their own
    // noncancellation proof before applying the common transform.
    super::shading::certify(part,quad,targets,default,track,authority,b,c)?;
    Ok(groups.len())
}
