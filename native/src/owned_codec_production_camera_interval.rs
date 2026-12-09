//! A directed whole-path enclosure of fixed-basis affine production
//! cameras. This certifies the ideal projective laws defined by the
//! original and reopened keys; it is not continuous raster equivalence.
use super::{Camera,Limits,Observation,Point,Value, json,sub,cross,dot,length};
use crate::{owned_inference::Budget,owned_mechanics::interval::{Range,sine_cosine},
    scene_camera_dolly::{Dolly,Interpolation,Key},Result};
use std::sync::atomic::AtomicBool;

fn hull(a:Range,z:Range)->Range{
    if a.defined&&z.defined{Range::interval(a.low.min(z.low),a.high.max(z.high))}
    else{Range::interval(f64::NEG_INFINITY,f64::INFINITY)}
}
fn abs(a:Range)->f64{if a.defined{a.low.abs().max(a.high.abs())}else{f64::INFINITY}}
fn affine(ends:[Range;2],u:[f64;2])->Range{
    let at=|x:f64|ends[0].add(ends[1].sub(ends[0]).mul(Range::exact(x)));
    hull(at(u[0]),at(u[1]))
}
fn keys(model:&Camera,p:Point,eyes:[Key;2])->[[Range;2];3]{
    [model.right,model.up,model.forward].map(|axis|eyes.map(|key|(0..3).fold(Range::exact(0.),|sum,i|
        sum.add(Range::exact(p[i]).sub(Range::exact(f64::from(key.eye[i]))).mul(Range::exact(axis[i]))))))
}
fn clip(r:Range,lo:f64,hi:f64)->bool{r.defined&&r.low>lo&&r.high<hi}
fn differ(a:[Range;2],z:[Range;2])->[Range;2]{std::array::from_fn(|i|a[i].sub(z[i]))}
fn lens(camera:&Camera,ends:[Key;2])->[Range;2]{
    ends.map(|k|Range::exact(k.fov.map(f64::from).unwrap_or(camera.lens)))
}
fn half_angle(degrees:Range)->Range{
    // Adjacent IEEE-754 values bracketing the mathematical constant pi.
    degrees.mul(Range::interval(f64::from_bits(0x4009_21fb_5444_2d18),f64::from_bits(0x4009_21fb_5444_2d19)))
        .div(Range::exact(360.))
}
#[derive(Clone,Copy)]
struct Gain{a:Range,z:Range,difference:Range}
fn gain(source:&Camera,decoded:&Camera,old:[Key;2],new:[Key;2],u:[f64;2],height:u32,b:&mut Budget,c:&AtomicBool)->Result<Gain>{
    let one=lens(source,old);let two=lens(decoded,new);
    let extent_a=affine(one,u);let extent_z=affine(two,u);
    let d=affine(differ(one,two),u);
    let h=Range::exact(f64::from(height));
    if !source.perspective{
        let denom=extent_a.mul(extent_z);
        return Ok(Gain{a:h.div(extent_a),z:h.div(extent_z),difference:h.mul(d.neg()).div(denom)});
    }
    let h=h.mul(Range::exact(0.5));
    let a=half_angle(extent_a);let z=half_angle(extent_z);
    // Cotangent is decreasing between 0 and pi/2. Enclosing only the
    // endpoints avoids replacing a broad continuous lens curve by samples.
    let sin_on=|angle:Range,b:&mut Budget|->Result<Range>{
        let lower=sine_cosine(Range::exact(angle.low),false,b,c)?;
        let upper=sine_cosine(Range::exact(angle.high),false,b,c)?;
        Ok(if angle.defined&&angle.low>0.&&angle.high<std::f64::consts::FRAC_PI_2{
            Range::interval(lower.low,upper.high)}else{Range::interval(-1.,1.)})
    };
    let cot=|angle:Range,b:&mut Budget|->Result<Range>{
        let endpoint=|x:f64,b:&mut Budget|->Result<Range>{let p=Range::exact(x);
            Ok(sine_cosine(p,true,b,c)?.div(sine_cosine(p,false,b,c)?))};
        let lower=endpoint(angle.high,b)?;let upper=endpoint(angle.low,b)?;
        Ok(if angle.defined&&angle.low>0.&&angle.high<std::f64::consts::FRAC_PI_2&&lower.defined&&upper.defined{
            Range::interval(lower.low,upper.high)}else{Range::interval(f64::NEG_INFINITY,f64::INFINITY)})
    };
    let sine=sine_cosine(half_angle(d.neg()),false,b,c)?;
    let difference=h.mul(sine).div(sin_on(a,b)?.mul(sin_on(z,b)?));
    Ok(Gain{a:h.mul(cot(a,b)?),z:h.mul(cot(z,b)?),difference})
}

#[derive(Clone,Copy,Default)]
struct Cell{mask:u64,pixel:f64,depth:f64}
fn cell(observer:&Observation,a:&Camera,z:&Camera,old:[Key;2],new:[Key;2],u:[f64;2],carried:u64,
    profile:&Limits,b:&mut Budget,c:&AtomicBool)->Result<Cell>{
    let gain=gain(a,z,old,new,u,profile.height,b,c)?;
    let mut result=Cell::default();
    for (i,p) in observer.points.iter().enumerate(){
        if carried&(1u64<<i)==0{continue;}
        b.charge(896,c)?;
        let x=keys(a,*p,old);let y=keys(z,*p,new);
        let x_ax=x.map(|k|affine(k,u));let y_ax=y.map(|k|affine(k,u));
        let diff:[Range;3]=std::array::from_fn(|j|affine(differ(x[j],y[j]),u));
        let dx=x_ax[2];let dy=y_ax[2];
        if !clip(dx,a.near,a.far)||!clip(dy,z.near,z.far)||abs(diff[2])>observer.policy.depth{continue;}
        let mut screen_error=Range::exact(0.);
        let mut inside=true;
        for (j,extent) in [profile.width,profile.height].into_iter().enumerate(){
            let half=f64::from(extent)*0.5;
            let source=gain.a.mul(x_ax[j]);
            let conventional=gain.z.mul(y_ax[j]);
            // Paired interval factorization preserves the common motion:
            // a*x/d-z*y/e=(a-z)*x/d+z*(x-y)/d+z*y*(e-d)/(d*e).
            // Merely subtracting two separately projected sweeping ranges
            // would require arbitrarily tiny intervals for equal curves.
            let weighted=gain.difference.mul(x_ax[j]).add(gain.z.mul(diff[j]));
            let (source,conventional,residual)=if a.perspective{
                (source.div(dx),conventional.div(dy),weighted.div(dx).sub(
                    conventional.mul(diff[2]).div(dx.mul(dy))))
            }else{(source,conventional,weighted)};
            inside&=clip(source,-half,half)&&clip(conventional,-half,half);
            screen_error=screen_error.add(Range::exact(abs(residual)));
        }
        // L1 is a directed upper bound on Euclidean screen displacement.
        if inside&&screen_error.defined&&screen_error.high<=observer.policy.pixel{
            result.mask|=1u64<<i;
            result.pixel=result.pixel.max(screen_error.high);
            result.depth=result.depth.max(abs(diff[2]));
        }
    }
    Ok(result)
}
fn volume(points:&[Point],mask:u64)->Result<bool>{
    let (mut anchor,mut edge,mut plane):(Option<Point>,Option<Point>,Option<Point>)=(None,None,None);
    for (i,p) in points.iter().enumerate(){
        if mask&(1u64<<i)==0{continue;}
        if let Some(first)=anchor{
            let ray=sub(*p,first);
            if let Some(n)=plane{if dot(n,ray).abs()>1e-8{return Ok(true);}}
            else if let Some(e)=edge{
                let n=cross(e,ray);let d=length(n);if d>1e-8{plane=Some(n.map(|v|v/d));}
            }else{let d=length(ray);if d>1e-8{edge=Some(ray.map(|v|v/d));}}
        }else{anchor=Some(*p);}
    }
    Ok(false)
}
pub(super) fn evaluate(observer:&Observation,source:&Value,reopened:&Value,profile:&Limits,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let Some(maximum_checks)=observer.maximum_continuous_checks else{return Ok(Value::Null);};
    let unavailable=|reason:&'static str|json!({"state":"continuous-camera-projection-not-proven",
        "matched":false,"reason":reason,"continuousRasterEquivalence":false});
    let source_track=&source["dolly"];let wire_track=&reopened["cameraDolly"];
    let na=Dolly::count(source_track)?;let nz=Dolly::count(wire_track)?;
    let total=na.checked_add(nz).ok_or("E_LIMIT: both actual independent camera curve keys")?;
    b.reserve(u64::try_from(total)?.checked_mul(192).and_then(|n|n.checked_add(8192))
        .ok_or("E_LIMIT: simultaneously live camera curve observations and bounded subdivision stack")?)?;
    b.charge(u64::try_from(total)?.checked_mul(128).ok_or("E_LIMIT: reopened camera interval readback")?,c)?;
    let old=Dolly::read(source_track,c)?;let new=Dolly::read(wire_track,c)?;
    if old.interpolation!=Interpolation::Linear||new.interpolation!=Interpolation::Linear||
        old.has_orientation()||new.has_orientation()||old.has_lens()!=new.has_lens()||na!=nz{
        return Ok(unavailable("needs independently bound common exact clocks and fixed-basis affine translation/lens tracks"));
    }
    for (a,z) in old.keys.iter().zip(&new.keys){
        b.charge(64,c)?;
        let [n,d]=a.rational;let [nn,dd]=z.rational;
        if u128::from(n)*u128::from(dd)!=u128::from(nn)*u128::from(d){
            return Ok(unavailable("actual original and reopened camera interpolation knots differ"));
        }
    }
    let normalized=|raw:&Value|crate::scene_asset::NativeView::from_value(&json!({"camera":raw})).map(|view|view.value());
    let a=Camera::effective(&normalized(&source["camera"])?["camera"],profile)?;
    let z=Camera::effective(&normalized(&reopened["camera"])?["camera"],profile)?;
    if a.perspective!=z.perspective||!a.perspective&&old.has_lens(){
        return Ok(unavailable("original and reopened camera projection families differ"));
    }
    // Bound the public pose parameters continuously as well. Translation
    // and lens difference are affine on exactly shared knots, so signed
    // endpoint maxima enclose them over the whole domain. Static axes and
    // planes are independent of every camera interpolation cell.
    let magnitude=|a:Point,z:Point|abs((0..3).fold(Range::exact(0.),|sum,j|
        sum.add(Range::exact(abs(Range::exact(a[j]).sub(Range::exact(z[j])))))));
    let mut eye_bound=0f64;let mut lens_bound=0f64;
    let axis_bound=[(a.right,z.right),(a.up,z.up),(a.forward,z.forward)].into_iter().map(|(x,y)|magnitude(x,y)).fold(0.,f64::max);
    let clip_bound=abs(Range::exact(a.near).sub(Range::exact(z.near))).max(abs(Range::exact(a.far).sub(Range::exact(z.far))));
    for (x,y) in old.keys.iter().zip(&new.keys){
        b.charge(96,c)?;
        eye_bound=eye_bound.max(magnitude(x.eye.map(f64::from),y.eye.map(f64::from)));
        let first=x.fov.map(f64::from).unwrap_or(a.lens);
        let last=y.fov.map(f64::from).unwrap_or(z.lens);
        lens_bound=lens_bound.max(abs(Range::exact(first).sub(Range::exact(last))));
    }
    let lens_limit=if a.perspective{observer.policy.lens}else{observer.policy.height};
    if eye_bound>observer.policy.eye||axis_bound>observer.policy.basis||clip_bound>observer.policy.frustum||lens_bound>lens_limit{
        return Ok(unavailable("the actual paired camera curve coefficients exceed the signed whole-path pose bounds"));
    }
    let mut visited=0usize;let mut certified=0usize;
    let(mut pixel,mut depth)=(0f64,0f64);
    let mut common=u64::MAX>>(64-observer.points.len());
    for (x,y) in old.keys.windows(2).zip(new.keys.windows(2)){
        let mut work=[([0.,0.],0u8);14];
        work[0]=([0.,1.],0);let mut pending=1;
        while pending>0{
            pending-=1;
            let (u,level)=work[pending];
            if visited>=maximum_checks{
                return Ok(unavailable("signed continuous camera interval check allowance was exhausted"));
            }
            visited+=1;b.charge(128+u64::from(common.count_ones())*160,c)?;
            let report=cell(observer,&a,&z,[x[0],x[1]],[y[0],y[1]],u,common,profile,b,c)?;
            if report.mask.count_ones()as usize>=observer.policy.minimum_visible&&volume(&observer.points,report.mask)?{
                common&=report.mask;certified+=1;
                pixel=pixel.max(report.pixel);depth=depth.max(report.depth);
            }else{
                if level==12{return Ok(unavailable("an actual span could not retain common visible noncoplanar anchors within the signed projection bound"));}
                let middle=(u[0]+u[1])*0.5;
                work[pending]=([middle,u[1]],level+1);
                work[pending+1]=([u[0],middle],level+1);pending+=2;
            }
        }
    }
    Ok(json!({"state":"certified-continuous-affine-camera-projection","matched":true,
        "clockCells":na-1,"certifiedIntervalLeaves":certified,"intervalChecks":visited,
        "sameVisibleCalibrationAnchorOrdinalsThroughout":(0..observer.points.len()).filter(|&i|common&(1u64<<i)!=0).collect::<Vec<_>>(),
        "maximumDirectedEyeDisplacementUpperMetres":eye_bound,"maximumDirectedAxisChordUpper":axis_bound,
        "maximumDirectedClipPlaneDisplacementUpperMetres":clip_bound,
        "maximumDirectedLensDisplacementUpper":lens_bound,"lensDisplacementUnit":if a.perspective{"degrees"}else{"metres"},
        "maximumDirectedAnchorPixelErrorUpperBound":pixel,"maximumDirectedCameraDepthErrorUpperMetres":depth,
        "continuousRasterEquivalence":false,
        "scope":"ideal continuous fixed-basis projection of common world anchors, with directed enclosures of the original and reopened camera curve coefficients"}))
}
