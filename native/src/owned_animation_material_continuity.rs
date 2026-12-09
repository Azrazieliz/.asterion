//! Actual committed artwork disocclusion appearance in native material
//! coordinates. Generated completions remain task-local, not canonical.
use super::{count,finite,product,Budget,Result,Value};
use crate::owned_mechanics::interval::Range;
use serde_json::json;
use std::collections::{BTreeMap,BTreeSet};

struct Limits{atlas:usize,window:usize,difference:f64}
impl Limits{
    fn read(value:&Value)->Result<Self>{
        if value["schema"]!="asterion.native-revealed-material-continuity-policy/1"||value.as_object().is_none_or(|v|v.len()!=4){
            return Err("E_SCOPE: signed revealed material continuity policy".into());
        }
        let out=Self{atlas:count(&value["maximumAtlasSamples"])?,window:count(&value["maximumWindowSamples"])?,
            difference:finite(&value["maximumAppearanceDifference"])?};
        if !(1..=1048576).contains(&out.atlas)||!(1..=1048576).contains(&out.window)||!(0. ..=2.).contains(&out.difference){
            return Err("E_SCOPE: bounded revealed material appearance and actual sample population".into());
        }Ok(out)
    }
}
fn digest(value:&Value)->Result<&str>{
    value.as_str().filter(|v|v.len()==64&&v.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
        .ok_or_else(||"E_BINDING: original artwork digest".into())
}
fn label(value:&Value)->Result<&str>{
    value.as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or_else(||"E_BINDING: original material region identity".into())
}
#[derive(Clone,PartialEq,Eq,PartialOrd,Ord)]
struct Key{region:String,occluder:String,position:[u64;2]}
fn key(row:&Value,width:usize,height:usize)->Result<Key>{
    let region=label(&row["region"])?;let occluder=label(&row["originalOccluder"])?;
    if region==occluder{return Err("E_BINDING: separately identified original occluder and revealed material".into());}
    let coords=row["sourceCoordinate"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: source material coordinates")?;
    let x=finite(&coords[0])?;let y=finite(&coords[1])?;
    if x<0.||x>width.saturating_sub(1)as f64||y<0.||y>height.saturating_sub(1)as f64{
        return Err("E_BINDING: actual source material coordinate outside enrolled artwork".into());
    }
    let bits=|v:f64|if v==0.{0}else{v.to_bits()};
    Ok(Key{region:region.into(),occluder:occluder.into(),position:[bits(x),bits(y)]})
}
fn rgba(row:&Value,channels:usize)->Result<Vec<f64>>{
    row.as_array().filter(|v|v.len()==channels).ok_or("E_BINDING: actual revealed material channels")?
        .iter().map(|v|{let v=finite(v)?;if !(-1. ..=1.).contains(&v){return Err("E_BINDING: signed-unit revealed material channel".into());}Ok(v)}).collect()
}
fn fully_visible(sample:&[f64],channels:usize)->bool{channels==3||channels==4&&sample[3]==1.}
struct Entry{first:usize,last:usize,first_sample:Vec<f64>,last_sample:Vec<f64>}
fn difference(a:&[f64],z:&[f64])->Result<f64>{
    let mut largest=0f64;
    for (&a,&z) in a.iter().zip(z){
        let e=Range::exact(a).sub(Range::exact(z));
        if !e.defined{return Err("E_NUMERIC: directed material appearance difference".into());}
        largest=largest.max(e.low.abs().max(e.high.abs()));
    }Ok(largest)
}
pub(super) fn workspace(policy:&Value,input:&Value,prior:&Value,b:&mut Budget<'_>)->Result<u64>{
    let limits=Limits::read(policy)?;
    if input.is_null(){
        if !prior.is_null(){return Err("E_BINDING: artwork material frontier cannot disappear mid-sequence".into());}
        return Ok(0);
    }
    let previous=if prior.is_null(){0}else{prior["entries"].as_array().filter(|v|v.len()<=limits.atlas)
        .ok_or("E_BINDING: bounded authentic prior material atlas")?.len()};
    let frames=input["frames"].as_array().ok_or("E_BINDING: complete material sample frame roster")?;
    let mut samples=0usize;
    for row in frames{
        b.charge(32,0)?;
        samples=samples.checked_add(row["samples"].as_array().ok_or("E_BINDING: actual revealed sample roster")?.len())
            .filter(|n|*n<=limits.window).ok_or("E_LIMIT: revealed material per-window sample grant")?;
    }
    u64::try_from(previous.checked_add(samples).ok_or("E_LIMIT: material atlas workspace extent")?)?
        .checked_mul(4096).and_then(|n|n.checked_add(65536)).ok_or_else(||"E_LIMIT: actual revealed material workspace".into())
}

/// Only compare actual fully opaque visible completion samples, before
/// any claim about material identity. Pigment and layered mixtures are
/// not mistaken for directly observable material appearance. Unobserved
/// source coordinates remain generated and their continuity unestablished.
pub(super) fn observe(policy:&Value,input:&Value,prior:&Value,proposal:&[Value],shape:[usize;4],
    clock:[usize;3],b:&mut Budget<'_>)->Result<(Value,Value)>{
    let limits=Limits::read(policy)?;
    if input.is_null(){
        if !prior.is_null(){return Err("E_BINDING: original artwork material frontier missing".into());}
        return Ok((Value::Null,Value::Null));
    }
    let [channels,frames,width,height]=shape;let [offset,skip,append]=clock;
    if input["schema"]!="asterion.native-artwork-revealed-material-samples/1"||!matches!(channels,3|4)
        ||width==0||height==0||append==0||skip.checked_add(append).is_none_or(|n|n>frames)
        ||proposal.len()!=product(&[channels,frames,height,width])?{
        return Err("E_BINDING: actual revealed artwork committed sample domain".into());
    }
    let source=digest(&input["sourceSha256"])?;
    let plane=product(&[width,height])?;
    let mut atlas=BTreeMap::<Key,Entry>::new();
    if offset==0{
        if !prior.is_null(){return Err("E_BINDING: first artwork window cannot invent prior material observations".into());}
    }else{
        if prior["schema"]!="asterion.native-committed-material-frontier/1"||prior["sourceSha256"]!=source
            ||prior["nextFrame"].as_u64()!=Some(u64::try_from(offset)?)||prior["policy"]!=*policy||prior["extent"]!=json!([channels,height,width]){
            return Err("E_BINDING: exact authenticated material frontier at original global clock".into());
        }
        let rows=prior["entries"].as_array().filter(|v|v.len()<=limits.atlas).ok_or("E_BINDING: retained original material atlas")?;
        for row in rows{
            b.charge(128,0)?;
            let id=key(row,width,height)?;let first=count(&row["firstFrame"])?;let last=count(&row["lastFrame"])?;
            let first_sample=rgba(&row["firstSample"],channels)?;let last_sample=rgba(&row["lastSample"],channels)?;
            if first>last||last>=offset||!fully_visible(&first_sample,channels)||!fully_visible(&last_sample,channels)
                ||difference(&first_sample,&last_sample)?>limits.difference||
                atlas.insert(id,Entry{first,last,first_sample,last_sample}).is_some(){
                return Err("E_BINDING: authentic retained committed appearance samples".into());
            }
        }
    }
    let rows=input["frames"].as_array().ok_or("E_BINDING: complete original material sample roster")?;
    // The producer passes one record per real window frame, including
    // overlap; only the new committed frame interval may change the atlas.
    let origin=offset.checked_sub(skip).ok_or("E_CLOCK: artwork material observation cannot use uncommitted preroll")?;
    if rows.len()<skip+append||rows.len()>frames{return Err("E_BINDING: actual material sample frame coverage".into());}
    let mut total=0usize;let mut comparable=0usize;let mut repeated=0usize;let mut reappeared=0usize;let mut skipped=0usize;
    let mut largest=0f64;
    for (local,row) in rows.iter().enumerate(){
        b.charge(64,0)?;
        let frame=origin.checked_add(local).ok_or("E_LIMIT: material source frame clock")?;
        if count(&row["frame"])?!=frame{return Err("E_BINDING: complete ordered artwork material clock".into());}
        let samples=row["samples"].as_array().ok_or("E_BINDING: actual per-frame material samples")?;
        if count(&row["sampleCount"])?!=samples.len(){return Err("E_BINDING: material sample roster count changed".into());}
        total=total.checked_add(samples.len()).filter(|n|*n<=limits.window).ok_or("E_LIMIT: per-window material sample work")?;
        if local<skip||local>=skip+append{continue;}
        let mut pixels=BTreeSet::new();
        for sample in samples{
            b.charge(192,0)?;
            let index=count(&sample["pixelIndex"])?;
            if index>=plane||!pixels.insert(index)||sample["completionWasGenerated"]!=true{
                return Err("E_BINDING: actual distinct newly revealed output sample incidence".into());
            }
            let id=key(sample,width,height)?;
            let generated=rgba(&sample["completionSample"],channels)?;
            let opacity=finite(&sample["surfaceOpacity"])?;
            if !(0. ..=1.).contains(&opacity){return Err("E_BINDING: actual material surface opacity".into());}
            if opacity!=1.||count(&sample["pigmentOperationCount"])?!=0||!fully_visible(&generated,channels){
                skipped+=1;continue;
            }
            let mut observed=Vec::new();
            for ch in 0..channels{
                let value=finite(&proposal[(ch*frames+local)*plane+index])?;
                if value!=generated[ch]{
                    return Err("E_EVIDENCE: directly visible revealed material sample does not equal actual committed raster".into());
                }
                observed.push(value);
            }
            comparable+=1;
            if let Some(entry)=atlas.get_mut(&id){
                let error=difference(&entry.first_sample,&observed)?.max(difference(&entry.last_sample,&observed)?);
                if error>limits.difference{
                    return Err("E_UNACCEPTED: actual reappearing material differs from retained committed appearance".into());
                }
                largest=largest.max(error);repeated+=1;
                if frame>entry.last.saturating_add(1){reappeared+=1;}
                entry.last=frame;entry.last_sample=observed;
            }else{
                if atlas.len()>=limits.atlas{return Err("E_LIMIT: actual material correspondence atlas grant".into());}
                atlas.insert(id,Entry{first:frame,last:frame,first_sample:observed.clone(),last_sample:observed});
            }
        }
    }
    let entries=atlas.into_iter().map(|(key,value)|json!({"region":key.region,"originalOccluder":key.occluder,
        "sourceCoordinate":key.position.map(f64::from_bits),"firstFrame":value.first,"lastFrame":value.last,
        "firstSample":value.first_sample,"lastSample":value.last_sample})).collect::<Vec<_>>();
    let next=offset.checked_add(append).ok_or("E_LIMIT: material frontier clock")?;
    let observation=json!({"schema":"asterion.native-committed-material-continuity-observation/1",
        "sourceSha256":source,"firstFrame":offset,"frameCount":append,"actualComparableOutputSamples":comparable,
        "actualRepeatedSourceCoordinateComparisons":repeated,"actualMaterialReappearancesAfterVisibilityGap":reappeared,
        "mixedOrPigmentedSamplesNotCompared":skipped,"retainedMaterialCoordinates":entries.len(),
        "maximumDirectedAppearanceDifference":largest,"signedMaximumAppearanceDifference":limits.difference,
        "scope":"fully opaque generated material at identical source coordinates; actual committed raster",
        "noncoincidentCoordinatesNotProved":true,"canonicalHiddenAppearanceProved":false});
    Ok((json!({"schema":"asterion.native-committed-material-frontier/1","sourceSha256":source,"nextFrame":next,
        "extent":[channels,height,width],"policy":policy,"entries":entries}),observation))
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn actual_material_reappears_after_gap_and_inconsistent_completion_fails(){
        let c=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:1<<22,read_bytes:1<<20,output_bytes:1<<20,
            memory_bytes:32<<20,depth:64,branches:10_000},&c);
        let policy=json!({"schema":"asterion.native-revealed-material-continuity-policy/1",
            "maximumAtlasSamples":16,"maximumWindowSamples":16,"maximumAppearanceDifference":0.01});
        let sample=json!({"region":"rear","originalOccluder":"front","sourceCoordinate":[0.,0.],
            "pixelIndex":0,"completionWasGenerated":true,"completionSample":[0.25,0.5,-0.25],
            "surfaceOpacity":1.,"pigmentOperationCount":0});
        let input=json!({"schema":"asterion.native-artwork-revealed-material-samples/1",
            "sourceSha256":"a".repeat(64),"frames":[
            {"frame":0,"sampleCount":1,"samples":[sample.clone()]},
            {"frame":1,"sampleCount":0,"samples":[]}]});
        let values=json!([0.25,0.,0.5,0.,-0.25,0.]);
        let (prior,_)=observe(&policy,&input,&Value::Null,values.as_array().unwrap(),[3,2,1,1],[0,0,2],&mut b).unwrap();
        let mut next=input.clone();
        next["frames"].as_array_mut().unwrap().push(json!({"frame":2,"sampleCount":1,"samples":[sample.clone()]}));
        let next_values=json!([0.25,0.,0.25,0.5,0.,0.5,-0.25,0.,-0.25]);
        let (_,receipt)=observe(&policy,&next,&prior,next_values.as_array().unwrap(),[3,3,1,1],[2,2,1],&mut b).unwrap();
        assert_eq!(receipt["actualRepeatedSourceCoordinateComparisons"],1);
        assert_eq!(receipt["actualMaterialReappearancesAfterVisibilityGap"],1);
        next["frames"][2]["samples"][0]["completionSample"][0]=json!(-0.25);
        assert!(observe(&policy,&next,&prior,next_values.as_array().unwrap(),[3,3,1,1],[2,2,1],&mut b).is_err());
        let mut changed=next_values.clone();changed[2]=json!(-0.25);
        assert!(observe(&policy,&next,&prior,changed.as_array().unwrap(),[3,3,1,1],[2,2,1],&mut b).is_err());
    }
}
