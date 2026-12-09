//! Exact plane-affine LBS for independently translating weighted joints.
//! Prove actual corner positions and tangent vectors before comparing
//! continuous spatial rank; a safe endpoint pose is never a substitute.
use super::{BTreeMap,BTreeSet,Joint,Palette,Rig,Vec3,coords,exact,finite,rows};
use crate::{native_geometry::{exact_affine_enclosure,orientation_2d,orientation_3d},
    owned_inference::Budget,owned_mechanics::interval::Range,Result};
use serde_json::Value;
use std::{cmp::Ordering,sync::atomic::AtomicBool};

const ZERO:Range=Range{low:0.,high:0.,defined:true};
fn exactly(coefficients:&[f64],values:&[f64],offset:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let [lo,hi]=exact_affine_enclosure(coefficients,values,offset,b,c)?;
    if lo!=hi||!lo.is_finite(){return Err("E_UNIDENTIFIED: relative diagonal LBS control has no exact binary64 witness".into());}
    Ok(lo)
}
fn uniform_directions(part:&Value,quad:[usize;4],b:&mut Budget,c:&AtomicBool)->Result<()>{
    if part.get("morphTargets").or_else(||part.get("morph_targets")).is_some_and(|v|!v.is_null()&&v.as_array().is_none_or(|a|!a.is_empty())){
        return Err("E_SCOPE: relative diagonal skin mode cannot currently combine an independent morph field".into());
    }
    for (field,width) in [("normals",3),("tangents",4)]{
        if field=="tangents"&&part[field].is_null(){continue;}
        let field=rows(&part[field])?;
        for vertex in quad{
            b.charge(32,c)?;
            let row=field.get(vertex).ok_or("E_BINDING: actual authored relative diagonal shading incidence")?;
            if rows(row)?.len()!=width||row!=&field[quad[0]]{
                return Err("E_SCOPE: relative diagonal skin needs constant actual authored normal and tangent directions".into());
            }
            let mut direction=false;
            for (i,value) in rows(row)?.iter().enumerate(){let value=finite(value)?;direction|=i<3&&value!=0.;}
            if !direction{return Err("E_SCOPE: relative diagonal shading needs a nonzero authored direction".into());}
        }
    }
    Ok(())
}
fn bind_points(shapes:&[Vec3;4],palette:&Palette,joints:&BTreeMap<usize,Joint<'_>>,b:&mut Budget,c:&AtomicBool)
    ->Result<[Vec<(usize,f64,Vec3)>;4]>{
    let mut result:[Vec<(usize,f64,Vec3)>;4]=std::array::from_fn(|_|Vec::new());
    for (i,p) in shapes.iter().enumerate(){
        let row=&palette[i];
        b.reserve(u64::try_from(row.len())?.checked_mul(112).ok_or("E_LIMIT: diagonal relative bind workset")?)?;
        result[i].try_reserve_exact(row.len())?;
        let weights=row.values().copied().collect::<Vec<_>>();
        if weights.is_empty()||exact_affine_enclosure(&vec![1.;weights.len()],&weights,-1.,b,c)?!=[0.,0.]{
            return Err("E_BINDING: actual relative diagonal LBS partition is not exactly one".into());
        }
        let homogeneous=[p[0],p[1],p[2],1.];
        for (&id,&weight) in row{
            b.charge(96,c)?;
            let joint=joints.get(&id).ok_or("E_BINDING: actual relative diagonal LBS joint")?;
            let inverse=joint.inverse.ok_or("E_BINDING: actual relative diagonal inverse bind")?;
            let mut bind=[0.;3];
            for k in 0..3{
                let local=exactly(&inverse[k],&homogeneous,0.,b,c)?;
                bind[k]=exactly(&[joint.scale[k]],&[local],0.,b,c)?;
            }
            result[i].push((id,weight,bind));
        }
    }
    Ok(result)
}
fn control(bind:&[Vec<(usize,f64,Vec3)>;4],joints:&BTreeMap<usize,Joint<'_>>,key:Option<(usize,usize,bool)>,
    b:&mut Budget,c:&AtomicBool)->Result<[Vec3;4]>{
    let mut result=[[0.;3];4];
    for (i,stored) in bind.iter().enumerate(){
        b.with_live_scope(|b|->Result<()>{
            b.reserve(u64::try_from(stored.len())?.checked_mul(16).ok_or("E_LIMIT: exact relative diagonal pose workset")?)?;
            let weights=stored.iter().map(|r|r.1).collect::<Vec<_>>();
            let mut values=vec![0.;stored.len()];
            for (k,coordinate) in result[i].iter_mut().enumerate(){
                for (slot,(id,_,bind)) in stored.iter().enumerate(){
                    b.charge(48,c)?;
                    let joint=joints.get(id).ok_or("E_BINDING: actual relative diagonal control joint")?;
                    let translation=match (key,&joint.path){
                        (Some((i,slot,_)),Some(path))=>finite(&path.sample(i,slot)?[k])?,
                        (Some((_,_,true)),None)=>0.,
                        _=>joint.translation[k],
                    };
                    values[slot]=if key.is_some_and(|(_,_,rate)|rate){translation}
                        else{exactly(&[1.,1.],&[bind[k],translation],0.,b,c)?};
                }
                *coordinate=exactly(&weights,&values,0.,b,c)?;
            }
            Ok(())
        })?;
    }
    Ok(result)
}
fn affine(p:[Vec3;4],plane:[[f64;2];4],b:&mut Budget,c:&AtomicBool)->Result<[Vec3;4]>{
    for axis in 0..3{
        if orientation_3d(std::array::from_fn(|i|[plane[i][0],plane[i][1],p[i][axis]]),b,c)?!=Ordering::Equal{
            return Err("E_UNIDENTIFIED: actual relative diagonal LBS controls are not one affine law across the patch".into());
        }
    }
    Ok(p)
}
fn rank(p:[Vec3;4],b:&mut Budget,c:&AtomicBool)->Result<()>{
    for k in 0..3{
        if orientation_2d(std::array::from_fn(|i|[p[i][(k+1)%3],p[i][(k+2)%3]]),b,c)?!=Ordering::Equal{return Ok(());}
    }
    Err("E_UNIDENTIFIED: actual relative diagonal LBS loses rank at a key".into())
}
fn edges(p:[Vec3;4])->[[Range;3];2]{
    std::array::from_fn(|j|std::array::from_fn(|k|Range::exact(p[j+1][k]).sub(Range::exact(p[0][k]))))
}

pub(super) fn certify(rig:Rig<'_>,part:&Value,quad:[usize;4],palette:&Palette,b:&mut Budget,c:&AtomicBool)->Result<usize>{
    uniform_directions(part,quad,b,c)?;
    let mut points=[[0.;3];4];
    for (p,v) in points.iter_mut().zip(quad){*p=coords(&part["vertices"][v])?;}
    let mut plane=None;
    for k in 0..3{
        let plane_k=points.map(|p|[p[(k+1)%3],p[(k+2)%3]]);
        if orientation_2d([plane_k[0],plane_k[1],plane_k[2]],b,c)?!=Ordering::Equal{plane=Some(plane_k);break;}
    }
    let plane=plane.ok_or("E_BINDING: actual relative diagonal rest plane")?;
    let mut support=BTreeSet::new();
    for row in palette{
        b.reserve(u64::try_from(row.len())?.checked_mul(112).ok_or("E_LIMIT: relative diagonal joint support")?)?;
        support.extend(row.keys().copied());
    }
    let mut joints=BTreeMap::new();
    for id in support{joints.insert(id,rig.joint(id,true,b,c)?);}
    let first=joints.values().next().ok_or("E_BINDING: actual relative diagonal joint support")?;
    let inverse=first.inverse.ok_or("E_BINDING: common relative diagonal inverse bind")?;
    for joint in joints.values(){
        if joint.parent!=first.parent{return Err("E_SCOPE: currently admitted relative diagonal skin needs a common parent".into());}
        let candidate=joint.inverse.ok_or("E_BINDING: actual relative diagonal inverse bind")?;
        for i in 0..3{for j in 0..3{
            // Same effective directional transform preserves the constant
            // authored normal/tangent field despite relative translation.
            if !exact(&[first.scale[i],-joint.scale[i]],&[inverse[i][j],candidate[i][j]],b,c)?{
                return Err("E_SCOPE: relative diagonal skin needs one common directional map".into());
            }
        }}
    }
    let inv=inverse.map(|r|[r[0],r[1],r[2]]);
    if orientation_3d([[0.;3],inv[0],inv[1],inv[2]],b,c)?==Ordering::Equal{
        return Err("E_UNIDENTIFIED: common directional skin matrix is singular".into());
    }
    let mut parent=first.parent;
    while let Some(i)=parent{b.charge(64,c)?;parent=rig.joint(i,false,b,c)?.parent;}

    let bind=bind_points(&points,palette,&joints,b,c)?;
    rank(affine(control(&bind,&joints,None,b,c)?,plane,b,c)?,b,c)?;
    let Some(timeline)=joints.values().find_map(|j|j.path.as_ref()) else{return Ok(0);};
    for joint in joints.values(){
        if let Some(path)=&joint.path{
            if path.clock!=timeline.clock||path.mode!=timeline.mode{
                return Err("E_SCOPE: exact shared relative diagonal clock and interpolation are required".into());
            }
        }
    }
    let sample=|key,slot,rate,b:&mut Budget|->Result<[Vec3;4]>{
        affine(control(&bind,&joints,Some((key,slot,rate)),b,c)?,plane,b,c)
    };
    let slot=timeline.value_slot();let mut a=sample(0,slot,false,b)?;let mut spans=0usize;
    for k in 0..timeline.clock.len(){
        rank(a,b,c)?;
        if k+1==timeline.clock.len(){break;}
        let z=sample(k+1,slot,false,b)?;
        if timeline.mode!="STEP"{
            let degree=if timeline.mode=="LINEAR"{1}else{3};
            let mut field=[[[ZERO;3];4];2];let a_edges=edges(a);let z_edges=edges(z);
            for j in 0..2{field[j][0]=a_edges[j];field[j][degree]=z_edges[j];}
            if degree==3{
                let width=timeline.time(k+1)?.sub(timeline.time(k)?).div(Range::exact(3.));
                let outgoing=edges(sample(k,2,true,b)?);let incoming=edges(sample(k+1,0,true,b)?);
                for i in 0..2{for j in 0..3{
                    field[i][1][j]=a_edges[i][j].add(outgoing[i][j].mul(width));
                    field[i][2][j]=z_edges[i][j].sub(incoming[i][j].mul(width));
                }}
            }
            super::super::morph_path::prove_edges(field,degree,b,c)?;
            spans=spans.checked_add(1).ok_or("E_LIMIT: relative diagonal continuous span count")?;
        }
        a=z;
    }
    Ok(spans)
}

#[cfg(test)]
mod fixtures{
    use super::*;
    use super::super::{native,native_relative,reopen_relative};
    use serde_json::json;
    #[test]
    fn actual_relative_sibling_motion_preserves_plane_or_rejects_corner_and_midspan_failures(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);let q=[0,1,2,3];
        let joint=|name:&str,x:f64|json!({"id":name,"parent":null,"translation":[x,0.,0.],
            "scale":[1.,1.,1.],"rotation":[0.,0.,0.,1.]});
        let inverse=|offset:f64|[[1.,0.,0.,offset],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
        let flat=|m:[[f64;4];4]|(0..4).flat_map(|j|(0..4).map(move|i|m[i][j])).collect::<Vec<_>>();
        let mut asset=json!({"joints":[joint("left",1.),joint("right",2.)],
            "inverse_bind_matrices":[inverse(-1.),inverse(-2.)],
            "timeline":{"times":[0.,1.],"channels":[{"target":{"kind":"joint","id":"right"},"path":"translation",
                "interpolation":"LINEAR","samples":[[2.,0.,0.],[2.5,0.,0.]]}]}});
        let mut part=json!({"vertices":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],
            "normals":vec![[0.,0.,1.];4],"joint_indices":[[0],[1],[1],[0]],"weights":[[1.],[1.],[1.],[1.]],
            "jointSets":{"0":[[0,0,0,0],[1,0,0,0],[1,0,0,0],[0,0,0,0]]},
            "weightSets":{"0":vec![[1.,0.,0.,0.];4]}});
        assert!(native(&asset,&part,q,&mut b,&c).is_err());
        assert_eq!(native_relative(&asset,&part,q,&mut b,&c).unwrap(),1);
        let glb=json!({"document":{"nodes":[{},{},{}]},
            "nodes":[{"index":0,"mesh":0,"children":[]},
                {"index":1,"name":"left","children":[],"scale":[1.,1.,1.],"translation":[1.,0.,0.],"rotation":[0.,0.,0.,1.]},
                {"index":2,"name":"right","children":[],"scale":[1.,1.,1.],"translation":[2.,0.,0.],"rotation":[0.,0.,0.,1.]}],
            "skins":[{"joints":[1,2],"inverseBindMatrices":[flat(inverse(-1.)),flat(inverse(-2.))]}],
            "animations":[{"channels":[{"target":{"node":2,"path":"translation"},"times":[0.,1.],"sampleWidth":3,
                "interpolation":"LINEAR","samples":[[2.,0.,0.],[2.5,0.,0.]]}]}]});
        assert_eq!(reopen_relative(&asset,&glb,&part,q,&mut b,&c).unwrap(),1);
        // Same exact partition and same underlying joints, but deformation
        // changes only one corner's affine footprint.
        part["jointSets"]["0"][3]=json!([0,1,0,0]);
        part["weightSets"]["0"][3]=json!([0.5,0.5,0.,0.]);
        assert!(reopen_relative(&asset,&glb,&part,q,&mut b,&c).is_err());
        asset["timeline"]["channels"][0]["interpolation"]=json!("CUBICSPLINE");
        // Both actual poses equal the noncollapsed base. The outgoing/incoming
        // velocity pair drives the right edge exactly onto the left halfway.
        asset["timeline"]["channels"][0]["samples"]=json!([[[0.,0.,0.],[2.,0.,0.],[-4.,0.,0.]],
            [[4.,0.,0.],[2.,0.,0.],[0.,0.,0.]]]);
        assert!(native_relative(&asset,&part,q,&mut b,&c).is_err());
    }
}
