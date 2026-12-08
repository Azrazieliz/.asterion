//! Independent angular enclosure of decoded conventional world-surface
//! normals against the continuous area-weighted native geometric normal.
use super::{Budget,Result};
use crate::owned_mechanics::interval::Range;
use std::sync::atomic::AtomicBool;

pub(super) type V=[Range;3];
const ZERO:Range=Range{low:0.,high:0.,defined:true};
const N:usize=10;

fn sub(a:V,z:V)->V{std::array::from_fn(|k|a[k].sub(z[k]))}
fn cross(a:V,z:V)->V{[a[1].mul(z[2]).sub(a[2].mul(z[1])),a[2].mul(z[0]).sub(a[0].mul(z[2])),a[0].mul(z[1]).sub(a[1].mul(z[0]))]}
fn dot(a:V,z:V)->Range{(0..3).fold(ZERO,|sum,k|sum.add(a[k].mul(z[k])))}
fn choose(n:usize,k:usize)->usize{(0..k).fold(1,|a,i|a*(n-i)/(i+1))}
fn coefficient(n:usize,i:usize,m:usize,j:usize)->Range{
    Range::exact((choose(n,i)*choose(m,j))as f64).div(Range::exact(choose(n+m,i+j)as f64))
}
fn indexed(states:&serde_json::Value,field:&str,axes:[usize;3])->Result<V>{
    let values=super::row(&states[field])?;let mut output=[ZERO;3];
    for (i,key) in axes.into_iter().enumerate(){
        output[i]=Range::exact(super::number(values.get(key).ok_or("E_SHAPE: actual native normal path coordinate")?)?);
    }
    Ok(output)
}
fn controls(start:&serde_json::Value,end:&serde_json::Value,axes:[usize;3],dt:f64,cubic:bool)->Result<[V;4]>{
    let first=indexed(start,"coordinates",axes)?;let last=indexed(end,"coordinates",axes)?;
    if !cubic{return Ok([first,last,[ZERO;3],[ZERO;3]]);}
    let left=indexed(start,"velocity",axes)?;let right=indexed(end,"velocity",axes)?;
    let dt=Range::exact(dt).div(Range::exact(3.));
    Ok([first,std::array::from_fn(|k|first[k].add(left[k].mul(dt))),
        std::array::from_fn(|k|last[k].sub(right[k].mul(dt))),last])
}
type Alignment=[Range;N];
type Difference=[V;N];

fn split_dot(mut curve:Alignment,degree:usize)->(Alignment,Alignment){
    let mut left=[ZERO;N];let mut right=[ZERO;N];left[0]=curve[0];right[degree]=curve[degree];
    for tier in 1..=degree{
        for i in 0..=degree-tier{curve[i]=curve[i].mul(Range::exact(0.5)).add(curve[i+1].mul(Range::exact(0.5)));}
        left[tier]=curve[0];right[degree-tier]=curve[degree-tier];
    }
    (left,right)
}
fn split_cross(mut curve:Difference,degree:usize)->(Difference,Difference){
    let mut left=[[ZERO;3];N];let mut right=[[ZERO;3];N];left[0]=curve[0];right[degree]=curve[degree];
    for tier in 1..=degree{
        for i in 0..=degree-tier{
            for axis in 0..3{curve[i][axis]=curve[i][axis].mul(Range::exact(0.5)).add(curve[i+1][axis].mul(Range::exact(0.5)));}
        }
        left[tier]=curve[0];right[degree-tier]=curve[degree-tier];
    }
    (left,right)
}
fn enclose(positive:Alignment,perpendicular:Difference,degree:usize,depth:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    b.charge(u64::try_from(degree+1)?.checked_mul(16).ok_or("E_LIMIT: decoded normal curve proof work")?,c)?;
    let mut lower=f64::INFINITY;let mut best=f64::NEG_INFINITY;let mut upper=0f64;
    for (alignment,cross) in positive[..=degree].iter().zip(&perpendicular[..=degree]){
        if !alignment.defined||cross.iter().any(|a|!a.defined){return Ok(None);}
        lower=lower.min(alignment.low);best=best.max(alignment.high);
        let one_norm=cross.iter().fold(ZERO,|sum,x|sum.add(Range::exact(x.low.abs().max(x.high.abs()))));
        if !one_norm.defined{return Ok(None);}
        upper=upper.max(one_norm.high);
    }
    if lower>0.{
        let ratio=Range::exact(upper).div(Range::exact(lower));
        return Ok(ratio.defined.then_some(ratio.high));
    }
    // A definite nonpositive endpoint already falsifies the full interval.
    // Otherwise an ambiguous control hull may merely be too conservative.
    if depth==0||best<=0.||positive[0].high<=0.||positive[degree].high<=0.{return Ok(None);}
    b.charge(u64::try_from(degree*degree*12)?,c)?;
    let(left,right)=split_dot(positive,degree);let(a,z)=split_cross(perpendicular,degree);
    let Some(left)=enclose(left,a,degree,depth-1,b,c)?else{return Ok(None);};
    let Some(right)=enclose(right,z,degree,depth-1,b,c)?else{return Ok(None);};
    Ok(Some(left.max(right)))
}
fn tangent(area:&[V],encoded:&[V],b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    let mut positive=[ZERO;N];let mut perpendicular=[[ZERO;3];N];
    let d=area.len()-1;let e=encoded.len()-1;
    for (i,&area) in area.iter().enumerate(){for (j,&normal) in encoded.iter().enumerate(){
        b.charge(42,c)?;let k=i+j;let weight=coefficient(d,i,e,j);
        positive[k]=positive[k].add(dot(area,normal).mul(weight));
        let difference=cross(area,normal);
        for axis in 0..3{perpendicular[k][axis]=perpendicular[k][axis].add(difference[axis].mul(weight));}
    }}
    enclose(positive,perpendicular,d+e,5,b,c)
}
pub(super) fn observe(part:&serde_json::Value,indices:&[[usize;3]],start:&serde_json::Value,end:&serde_json::Value,
    first:&[V],last:&[V],encoded_rates:Option<(&[V],&[V],Range)>,source_duration:f64,cubic:bool,b:&mut Budget,c:&AtomicBool)->Result<(Option<f64>,usize)>{
    let n=indices.len();let bytes=u64::try_from(n)?.checked_mul(2048).and_then(|v|v.checked_add(4096))
        .ok_or("E_LIMIT: decoded continuous normal bounds")?;
    b.reserve(bytes)?;
    let result=(||->Result<_>{
        let degree=if cubic{3}else{1};let area_degree=2*degree;
        let mut path=Vec::new();path.try_reserve_exact(n)?;
        for axes in indices{b.charge(48,c)?;path.push(controls(start,end,*axes,source_duration,cubic)?);}
        let mut area=vec![[[ZERO;3];7];n];
        for face in super::row(&part["triangles"])?{
            let face=super::row(face)?;
            if face.len()!=3{return Err("E_SHAPE: actual normal face topology".into());}
            let ids=[super::index(&face[0])?,super::index(&face[1])?,super::index(&face[2])?];
            if ids.iter().any(|i|*i>=n){return Err("E_SHAPE: actual continuous normal face topology".into());}
            for i in 0..=degree{for j in 0..=degree{
                b.charge(50,c)?;
                let a=sub(path[ids[1]][i],path[ids[0]][i]);let z=sub(path[ids[2]][j],path[ids[0]][j]);
                let candidate=cross(a,z);let weight=coefficient(degree,i,degree,j);
                for id in ids{for axis in 0..3{area[id][i+j][axis]=area[id][i+j][axis].add(candidate[axis].mul(weight));}}
            }}
        }
        let mut upper=0f64;let mut unknown=0usize;
        for i in 0..n{
            let shading=if cubic{
                let (left,right,scale)=encoded_rates.ok_or("E_EXPORT: actual decoded normal derivative controls are absent")?;
                if left.len()!=n||right.len()!=n{return Err("E_EXPORT: actual decoded normal derivative incidence".into());}
                let scale=scale.div(Range::exact(3.));
                [first[i],std::array::from_fn(|k|first[i][k].add(left[i][k].mul(scale))),
                    std::array::from_fn(|k|last[i][k].sub(right[i][k].mul(scale))),last[i]]
            }else{[first[i],last[i],[ZERO;3],[ZERO;3]]};
            match tangent(&area[i][..=area_degree],&shading[..=degree],b,c)?{
                Some(bound)=>upper=upper.max(bound),
                None=>unknown+=1,
            }
        }
        Ok(((unknown<n).then_some(upper),unknown))
    })();
    b.release(bytes);result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn coefficient_observer_encloses_the_continuous_angle_without_trusting_safe_endpoints(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let point=|v:[f64;3]|v.map(Range::exact);
        let shading=[point([0.,0.,1.]),point([0.,0.,1.])];
        let flat=[point([0.,0.,1.]),point([0.,0.,2.]),point([0.,0.,1.])];
        assert!(tangent(&flat,&shading,&mut b,&c).unwrap().unwrap()<1e-10);
        let actual=[point([0.,0.,1.]),point([0.,0.,-2.]),point([0.,0.,1.])];
        assert!(tangent(&actual,&shading,&mut b,&c).unwrap().is_none());
        let positive_with_loose_controls=[point([0.,0.,1.]),point([0.,0.,-0.1]),point([0.,0.,1.])];
        assert!(tangent(&positive_with_loose_controls,&shading,&mut b,&c).unwrap().unwrap()<1e-10);
    }
}
