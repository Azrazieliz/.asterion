//! Align the order of local activity in an observed motion with the activity
//! of the target clip. Compare distributions over supported screen cells.
//! An unmatched source cell is unknown, never evidence of a stationary part.
use super::*;

fn activity(row:&[Option<[f64;2]>])->[Option<f64>;16]{
    std::array::from_fn(|i|row[i].map(|[x,y]|libm::sqrt(x*x+y*y)))
}
fn distance(law:&[Option<f64>;16],clip:&[f64;16])->Option<f64>{
    let mut a=0.;let mut z=0.;let mut matched=0;
    for (x,y) in law.iter().zip(clip){
        if let Some(x)=x{a+=x;z+=y;matched+=1;}
    }
    if matched<4||a<=1e-10||z<=1e-10{return None}
    let mut affinity=0.;
    for (x,y) in law.iter().zip(clip){
        if let Some(x)=x{affinity+=libm::sqrt((x/a)*(y/z));}
    }
    Some((1.0-affinity).clamp(0.,1.))
}
pub(super) fn describe(m:&Motion,b:&mut Budget<'_>)->Result<Value>{
    let mut rows=Vec::new();
    for (i,row) in m.tracks.iter().enumerate(){
        b.charge(2048,0)?;
        let observed=activity(row);
        let mut centroid=[0.;2];let mut sum=0.;let mut vector=[0.;2];
        for (k,v) in row.iter().enumerate(){
            if let Some([dx,dy])=v{
                let magnitude=observed[k].unwrap_or_default();
                sum+=magnitude;
                vector[0]+=dx;vector[1]+=dy;
                centroid[0]+=magnitude*((k%4)as f64+0.5)/4.;
                centroid[1]+=magnitude*((k/4)as f64+0.5)/4.;
            }
        }
        let support=row.iter().flatten().count();
        let mut record=json!({"interval":i,"support":support,"moving":sum>1e-10});
        if sum>1e-10{
            record["centre"]=json!(centroid.map(|x|x/sum));
            record["directionalAgreement"]=json!((libm::sqrt(vector[0]*vector[0]+vector[1]*vector[1])/sum).min(1.));
        }
        if i>0{
            // Compare only repeated support. A tile that dropped out cannot
            // by itself create a reversal or an activity change.
            let mut opposed=0;let mut both=0;
            for (prev,next) in m.tracks[i-1].iter().zip(row){
                if let (Some([x,y]),Some([a,z]))=(prev,next){
                    let norm=libm::sqrt((x*x+y*y)*(a*a+z*z));
                    if norm>1e-12{both+=1;if x*a+y*z< -0.5*norm{opposed+=1;}}
                }
            }
            record["sharedMotion"]=json!(both);record["opposingDirections"]=json!(opposed);
        }
        rows.push(record);
    }
    Ok(json!(rows))
}

// A monotone alignment with constrained drift. Keep only the predecessor
// directions and two cost rows. Endpoints are always retained. The source
// timing is used only when a warped correspondence improves on equal time.
pub(super) fn align(law:&Motion,trajectory:&[[f64;16]],b:&mut Budget<'_>)->Result<Option<Vec<f64>>>{
    let n=law.tracks.len();let m=trajectory.len()-1;
    let cells=n.checked_mul(m).ok_or("E_LIMIT: event alignment")?;
    if m<3{return Ok(None)}
    if cells as u64+64*m as u64>b.limits.memory_bytes/32{
        return Err("E_RESOURCE_EXHAUSTED: action alignment workspace".into())
    }
    let mut parent=vec![0u8;cells];let mut previous=vec![f64::INFINITY;m];
    let mut current=previous.clone();let mut equal=0.;let mut coverage=0usize;
    for (i,row) in law.tracks.iter().enumerate(){
        b.charge(256*m as u64,0)?;
        let source=activity(row);
        current.fill(f64::INFINITY);
        for j in 0..m{
            if j%1024==0{b.check()?}
            let x=(i as f64+0.5)/n as f64;
            let y=(j as f64+0.5)/m as f64;
            if (x-y).abs()>0.34{continue}
            let target=std::array::from_fn(|k|(trajectory[j+1][k]-trajectory[j][k]).max(0.));
            let score=distance(&source,&target);
            let d=score.unwrap_or(0.5);
            if i==((2*j+1)*n/(2*m)).min(n-1){equal+=d;coverage+=usize::from(score.is_some());}
            let mut best=if i==0&&j==0{0.}else if i>0&&j>0{previous[j-1]}else{f64::INFINITY};
            let mut direction=0;
            if previous[j]+0.015<best{best=previous[j]+0.015;direction=1;}
            if j>0&&current[j-1]+0.015<best{best=current[j-1]+0.015;direction=2;}
            current[j]=best+d+0.1*(x-y).abs();
            parent[i*m+j]=direction;
        }
        std::mem::swap(&mut previous,&mut current);
    }
    if coverage*2<m||!previous[m-1].is_finite()||previous[m-1]>=equal*0.9{return Ok(None)}
    let mut clock=vec![0.;n+1];clock[n]=m as f64;
    let(mut i,mut j)=(n-1,m-1);
    while i>0||j>0{
        let dir=parent[i*m+j];
        if dir!=2{
            if i==0{return Err("E_INTEGRITY: event row".into())}
            clock[i]=if dir==0{j as f64}else{j as f64+0.5};
            i-=1;
        }
        if dir!=1{j=j.checked_sub(1).ok_or("E_INTEGRITY: event column")?;}
    }
    if clock.windows(2).any(|p|p[0]>p[1]){return Err("E_INTEGRITY: nonmonotone action correspondence".into())}
    let result=(0..=m).map(|k|{
        let p=k as f64*n as f64/m as f64;
        let a=(p as usize).min(n-1);let f=p-a as f64;
        clock[a]*(1.-f)+clock[a+1]*f
    }).collect();
    Ok(Some(result))
}
