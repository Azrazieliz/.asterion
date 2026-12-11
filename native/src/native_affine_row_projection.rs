//! Bounded row-space minimum-norm projection for ordinary pure native algebra.
//! The caller supplies coefficients and RHS in the same declared units. Its
//! rank/consistency statements are numerical under the signed tolerances, not
//! claims about a larger physical system or exact symbolic inconsistency.
use crate::{operative::Budget,Result};
use serde_json::{json,Value};

const MAX_ROWS:usize=8;
const MAX_AXES:usize=12;
struct Row{axis:Vec<f64>,combination:Vec<f64>,rhs:f64,ordinal:usize}
pub(super) struct Scope{rows:usize,axes:usize,pub(super) memory:u64,pub(super) work:u64}

pub(super) fn scope(rows:&Value,right:&Value,rank:f64,residual:f64)->Result<Scope>{
    if !rank.is_finite()||!(1e-14..=1e-3).contains(&rank)||!residual.is_finite()||!(0.0..=1.0).contains(&residual){
        return Err("E_TYPE: finite guarded row projection tolerances".into());
    }
    let table=rows.as_array().filter(|v|!v.is_empty()&&v.len()<=MAX_ROWS)
        .ok_or("E_LIMIT: bounded row projection relation count")?;
    let axes=table[0].as_array().filter(|v|!v.is_empty()&&v.len()<=MAX_AXES)
        .ok_or("E_LIMIT: bounded row projection axis count")?.len();
    if table.iter().any(|row|row.as_array().is_none_or(|v|v.len()!=axes))||
        right.as_array().is_none_or(|v|v.len()!=table.len()){
        return Err("E_TYPE: complete matched row projection axes and right-hand scope".into());
    }
    let r=u64::try_from(table.len())?;let n=u64::try_from(axes)?;
    let memory=r.checked_mul(n+r).and_then(|v|v.checked_mul(96)).and_then(|v|v.checked_add(32768))
        .ok_or("E_LIMIT: bounded row projection workspace")?;
    let work=r.checked_mul(r).and_then(|v|v.checked_mul(n+r)).and_then(|v|v.checked_mul(160))
        .and_then(|v|v.checked_add(1024)).ok_or("E_LIMIT: guarded row projection work")?;
    Ok(Scope{rows:table.len(),axes,memory,work})
}
fn finite(value:f64)->Result<f64>{
    if !value.is_finite(){return Err("E_NUMERIC: non-finite row projection operation".into());}Ok(value)
}
fn norm(values:&[f64])->Result<f64>{
    finite(values.iter().fold(0.0f64,|acc,value|acc.hypot(*value)))
}
fn dot(a:&[f64],z:&[f64])->Result<f64>{
    finite(a.iter().zip(z).fold(0.0f64,|acc,(a,z)|a.mul_add(*z,acc)))
}
fn remove(row:&mut Row,normalized:&Row)->Result<()> {
    for _ in 0..2{
        let scale=dot(&row.axis,&normalized.axis)?;
        for (x,q) in row.axis.iter_mut().zip(&normalized.axis){*x=finite((-scale).mul_add(*q,*x))?;}
        for (x,q) in row.combination.iter_mut().zip(&normalized.combination){*x=finite((-scale).mul_add(*q,*x))?;}
        row.rhs=finite((-scale).mul_add(normalized.rhs,row.rhs))?;
    }
    Ok(())
}
pub(super) fn project(rows:&Value,right:&Value,rank_tol:f64,residual_tol:f64,s:&Scope,b:&mut Budget<'_>)->Result<Value>{
    b.check()?;
    let mut work=Vec::with_capacity(s.rows);
    let mut extent=0.0f64;
    let mut max_rhs=0.0f64;
    for i in 0..s.rows{
        b.check()?;
        let axis=(0..s.axes).map(|j|super::numeric(&rows[i][j])).collect::<Result<Vec<_>>>()?;
        let rhs=super::numeric(&right[i])?;
        extent=extent.max(norm(&axis)?);max_rhs=max_rhs.max(rhs.abs());
        let mut combination=vec![0.0;s.rows];combination[i]=1.0;
        work.push(Row{axis,combination,rhs,ordinal:i});
    }
    let cutoff=finite(extent*rank_tol)?;
    let bound=finite(residual_tol.max(max_rhs*rank_tol))?;
    let mut rank=0usize;
    while rank<s.rows{
        b.check()?;
        let mut pivot=rank;let mut magnitude=0.0;
        for i in rank..s.rows{
            let value=norm(&work[i].axis)?;
            if value>magnitude||(value==magnitude&&work[i].ordinal<work[pivot].ordinal){
                (pivot,magnitude)=(i,value);
            }
        }
        if magnitude<=cutoff||magnitude==0.0{break;}
        work.swap(rank,pivot);
        let (ready,remaining)=work.split_at_mut(rank+1);
        let q=&mut ready[rank];
        for v in q.axis.iter_mut().chain(q.combination.iter_mut()){*v=finite(*v/magnitude)?;}
        q.rhs=finite(q.rhs/magnitude)?;
        for residual in remaining{b.check()?;remove(residual,q)?;}
        rank+=1;
    }
    for row in &work[rank..]{
        b.check()?;
        let axes=norm(&row.axis)?;
        if row.rhs.abs()>bound{
            return Ok(json!({"state":"unresolved-inconsistent-at-guarded-rank","rank":rank,
                "solution":null,"multipliers":null,"witness":{"sourceRow":row.ordinal,
                    "rowCombination":row.combination,"combinedResidualRowNorm":axes,"combinedRightHand":row.rhs,
                    "rankTolerance":rank_tol,"absoluteResidualTolerance":bound,"numericalOnly":true}}));
        }
    }
    let mut solution=vec![0.0;s.axes];
    let mut dual=vec![0.0;s.rows];
    for q in &work[..rank]{
        b.check()?;
        for (x,v) in solution.iter_mut().zip(&q.axis){*x=finite(q.rhs.mul_add(*v,*x))?;}
        for (x,v) in dual.iter_mut().zip(&q.combination){*x=finite(q.rhs.mul_add(*v,*x))?;}
    }
    // Reopen the original coefficient rows instead of validating against
    // reduced equations, which could conceal an unstable rank decision.
    let mut maximum_residual=0.0f64;
    for i in 0..s.rows{
        b.check()?;
        let mut error=-super::numeric(&right[i])?;
        for (j,&x) in solution.iter().enumerate(){error=super::numeric(&rows[i][j])?.mul_add(x,error);}
        maximum_residual=maximum_residual.max(finite(error)?.abs());
    }
    if maximum_residual>bound{
        return Ok(json!({"state":"unresolved-original-equation-residual","rank":rank,
            "solution":null,"multipliers":null,"witness":{"maximumResidual":maximum_residual,
                "absoluteResidualTolerance":bound,"numericalOnly":true}}));
    }
    Ok(json!({"state":"solved","rank":rank,"redundant":rank<s.rows,
        "solution":solution,"multipliers":dual,"maximumResidual":maximum_residual,
        "absoluteResidualTolerance":bound,"rankTolerance":rank_tol}))
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn exact_redundant_rows_reopen_and_conflicting_rows_are_not_fitted(){
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(crate::operative::Limits{work:10_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let rows=json!([[1.0,-1.0],[2.0,-2.0]]);
        let mut rhs=json!([0.01,0.02]);
        let s=scope(&rows,&rhs,1e-10,1e-12).unwrap();
        let same=project(&rows,&rhs,1e-10,1e-12,&s,&mut budget).unwrap();
        assert_eq!(same["state"],"solved");
        assert_eq!(same["rank"],1);
        assert!(same["maximumResidual"].as_f64().unwrap()<=1e-12);
        rhs[1]=json!(0.021);
        let conflict=project(&rows,&rhs,1e-10,1e-12,&s,&mut budget).unwrap();
        assert_eq!(conflict["state"],"unresolved-inconsistent-at-guarded-rank");
        assert_eq!(conflict["solution"],Value::Null);
        assert!(conflict["witness"]["combinedRightHand"].as_f64().unwrap().abs()>1e-5);
    }
}
