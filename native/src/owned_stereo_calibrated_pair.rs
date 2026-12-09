//! Recover relative pose from original signed two-image correspondences and
//! independently known intrinsics and metric baseline. No scale is inferred
//! from pixels. Both axis assumptions and metric evidence precede the solve.
use super::{add,cap,cross,dot,finite_row,length,observe_pair,real,sample,scale,sub,Budget,Camera,Numerics,Result,V3,View};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};
type M3=[V3;3];

const ID:M3=[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
const W:M3=[[0.,-1.,0.],[1.,0.,0.],[0.,0.,1.]];
fn transpose(m:M3)->M3{std::array::from_fn(|i|m.map(|r|r[i]))}
fn matrix(a:M3,z:M3)->M3{let columns=transpose(z);a.map(|row|columns.map(|v|dot(row,v)))}
fn apply(m:M3,p:V3)->V3{m.map(|r|dot(r,p))}
fn unit(p:V3)->Option<V3>{let n=length(p);(n>1.e-14&&n.is_finite()).then(||scale(p,1./n))}
fn pose_basis(r:M3)->bool{
    (dot(cross(r[0],r[1]),r[2])-1.).abs()<1.e-6&&
        (0..3).all(|i|(0..3).all(|j|(dot(r[i],r[j])-ID[i][j]).abs()<1.e-6))
}
#[derive(Clone,Copy)]
struct Intrinsics{fx:f64,fy:f64,skew:f64,cx:f64,cy:f64}
impl Intrinsics{
    fn new(v:&Value)->Result<Self>{
        let [fx,fy,skew,cx,cy]=finite_row::<5>(v)?;
        if fx<=0.||fy<=0.||!fx.recip().is_finite()||!fy.recip().is_finite(){
            return Err("E_TYPE: actual rectilinear focal gauges".into());
        }
        Ok(Self{fx,fy,skew,cx,cy})
    }
    fn ray(self,p:[f64;2])->V3{let y=(p[1]-self.cy)/self.fy;[(p[0]-self.cx-y*self.skew)/self.fx,y,1.]}
    fn matrix(self)->M3{[[self.fx,self.skew,self.cx],[0.,self.fy,self.cy],[0.,0.,1.]]}
    fn pixel(self,p:V3)->Option<[f64;2]>{
        if p[2]<=0.||!p[2].is_finite(){return None;}
        let h=apply(self.matrix(),p);
        let uv=[h[0]/p[2],h[1]/p[2]];
        uv.iter().all(|v|v.is_finite()).then_some(uv)
    }
    fn world_basis(self,camera:Camera)->Result<M3>{
        let r3=camera.left[2];
        let r2=scale(sub(camera.left[1],scale(r3,self.cy)),1./self.fy);
        let r1=scale(sub(sub(camera.left[0],scale(r3,self.cx)),scale(r2,self.skew)),1./self.fx);
        let r=[r1,r2,r3];
        if !pose_basis(r){return Err("E_EVIDENCE: signed primary rectilinear intrinsics do not reproduce the actual proper metric camera".into());}
        Ok(r)
    }
}

// Jacobi over fixed-size symmetric normal matrices; deterministic ordering
// and separate rank/finite gates cover critical surfaces with no unique E.
fn eigen<const N:usize>(mut a:[[f64;N];N],sweeps:usize,tol:f64,b:&mut Budget,c:&AtomicBool)->Result<([f64;N],[[f64;N];N])>{
    let mut v=[[0.;N];N];for (i,row) in v.iter_mut().enumerate(){row[i]=1.;}
    for sweep in 0..=sweeps{
        b.charge((N*N)as u64,c)?;
        let mut last:f64=0.;let mut scale_:f64=0.;
        for i in 0..N{scale_=scale_.max(a[i][i].abs());for j in i+1..N{last=last.max(a[i][j].abs());}}
        if !scale_.is_finite()||scale_<=0.||!last.is_finite(){break;}
        if last<=scale_*tol{
            let mut ids:[usize;N]=std::array::from_fn(|i|i);
            ids.sort_by(|i,j|a[*j][*j].total_cmp(&a[*i][*i]).then(i.cmp(j)));
            return Ok((ids.map(|i|a[i][i]),ids.map(|i|v.map(|row|row[i]))));
        }
        if sweep==sweeps{break;}
        for i in 0..N{for j in i+1..N{
            b.charge((8*N+32)as u64,c)?;
            let off=a[i][j];if off.abs()<=scale_*tol{continue;}
            let delta=(a[j][j]-a[i][i])/(2.*off);
            let t=if delta>=0.{1./(delta+delta.hypot(1.))}else{-1./(-delta+delta.hypot(1.))};
            if !t.is_finite(){return Err("E_NUMERIC: original relative-pose eigensolve".into());}
            let x=1./t.hypot(1.);let y=t*x;
            a[i][i]-=t*off;a[j][j]+=t*off;a[i][j]=0.;a[j][i]=0.;
            for k in 0..N{if k!=i&&k!=j{
                let p=a[k][i];let q=a[k][j];
                a[k][i]=x*p-y*q;a[i][k]=a[k][i];a[k][j]=y*p+x*q;a[j][k]=a[k][j];
            }}
            for row in &mut v{let p=row[i];let q=row[j];row[i]=x*p-y*q;row[j]=y*p+x*q;}
        }}
    }
    Err("E_UNACCEPTED: bounded original relative camera eigensolve did not converge".into())
}

#[derive(Clone,Copy)]
struct Row{p:V3,q:V3,left:[f64;2],right:[f64;2]}
fn normalization(rows:&[Row],right:bool)->Result<M3>{
    let ray=|row:&Row|if right{row.q}else{row.p};
    let mut mean=[0.;2];
    let inv=1./rows.len() as f64;
    for row in rows{let xy=ray(row);for i in 0..2{mean[i]+=inv*xy[i];}}
    let mut radius=0.;
    for row in rows{let xy=ray(row);radius+=inv*(xy[0]-mean[0]).hypot(xy[1]-mean[1]);}
    let s=std::f64::consts::SQRT_2/radius;
    if !s.is_finite()||s<=0.||!mean.iter().all(|n|n.is_finite()){
        return Err("E_EVIDENCE: distinct spread of original epipolar correspondences".into());
    }
    Ok([[s,0.,-s*mean[0]],[0.,s,-s*mean[1]],[0.,0.,1.]])
}
fn relative(rows:&[Row],sweeps:usize,tol:f64,rank:f64,defect:f64,b:&mut Budget,c:&AtomicBool)->Result<[(M3,V3);4]>{
    let l=normalization(rows,false)?;let r=normalization(rows,true)?;
    let mut a=[[0.;9];9];
    for row in rows{
        b.charge(430,c)?;
        let p=apply(l,row.p);let q=apply(r,row.q);
        let x:[f64;9]=std::array::from_fn(|i|q[i/3]*p[i%3]);
        for i in 0..9{for j in 0..9{a[i][j]+=x[i]*x[j];}}
    }
    let (lambda,v)=eigen(a,sweeps,tol,b,c)?;
    if lambda[7]<=rank*lambda[0]||lambda[8].abs()>defect*lambda[7]{
        return Err("E_UNACCEPTED: original pair epipolar system is underidentified or inconsistent".into());
    }
    let e:M3=std::array::from_fn(|i|std::array::from_fn(|j|v[8][i*3+j]));
    let e=matrix(transpose(r),matrix(e,l));
    let (vals,vs)=eigen(matrix(transpose(e),e),sweeps,tol,b,c)?;
    if vals[1]<=0.||vals[1]<vals[0]*(1.-defect).powi(2)||vals[2].abs()>defect*defect*vals[0]{
        return Err("E_UNACCEPTED: signed intrinsics and original correspondences do not support an essential matrix".into());
    }
    let v0=vs[0];let v1=vs[1];
    let u0=unit(apply(e,v0)).ok_or("E_NUMERIC: essential first direction")?;
    let q=apply(e,v1);let u1=unit(sub(q,scale(u0,dot(q,u0)))).ok_or("E_NUMERIC: essential second direction")?;
    let u2=cross(u0,u1);let u=transpose([u0,u1,u2]);let vt=[v0,v1,cross(v0,v1)];
    let a=matrix(u,matrix(W,vt));let z=matrix(u,matrix(transpose(W),vt));
    if !pose_basis(a)||!pose_basis(z){return Err("E_UNACCEPTED: required proper metric rotations".into());}
    Ok([(a,u2),(a,scale(u2,-1.)),(z,u2),(z,scale(u2,-1.))])
}
fn closest(p:V3,q:V3,r:M3,t:V3,min_sine:f64,max_gap:f64)->Option<V3>{
    let a=unit(p)?;let z=unit(apply(transpose(r),q))?;
    let center=scale(apply(transpose(r),t),-1.);
    let cosine=dot(a,z);let d=1.-cosine*cosine;
    if !d.is_finite()||d<min_sine*min_sine{return None;}
    let x=dot(a,center);let y=dot(z,center);
    let s=(x-cosine*y)/d;let v=(cosine*x-y)/d;
    if !s.is_finite()||!v.is_finite()||s<=0.||v<=0.{return None;}
    let first=scale(a,s);let second=add(center,scale(z,v));
    let error=length(sub(first,second));
    (error.is_finite()&&error<=max_gap).then(||scale(add(first,second),0.5))
}

pub(super) fn camera(evidence:&Value,seed:View<'_>,target:&image::RgbaImage,hashes:&[String;2],frame:&Value,
    ranges:[[f64;2];2],p:Numerics,settings:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Camera,Value)>{
    let params=&settings["stereoRelativePose"];
    if params.is_null()||evidence["schema"]!="asterion.two-original-rectilinear-pose/1"||evidence["sourceSha256"]!=json!(hashes)||
        evidence["frame"]!=*frame||evidence["rectilinearOriginals"]!=true||
        evidence["baselineAuthority"]!="independently-measured-original-camera-centres"||
        evidence["rasterExtents"]!=json!([[seed.image.width(),seed.image.height()],[target.width(),target.height()]]){
        return Err("E_EVIDENCE: actual pinned rectilinear originals and independent baseline authority".into());
    }
    let left=Intrinsics::new(&evidence["leftIntrinsics"])?;
    let right=Intrinsics::new(&evidence["rightIntrinsics"])?;
    let primary=left.world_basis(seed.camera)?;
    let baseline=real(&evidence["baselineMetres"])?;
    let max_baseline=real(&params["maximumBaselineMetres"])?;
    if baseline<real(&settings["minimumBaselineMetres"])?||baseline>max_baseline||baseline<=0.{
        return Err("E_RANGE: independently measured original baseline outside signed scope".into());
    }
    let sweeps=cap(params,"eigenSweeps")?;
    let tol=real(&params["eigenTolerance"])?;let rank=real(&params["minimumRelativeRank"])?;
    let defect=real(&params["maximumEssentialDefect"])?;
    let max_pixel=real(&params["maximumReprojectionPixels"])?;
    let min_sine=real(&params["minimumTriangulationSine"])?;
    let gap=real(&params["maximumTriangulationGapMetres"])?;
    if sweeps>256||!(0. ..1.).contains(&tol)||tol==0.||!(0. ..1.).contains(&rank)||rank==0.||
        !(0. ..0.5).contains(&defect)||defect==0.||max_pixel<=0.||max_pixel>p.reciprocal_pixels||
        !(0. ..1.).contains(&min_sine)||min_sine==0.||gap<=0.||gap>p.reciprocal_metres{
        return Err("E_RANGE: signed relative-pose conditioning and geometric consistency bounds".into());
    }
    let fit=evidence["fitting"].as_array().ok_or("E_EVIDENCE: fitting original correspondence partition")?;
    let held=evidence["heldout"].as_array().ok_or("E_EVIDENCE: held-out original correspondence partition")?;
    let maximum=cap(params,"maximumAnchorCount")?;
    let count=fit.len().checked_add(held.len()).filter(|n|*n<=maximum)
        .ok_or("E_LIMIT: admitted original epipolar correspondence extent")?;
    if fit.len()<8||held.len()<4{return Err("E_EVIDENCE: disjoint fitting and withheld relative-pose correspondences".into());}
    let (camera,receipt)=b.with_live_scope(|b|->Result<(Camera,Value)>{
        b.reserve(u64::try_from(count)?.checked_mul(1024).and_then(|n|n.checked_add((p.width as u64).checked_mul(8)?))
            .ok_or("E_LIMIT: relative-pose retained anchors and independent stereo verifier")?)?;
        let mut rows=[Vec::new(),Vec::new()];
        let mut names=BTreeSet::new();
        let mut pixels=[BTreeSet::new(),BTreeSet::new()];
        for (split,source) in [fit,held].into_iter().enumerate(){for row in source{
            b.charge(128,c)?;
            let label=row["id"].as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_EVIDENCE: exact original epipolar landmark identity")?;
            if !names.insert(label){return Err("E_EVIDENCE: relative-pose anchor recurs across original partitions".into());}
            let l=finite_row::<2>(&row["leftPixel"])?;let r=finite_row::<2>(&row["rightPixel"])?;
            for ((xy,set),image) in [l,r].into_iter().zip(&mut pixels).zip([seed.image,target]){
                if !set.insert(xy.map(|x|if x==0.{0}else{x.to_bits()}))||sample(image,xy,p.alpha).is_none(){
                    return Err("E_EVIDENCE: repeated, invisible or invalid original epipolar point".into());
                }
            }
            rows[split].push(Row{p:left.ray(l),q:right.ray(r),left:l,right:r});
        }}
        let candidates=relative(&rows[0],sweeps,tol,rank,defect,b,c)?;
        let measure=|row:&Row,r:M3,t:V3|->Option<(f64,V3)>{
            let point=closest(row.p,row.q,r,t,min_sine,gap)?;
            if !(ranges[0][0]..=ranges[0][1]).contains(&point[2]){return None;}
            let px=left.pixel(point)?;let q=right.pixel(add(apply(r,point),t))?;
            let residual=(px[0]-row.left[0]).hypot(px[1]-row.left[1]).max((q[0]-row.right[0]).hypot(q[1]-row.right[1]));
            (residual<=max_pixel).then_some((residual,point))
        };
        let mut selected=None;
        for (rot,direction) in candidates{
            let t=scale(direction,baseline);
            let mut worst:f64=0.;let mut accepted=true;
            for row in &rows[0]{
                b.charge(256,c)?;
                let Some((error,_))=measure(row,rot,t)else{accepted=false;break;};
                worst=worst.max(error);
            }
            if accepted&&selected.replace((rot,t,worst)).is_some(){
                return Err("E_UNACCEPTED: multiple source-fit proper poses satisfy the independent metric gauge".into());
            }
        }
        let (rot,t,fit_error)=selected.ok_or("E_UNACCEPTED: no proper source-fit pose passes cheirality and triangulation")?;
        let world=matrix(rot,primary);
        let translation=sub(t,apply(world,seed.camera.origin));
        let k=right.matrix();
        let a=matrix(k,world);let l=apply(k,translation);
        let projection:[[f64;4];3]=std::array::from_fn(|i|[a[i][0],a[i][1],a[i][2],l[i]]);
        let camera=Camera::new(&json!(projection))?;
        let target_view=View{image:target,camera};
        let mut worst:f64=0.;let mut weakest:f64=1.;let mut scores=vec![0.;p.width];
        for row in &rows[1]{
            b.charge(256,c)?;
            let (error,point)=measure(row,rot,t).ok_or("E_UNACCEPTED: original withheld correspondence disagrees with frozen relative pose")?;
            let observed=observe_pair(seed,target_view,0,row.left,ranges[0],ranges[1],p,&mut scores,b,c)?
                .filter(|hit|(hit.pixel[0]-row.right[0]).hypot(hit.pixel[1]-row.right[1])<=max_pixel)
                .ok_or("E_UNACCEPTED: actual withheld target patch disagrees with frozen relative pose")?;
            let relative_ray=left.ray(row.left);
            let metric_difference=length(scale(relative_ray,observed.match_[0].depth-point[2]));
            if !metric_difference.is_finite()||metric_difference>p.reciprocal_metres{
                return Err("E_UNACCEPTED: withheld original stereo depth disagrees with the frozen relative-pose anchors".into());
            }
            worst=worst.max(error);weakest=weakest.min(observed.match_[0].correlation.min(observed.match_[1].correlation));
        }
        Ok((camera,json!({"authority":"verified-relative-pose-from-two-original-images-and-independent-metric-baseline",
            "sourceSha256":hashes[1],"seedSourceSha256":hashes[0],"baselineMetres":baseline,"projection":projection,
            "fittingCount":rows[0].len(),"heldoutCount":rows[1].len(),"maximumFittingReprojectionPixels":fit_error,
            "maximumHeldOutReprojectionPixels":worst,"minimumHeldOutOriginalPatchAgreement":weakest,
            "heldOutUsedToFitCamera":false,"independentShapeDepthQualifiedByCalibration":false})))
    })?;
    b.reserve(8192)?;
    Ok((camera,receipt))
}

#[cfg(test)]
mod future_original_relative_pose{
    use super::*;
    use image::{Rgba,RgbaImage};
    #[test]
    fn exact_unregistered_right_camera_needs_independent_metric_gauge_and_original_holdout(){
        let (w,h)=(58u32,48u32);
        let shift=|y:u32|2+(y/12)%3;
        let texture=|x:u32,y:u32|{
            let v=((x.wrapping_mul(1731)^y.wrapping_mul(3913)^((x+3)*(y+5)*97))%251)as u8;
            Rgba([v,v,v,255])
        };
        let left=RgbaImage::from_fn(w,h,texture);
        let right=RgbaImage::from_fn(w,h,|x,y|texture(x+shift(y),y));
        let seed=View{image:&left,camera:Camera::new(&json!([[30.,0.,29.,0.],[0.,30.,24.,0.],[0.,0.,1.,0.]])).unwrap()};
        // Synthetic exact byte identities serve only the future numeric fixture.
        // The ordinary entry computes SHA-256 from the actual original files.
        let hashes=["a".repeat(64),"b".repeat(64)];
        let mut fit=Vec::new();let mut held=Vec::new();
        for (i,y) in [5,8,17,20,29,32,41,44].into_iter().enumerate(){
            for (j,x) in [14,22,32,41,51].into_iter().enumerate(){
                let row=json!({"id":format!("source:{i}:{j}"),"leftPixel":[x,y],"rightPixel":[x-shift(y),y]});
                if (i+j)%4==0{held.push(row);}else{fit.push(row);}
            }
        }
        let mut evidence=json!({"schema":"asterion.two-original-rectilinear-pose/1","sourceSha256":hashes,
            "frame":"metric-source","rectilinearOriginals":true,"rasterExtents":[[w,h],[w,h]],
            "baselineAuthority":"independently-measured-original-camera-centres","baselineMetres":0.2,
            "leftIntrinsics":[30.,30.,0.,29.,24.],"rightIntrinsics":[30.,30.,0.,29.,24.],"fitting":fit,"heldout":held});
        let policy=json!({"minimumBaselineMetres":0.1,"stereoRelativePose":{"maximumAnchorCount":48,"eigenSweeps":128,
            "eigenTolerance":1.e-13,"minimumRelativeRank":1.e-10,"maximumEssentialDefect":0.08,
            "minimumTriangulationSine":0.02,"maximumBaselineMetres":0.5,"maximumReprojectionPixels":0.25,
            "maximumTriangulationGapMetres":0.03},"inverseDepthSamples":481,"patchRadiusPixels":2,
            "minimumTextureVariance":1.e-4,"minimumCorrelation":0.97,"minimumDistinctCorrelationMargin":1.e-6,
            "maximumReciprocalPixels":0.3,"maximumReciprocalMetres":0.04,"maximumSurfaceEdgeMetres":0.4,
            "maximumNeighbourDepthRatio":1.05,"minimumAlpha":255});
        let p=Numerics::new(&policy).unwrap();let cancel=AtomicBool::new(false);
        let frame=json!("metric-source");
        let project=|v:&Value|camera(v,seed,&right,&hashes,&frame,[[1.,4.];2],p,&policy,&mut Budget::new(1<<28,1<<31),&cancel);
        let (recovered,receipt)=project(&evidence).unwrap();
        assert!(length(sub(recovered.origin,[0.2,0.,0.]))<0.003);
        assert!(receipt["minimumHeldOutOriginalPatchAgreement"].as_f64().unwrap()>=p.correlation);
        assert_eq!(receipt["heldOutUsedToFitCamera"],false);
        evidence["heldout"][0]["rightPixel"][0]=json!(48.);
        assert!(project(&evidence).is_err());
        evidence["baselineAuthority"]=json!("guessed-from-image");
        assert!(project(&evidence).is_err());
    }
}
