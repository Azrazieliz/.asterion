//! Evidence-seeded visible regions; no canonical assignment or occluded fill.
use super::{count,finite,linear_rgb};
use crate::{owned_inference::Budget,Result};
use image::RgbaImage;
use serde_json::{json,Value};
use std::collections::{BTreeMap,VecDeque};
use std::sync::atomic::AtomicBool;

const UNKNOWN:usize=usize::MAX;

fn distance_squared(a:[f64;3],z:[f64;3])->f64{
    (0..3).map(|k|(a[k]-z[k]).powi(2)).sum()
}

pub(super) fn observe(image:&RgbaImage,seeds:&[&Value],root:&str,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let cutoff=finite(&policy["maximumLinearColorDistance"])?;
    let separation=finite(&policy["minimumLinearColorMargin"])?;
    let alpha=u8::try_from(count(policy,"minimumRegionAlpha")?)?;
    let max_spans=count(policy,"maximumSpans")?;
    if !(0.<cutoff&&cutoff<=3_f64.sqrt()&&0.<separation&&separation<=3_f64.sqrt()){
        return Err("E_RANGE: calibrated Character region appearance model".into());
    }
    if seeds.is_empty()||seeds.len()>count(policy,"maximumSeeds")?{return Err("E_LIMIT: actual named region seed scope".into());}
    let width=usize::try_from(image.width())?;let height=usize::try_from(image.height())?;
    let extent=width.checked_mul(height).ok_or("E_LIMIT: real source region pixel domain")?;
    // One label, one queue slot and one visited bit per actual pixel. The
    // worst-case queue is reserved before any propagation begins.
    let scratch=u64::try_from(extent)?.checked_mul(24).and_then(|v|v.checked_add(u64::try_from(seeds.len()).ok()?.checked_mul(320)?))
        .ok_or("E_LIMIT: source region model scratch")?;
    b.reserve(scratch)?;
    let mut retained=0u64;
    let result=(||->Result<Value>{
        let mut names=BTreeMap::<&str,usize>::new();
        let mut centers=Vec::new();centers.try_reserve_exact(seeds.len())?;
        let mut hints=Vec::new();hints.try_reserve_exact(seeds.len())?;
        for seed in seeds{
            b.charge(96,c)?;
            let id=seed["region"].as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_TYPE: actual named region seed")?;
            let coordinates=seed["pixel"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: registered actual region pixel")?;
            let x=u32::try_from(coordinates[0].as_u64().ok_or("E_TYPE: actual region seed x")?)?;
            let y=u32::try_from(coordinates[1].as_u64().ok_or("E_TYPE: actual region seed y")?)?;
            if x>=image.width()||y>=image.height(){return Err("E_RANGE: actual region seed outside source".into());}
            let rgba=image.get_pixel(x,y).0;
            if rgba[3]<alpha{return Err("E_EVIDENCE: actual region seed has insufficient visible coverage".into());}
            let next=names.len();let label=*names.entry(id).or_insert(next);
            let pixel=usize::try_from(y)?.checked_mul(width).and_then(|n|n.checked_add(usize::try_from(x).ok()?))
                .ok_or("E_LIMIT: regional seed index")?;
            centers.push((label,linear_rgb(rgba)));hints.push((label,pixel));
        }
        let mut labels=Vec::new();labels.try_reserve_exact(extent)?;
        let mut scores=vec![f64::INFINITY;names.len()];
        let distance_limit=cutoff*cutoff;
        for row in 0..height{
            b.charge(u64::try_from(width)?.checked_mul(u64::try_from(seeds.len())?.checked_mul(16).and_then(|n|n.checked_add(24))
                .ok_or("E_LIMIT: actual visible region classification rate")?).ok_or("E_LIMIT: actual visible region row work")?,c)?;
            for col in 0..width{
                let rgba=image.get_pixel(col as u32,row as u32).0;
                if rgba[3]<alpha{labels.push(UNKNOWN);continue;}
                let pixel=linear_rgb(rgba);
                scores.fill(f64::INFINITY);
                for (id,center) in &centers{scores[*id]=scores[*id].min(distance_squared(pixel,*center));}
                let mut best=(UNKNOWN,f64::INFINITY);let mut second=f64::INFINITY;
                for (id,&score) in scores.iter().enumerate(){
                    if score<best.1{second=best.1;best=(id,score);}else if score<second{second=score;}
                }
                labels.push(if best.1<=distance_limit&&(second.sqrt()-best.1.sqrt())>=separation{best.0}else{UNKNOWN});
            }
        }
        let mut connected=vec![false;extent];let mut queue=VecDeque::new();queue.try_reserve_exact(extent)?;
        for (id,pixel) in hints{
            if labels[pixel]==id&&!connected[pixel]{connected[pixel]=true;queue.push_back(pixel);}
        }
        while let Some(pixel)=queue.pop_front(){
            b.charge(12,c)?;
            let x=pixel%width;let y=pixel/width;
            let neighbours=[(x>0).then(||pixel-1),(x+1<width).then(||pixel+1),
                (y>0).then(||pixel-width),(y+1<height).then(||pixel+width)];
            for other in neighbours.into_iter().flatten(){
                if labels[other]==labels[pixel]&&!connected[other]{connected[other]=true;queue.push_back(other);}
            }
        }
        let mut spans=vec![Vec::<[usize;3]>::new();names.len()];let mut counts=vec![0usize;names.len()];let mut represented=0usize;
        for y in 0..height{
            b.charge(u64::try_from(width)?.checked_mul(3).ok_or("E_LIMIT: actual region span traversal")?,c)?;
            let mut x=0usize;
            while x<width{
                let index=y*width+x;
                if !connected[index]{x+=1;continue;}
                let id=labels[index];let left=x;x+=1;
                while x<width&&connected[y*width+x]&&labels[y*width+x]==id{x+=1;}
                represented=represented.checked_add(1).ok_or("E_LIMIT: actual region span count")?;
                if represented>max_spans{return Err("E_LIMIT: actual visible region result exceeds its span grant".into());}
                b.reserve(384)?;retained+=384;spans[id].push([y,left,x]);counts[id]+=x-left;
            }
        }
        let unmapped=extent-counts.iter().sum::<usize>();
        let regions=names.into_iter().map(|(name,id)|json!({"region":name,"visiblePixels":counts[id],"spans":spans[id],
            "state":if counts[id]>0{"source-connected-appearance-candidate"}else{"unresolved"}})).collect::<Vec<_>>();
        let output=u64::try_from(regions.len())?.checked_mul(768).and_then(|n|n.checked_add(2048)).ok_or("E_LIMIT: actual region result metadata")?;
        b.reserve(output)?;retained+=output;
        Ok(json!({"schema":"asterion.character-visible-regions/1","source":root,"extent":[width,height],
            "encoding":"row-start-inclusive-end-exclusive","regions":regions,"unmappedPixels":unmapped,
            "connectivity":"actual four-connected seed support; nonseed islands and ambiguous colors stay unmapped",
            "canonicalMutation":false,"occludedPixelsInferred":false}))
    })();
    b.release(scratch);
    if result.is_err(){b.release(retained);}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_seed_connected_unambiguous_actual_pixels_enter_region_candidates(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let source=RgbaImage::from_fn(6,1,|x,_|image::Rgba(match x{0|1|5=>[255,0,0,255],2=>[0,0,0,0],_=>[0,0,255,255]}));
        let red=json!({"region":"cloak","pixel":[0,0]});let blue=json!({"region":"trim","pixel":[3,0]});
        let policy=json!({"maximumSeeds":8,"maximumSpans":8,"maximumLinearColorDistance":0.3,"minimumLinearColorMargin":0.05,"minimumRegionAlpha":255});
        let observed=observe(&source,&[&red,&blue],"actual-root",&policy,&mut b,&c).unwrap();
        assert_eq!(observed["regions"][0]["spans"],json!([[0,0,2]]));
        assert_eq!(observed["regions"][1]["spans"],json!([[0,3,5]]));
        assert_eq!(observed["unmappedPixels"],2);
    }

    #[test]
    fn indistinguishable_seed_labels_are_never_resolved_by_sort_order(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let source=RgbaImage::from_pixel(2,1,image::Rgba([128,25,50,255]));
        let first=json!({"region":"cloak","pixel":[0,0]});let second=json!({"region":"hair","pixel":[1,0]});
        let policy=json!({"maximumSeeds":8,"maximumSpans":8,"maximumLinearColorDistance":0.3,"minimumLinearColorMargin":0.05,"minimumRegionAlpha":255});
        let observed=observe(&source,&[&first,&second],"actual-root",&policy,&mut b,&c).unwrap();
        assert_eq!(observed["unmappedPixels"],2);
        assert!(observed["regions"].as_array().unwrap().iter().all(|region|region["state"]=="unresolved"));
    }

}
