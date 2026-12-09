//! Independent kinetic change at the same original impact position and clock.
//! Does not use the actor's momentum solve, Cholesky buffer or projection multipliers.
use super::{bytes,exact,interval,optional,real,Budget,Result,Value};
use interval::Range;
use std::sync::atomic::AtomicBool;

fn change(a:f64,z:f64)->Range{if a==z{exact(0.)}else{exact(z).sub(exact(a))}}
fn average(a:f64,z:f64)->Range{if a==z{exact(a)}else{exact(z).add(exact(a)).mul(exact(0.5))}}
fn kinetic_direct(rows:&[Value],phase:&interval::State<'_>,pre:&[f64],post:&[f64],program:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<Range>{
    let n=pre.len();
    let mut kinetic=exact(0.);
    for (i,row) in rows.iter().enumerate(){
        let entries=row.as_array().filter(|v|v.len()==n).ok_or("E_BINDING: original direct impact mass row")?;
        let delta=change(pre[i],post[i]);
        if delta.low==0.&&delta.high==0.{continue;}
        let mut momentum=exact(0.);
        for (j,value) in entries.iter().enumerate(){
            b.charge(32,c)?;
            let speed=average(pre[j],post[j]);
            if speed.low==0.&&speed.high==0.{continue;}
            let entry=interval::evaluate(value,phase,program,b,c)?;
            momentum=momentum.add(entry.mul(speed));
        }
        kinetic=kinetic.add(delta.mul(momentum));
    }
    Ok(kinetic)
}

fn kinetic_inverse(rows:&[Value],pre:&[f64],post:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Range>{
    let n=pre.len();let count=n.checked_mul(n).ok_or("E_LIMIT: independent dense inverse impact metric")?;
    b.reserve(bytes(count.checked_add(n).ok_or("E_LIMIT: directed impact metric and RHS")?,std::mem::size_of::<Range>())?)?;
    let mut metric=Vec::<Range>::new();metric.try_reserve_exact(count)?;
    for (row,source) in rows.iter().enumerate(){
        let entries=source.as_array().filter(|v|v.len()==n).ok_or("E_BINDING: actual dense inverse impact metric row")?;
        for (col,entry) in entries.iter().enumerate(){
            b.charge(16,c)?;
            let value=real(entry)?;
            if row>col&&metric[col*n+row].low!=value{
                return Err("E_BINDING: actual dense inverse impact metric must be symmetric".into());
            }
            metric.push(exact(value));
        }
    }
    let mut rhs=Vec::new();rhs.try_reserve_exact(n)?;
    rhs.extend(pre.iter().zip(post).map(|(&a,&z)|average(a,z)));
    // Every admitted pivot encloses the original Schur complement.
    // Refuse a near-singular interval; do not ask the producer's solve.
    for k in 0..n{
        b.charge(32,c)?;
        let pivot=metric[k*n+k];
        if !pivot.defined||pivot.low<=0.{return Err("E_UNIDENTIFIED: independent dense impact kinetic pivot is not positive".into());}
        for i in k+1..n{
            let factor=metric[i*n+k].div(pivot);
            for j in k+1..n{
                b.charge(32,c)?;
                metric[i*n+j]=metric[i*n+j].sub(factor.mul(metric[k*n+j]));
            }
            rhs[i]=rhs[i].sub(factor.mul(rhs[k]));
        }
    }
    for i in (0..n).rev(){
        let mut v=rhs[i];
        for j in i+1..n{b.charge(32,c)?;v=v.sub(metric[i*n+j].mul(rhs[j]));}
        rhs[i]=v.div(metric[i*n+i]);
    }
    let mut kinetic=exact(0.);
    for (i,momentum) in rhs.into_iter().enumerate(){
        b.charge(24,c)?;kinetic=kinetic.add(change(pre[i],post[i]).mul(momentum));
    }
    Ok(kinetic)
}

pub(super) fn observe(inputs:&Value,phase:&interval::State<'_>,pre:&[f64],post:&[f64],program:&Value,
    b:&mut Budget,c:&AtomicBool)->Result<(Range,&'static str)>{
    let n=pre.len();
    if n==0||n!=post.len(){return Err("E_BINDING: actual Cartesian impact energy phase extent".into());}
    if let Some(mass)=optional(inputs,"massMatrix"){
        let rows=mass["entries"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: actual direct impact mass entries")?;
        return Ok((kinetic_direct(rows,phase,pre,post,program,b,c)?,"direct-original-mass-at-exact-source-phase"));
    }
    let inverse=&inputs["inverseMass"];
    if let Some(rows)=inverse["matrix"].as_array().filter(|v|v.len()==n){
        return Ok((kinetic_inverse(rows,pre,post,b,c)?,"directed-independent-inverse-metric-elimination"));
    }
    let rows=inverse["diagonal"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: actual original Cartesian impact diagonal")?;
    let mut kinetic=exact(0.);
    for (i,row) in rows.iter().enumerate(){
        b.charge(64,c)?;
        let inverse=real(row)?;
        if inverse<0.{return Err("E_EVIDENCE: actual diagonal impact work coefficient".into());}
        if inverse==0.{continue;}
        kinetic=kinetic.add(change(pre[i],post[i]).mul(average(pre[i],post[i])).div(exact(inverse)));
    }
    Ok((kinetic,"fixed-diagonal-Cartesian-free-coordinates"))
}

#[cfg(test)]
mod future_fixtures{
    use super::*;
    use serde_json::json;
    #[test]
    fn directed_dense_impact_work_observes_exact_original_cross_coordinate_coupling(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<19,1<<25);
        let pre=[-1.,0.5];let post=[2.,1.];
        let empty=|_:usize|->Result<Range>{Err("coordinate not enrolled".into())};
        let phase=interval::State{coordinate:&empty,velocity:&empty,time:Some(exact(0.))};
        let program=json!({"maximumExpressionDepth":16,"maximumExpressionNodes":32});
        for (source,expected) in [(json!({"inverseMass":{"matrix":[[0.5,0.125],[0.125,0.5]]}}),8./3.),
            (json!({"massMatrix":{"entries":[[2.,0.5],[0.5,3.]]}}),5.375)]{
            let (bounds,_)=observe(&source,&phase,&pre,&post,&program,&mut b,&c).unwrap();
            assert!(bounds.defined&&bounds.low<=expected&&bounds.high>=expected);
            assert!(bounds.high-bounds.low<1e-10);
        }
    }
}
