//! Candidate-only semantic binding for actual unseeded visible components.
//! Source image connectivity alone cannot name a feature. Each match also
//! needs mutual uniquely supported overlap with exact independently authored
//! and registered native geometry; ambiguous edge coverage is carried as
//! an interval, not snapped to the most convenient assignment.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

const PPM:u128=1_000_000;
fn count(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: actual registered Character mask extent")?)?)}
fn rows(value:&Value)->Result<&[Value]>{Ok(value.as_array().ok_or("E_TYPE: actual registered Character rows")?.as_slice())}
#[derive(Clone,Copy)]struct Bound{lower:[u64;2],upper:[u64;2]}
fn clears_minimum([n,d]:[u64;2],minimum:u128)->bool{u128::from(n)*PPM>=u128::from(d)*minimum}
fn clears_rival([n,d]:[u64;2],[r,s]:[u64;2],margin:u128)->bool{
    let a=u128::from(n)*u128::from(s);let z=u128::from(r)*u128::from(d);
    a.checked_sub(z).and_then(|v|v.checked_mul(PPM)).zip(u128::from(d).checked_mul(u128::from(s)).and_then(|v|v.checked_mul(margin)))
        .is_some_and(|(x,y)|x>y)
}
fn raster(template:&Value,width:u32,height:u32,b:&mut Budget,c:&AtomicBool)->Result<(image::RgbaImage,u64)>{
    let size=crate::native_program::value_bytes(template,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let memory=size.checked_mul(2).and_then(|v|v.checked_add(2048)).ok_or("E_LIMIT: actual enrolled native plate path copy")?;
    b.reserve(memory)?;b.charge(size,c)?;
    let result=(||->Result<_>{
        let mut path=template.as_object().filter(|v|v.get("closed")==Some(&Value::Bool(true)))
            .ok_or("E_SCOPE: independently authored closed native feature outline")?.clone();
        for key in ["stroke","strokeWidth","widths","opacity","fill","paintResource"]{path.remove(key);}
        path.insert("fill".into(),json!("#ffffffff"));
        let scene=json!({"width":width,"height":height,"paths":[path]});
        let no_assets=|_:&str,_:usize,_:&AtomicBool|->Result<Vec<u8>>{Err("E_PERMISSION: isolated exact enrolled path cannot resolve ambient raster resources".into())};
        let mut work=0;
        let result=crate::neutral_view::rasterize_illustration_observed(&scene,Some([width,height]),&no_assets,c,
            b.max_bytes.saturating_sub(b.live_bytes),b.max_work.saturating_sub(b.work),&mut work);
        b.charge(work,c)?;
        let (image,peak)=result?;
        let image_bytes=u64::try_from(image.as_raw().capacity())?;
        if image.dimensions()!=(width,height)||image_bytes>peak{return Err("E_INTEGRITY: isolated feature path retained the wrong canvas".into());}
        b.reserve(peak)?;b.release(peak-image_bytes);
        Ok((image,image_bytes))
    })();
    b.release(memory);result
}

pub(super) fn observe(observation:&Value,catalog:&Value,canvas:(u32,u32),b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    if catalog["schema"]!="asterion.character-plate-feature-correspondence/1"||catalog["source"]!=observation["source"]||
        catalog["source"]==catalog["prototypeEvidence"]||catalog["extent"]!=json!([canvas.0,canvas.1]){
        return Err("E_BINDING: exact independent Character feature registration".into());
    }
    let minimum=count(&catalog["minimumOverlapPpm"])? as u128;
    let margin=count(&catalog["minimumSeparationPpm"])? as u128;
    if minimum==0||minimum>PPM||margin==0||margin>PPM{return Err("E_TYPE: owned feature overlap and distinction bounds".into());}
    let actual=rows(&observation["regions"])?;
    if actual.is_empty(){
        b.reserve(1024)?;
        return Ok(json!({"state":"unresolved-no-observed-components","assignments":[],"canonicalMutation":false}));
    }
    let prototypes=rows(&catalog["features"])?;
    if prototypes.is_empty(){return Err("E_TYPE: exact registered native feature catalog".into());}
    let (width,height)=(usize::try_from(canvas.0)?,usize::try_from(canvas.1)?);
    let extent=width.checked_mul(height).filter(|v|*v<=u32::MAX as usize).ok_or("E_LIMIT: actual registered feature raster")?;
    let pairs=actual.len().checked_mul(prototypes.len()).ok_or("E_LIMIT: independent Character match cells")?;
    let workspace=u64::try_from(extent)?.checked_mul(8).and_then(|v|v.checked_add((pairs as u64).checked_mul(384)?))
        .and_then(|v|v.checked_add(u64::try_from(actual.len()).ok()?.checked_mul(512)?))
        .ok_or("E_LIMIT: complete Character candidate overlap workspace")?;
    let baseline=b.live_bytes;
    b.reserve(workspace)?;
    let result=(||->Result<Value>{
        let mut owners=vec![usize::MAX;extent];
        let mut sizes=Vec::new();sizes.try_reserve_exact(actual.len())?;
        for (index,row) in actual.iter().enumerate(){
            let mut size=0usize;
            for span in rows(&row["spans"])?{
                let [y,l,r]=rows(span)? else{return Err("E_TYPE: exact actual source region span".into());};
                let row=count(y)?;let l=count(l)?;let r=count(r)?;
                if row>=height||l>=r||r>width{return Err("E_SCOPE: actual source region span outside its canvas".into());}
                b.charge(u64::try_from(r-l)?.checked_mul(8).ok_or("E_LIMIT: actual region overlap work")?,c)?;
                for owner in &mut owners[row*width+l..row*width+r]{
                    if *owner!=usize::MAX{return Err("E_INTEGRITY: unseeded source region spans are not mutually disjoint".into());}
                    *owner=index;size+=1;
                }
            }
            if size==0||size!=count(&row["visiblePixels"])?{return Err("E_INTEGRITY: actual unseeded component area".into());}
            sizes.push(u64::try_from(size)?);
        }
        let mut scores=Vec::<Vec<Bound>>::new();scores.try_reserve_exact(prototypes.len())?;
        let mut identities=std::collections::BTreeSet::new();
        for feature in prototypes{
            let id=feature["feature"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual enrolled feature")?;
            if !identities.insert(id){return Err("E_SCOPE: nonunique enrolled Character feature paths".into());}
            let (mask,image_bytes)=raster(&feature["path"],canvas.0,canvas.1,b,c)?;
            let mut inside=0u64;let mut possible=0u64;
            let mut overlap=vec![[0u64;2];actual.len()];
            for y in 0..height{
                b.charge(u64::try_from(width)?.checked_mul(8).ok_or("E_LIMIT: actual independent raster mask comparison")?,c)?;
                for x in 0..width{
                    let alpha=mask.get_pixel(x as u32,y as u32).0[3];
                    if alpha==0{continue;}
                    possible+=1;
                    if alpha==255{inside+=1;}
                    let owner=owners[y*width+x];
                    if owner!=usize::MAX{
                        overlap[owner][1]+=1;
                        if alpha==255{overlap[owner][0]+=1;}
                    }
                }
            }
            drop(mask);b.release(image_bytes);
            let ranges=overlap.into_iter().zip(&sizes).map(|([lo,hi],actual)|Bound{
                lower:[lo,*actual+possible-lo],
                upper:[hi,*actual+inside-lo],
            }).collect::<Vec<_>>();
            scores.push(ranges);
        }
        let mut assignments=Vec::new();assignments.try_reserve_exact(actual.len())?;
        for(i,row)in actual.iter().enumerate(){
            let mut unique=None;let mut count=0usize;let mut alternatives=Vec::new();
            for(j,column)in scores.iter().enumerate(){
                let own=column[i];
                let scan=actual.len().checked_add(prototypes.len()).ok_or("E_LIMIT: actual Character ambiguity comparison")?;
                b.charge(u64::try_from(scan)?.checked_mul(16).ok_or("E_LIMIT: actual Character ambiguity work")?,c)?;
                let across_features=scores.iter().enumerate().all(|(other,score)|other==j||clears_rival(own.lower,score[i].upper,margin));
                let across_components=column.iter().enumerate().all(|(other,score)|other==i||clears_rival(own.lower,score.upper,margin));
                if clears_minimum(own.lower,minimum)&&across_features&&across_components{count+=1;unique=Some(j);}
                if own.upper[0]>0{
                    alternatives.push(json!({"feature":prototypes[j]["feature"],"overlapLower":own.lower,"overlapUpper":own.upper}));
                }
            }
            let selected=unique.filter(|_|count==1);
            assignments.push(json!({"component":row["localCandidate"],"feature":selected.map(|j|prototypes[j]["feature"].clone()),
                "state":if selected.is_some(){"candidate-registered-visible-feature"}else{"unresolved"},
                "possibleMatches":alternatives}));
        }
        Ok(json!({"state":"independent-visible-candidates","source":catalog["source"],"prototypeEvidence":catalog["prototypeEvidence"],
            "registration":catalog["registration"],"form":catalog["form"],"representation":catalog["representation"],"prototypeDigest":catalog["prototypeDigest"],
            "scope":"unique conservative raster overlap in independently enrolled same-form same-pixel frame",
            "assignments":assignments,"canonicalMutation":false,"hiddenOrUnseenFeaturesAssigned":false}))
    })();
    b.live_bytes=baseline;
    let value=result?;
    let bytes=crate::native_program::value_bytes(&value,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.charge(bytes.div_ceil(16)+1,c)?;b.reserve(bytes)?;Ok(value)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_unseeded_components_need_mutual_unique_observed_feature_overlap(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<23);
        let observation=json!({"source":"actual-observation","regions":[
            {"localCandidate":"one","visiblePixels":4,"spans":[[1,1,3],[2,1,3]]},
            {"localCandidate":"two","visiblePixels":4,"spans":[[1,5,7],[2,5,7]]}]});
        let path=|x:usize|json!({"id":format!("feature-{x}"),"closed":true,"points":[[x,1],[x+2,1],[x+2,3],[x,3]]});
        let mut catalog=json!({"schema":"asterion.character-plate-feature-correspondence/1","source":"actual-observation",
            "prototypeEvidence":"original-independent","extent":[8,4],"minimumOverlapPpm":500000,"minimumSeparationPpm":100000,
            "features":[{"feature":"known-left","path":path(1)},{"feature":"known-right","path":path(5)}]});
        let good=observe(&observation,&catalog,(8,4),&mut b,&c).unwrap();
        assert_eq!(good["assignments"][0]["feature"],"known-left");
        assert_eq!(good["assignments"][1]["feature"],"known-right");
        catalog["features"][1]["path"]=path(1);
        let ambiguous=observe(&observation,&catalog,(8,4),&mut b,&c).unwrap();
        assert_eq!(ambiguous["assignments"][0]["state"],"unresolved");
        assert_eq!(ambiguous["assignments"][1]["state"],"unresolved");
        assert_eq!(ambiguous["canonicalMutation"],false);
    }
}
