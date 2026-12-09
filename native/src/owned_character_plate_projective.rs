//! Independent measured registration of an explicitly planar Character
//! feature. No transform is extrapolated to unknown hidden geometry.
use super::{positive,Landmark,Point};
use crate::{owned_inference::Budget,owned_mechanics::interval::{atan2_range,sqrt_range,Range},Result};
use serde_json::{json,Value};
use std::{f64::consts::PI,sync::atomic::AtomicBool};

#[derive(Clone,Copy)]
pub(super) struct Projective{
    origin:Point,
    target:Point,
    input_scale:f64,
    output_scale:f64,
    terms:[f64;8],
}
impl Projective{
    fn normalized(&self,p:[Range;2])->[Range;2]{
        std::array::from_fn(|k|p[k].sub(Range::exact(self.origin[k])).div(Range::exact(self.input_scale)))
    }
    fn numerator(&self,x:Range,y:Range)->([Range;2],Range){
        let [a,b,c,d,e,f,g,h]=self.terms.map(Range::exact);
        ([a.mul(x).add(b.mul(y)).add(c),d.mul(x).add(e.mul(y)).add(f)],Range::exact(1.).add(g.mul(x)).add(h.mul(y)))
    }
    pub(super) fn projected(&self,p:Point)->Option<[Range;2]>{
        let [x,y]=self.normalized(p.map(Range::exact));
        let (numerator,d)=self.numerator(x,y);
        if !d.defined||d.low<=0.{return None;}
        let result=std::array::from_fn(|k|numerator[k].div(d).mul(Range::exact(self.output_scale)).add(Range::exact(self.target[k])));
        result.iter().all(|v|v.defined).then_some(result)
    }
    pub(super) fn payload(&self)->Value{
        json!({"prototypeNormalizationOrigin":self.origin,"targetNormalizationOrigin":self.target,
            "prototypeScalar":self.input_scale,"targetScalar":self.output_scale,
            "rowMajorNormalizedHomography":[&self.terms[..3],&self.terms[3..6],&[self.terms[6],self.terms[7],1.]],
            "scope":"positive-denominator plane registration; no three-dimensional depth inference"})
    }
    fn derivative(&self,domain:[Range;2])->Option<([[Range;2];2],Range)>{
        let [x,y]=self.normalized(domain);
        let (uv,w)=self.numerator(x,y);
        if !w.defined||w.low<=0.{return None;}
        let scale=Range::exact(self.output_scale).div(Range::exact(self.input_scale));
        let j=std::array::from_fn(|k|std::array::from_fn(|a|Range::exact(self.terms[k*3+a]).mul(w)
            .sub(uv[k].mul(Range::exact(self.terms[6+a]))).div(w.square()).mul(scale)));
        j.iter().flatten().all(|v|v.defined).then_some((j,w))
    }
}

pub(super) struct Proof{pub minimum_scale:f64,pub maximum_scale:f64,pub area_scale:f64,pub rotation:f64}

pub(super) fn fit(samples:&[Landmark],origin:Point,target:Point,input_scale:f64,output_scale:f64,policy:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Option<Projective>>{
    if samples.len()<4||!input_scale.is_finite()||!output_scale.is_finite()||input_scale<=0.||output_scale<=0.{return Ok(None);}
    b.reserve(4096)?;
    let mut matrix=[[0f64;9];8];
    for sample in samples{
        let [x,y]=std::array::from_fn(|i|(sample.prototype[i]-origin[i])/input_scale);
        let [u,v]=std::array::from_fn(|i|(sample.target[i]-target[i])/output_scale);
        let weight=1./sample.error.max(1e-6).powi(2);
        for row in [[x,y,1.,0.,0.,0.,-u*x,-u*y,u],[0.,0.,0.,x,y,1.,-v*x,-v*y,v]]{
            b.charge(192,c)?;
            for i in 0..8{for j in 0..9{matrix[i][j]+=weight*row[i]*row[j];}}
        }
    }
    let maximum=matrix.iter().flatten().copied().map(f64::abs).fold(0.,f64::max);
    let floor=positive(&policy["minimumProjectivePivotRatio"])?;
    if floor>=1.||maximum<=0.||!maximum.is_finite(){return Ok(None);}
    for row in &mut matrix{for entry in row{*entry/=maximum;}}
    for column in 0..8{
        b.charge(256,c)?;
        let pivot=(column..8).max_by(|a,z|matrix[*a][column].abs().total_cmp(&matrix[*z][column].abs()))
            .ok_or("E_INVARIANT: actual projective registration pivot")?;
        matrix.swap(column,pivot);
        let divisor=matrix[column][column];
        if !divisor.is_finite()||divisor.abs()<floor{return Ok(None);}
        for entry in &mut matrix[column][column..]{*entry/=divisor;}
        let normalized=matrix[column];
        for (i,row) in matrix.iter_mut().enumerate(){
            if i==column{continue;}
            let factor=row[column];
            for k in column..9{row[k]-=factor*normalized[k];}
        }
    }
    let terms=matrix.map(|row|row[8]);
    Ok(terms.iter().all(|v|v.is_finite()).then_some(Projective{origin,target,input_scale,output_scale,terms}))
}

pub(super) fn prove(model:Projective,points:&[Point],policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Proof>>{
    let ratio_limit=positive(&policy["maximumPrincipalStretchRatio"])?;
    let minimum=positive(&policy["minimumScale"])?;
    let maximum=positive(&policy["maximumScale"])?;
    let angle=positive(&policy["maximumRotationRadians"])?;
    let denominator_floor=positive(&policy["minimumProjectiveDenominator"])?;
    if ratio_limit<1.||angle>PI||denominator_floor>1.{return Ok(None);}
    let domain=std::array::from_fn(|k|Range::interval(points.iter().map(|v|v[k]).fold(f64::INFINITY,f64::min),
        points.iter().map(|v|v[k]).fold(f64::NEG_INFINITY,f64::max)));
    let Some(([[a,z],[q,d]],w))=model.derivative(domain)else{return Ok(None);};
    let determinant=a.mul(d).sub(z.mul(q));
    let upper=sqrt_range(a.add(d).square().add(q.sub(z).square()),b,c)?
        .add(sqrt_range(a.sub(d).square().add(q.add(z).square()),b,c)?).mul(Range::exact(0.5));
    let lower=determinant.div(upper);
    let relative=upper.div(lower);
    let rotation=atan2_range(q.sub(z),a.add(d),b,c)?;
    if w.low<denominator_floor||!determinant.defined||determinant.low<=0.||!lower.defined||!upper.defined||
        lower.low<minimum||upper.high>maximum||!relative.defined||relative.high>ratio_limit||
        !rotation.defined||rotation.low< -angle||rotation.high>angle{return Ok(None);}
    let exact=model.derivative(model.origin.map(Range::exact));
    let Some(([[a,z],[q,d]],_))=exact else{return Ok(None);};
    let area=sqrt_range(a.mul(d).sub(z.mul(q)),b,c)?;
    let local=atan2_range(q.sub(z),a.add(d),b,c)?;
    if !area.defined||!local.defined{return Ok(None);}
    Ok(Some(Proof{minimum_scale:lower.low,maximum_scale:upper.high,area_scale:(area.low+area.high)*0.5,
        rotation:(local.low+local.high)*0.5}))
}

#[cfg(test)]
mod future_projective_originals{
    use super::*;

    #[test]
    fn known_perspective_matches_independent_landmarks_but_reflected_plate_does_not()->Result<()>{
        let c=AtomicBool::new(false);let mut budget=Budget::new(1<<23,1<<27);
        let project=|[x,y]:Point|[20.+(1.2*x+0.1*y)/(1.+0.001*x),15.+(0.07*x+y)/(1.+0.001*x)];
        let fitting=[[8.,8.],[40.,8.],[8.,40.],[40.,40.],[24.,25.]].map(|prototype|
            Landmark{prototype,target:project(prototype),error:0.01});
        let heldout=[[12.,14.],[30.,11.],[34.,34.],[13.,33.]];
        let policy=json!({"minimumProjectivePivotRatio":1e-11,"minimumProjectiveDenominator":0.5,
            "minimumScale":0.4,"maximumScale":3.,"maximumPrincipalStretchRatio":4.,"maximumRotationRadians":0.4});
        let model=fit(&fitting,[24.,24.],[48.,40.],48.,64.,&policy,&mut budget,&c)?.unwrap();
        assert!(prove(model,&heldout,&policy,&mut budget,&c)?.is_some());
        for point in heldout{
            let observed=model.projected(point).unwrap();
            let expected=project(point);
            for axis in 0..2{assert!((0.5*(observed[axis].low+observed[axis].high)-expected[axis]).abs()<1e-8);}
        }
        let reflected=fitting.map(|mut row|{row.target[0]=100.-row.target[0];row});
        let reflected=fit(&reflected,[24.,24.],[52.,40.],48.,64.,&policy,&mut budget,&c)?.unwrap();
        assert!(prove(reflected,&heldout,&policy,&mut budget,&c)?.is_none());
        Ok(())
    }
}
