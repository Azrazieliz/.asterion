//! Check geometric joint envelopes on the retained solver path, independent
//! of solver convergence or declared contact predicates.
use super::{bytes,continuous::Path,interval::{Range,State,evaluate},real,size,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

#[derive(Clone,Copy,PartialEq,Eq)]
enum Verdict{Proved,Unresolved,Violating}
impl Verdict{
    fn add(self,other:Self)->Self{
        if self==Self::Violating||other==Self::Violating{Self::Violating}
        else if self==Self::Unresolved||other==Self::Unresolved{Self::Unresolved}else{Self::Proved}
    }
    fn text(self)->&'static str{match self{Self::Proved=>"proved",Self::Unresolved=>"unresolved",Self::Violating=>"violating"}}
}
fn inside(value:Range,min:f64,max:f64)->Verdict{
    if !value.defined{Verdict::Unresolved}
    else if value.low>=min&&value.high<=max{Verdict::Proved}
    else if value.high<min||value.low>max{Verdict::Violating}else{Verdict::Unresolved}
}
fn array<const N:usize>(value:&Value)->Result<[f64;N]>{
    let rows=value.as_array().filter(|v|v.len()==N).ok_or("E_TYPE: actual joint envelope extent")?;
    let mut result=[0.;N];for i in 0..N{result[i]=real(&rows[i])?;}Ok(result)
}
fn expression<const N:usize>(value:&Value,state:&State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<[Range;N]>{
    let rows=value.as_array().filter(|v|v.len()==N).ok_or("E_TYPE: actual joint coordinate expression extent")?;
    let mut result=[Range::exact(0.);N];for i in 0..N{
        let live=b.live_bytes;let out=evaluate(&rows[i],state,program,b,c);b.live_bytes=live;
        result[i]=out?;
    }Ok(result)
}
fn norm_sq<const N:usize>(values:[Range;N])->Range{
    values.into_iter().fold(Range::exact(0.),|sum,value|sum.add(value.square()))
}
fn dot<const N:usize>(first:[Range;N],second:[Range;N])->Range{
    first.into_iter().zip(second).fold(Range::exact(0.),|sum,(a,z)|sum.add(a.mul(z)))
}
fn ranges(bounds:&Value,values:[Range;3])->Result<Verdict>{
    if bounds.is_null(){return Ok(Verdict::Proved);}
    let low=array::<3>(&bounds["minimum"])?;let high=array::<3>(&bounds["maximum"])?;
    if (0..3).any(|axis|low[axis]>high[axis]){return Err("E_TYPE: ordered actual joint range bounds".into());}
    Ok((0..3).fold(Verdict::Proved,|result,i|result.add(inside(values[i],low[i],high[i]))))
}

fn swing_twist(profile:&Value,q:[Range;4],b:&mut Budget,c:&AtomicBool)->Result<Verdict>{
    b.charge(96,c)?;
    let reference=array::<4>(&profile["referenceQuaternion"])?.map(Range::exact);
    let direction=array::<3>(&profile["axisInReferenceFrame"])?.map(Range::exact);
    let limits=array::<2>(&profile["twistRadians"])?;
    let cutoff=real(&profile["minimumSwingCosHalfAngle"])?;
    let pi=std::f64::consts::PI;
    if !(0. ..=1.).contains(&cutoff)||limits[0]>limits[1]||limits[0] < -pi||limits[1]>pi
        ||norm_sq(reference).low<=1e-24{
        return Err("E_TYPE: actual authored relative swing and signed twist profile".into());
    }
    let direction_norm=super::interval::sqrt_range(norm_sq(direction),b,c)?;
    if !direction_norm.defined||direction_norm.low<=0.{return Err("E_TYPE: actual swing/twist reference axis".into());}
    let axis=direction.map(|v|v.div(direction_norm));
    let p=[reference[0],reference[1],reference[2]];let v=[q[0],q[1],q[2]];
    let cross=[p[1].mul(v[2]).sub(p[2].mul(v[1])),p[2].mul(v[0]).sub(p[0].mul(v[2])),p[0].mul(v[1]).sub(p[1].mul(v[0]))];
    let imaginary=std::array::from_fn::<_,3,_>(|k|reference[3].mul(v[k]).sub(q[3].mul(p[k])).sub(cross[k]));
    let mut scalar=reference[3].mul(q[3]).add(dot(p,v));
    let mut axial=dot(imaginary,axis);
    // Relative quaternion = conjugate(reference) * q. The projection of its
    // imaginary part onto the owned axis, with the scalar part, is the raw
    // twist. Its squared norm divided by the relative squared norm is the
    // squared cosine of half the swing; no projection division is needed.
    let twist_norm=axial.square().add(scalar.square());
    let relative_norm=norm_sq(q).mul(norm_sq(reference));
    let swing=inside(twist_norm.sub(Range::exact(cutoff).square().mul(relative_norm)),0.,f64::INFINITY);
    if swing==Verdict::Violating{return Ok(swing);}
    if !twist_norm.defined||twist_norm.low<=1e-24{return Ok(swing.add(Verdict::Unresolved));}
    if scalar.defined&&scalar.high<0.{scalar=scalar.neg();axial=axial.neg();}
    if !scalar.defined||scalar.low<=0.{return Ok(swing.add(Verdict::Unresolved));}
    let twist=super::interval::atan2_range(axial,scalar,b,c)?.mul(Range::exact(2.));
    Ok(swing.add(inside(twist,limits[0],limits[1])))
}

fn evaluate_joint(joint:&Value,state:&State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Verdict>{
    let quaternion=expression::<4>(&joint["rawRotation"],state,program,b,c)?;
    let scale=expression::<3>(&joint["scale"],state,program,b,c)?;
    let translation=expression::<3>(&joint["translation"],state,program,b,c)?;
    let norm=norm_sq(quaternion);
    let mut result=inside(norm,1e-24,f64::INFINITY);
    for value in scale{result=result.add(inside(value,f64::MIN_POSITIVE,f64::INFINITY));}
    let envelope=&joint["authoredEnvelope"];
    if !envelope.is_null(){
        if envelope["schema"]!="asterion.native-joint-envelope/1"{
            return Err("E_TYPE: unknown authored joint envelope schema".into());
        }
        result=result.add(ranges(&envelope["translationMetres"],translation)?).add(ranges(&envelope["scale"],scale)?);
        if !envelope["rotation"].is_null(){
            let cone=&envelope["rotation"];
            let reference=array::<4>(&cone["referenceQuaternion"])?.map(Range::exact);
            let cutoff=real(&cone["minimumAbsoluteCosHalfAngle"])?;
            let base_norm=norm_sq(reference);
            if !(0. ..=1.).contains(&cutoff)||!base_norm.defined||base_norm.low<=1e-24{
                return Err("E_TYPE: actual joint reference orientation or rotation envelope".into());
            }
            // q and -q represent the same orientation. Compare squared dot
            // against the squared norm product without dividing by the norm.
            let margin=dot(quaternion,reference).square().sub(Range::exact(cutoff).square().mul(norm).mul(base_norm));
            result=result.add(inside(margin,0.,f64::INFINITY));
        }
        if !envelope["swingTwist"].is_null(){result=result.add(swing_twist(&envelope["swingTwist"],quaternion,b,c)?);}
    }
    if !joint["hingeLimits"].is_null(){
        // Signed hinge limits are not interchangeable with a quaternion cone.
        // Do not guess through the canonical branch cut.
        let [low,high]=array::<2>(&joint["hingeLimits"])?;
        if low>high{return Err("E_TYPE: actual signed hinge limits".into());}
        result=result.add(verify_hinge(joint,quaternion,[low,high],b,c)?);
    }
    Ok(result)
}

fn verify_hinge(joint:&Value,mut q:[Range;4],limits:[f64;2],b:&mut Budget,c:&AtomicBool)->Result<Verdict>{
    if joint["hingeAxis"].is_null()||limits[0] < -std::f64::consts::PI||limits[1]>std::f64::consts::PI{
        return Ok(Verdict::Unresolved);
    }
    let raw=array::<3>(&joint["hingeAxis"])?;
    let raw=raw.map(Range::exact);
    let magnitude=super::interval::sqrt_range(norm_sq(raw),b,c)?;
    if !magnitude.defined||magnitude.low<=0.{return Err("E_TYPE: actual finite nonzero hinge axis".into());}
    if q[3].defined&&q[3].high<0.{q=q.map(Range::neg);}
    if !q[3].defined||q[3].low<=0.{return Ok(Verdict::Unresolved);}
    let axis=raw.map(|v|v.div(magnitude));
    let imaginary=[q[0],q[1],q[2]];
    let axial=dot(imaginary,axis);
    let perpendicular=std::array::from_fn::<_,3,_>(|i|imaginary[i].sub(axial.mul(axis[i])));
    let off_axis=inside(norm_sq(perpendicular).sub(Range::exact(1e-12).mul(norm_sq(q))),f64::NEG_INFINITY,0.);
    if off_axis!=Verdict::Proved{return Ok(off_axis);}
    let angle=super::interval::atan2_range(axial,q[3],b,c)?.mul(Range::exact(2.));
    Ok(inside(angle,limits[0],limits[1]))
}

pub(super) fn verify(program:&Value,inputs:&Value,path:&Path<'_>,start:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let Some(joints)=inputs["collisionGeometry"].get("jointEnvelopes")else{return Ok(None);};
    let joints=joints.as_array().ok_or("E_TYPE: enumerated retained joint envelopes")?;
    let policy=&program["continuous"];
    let maximum=size(&policy["maximumIntervals"])?;let depth=size(&policy["maximumDepth"])?;
    let width=real(&policy["minimumParameterWidth"])?;
    if maximum==0||depth==0||depth>53||width<=0.||width>1.{return Err("E_TYPE: bounded joint envelope partition policy".into());}
    b.reserve(bytes(joints.len(),1024)?.checked_add(4096).ok_or("E_LIMIT: joint proof admission")?)?;
    let mut total=Verdict::Proved;
    let mut reports=Vec::new();reports.try_reserve_exact(joints.len())?;
    let mut identities=BTreeSet::new();
    for joint in joints{
        let id=joint["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual joint identity")?;
        if !identities.insert(id){return Err("E_BINDING: duplicate derived joint envelope".into());}
        let scratch=bytes(depth+2,32)?;b.reserve(scratch)?;
        let mut pending=Vec::new();pending.try_reserve_exact(depth+2)?;pending.push((0f64,1f64,0usize));
        let mut intervals=Vec::new();let mut used=0usize;let mut result=Verdict::Proved;let mut cursor=0.;
        while let Some((a,z,level))=pending.pop(){
            b.charge(32,c)?;
            let bound=if used==maximum{Verdict::Unresolved}else{
                used+=1;let u=Range::interval(a,z);
                let coordinate=|i|path.value(i,u,false);let velocity=|i|path.value(i,u,true);
                let state=State{coordinate:&coordinate,velocity:&velocity,time:Some(Range::exact(start).add(u.mul(Range::exact(path.dt))))};
                evaluate_joint(joint,&state,program,b,c)?
            };
            if bound==Verdict::Unresolved&&used<maximum&&level<depth&&z-a>width{
                let middle=a+(z-a)*0.5;
                if middle>a&&middle<z{pending.push((middle,z,level+1));pending.push((a,middle,level+1));continue;}
            }
            if a!=cursor||z<=a{return Err("E_INVARIANT: incomplete joint path interval enumeration".into());}
            cursor=z;result=result.add(bound);b.reserve(768)?;
            intervals.push(json!({"parameter":[a,z],"state":bound.text()}));
        }
        if cursor!=1.{return Err("E_INVARIANT: joint interval enumeration did not reach the endpoint".into());}
        total=total.add(result);drop(pending);b.release(scratch);
        reports.push(json!({"joint":id,"state":result.text(),"intervals":intervals}));
    }
    Ok(Some(json!({"state":total.text(),"joints":reports,"scope":"all supplied native joint envelopes on the full retained coordinate path",
        "coverageComplete":true,"independentAuthorityBinding":"native scene playback joint enumeration"})))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn bounded_joint_rotation_detects_an_interior_overshoot_with_legal_endpoints(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<22);
        let program=json!({"maximumExpressionNodes":256,"maximumExpressionDepth":16,
            "continuous":{"maximumIntervals":1024,"maximumDepth":12,"minimumParameterWidth":0.001}});
        let inputs=json!({"collisionGeometry":{"jointEnvelopes":[{
            "id":"wrist","rawRotation":[0.,0.,{"op":"coordinate","index":0},1.],
            "scale":[1.,1.,1.],"translation":[0.,0.,0.],
            "authoredEnvelope":{"schema":"asterion.native-joint-envelope/1",
                "rotation":{"referenceQuaternion":[0.,0.,0.,1.],"minimumAbsoluteCosHalfAngle":0.9}}
        }]}});
        let path=Path{previous:&[0.],previous_velocity:&[4.],current:&[0.],current_velocity:&[-4.],dt:1.,cubic:true};
        let result=verify(&program,&inputs,&path,0.,&mut b,&c).unwrap().unwrap();
        assert_eq!(result["state"],"violating");
        assert_eq!(result["coverageComplete"],true);
        let resting=Path{previous:&[0.],previous_velocity:&[0.],current:&[0.],current_velocity:&[0.],dt:1.,cubic:true};
        let result=verify(&program,&inputs,&resting,0.,&mut b,&c).unwrap().unwrap();
        assert_eq!(result["state"],"proved");
    }
}

#[cfg(test)]
mod anatomical_envelope_tests{
    use super::*;
    #[test]
    fn relative_swing_and_twist_are_independently_admitted_and_quaternion_sign_invariant(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<23);
        let profile=json!({"referenceQuaternion":[0.,0.,0.,1.],"axisInReferenceFrame":[0.,0.,1.],
            "twistRadians":[-0.2,0.2],"minimumSwingCosHalfAngle":0.99});
        let mut observe=|q:[f64;4]|swing_twist(&profile,q.map(Range::exact),&mut b,&c).unwrap();
        assert_eq!(observe([0.02,0.,0.03,1.]).text(),"proved");
        assert_eq!(observe([-0.02,0.,-0.03,-1.]).text(),"proved");
        assert_eq!(observe([0.25,0.,0.,1.]).text(),"violating");
        assert_eq!(observe([0.,0.,0.25,1.]).text(),"violating");
    }
}
