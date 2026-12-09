//! Independently bounded 3/4-influence shape from real registered native
//! poses. Held-out data cannot influence normal equations or weight choices.
use super::*;
use crate::owned_mechanics::interval::Range;

fn world(matrix:&Matrix,p:Point)->[Range;3]{
    std::array::from_fn(|axis|(0..3).fold(Range::exact(matrix[axis][3]),|sum,k|
        sum.add(Range::exact(matrix[axis][k]).mul(Range::exact(p[k])))))
}
fn verified_sqrt_upper(value:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    if !value.is_finite()||value<0.{return Ok(None);}
    let mut candidate=libm::sqrt(value);
    for _ in 0..8{
        b.charge(16,c)?;
        let exact=Range::exact(candidate).square();
        if exact.defined&&exact.low>=value{return Ok(Some(candidate));}
        candidate=outward(candidate,true);
    }
    Ok(None)
}
fn center(x:Range)->f64{0.5*x.low+0.5*x.high}
fn upper_abs(x:Range)->f64{x.low.abs().max(x.high.abs())}

fn nominal_inverse(mut left:[[f64;3];3],n:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<[[f64;3];3]>>{
    let mut right=[[0.;3];3];
    for i in 0..n{right[i][i]=1.;}
    for k in 0..n{
        b.charge(256,c)?;
        let pivot=(k..n).max_by(|&a,&z|left[a][k].abs().total_cmp(&left[z][k].abs())).unwrap_or(k);
        left.swap(k,pivot);right.swap(k,pivot);
        let value=left[k][k];
        if !value.is_finite()||value==0.{return Ok(None);}
        for j in 0..n{left[k][j]/=value;right[k][j]/=value;}
        let la=left[k];let ra=right[k];
        for i in 0..n{
            if i==k{continue;}
            let scale=left[i][k];
            for j in 0..n{left[i][j]-=scale*la[j];right[i][j]-=scale*ra[j];}
        }
    }
    Ok(right.iter().flatten().all(|v|v.is_finite()).then_some(right))
}
fn data(sample:&Observation,actual:&[[Range;3];4],n:usize,axis:usize)->([Range;3],Range){
    let one=actual[0][axis];
    let mut a=[Range::exact(0.);3];
    for i in 1..=n{a[i-1]=actual[i][axis].sub(one);}
    let z=Range::exact(sample.point[axis]).add(Range::interval(-sample.error,sample.error)).sub(one);
    (a,z)
}

pub(super) fn fit(p:Point,id:usize,palette:&[usize],poses:&[Pose<'_>],s:&Settings,b:&mut Budget,c:&AtomicBool)->Result<Option<Acquired>>{
    let n=palette.len()-1;
    let mut gram=[[Range::exact(0.);3];3];let mut rhs=[Range::exact(0.);3];
    // Work only on the enrolled true fit poses. Their metrology uncertainty
    // bounds every data row in the linear coordinate law after eliminating
    // the first weight with the exact unity constraint.
    for pose in poses.iter().filter(|v|!v.heldout){
        let Some(sample)=pose.samples.get(id).and_then(Option::as_ref)else{return Ok(None);};
        b.charge(1024,c)?;
        let actual=std::array::from_fn(|i|if i<palette.len(){world(&pose.bank[palette[i]],p)}else{[Range::exact(0.);3]});
        for axis in 0..3{
            b.charge(384,c)?;
            let (a,z)=data(sample,&actual,n,axis);
            for i in 0..n{
                rhs[i]=rhs[i].add(a[i].mul(z));
                for j in 0..n{
                    gram[i][j]=gram[i][j].add(if i==j{a[i].square()}else{a[i].mul(a[j])});
                }
            }
        }
    }
    if gram.iter().flatten().chain(&rhs).any(|x|!x.defined){return Ok(None);}
    let Some(preconditioner)=nominal_inverse(gram.map(|row|row.map(center)),n,b,c)?else{return Ok(None);};
    let mut nominal=[0f64;3];
    for i in 0..n{
        nominal[i]=(0..n).map(|j|preconditioner[i][j]*center(rhs[j])).sum::<f64>();
        if !nominal[i].is_finite(){return Ok(None);}
        nominal[i]=nominal[i].max(0.);
    }
    let denominator=nominal.iter().take(n).copied().sum::<f64>().max(1.);
    if !denominator.is_finite(){return Ok(None);}
    for value in nominal.iter_mut().take(n){*value/=denominator;}

    let mut contraction=0f64;let mut inv_bound=0f64;
    for i in 0..n{
        b.charge(256,c)?;
        let mut row=Range::exact(0.);let mut inv=Range::exact(0.);
        for k in 0..n{
            inv=inv.add(Range::exact(preconditioner[i][k].abs()));
            let product=(0..n).fold(Range::exact(0.),|v,j|v.add(Range::exact(preconditioner[i][j]).mul(gram[j][k])));
            let mismatch=Range::exact(f64::from(u8::from(i==k))).sub(product);
            if !mismatch.defined{return Ok(None);}
            row=row.add(Range::exact(upper_abs(mismatch)));
        }
        if !row.defined||!inv.defined{return Ok(None);}
        contraction=contraction.max(row.high);
        inv_bound=inv_bound.max(inv.high);
    }
    if contraction>=1.||inv_bound<=0.{return Ok(None);}
    let stability=Range::exact(1.).sub(Range::exact(contraction));
    // Since G is symmetric, its inverse infinity norm bounds the inverse
    // spectral norm. A low-excitation fit may not claim precise support
    // merely by hiding uncertainty through its numerical preconditioner.
    let excitation=stability.div(Range::exact(inv_bound));
    if !excitation.defined||excitation.low<Range::exact(s.excitation).square().high{return Ok(None);}

    let mut residual=[Range::exact(0.);3];
    for i in 0..n{
        residual[i]=rhs[i].sub((0..n).fold(Range::exact(0.),|v,j|v.add(gram[i][j].mul(Range::exact(nominal[j])))));
    }
    let mut bound=0f64;
    for row in preconditioner.iter().take(n){
        b.charge(112,c)?;
        let delta=(0..n).fold(Range::exact(0.),|v,j|v.add(Range::exact(row[j]).mul(residual[j])));
        if !delta.defined{return Ok(None);}
        bound=bound.max(upper_abs(delta));
    }
    let enclosure=Range::exact(bound).div(stability);
    if !enclosure.defined{return Ok(None);}
    let radius=enclosure.high;
    let mut weights=[0f64;4];let mut intervals=[[0f64;2];4];
    let mut sum=Range::exact(0.);
    for i in 0..n{
        weights[i+1]=nominal[i];
        let fitted=Range::exact(nominal[i]).add(Range::interval(-radius,radius));
        if !fitted.defined{return Ok(None);}
        intervals[i+1]=[fitted.low.max(0.),fitted.high.min(1.)];
        sum=sum.add(fitted);
    }
    weights[0]=1.-nominal.iter().take(n).sum::<f64>();
    if weights[0]<0.{return Ok(None);}
    let base=Range::exact(1.).sub(sum);
    if !base.defined{return Ok(None);}
    intervals[0]=[base.low.max(0.),base.high.min(1.)];
    if intervals[..palette.len()].iter().any(|i|i[0]>i[1]||Range::exact(i[1]).sub(Range::exact(i[0])).high>s.width){
        return Ok(None);
    }
    let mut out=Acquired{ids:[0;4],weights,count:palette.len(),weight_enclosure:intervals[1],
        per_joint_enclosure:intervals,max_fit:0.,max_check:0.};
    out.ids[..palette.len()].copy_from_slice(palette);
    if !verify(p,id,&mut out,poses,s,b,c)?{return Ok(None);}
    Ok(Some(out))
}

// This independent observer consumes frozen weights. The caller may give
// only withheld poses after selecting an identifiable fit-only palette.
pub(super) fn verify(p:Point,id:usize,out:&mut Acquired,poses:&[Pose<'_>],s:&Settings,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    for pose in poses{
        b.charge(1280,c)?;
        let Some(sample)=pose.samples.get(id).and_then(Option::as_ref)else{return Ok(false);};
        let mut predicted=[Range::exact(0.);3];
        for (k,&joint) in out.ids[..out.count].iter().enumerate(){
            let q=world(&pose.bank[joint],p);
            for axis in 0..3{predicted[axis]=predicted[axis].add(q[axis].mul(Range::exact(out.weights[k])));}
        }
        let square=(0..3).fold(Range::exact(0.),|v,axis|
            v.add(predicted[axis].sub(Range::exact(sample.point[axis])).square()));
        if !square.defined{return Ok(false);}
        let Some(distance)=verified_sqrt_upper(square.high,b,c)?else{return Ok(false);};
        let error=outward(distance+sample.error,true);
        if !error.is_finite()||error>(if pose.heldout{s.heldout}else{s.fit}){return Ok(false);}
        if pose.heldout{out.max_check=out.max_check.max(error);}else{out.max_fit=out.max_fit.max(error);}
    }
    Ok(true)
}

// An unresolved/ill-conditioned candidate is not automatically disproved.
// This independent convex envelope excludes a support only when its
// positive-weight range cannot meet an actual fit pose measurement.
pub(super) fn support_excluded(p:Point,id:usize,palette:&[usize],fit:&[Pose<'_>],minimum:f64,s:&Settings,
    b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let minimum=Range::exact(minimum);
    let rest=Range::exact(1.).sub(minimum.mul(Range::exact(palette.len() as f64)));
    if !rest.defined{return Ok(false);}
    if rest.high<0.{return Ok(true);}
    let rest=Range::interval(rest.low.max(0.),rest.high);
    for pose in fit{
        b.charge(768,c)?;
        let Some(sample)=pose.samples.get(id).and_then(Option::as_ref)else{return Ok(false);};
        let mut sum=[Range::exact(0.);3];
        let mut extremes=[[f64::INFINITY,f64::NEG_INFINITY];3];
        for &joint in palette{
            b.charge(384,c)?;
            let points=world(&pose.bank[joint],p);
            if points.iter().any(|v|!v.defined){return Ok(false);}
            for k in 0..3{
                sum[k]=sum[k].add(minimum.mul(points[k]));
                extremes[k][0]=extremes[k][0].min(points[k].low);
                extremes[k][1]=extremes[k][1].max(points[k].high);
            }
        }
        let margin=Range::exact(s.fit).add(Range::exact(sample.error));
        for k in 0..3{
            let [a,z]=extremes[k];
            let model=sum[k].add(rest.mul(Range::interval(a,z)));
            let observed=Range::exact(sample.point[k]).add(Range::interval(-margin.high,margin.high));
            if model.defined&&observed.defined&&(model.high<observed.low||observed.high<model.low){
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod future_original_multi_joint_rig_fixtures{
    use super::*;
    fn transform_by(v:Point)->Matrix{
        [[1.,0.,0.,v[0]],[0.,1.,0.,v[1]],[0.,0.,1.,v[2]],[0.,0.,0.,1.]]
    }

    #[test]
    fn independent_alternate_capture_separates_four_joint_weights_and_refuses_collinear_support(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<22,1<<24);
        let p=[0.25,0.5,0.75];
        let truth=[0.25,0.125,0.375,0.25];
        let mut offsets=[[[0.;3],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],
            [[0.;3],[0.,1.,0.],[0.,0.,1.],[1.,0.,0.]],
            [[0.;3],[0.5,0.,0.25],[0.,0.75,0.],[0.125,0.25,1.]]];
        let scope=json!({});
        let s=Settings{excitation:0.1,measurement:1e-5,fit:1e-4,heldout:1e-4,width:0.01,vertices:8,samples:20,pairs:64};
        let candidate=|offsets:[[Point;4];3],palette:&[usize],corrupt:bool,b:&mut Budget|{
            let bank=offsets.map(|row|row.map(transform_by));
            let mut observations=offsets.map(|row|[Some(Observation{
                point:std::array::from_fn(|k|p[k]+row[1][k]/8.+3.*row[2][k]/8.+row[3][k]/4.),
                error:1e-6})]);
            if corrupt{observations[2][0].as_mut().unwrap().point[1]+=0.125;}
            let poses=(0..3).map(|i|Pose{scope:&scope,bank:&bank[i],samples:&observations[i],heldout:i==2}).collect::<Vec<_>>();
            fit(p,0,palette,&poses,&s,b,&c)
        };
        let observed=candidate(offsets,&[0,1,2,3],false,&mut b).unwrap().unwrap();
        assert_eq!(observed.count,4);
        for (i,expected) in truth.into_iter().enumerate(){
            assert!((observed.weights[i]-expected).abs()<1e-8);
            assert!(observed.per_joint_enclosure[i][0]<=expected&&expected<=observed.per_joint_enclosure[i][1]);
        }
        assert!(candidate(offsets,&[0,1,2,3],true,&mut b).unwrap().is_none());
        for row in &mut offsets{row[3]=row[2];}
        assert!(candidate(offsets,&[0,1,2,3],false,&mut b).unwrap().is_none());
        for row in &mut offsets{row[3]=row[0];}
        let observed=candidate(offsets,&[0,1,2],false,&mut b).unwrap().unwrap();
        assert_eq!(observed.count,3);
        assert!((observed.weights[0]-0.5).abs()<1e-8);
    }
}
