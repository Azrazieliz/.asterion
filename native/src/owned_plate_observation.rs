//! Independent raster-evidence observation for native Character artwork plates.
//! A planar guide defines where to look, not where the edge is. Only a single
//! supported alpha crossing is a fit sample; opaque, occluded or ambiguous
//! probes cannot be promoted to visible contour evidence.
use crate::{owned_inference::Budget, Result};
use image::RgbaImage;
use serde_json::{json, Value};
use sha2::{Digest,Sha256};
use std::sync::atomic::AtomicBool;

fn count(value:&Value,key:&str)->Result<usize>{
    Ok(usize::try_from(value[key].as_u64().filter(|n|*n>0).ok_or_else(||format!("E_TYPE: bounded plate {key}"))?)?)
}
fn finite(value:&Value)->Result<f64>{value.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_TYPE: finite plate coordinate".into())}
fn point(value:&Value)->Result<[f64;2]>{
    let rows=value.as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual planar point")?;
    Ok([finite(&rows[0])?,finite(&rows[1])?])
}
fn lerp(a:[f64;2],b:[f64;2],t:f64)->[f64;2]{[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t]}
fn alpha(image:&RgbaImage,p:[f64;2])->f64{
    let x=p[0].floor()as u32;let y=p[1].floor()as u32;
    let dx=p[0]-f64::from(x);let dy=p[1]-f64::from(y);
    let next_x=x.saturating_add(1).min(image.width()-1);let next_y=y.saturating_add(1).min(image.height()-1);
    let value=|x,y|f64::from(image.get_pixel(x,y).0[3]);
    (1.-dy)*((1.-dx)*value(x,y)+dx*value(next_x,y))+
        dy*((1.-dx)*value(x,next_y)+dx*value(next_x,next_y))
}

fn observe(image:&RgbaImage,probe:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<([f64;2],f64)>>{
    let from=point(&probe["from"])?;let to=point(&probe["to"])?;
    let inside=|[x,y]:[f64;2]|x>=0.&&y>=0.&&x<=f64::from(image.width()-1)&&y<=f64::from(image.height()-1);
    if !inside(from)||!inside(to){return Err("E_RANGE: contour probe exceeds the registered source raster".into());}
    let length=(to[0]-from[0]).hypot(to[1]-from[1]);
    // Use ordered pixel-grid intersections, not a coarse sampling density
    // supplied by the requester. Bilinear alpha is quadratic along each ray
    // segment; add every interior stationary point to expose double roots.
    if length==0.{return Err("E_RANGE: contour probe needs a nonzero span".into());}
    let crossings=((to[0]-from[0]).abs().ceil() as usize)
        .checked_add((to[1]-from[1]).abs().ceil() as usize).and_then(|n|n.checked_add(4)).ok_or("E_LIMIT: plate ray vertices")?;
    if crossings>count(policy,"maximumProbeCells")?{return Err("E_LIMIT: contour probe crosses too many cells".into());}
    let bytes=u64::try_from(crossings.checked_mul(16).ok_or("E_LIMIT: plate ray vertices")?)?;
    b.reserve(bytes)?;b.charge(u64::try_from(crossings)?.checked_mul(64).ok_or("E_LIMIT: plate ray work")?,c)?;
    let result=(||->Result<Option<([f64;2],f64)>>{
        let threshold=finite(&policy["alphaThreshold"])?;
        let contrast=finite(&policy["minimumAlphaContrast"])?;
        let tolerance=finite(&policy["minimumSigmaPixels"])?;
        if !(0.<threshold&&threshold<255.&&0.<contrast&&contrast<=255.&&tolerance>0.){
            return Err("E_RANGE: calibrated contour observation policy".into());
        }
        let mut keys=Vec::new();keys.try_reserve_exact(crossings)?;keys.extend([0.,1.]);
        for axis in 0..2{
            let delta=to[axis]-from[axis];if delta==0.{continue;}
            let low=from[axis].min(to[axis]).floor()as u32;
            let high=from[axis].max(to[axis]).ceil()as u32;
            for k in low..=high{
                b.charge(1,c)?;let t=(f64::from(k)-from[axis])/delta;
                if 0.<t&&t<1.{keys.push(t);}
            }
        }
        keys.sort_unstable_by(f64::total_cmp);keys.dedup();
        let value=|t|alpha(image,lerp(from,to,t))-threshold;
        let endpoints=[value(0.),value(1.)];
        if endpoints[0]*endpoints[1]>=0.||(endpoints[0]-endpoints[1]).abs()<contrast{return Ok(None);}
        let mut bracket=None;
        for pair in keys.windows(2){
            b.charge(64,c)?;
            let l=pair[0];let r=pair[1];let mid=(l+r)*0.5;
            let al=value(l);let am=value(mid);let ar=value(r);
            let quadratic=2.*(al+ar-2.*am);let linear=ar-al-quadratic;
            let vertex=if quadratic.abs()>1.0e-12{(-linear/(2.*quadratic)).clamp(0.,1.)}else{0.};
            let points=[l,l+(r-l)*vertex,r];
            for interval in points.windows(2){
                let a=interval[0];let z=interval[1];if a==z{continue;}
                let fa=value(a);let fz=value(z);
                // Tangency, a plateau or an exact internal grid-vertex hit
                // carries unresolved topology; do not turn it into a count.
                if fa.abs()<1.0e-10||fz.abs()<1.0e-10{return Ok(None);}
                if fa*fz<0.{
                    if bracket.is_some(){return Ok(None);}
                    bracket=Some((a,z,fa));
                }
            }
        }
        let Some((mut left,mut right,sign))=bracket else{return Ok(None)};
        let support=(right-left)*length;
        for _ in 0..32{
            b.charge(8,c)?;
            let t=(left+right)*0.5;let v=value(t);
            if v==0.{left=t;right=t;break;}
            if v.signum()==sign.signum(){left=t;}else{right=t;}
        }
        Ok(Some((lerp(from,to,(left+right)*0.5),(support/12_f64.sqrt()).max(tolerance))))
    })();
    b.release(bytes);
    result
}

pub fn acquire(request:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    b.reserve(4096)?;
    let mut fitted_fields=serde_json::Map::new();
    for field in ["frame","units","width","height","regions","palette","legend"]{
        let value=request.get(field).ok_or("E_TYPE: exact registered plate drawing fields")?;
        b.reserve(crate::native_program::value_bytes(value,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        fitted_fields.insert(field.into(),value.clone());
    }
    let mut output=Value::Object(fitted_fields);
    let Some(sources)=request.get("rasterEvidence") else{return Ok(output)};
    if request["units"]!="px"{return Err("E_TYPE: raster contour observation requires registered pixel coordinates".into());}
    let max_sources=count(policy,"maximumRasterSources")?;
    let max_bytes=count(policy,"maximumRasterBytes")?;
    let max_pixels=count(policy,"maximumRasterPixels")?;
    let source_rows=sources.as_object().filter(|rows|!rows.is_empty()&&rows.len()<=max_sources).ok_or("E_LIMIT: actual plate raster evidence count")?;
    let allowed=policy["evidence"].as_array().ok_or("E_TYPE: authorized plate raster roots")?;
    let expected=(u32::try_from(count(request,"width")?)?,u32::try_from(count(request,"height")?)?);
    let max_regions=count(policy,"maximumRegions")?;
    let regions=output["regions"].as_array_mut().filter(|rows|rows.len()<=max_regions).ok_or("E_LIMIT: plate regions")?;
    let max_segments=count(policy,"maximumSegments")?;
    let max_samples=count(policy,"maximumSamples")?;
    // Precharge ledger details before expanding any supported probe.
    let mut scan_count=0u64;
    for region in regions.iter(){
        let segments=region["segments"].as_array().filter(|rows|rows.len()<=max_segments).ok_or("E_LIMIT: plate segments")?;
        for segment in segments{
            let samples=segment["samples"].as_array().filter(|rows|rows.len()<=max_samples).ok_or("E_LIMIT: plate samples")?;
            b.charge(u64::try_from(samples.len())?,c)?;
            for s in samples{
                if s.get("probe").is_some(){
                    let root=s["evidence"].as_str().ok_or("E_TYPE: contour probe source pin")?;
                    if !source_rows.contains_key(root){return Err("E_EVIDENCE: contour probe raster is missing".into());}
                    scan_count=scan_count.checked_add(1).ok_or("E_LIMIT: plate scan count")?;
                }
            }
        }
    }
    if scan_count==0{return Err("E_EVIDENCE: provided plate raster has no actual contour probes".into());}
    b.reserve(scan_count.checked_mul(2048).ok_or("E_LIMIT: observed contour points")?)?;
    let mut cumulative=0usize;
    for (root,source) in source_rows{
        b.charge(u64::try_from(allowed.len())?.checked_mul(64).ok_or("E_LIMIT: plate authorization work")?,c)?;
        if root.len()!=64||!allowed.iter().any(|e|e.as_str()==Some(root.as_str())){
            return Err("E_EVIDENCE: plate raster root is not authorized".into());
        }
        let source=source["nativeBytes"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: bounded original plate raster")?;
        cumulative=cumulative.checked_add(source.len()).filter(|n|*n<=max_bytes).ok_or("E_LIMIT: cumulative plate raster bytes")?;
        b.reserve(u64::try_from(source.len())?)?;
        let mut bytes=Vec::new();bytes.try_reserve_exact(source.len())?;
        let mut hash=Sha256::new();
        for row in source.chunks(4096){
            b.charge(u64::try_from(row.len())?.checked_mul(8).ok_or("E_LIMIT: prepare plate raster bytes")?,c)?;
            let start=bytes.len();
            for octet in row{bytes.push(u8::try_from(octet.as_u64().ok_or("E_TYPE: plate source octet")?)?);}
            hash.update(&bytes[start..]);
        }
        if format!("{:x}",hash.finalize()).as_str()!=root.as_str(){return Err("E_HASH: actual plate raster evidence differs from its grant".into());}
        // Transparent, registered PNG plates are an explicitly supported input;
        // no color-based segmentation is substituted for opaque originals.
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n"){return Err("E_CAPABILITY: registered contour acquisition requires original PNG evidence".into());}
        let mut at=8usize;
        while at<bytes.len(){
            b.charge(1,c)?;
            let header=bytes.get(at..at.checked_add(8).ok_or("E_LIMIT: plate PNG header")?).ok_or("E_TRUNCATED: plate PNG header")?;
            if &header[4..8]==b"acTL"{return Err("E_CAPABILITY: plate contour input must be an unambiguous still raster".into());}
            let extent=usize::try_from(u32::from_be_bytes(header[..4].try_into()?))?;
            at=at.checked_add(extent).and_then(|n|n.checked_add(12)).filter(|n|*n<=bytes.len()).ok_or("E_TRUNCATED: plate PNG chunk")?;
        }
        let image=crate::owned_video::decode_image(&bytes,image::ImageFormat::Png,max_pixels,max_pixels,Some(expected),b,c)?;
        if image.dimensions()!=expected{return Err("E_TYPE: a plate raster must be registered in the same post-orientation frame".into());}
        let mut matched=false;
        for region in regions.iter_mut(){
            b.charge(1,c)?;
            for segment in region["segments"].as_array_mut().ok_or("E_TYPE: actual plate segments")?{
                let samples=segment["samples"].as_array_mut().ok_or("E_TYPE: actual plate samples")?;
                b.charge(u64::try_from(samples.len())?,c)?;
                for sample in samples{
                    if sample["evidence"].as_str()!=Some(root.as_str()){continue;}
                    let Some(probe)=sample.get("probe") else{continue};
                    matched=true;
                    let measurement=observe(&image,probe,policy,b,c)?;
                    if let Some((position,sigma))=measurement{
                        sample["visibility"]=json!("visible");sample["point"]=json!(position);sample["sigma"]=json!(sigma);
                    }else{
                        sample["visibility"]=json!("unresolved");
                        sample["point"]=Value::Null;sample["sigma"]=Value::Null;
                    }
                    sample["observationMethod"]=json!("single-evidenced-alpha-crossing");
                    sample["frame"]=request["frame"].clone();
                }
            }
        }
        if !matched{return Err("E_EVIDENCE: unused plate raster source".into());}
        let pixels=u64::from(expected.0).checked_mul(u64::from(expected.1)).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: plate raster bytes")?;
        let temporary=u64::try_from(bytes.len())?.checked_add(pixels).ok_or("E_LIMIT: plate decode release")?;
        drop(image);drop(bytes);b.release(temporary);
    }
    Ok(output)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_a_single_supported_visible_alpha_edge_yields_a_planar_point(){
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(1<<20,1<<20);
        let policy=json!({"maximumProbeCells":12,"alphaThreshold":128.,"minimumAlphaContrast":25.,"minimumSigmaPixels":0.1});
        let scan=json!({"from":[0.,0.],"to":[3.,0.]});
        let image=|values:[u8;4]|RgbaImage::from_fn(4,1,|x,_|image::Rgba([1,2,3,values[x as usize]]));
        let (p,sigma)=observe(&image([0,0,255,255]),&scan,&policy,&mut budget,&cancel).unwrap().unwrap();
        assert!((p[0]-(1.+128./255.)).abs()<1.0e-8);
        assert!(sigma>=0.1);
        assert!(observe(&image([0,255,0,255]),&scan,&policy,&mut budget,&cancel).unwrap().is_none());
        assert!(observe(&image([255,255,255,255]),&scan,&policy,&mut budget,&cancel).unwrap().is_none());
        assert!(observe(&image([0,128,255,255]),&scan,&policy,&mut budget,&cancel).unwrap().is_none());
    }
}
