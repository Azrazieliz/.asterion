//! Fit a proper rigid motion from signed registered Character patch anchors.
//! Held-out originals never contribute to the rotation normal matrix.
use super::{count,norm,positive,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeMap,sync::atomic::AtomicBool};
type Point=[f64;3];

#[derive(Clone,Copy)]
struct Transform{rotation:[Point;3],translation:Point,angle:f64,eigen_gap:f64}
impl Transform{
    fn apply(self,p:Point)->Point{
        std::array::from_fn(|i|(0..3).map(|j|self.rotation[i][j]*p[j]).sum::<f64>()+self.translation[i])
    }
}

fn fit(source:&[Point],target:&[Point],anchors:&[usize],maximum:usize,epsilon:f64,separation:f64,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<Transform>>{
    if anchors.len()<3{return Ok(None);}
    let mut origin=[0.;3];let mut destination=[0.;3];
    let n=anchors.len()as f64;
    for &i in anchors{
        b.charge(24,c)?;
        for k in 0..3{origin[k]+=source[i][k]/n;destination[k]+=target[i][k]/n;}
    }
    let mut cov=[[0f64;3];3];
    for &i in anchors{
        b.charge(96,c)?;
        for a in 0..3{for z in 0..3{cov[a][z]+=(source[i][a]-origin[a])*(target[i][z]-destination[z])/n;}}
    }
    let scale=cov.iter().flatten().map(|v|v.abs()).fold(0.,f64::max);
    if !scale.is_finite()||scale==0.{return Ok(None);}
    for row in &mut cov{for value in row{*value/=scale;}}
    let [[xx,xy,xz],[yx,yy,yz],[zx,zy,zz]]=cov;
    let mut matrix=[
        [xx+yy+zz,yz-zy,zx-xz,xy-yx],
        [yz-zy,xx-yy-zz,xy+yx,zx+xz],
        [zx-xz,xy+yx,-xx+yy-zz,yz+zy],
        [xy-yx,zx+xz,yz+zy,-xx-yy+zz],
    ];
    let mut vectors=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    let mut closed=false;
    for iteration in 0..=maximum{
        b.charge(192,c)?;
        let(mut p,mut q)=(0,1);
        for i in 0..4{for j in i+1..4{
            if matrix[i][j].abs()>matrix[p][q].abs(){(p,q)=(i,j);}
        }}
        let off=matrix[p][q];
        if off.abs()<=epsilon{closed=true;break;}
        if iteration==maximum{break;}
        let difference=(matrix[q][q]-matrix[p][p])*0.5;
        let t=if difference==0.{off.signum()}else{off/(difference+difference.signum()*difference.hypot(off))};
        let cosine=1./(1.+t*t).sqrt();let sine=t*cosine;
        let a=matrix[p][p];let z=matrix[q][q];
        matrix[p][p]=a-t*off;matrix[q][q]=z+t*off;matrix[p][q]=0.;matrix[q][p]=0.;
        for i in 0..4{
            if i!=p&&i!=q{
                let (u,v)=(matrix[i][p],matrix[i][q]);
                let lp=cosine*u-sine*v;let lq=sine*u+cosine*v;
                matrix[i][p]=lp;matrix[p][i]=lp;matrix[i][q]=lq;matrix[q][i]=lq;
            }
            let (u,v)=(vectors[i][p],vectors[i][q]);
            vectors[i][p]=cosine*u-sine*v;vectors[i][q]=sine*u+cosine*v;
        }
    }
    if !closed{return Ok(None);}
    let mut order=[0,1,2,3];
    order.sort_by(|&i,&j|matrix[j][j].total_cmp(&matrix[i][i]));
    let gap=matrix[order[0]][order[0]]-matrix[order[1]][order[1]];
    // An ambiguous optimal orientation cannot silently rotate the patch.
    if !gap.is_finite()||gap<=separation+8.*epsilon{return Ok(None);}
    let eigen=vectors.map(|row|row[order[0]]);
    let length=eigen.into_iter().fold(0f64,|length,value|length.hypot(value));
    if !length.is_finite()||length<=0.{return Ok(None);}
    let [w,x,y,z]=eigen.map(|value|value/length);
    let rotation=[
        [1.-2.*(y*y+z*z),2.*(x*y-z*w),2.*(x*z+y*w)],
        [2.*(x*y+z*w),1.-2.*(x*x+z*z),2.*(y*z-x*w)],
        [2.*(x*z-y*w),2.*(y*z+x*w),1.-2.*(x*x+y*y)],
    ];
    let translation=std::array::from_fn(|i|destination[i]-(0..3).map(|j|rotation[i][j]*origin[j]).sum::<f64>());
    let angle=2.*libm::atan2(x.hypot(y).hypot(z),w.abs());
    if translation.iter().any(|v|!v.is_finite())||!angle.is_finite(){return Ok(None);}
    Ok(Some(Transform{rotation,translation,angle,eigen_gap:gap}))
}

pub(super) fn align(policy:&Value,reference:&mut [Point],target:&[Point],outer:&[bool],checks:&BTreeMap<usize,(Point,&str)>,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    if policy["schema"]!="asterion.character-proper-rigid-differential-registration/1"{
        return Err("E_SCOPE: separately signed proper rigid differential registration".into());
    }
    let maximum=count(policy,"maximumJacobiRotations")?;
    let epsilon=positive(policy,"normalizedEigenTolerance")?;
    let separation=positive(policy,"minimumNormalizedEigenGap")?;
    let maximum_angle=positive(policy,"maximumRotationRadians")?;
    let maximum_translation=positive(policy,"maximumTranslationMetres")?;
    let fit_limit=positive(policy,"maximumFitErrorMetres")?;
    let check_limit=positive(policy,"maximumHeldoutErrorMetres")?;
    if maximum_angle>std::f64::consts::PI||epsilon>=1.||reference.len()!=target.len()||target.len()!=outer.len(){
        return Err("E_SCOPE: bounded original metric Character registration".into());
    }
    if checks.len()<count(policy,"minimumIndependentAlignmentChecks")?{return Ok(None);}
    b.reserve(u64::try_from(reference.len())?.checked_mul(8).and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: original metric registration")?)?;
    let anchors=outer.iter().enumerate().filter_map(|(i,&is_outer)|is_outer.then_some(i)).collect::<Vec<_>>();
    let Some(model)=fit(reference,target,&anchors,maximum,epsilon,separation,b,c)?else{return Ok(None);};
    if model.angle>maximum_angle||norm(model.translation)>maximum_translation{return Ok(None);}
    let error=|source:Point,observed:Point,b:&mut Budget|->Result<Option<f64>>{
        use crate::owned_mechanics::interval::{Range,sqrt_range};
        let r=Range::exact;let mut sum=r(0.);
        for i in 0..3{
            b.charge(64,c)?;
            let mut predicted=r(model.translation[i]);
            for (a,&x) in source.iter().enumerate(){predicted=predicted.add(r(model.rotation[i][a]).mul(r(x)));}
            sum=sum.add(predicted.sub(r(observed[i])).square());
        }
        let length=sqrt_range(sum,b,c)?;
        Ok(length.defined.then_some(length.high))
    };
    let mut fit_error=0f64;let mut heldout_error=0f64;
    for &i in &anchors{
        let Some(e)=error(reference[i],target[i],b)?else{return Ok(None);};
        if e>fit_limit{return Ok(None);}
        fit_error=fit_error.max(e);
    }
    for (&i,(observed,_)) in checks{
        let Some(e)=error(reference[i],*observed,b)?else{return Ok(None);};
        if e>check_limit{return Ok(None);}
        heldout_error=heldout_error.max(e);
    }
    for point in reference{
        b.charge(64,c)?;
        *point=model.apply(*point);
        if point.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: proper rigid reference transport".into());}
    }
    Ok(Some(json!({"rotation":model.rotation,"translationMetres":model.translation,"rotationRadians":model.angle,
        "normalizedFitEigenGap":model.eigen_gap,"fitMaximumErrorMetres":fit_error,"heldoutMaximumErrorMetres":heldout_error,
        "fitBoundaryAnchors":anchors.len(),"independentAlignmentChecks":checks.len(),"heldoutUsedForFitting":false})))
}

#[cfg(test)]
mod future_fixtures{
    use super::*;
    #[test]
    fn original_metric_rotation_transports_reference_without_fitting_the_independent_check(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<26);
        let mut input=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.],[0.25,0.25,0.25]];
        let original=input;
        let expected=input.map(|[x,y,z]|[2.-y,1.+x,3.+z]);
        let policy=json!({"schema":"asterion.character-proper-rigid-differential-registration/1",
            "maximumJacobiRotations":96,"normalizedEigenTolerance":1e-12,"minimumNormalizedEigenGap":0.001,
            "maximumRotationRadians":2.,"maximumTranslationMetres":4.,"maximumFitErrorMetres":1e-8,
            "maximumHeldoutErrorMetres":1e-8,"minimumIndependentAlignmentChecks":1});
        let observed=align(&policy,&mut input,&expected,&[true,true,true,true,false],
            &BTreeMap::from([(4,(expected[4],"independent-capture"))]),&mut b,&c).unwrap().unwrap();
        assert_eq!(observed["heldoutUsedForFitting"],false);
        assert!(norm(std::array::from_fn(|i|input[4][i]-expected[4][i]))<1e-8);
        input=original;
        let gap=[expected[4][0]+0.1,expected[4][1],expected[4][2]];
        assert!(align(&policy,&mut input,&expected,&[true,true,true,true,false],
            &BTreeMap::from([(4,(gap,"independent-capture"))]),&mut b,&c).unwrap().is_none());
        assert_eq!(input,original);
    }
}
