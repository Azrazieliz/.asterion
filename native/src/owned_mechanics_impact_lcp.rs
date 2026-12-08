//! Bounded deterministic candidate solve for simultaneous frictionless
//! normal impulses. The caller independently observes momentum and
//! restitution on the actual resulting state before publication.
use super::{bytes,Budget,Result};
use std::sync::atomic::AtomicBool;

pub(super) fn solve(matrix:&[f64],demand:&[f64],tolerance:f64,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
    let n=demand.len();
    if !(1..=8).contains(&n)||matrix.len()!=n*n||matrix.iter().chain(demand).any(|v|!v.is_finite())
        ||!tolerance.is_finite()||tolerance<=0.{
        return Err("E_TYPE: actual bounded simultaneous contact impulse data".into());
    }
    let baseline=b.live_bytes;
    let result=(||->Result<_>{
        b.reserve(8192)?;
        let mut candidate=None::<Vec<f64>>;
        for mask in 1usize..(1<<n){
            b.charge(96,c)?;
            let active=(0..n).filter(|i|mask&(1usize<<*i)!=0).collect::<Vec<_>>();
            let m=active.len();
            let mut rows=[[0.;9];8];
            let mut scale=0f64;
            for (i,&one) in active.iter().enumerate(){
                rows[i][8]=demand[one];
                for (j,&two) in active.iter().enumerate(){
                    b.charge(4,c)?;
                    rows[i][j]=matrix[one*n+two];
                    scale=scale.max(rows[i][j].abs());
                }
            }
            if scale<=0.{continue;}
            let mut full_rank=true;
            for k in 0..m{
                b.charge(96,c)?;
                let pivot=(k..m).max_by(|a,z|rows[*a][k].abs().total_cmp(&rows[*z][k].abs())).unwrap_or(k);
                if rows[pivot][k].abs()<=scale*1e-12{full_rank=false;break;}
                rows.swap(k,pivot);
                let d=rows[k][k];for j in 0..9{rows[k][j]/=d;}
                let pivot_row=rows[k];
                for i in 0..m{
                    if i==k{continue;}
                    let factor=rows[i][k];for j in 0..9{rows[i][j]-=factor*pivot_row[j];}
                }
            }
            if !full_rank{continue;}
            let mut load=vec![0.;n];
            for (i,&slot) in active.iter().enumerate(){load[slot]=rows[i][8];}
            if load.iter().any(|v|!v.is_finite()||*v<0.){continue;}
            let mut admissible=true;
            for i in 0..n{
                b.charge(32,c)?;
                let residual=(0..n).map(|j|matrix[i*n+j]*load[j]).sum::<f64>()-demand[i];
                if !residual.is_finite()||residual< -tolerance||load[i]>0.&&residual.abs()>tolerance{admissible=false;break;}
            }
            if !admissible{continue;}
            if let Some(prior)=&candidate{
                if prior.iter().zip(load).any(|(a,z)|(a-z).abs()>1e-10*(1.+a.abs().max(z.abs()))){
                    return Err("E_UNIDENTIFIED: simultaneous normal impulses are not uniquely resolved by the admitted active sets".into());
                }
            }else{candidate=Some(load);}
        }
        candidate.ok_or_else(||"E_EVIDENCE: no admissible simultaneously resolved normal impulse set".into())
    })();
    b.live_bytes=baseline;
    if let Ok(value)=&result{b.reserve(bytes(value.capacity(),8)?)?;}
    result
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn coupled_nonorthogonal_normals_do_not_use_independent_pairwise_bounces(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let full=solve(&[2.,1.,1.,2.],&[3.,3.],1e-10,&mut b,&c).unwrap();
        assert_eq!(full,vec![1.,1.]);
        let partial=solve(&[2.,1.,1.,2.],&[3.,1.],1e-10,&mut b,&c).unwrap();
        assert_eq!(partial,vec![1.5,0.]);
        assert!(solve(&[1.,1.,1.,1.],&[1.,1.],1e-10,&mut b,&c).is_err());
    }
}
