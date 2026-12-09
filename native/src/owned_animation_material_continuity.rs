//! Actual committed artwork disocclusion appearance in native material
//! coordinates. Generated completions remain task-local, not canonical.
use super::{count,finite,product,Budget,Result,Value};
use crate::owned_mechanics::interval::Range;
use serde_json::json;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Copy)]
struct CompositeLimits{visible:f64,uncertainty:f64,laws:usize}
struct Limits{atlas:usize,window:usize,difference:f64,composite:Option<CompositeLimits>}
impl Limits{
    fn read(value:&Value)->Result<Self>{
        let fields=value.as_object().map(|v|v.len());
        let composite=match (value["schema"].as_str(),fields){
            (Some("asterion.native-revealed-material-continuity-policy/1"),Some(4))=>None,
            (Some("asterion.native-revealed-material-continuity-policy/2"),Some(7))=>{
                let visible=finite(&value["minimumEffectiveOpacity"])?;
                let uncertainty=finite(&value["maximumSourceUncertainty"])?;
                let laws=count(&value["maximumPigmentLawsPerSample"])?;
                if visible<=0.||visible>1.||uncertainty<=0.||uncertainty>1.||!(1..=1024).contains(&laws){
                    return Err("E_SCOPE: signed composited appearance observability budget".into());
                }
                Some(CompositeLimits{visible,uncertainty,laws})
            },
            _=>return Err("E_SCOPE: signed revealed material continuity policy".into()),
        };
        let out=Self{atlas:count(&value["maximumAtlasSamples"])?,window:count(&value["maximumWindowSamples"])?,
            difference:finite(&value["maximumAppearanceDifference"])?,composite};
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
struct Entry{first:usize,last:usize,first_sample:Vec<Range>,last_sample:Vec<Range>}
fn intervals(sample:&[f64])->Vec<Range>{sample.iter().copied().map(Range::exact).collect()}
fn retained_sample(row:&Value,channels:usize,composite:Option<CompositeLimits>)->Result<Vec<Range>>{
    if let Some(limits)=composite{
        row.as_array().filter(|v|v.len()==channels).ok_or("E_BINDING: retained material channel intervals")?
            .iter().map(|v|{
                let r=v.as_array().filter(|x|x.len()==2).ok_or("E_BINDING: retained directed source interval")?;
                let r=Range::interval(finite(&r[0])?,finite(&r[1])?);
                if !r.defined||r.low< -1.||r.high>1.||r.sub(Range::exact(r.low)).high>limits.uncertainty{
                    return Err("E_BINDING: retained source uncertainty exceeds acquired observability".into());
                }Ok(r)
            }).collect()
    }else{
        let sample=rgba(row,channels)?;
        if !fully_visible(&sample,channels){return Err("E_BINDING: retained directly visible material sample".into());}
        Ok(intervals(&sample))
    }
}
fn saved_sample(sample:&[Range],composite:bool)->Value{
    if composite{json!(sample.iter().map(|r|[r.low,r.high]).collect::<Vec<_>>())}
    else{json!(sample.iter().map(|r|r.low).collect::<Vec<_>>())}
}
fn difference(a:&[Range],z:&[Range])->Result<f64>{
    let mut largest=0f64;
    for (&a,&z) in a.iter().zip(z){
        let e=a.sub(z);
        if !e.defined{return Err("E_NUMERIC: directed material appearance difference".into());}
        largest=largest.max(e.low.abs().max(e.high.abs()));
    }Ok(largest)
}
fn contains(r:Range,v:f64)->bool{r.defined&&r.low<=v&&v<=r.high}
fn signed_unit(v:&Value)->Result<f64>{
    let v=finite(v)?;
    if !(-1. ..=1.).contains(&v){return Err("E_BINDING: signed-unit committed artwork raster".into());}
    Ok(v)
}
fn compare_composite(sample:&Value,generated:&[f64],observed:&[f64],background:&[f64],
    opacity:f64,limits:CompositeLimits,b:&mut Budget<'_>)->Result<Option<Vec<Range>>>{
    let shared=sample["usesGeneratedBackground"].as_bool().ok_or("E_BINDING: actual compositor background provenance")?;
    let laws=sample["pigmentLaws"].as_array().filter(|v|v.len()<=limits.laws)
        .ok_or("E_LIMIT: actual pigment roster at sampled output")?;
    if laws.len()!=count(&sample["pigmentOperationCount"])?{
        return Err("E_BINDING: actual compositor pigment count".into());
    }
    let one=Range::exact(1.);let zero=Range::exact(0.);let two=Range::exact(2.);
    let alpha=|s:&[f64]|if s.len()==4{Range::exact(s[3]).add(one).div(two)}else{one};
    let fg=Range::exact(opacity).mul(alpha(generated));
    let bg=one.sub(fg).mul(alpha(background));
    let out=fg.add(bg);
    if observed.len()==4&&!contains(out.mul(two).sub(one),observed[3]){
        return Err("E_EVIDENCE: compositor alpha does not equal actual committed output".into());
    }
    if !out.defined{return Err("E_NUMERIC: directed composite alpha".into());}
    if out.high==0.{
        if observed.iter().any(|&v|v!= -1.){return Err("E_EVIDENCE: actual fully transparent sample is not canonical transparent".into());}
        return Ok(None);
    }
    if out.low<=0.{return Ok(None);}
    let mut invertible=fg.low>=limits.visible;
    let mut coefficients=if laws.first().is_some_and(|law|law["operator"]=="add"){[zero;3]}else{[one;3]};
    let mut linear=false;
    for law in laws{
        b.charge(96,0)?;
        let first=&laws[0];
        let op=law["operator"].as_str().ok_or("E_BINDING: original pigment operator")?;
        let units=law["units"].as_str().ok_or("E_BINDING: original pigment units")?;
        if law.as_object().is_none_or(|v|v.len()!=5)||!matches!(op,"add"|"multiply")||
            !matches!(units,"linear-rgb"|"srgb-unit")||
            !matches!(law["boundary"].as_str(),Some("clamp"|"reject"))||
            law["operator"]!=first["operator"]||law["units"]!=first["units"]||law["boundary"]!=first["boundary"]||
            (laws.len()>1&&law["composition"]!=if op=="add"{"additive"}else{"multiplicative"}){
            return Err("E_BINDING: signed compatible original pigment composition".into());
        }
        let values=law["value"].as_array().filter(|v|matches!(v.len(),1|3)).ok_or("E_BINDING: original pigment channel extent")?;
        for (ch,coef) in coefficients.iter_mut().enumerate(){
            let v=Range::exact(finite(&values[if values.len()==1{0}else{ch}])?);
            *coef=if op=="add"{coef.add(v)}else{coef.mul(v)};
        }
        linear|=units=="linear-rgb";
    }
    // Linear-light transfer has nonlinear power terms. Do not treat those
    // samples as independently invertible sRGB or count them as evidence.
    if linear{return Ok(None);}
    let mut result=Vec::with_capacity(observed.len());
    for ch in 0..3{
        let original=Range::exact(generated[ch]);let bg_observed=Range::exact(background[ch]);
        let additive=laws.first().is_some_and(|law|law["operator"]=="add");
        let (m,k)=if additive{(one,coefficients[ch].mul(two))}
            else{(coefficients[ch],coefficients[ch].sub(one))};
        let raw=m.mul(original).add(k);
        if !raw.defined{return Err("E_NUMERIC: finite independent compositor pigment calculation".into());}
        // Forward check independently in the renderer's signed-unit sRGB
        // equation, with directed arithmetic enclosing intermediate rounding.
        let unit=original.add(one).div(two);
        let unit=if additive{unit.add(coefficients[ch])}else{unit.mul(coefficients[ch])};
        let foreground=if laws.is_empty(){original}else{
            if laws[0]["boundary"]=="reject"&&(unit.high<0.||unit.low>1.){
                return Err("E_EVIDENCE: actual pigment crosses original reject boundary".into());
            }
            Range::interval(unit.low.clamp(0.,1.),unit.high.clamp(0.,1.)).mul(two).sub(one)
        };
        let color=fg.mul(foreground).add(bg.mul(bg_observed)).div(out);
        if !contains(color,observed[ch]){
            return Err("E_EVIDENCE: independently recomposed sample differs from actual committed color".into());
        }
        // Saturation destroys inverse information. Recover only the actual
        // locally injective compositor branch. The candidate must not lie on
        // a plateau threshold unless the pigment is exactly the identity.
        // With a shared generated background a negative pigment multiplier
        // can turn the composed law back across its own clipping thresholds,
        // creating another source solution even on a locally sloped branch.
        if (shared&&m.low<0.)||
            (m.low!=1.||m.high!=1.||k.low!=0.||k.high!=0.)&&(raw.low<= -1.||raw.high>=1.){

            invertible=false;
            continue;
        }
        let slope=if shared{fg.mul(m).add(bg)}else{fg.mul(m)};
        let base=if shared{fg.mul(k)}else{fg.mul(k).add(bg.mul(bg_observed))};
        // Bound renderer-vs-affine algebra roundoff at the admitted material
        // evaluation rather than assigning a guessed color tolerance.
        let nominal=fg.mul(raw).add(bg.mul(bg_observed)).div(out);
        let residual=color.sub(nominal);
        let recovered=Range::exact(observed[ch]).sub(residual).mul(out).sub(base).div(slope);
        if !recovered.defined{invertible=false;continue;}
        let recovered=Range::interval(recovered.low.max(-1.),recovered.high.min(1.));
        if !contains(recovered,generated[ch])||recovered.sub(Range::exact(recovered.low)).high>limits.uncertainty{
            invertible=false;continue;
        }
        result.push(recovered);
    }
    if !invertible{return Ok(None);}
    if observed.len()==4{result.push(Range::exact(generated[3]));}
    Ok(Some(result))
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
    let mut samples=0usize;let mut pigment_laws=0usize;
    for row in frames{
        b.charge(32,0)?;
        let roster=row["samples"].as_array().ok_or("E_BINDING: actual revealed sample roster")?;
        samples=samples.checked_add(roster.len()).filter(|n|*n<=limits.window)
            .ok_or("E_LIMIT: revealed material per-window sample grant")?;
        if let Some(calibration)=limits.composite{
            for sample in roster{
                b.charge(12,0)?;
                let laws=sample["pigmentLaws"].as_array().filter(|v|v.len()<=calibration.laws)
                    .ok_or("E_LIMIT: per-sample material pigment observation grant")?;
                pigment_laws=pigment_laws.checked_add(laws.len()).ok_or("E_LIMIT: material pigment work extent")?;
            }
        }
    }
    u64::try_from(previous.checked_add(samples).ok_or("E_LIMIT: material atlas workspace extent")?)?
        .checked_mul(4096).and_then(|n|n.checked_add(u64::try_from(pigment_laws).ok()?.checked_mul(768)?))
        .and_then(|n|n.checked_add(65536)).ok_or_else(||"E_LIMIT: actual revealed material workspace".into())
}

/// Compare directly visible v1 completion samples or v2 source intervals
/// recovered from the actual committed compositor. Ambiguous source colors
/// remain unproved and are not populated from production guesses.
pub(super) fn observe(policy:&Value,input:&Value,prior:&Value,proposal:&[Value],original:&Value,shape:[usize;4],
    clock:[usize;3],b:&mut Budget<'_>)->Result<(Value,Value)>{
    let limits=Limits::read(policy)?;
    if input.is_null(){
        if !prior.is_null(){return Err("E_BINDING: original artwork material frontier missing".into());}
        return Ok((Value::Null,Value::Null));
    }
    let [channels,frames,width,height]=shape;let [offset,skip,append]=clock;
    let v2=limits.composite.is_some();
    let sample_schema=if v2{"asterion.native-artwork-revealed-material-samples/2"}else{"asterion.native-artwork-revealed-material-samples/1"};
    let frontier_schema=if v2{"asterion.native-committed-material-frontier/2"}else{"asterion.native-committed-material-frontier/1"};
    if input["schema"]!=sample_schema||!matches!(channels,3|4)
        ||width==0||height==0||append==0||skip.checked_add(append).is_none_or(|n|n>frames)
        ||proposal.len()!=product(&[channels,frames,height,width])?{
        return Err("E_BINDING: actual revealed artwork committed sample domain".into());
    }
    let source=digest(&input["sourceSha256"])?;
    let plane=product(&[width,height])?;
    let original=if v2{
        if original["shape"]!=json!([1,channels,height,width]){
            return Err("E_BINDING: exact original artwork extent for independent compositor verification".into());
        }
        let count=product(&[channels,plane])?;
        Some(original["values"].as_array().filter(|v|v.len()==count)
            .ok_or("E_BINDING: original artwork samples for independent compositor verification")?)
    }else{None};
    let mut atlas=BTreeMap::<Key,Entry>::new();
    if offset==0{
        if !prior.is_null(){return Err("E_BINDING: first artwork window cannot invent prior material observations".into());}
    }else{
        if prior["schema"]!=frontier_schema||prior["sourceSha256"]!=source
            ||prior["nextFrame"].as_u64()!=Some(u64::try_from(offset)?)||prior["policy"]!=*policy||prior["extent"]!=json!([channels,height,width]){
            return Err("E_BINDING: exact authenticated material frontier at original global clock".into());
        }
        let rows=prior["entries"].as_array().filter(|v|v.len()<=limits.atlas).ok_or("E_BINDING: retained original material atlas")?;
        for row in rows{
            b.charge(128,0)?;
            let id=key(row,width,height)?;let first=count(&row["firstFrame"])?;let last=count(&row["lastFrame"])?;
            let first_sample=retained_sample(&row["firstSample"],channels,limits.composite)?;
            let last_sample=retained_sample(&row["lastSample"],channels,limits.composite)?;
            if first>last||last>=offset
                ||first!=last&&difference(&first_sample,&last_sample)?>limits.difference||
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
    let mut largest=0f64;let mut composited=0usize;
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
            let pigmentation=count(&sample["pigmentOperationCount"])?;
            let mut observed=Vec::with_capacity(channels);
            if let Some(calibration)=limits.composite{
                for ch in 0..channels{
                    let value=signed_unit(&proposal[(ch*frames+local)*plane+index])?;
                    observed.push(value);
                }
                let shared=sample["usesGeneratedBackground"].as_bool().ok_or("E_BINDING: actual compositor background provenance")?;
                let mut background=Vec::with_capacity(channels);
                for ch in 0..channels{
                    background.push(if shared{generated[ch]}else{
                        signed_unit(&original.ok_or("E_BINDING: verified original artwork")?[ch*plane+index])?
                    });
                }
                match compare_composite(sample,&generated,&observed,&background,opacity,calibration,b)?{
                    Some(enclosure)=>{
                        if opacity!=1.||pigmentation!=0||!fully_visible(&generated,channels){composited+=1;}
                        // Keep the inverse enclosure, not the renderer's proposed raw colour.
                        comparable+=1;
                        retain_observation(&mut atlas,id,frame,enclosure,limits.atlas,limits.difference,
                            &mut largest,&mut repeated,&mut reappeared)?;
                    },
                    None=>{skipped+=1;},
                }
                continue;
            }
            if opacity!=1.||pigmentation!=0||!fully_visible(&generated,channels){
                skipped+=1;continue;
            }
            for ch in 0..channels{
                let value=finite(&proposal[(ch*frames+local)*plane+index])?;
                if value!=generated[ch]{
                    return Err("E_EVIDENCE: directly visible revealed material sample does not equal actual committed raster".into());
                }
                observed.push(value);
            }
            comparable+=1;
            retain_observation(&mut atlas,id,frame,intervals(&observed),limits.atlas,limits.difference,
                &mut largest,&mut repeated,&mut reappeared)?;
        }
    }
    let entries=atlas.into_iter().map(|(key,value)|json!({"region":key.region,"originalOccluder":key.occluder,
        "sourceCoordinate":key.position.map(f64::from_bits),"firstFrame":value.first,"lastFrame":value.last,
        "firstSample":saved_sample(&value.first_sample,v2),"lastSample":saved_sample(&value.last_sample,v2)})).collect::<Vec<_>>();
    let next=offset.checked_add(append).ok_or("E_LIMIT: material frontier clock")?;
    let mut observation=json!({"schema":"asterion.native-committed-material-continuity-observation/1",
        "sourceSha256":source,"firstFrame":offset,"frameCount":append,"actualComparableOutputSamples":comparable,
        "actualRepeatedSourceCoordinateComparisons":repeated,"actualMaterialReappearancesAfterVisibilityGap":reappeared,
        "mixedOrPigmentedSamplesNotCompared":skipped,"retainedMaterialCoordinates":entries.len(),
        "maximumDirectedAppearanceDifference":largest,"signedMaximumAppearanceDifference":limits.difference,
        "scope":"fully opaque generated material at identical source coordinates; actual committed raster",
        "noncoincidentCoordinatesNotProved":true,"canonicalHiddenAppearanceProved":false});
    if v2{
        observation["schema"]=json!("asterion.native-committed-material-continuity-observation/2");
        observation["scope"]=json!("task-local generated material at identical source coordinates; observable from actual committed raster under signed sRGB pigment and alpha composition");
        observation["recoveredCompositedSourceSamples"]=json!(composited);
        observation["nonlinearOrNoninvertibleSamplesNotProved"]=json!(skipped);
    }
    Ok((json!({"schema":frontier_schema,"sourceSha256":source,"nextFrame":next,
        "extent":[channels,height,width],"policy":policy,"entries":entries}),observation))
}
fn retain_observation(atlas:&mut BTreeMap<Key,Entry>,id:Key,frame:usize,observed:Vec<Range>,atlas_limit:usize,difference_limit:f64,
    largest:&mut f64,repeated:&mut usize,reappeared:&mut usize)->Result<()>{
    if let Some(entry)=atlas.get_mut(&id){
        let error=difference(&entry.first_sample,&observed)?.max(difference(&entry.last_sample,&observed)?);
        if error>difference_limit{
            return Err("E_UNACCEPTED: actual reappearing material differs from retained committed appearance".into());
        }
        *largest=(*largest).max(error);*repeated+=1;
        if frame>entry.last.saturating_add(1){*reappeared+=1;}
        entry.last=frame;entry.last_sample=observed;
    }else{
        if atlas.len()>=atlas_limit{return Err("E_LIMIT: actual material correspondence atlas grant".into());}
        atlas.insert(id,Entry{first:frame,last:frame,first_sample:observed.clone(),last_sample:observed});
    }
    Ok(())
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
        let (prior,_)=observe(&policy,&input,&Value::Null,values.as_array().unwrap(),&Value::Null,[3,2,1,1],[0,0,2],&mut b).unwrap();
        let mut next=input.clone();
        next["frames"].as_array_mut().unwrap().push(json!({"frame":2,"sampleCount":1,"samples":[sample.clone()]}));
        let next_values=json!([0.25,0.,0.25,0.5,0.,0.5,-0.25,0.,-0.25]);
        let (_,receipt)=observe(&policy,&next,&prior,next_values.as_array().unwrap(),&Value::Null,[3,3,1,1],[2,2,1],&mut b).unwrap();
        assert_eq!(receipt["actualRepeatedSourceCoordinateComparisons"],1);
        assert_eq!(receipt["actualMaterialReappearancesAfterVisibilityGap"],1);
        next["frames"][2]["samples"][0]["completionSample"][0]=json!(-0.25);
        assert!(observe(&policy,&next,&prior,next_values.as_array().unwrap(),&Value::Null,[3,3,1,1],[2,2,1],&mut b).is_err());
        let mut changed=next_values.clone();changed[2]=json!(-0.25);
        assert!(observe(&policy,&next,&prior,changed.as_array().unwrap(),&Value::Null,[3,3,1,1],[2,2,1],&mut b).is_err());
    }
}

#[cfg(test)]
mod compositor_tests{
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn actual_cross_window_opacity_pigment_changes_preserve_only_observable_material(){
        let c=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:1<<22,read_bytes:1<<20,output_bytes:1<<20,
            memory_bytes:32<<20,depth:64,branches:10_000},&c);
        let policy=json!({"schema":"asterion.native-revealed-material-continuity-policy/2",
            "maximumAtlasSamples":16,"maximumWindowSamples":16,"maximumAppearanceDifference":0.001,
            "minimumEffectiveOpacity":0.1,"maximumSourceUncertainty":0.000001,"maximumPigmentLawsPerSample":6});
        let original=json!({"shape":[1,3,1,2],"values":[-0.5,0.5,-0.5,0.5,-0.5,0.5]});
        let sample=json!({"region":"rear","originalOccluder":"front","sourceCoordinate":[0.25,0.],
            "pixelIndex":0,"completionWasGenerated":true,"completionSample":[0.25,0.25,0.25],
            "surfaceOpacity":0.5,"usesGeneratedBackground":false,"pigmentOperationCount":1,
            "pigmentLaws":[{"value":[0.125],"units":"srgb-unit","operator":"add","boundary":"clamp","composition":"exclusive"}]});
        let initial=json!({"schema":"asterion.native-artwork-revealed-material-samples/2",
            "sourceSha256":"a".repeat(64),"frames":[
            {"frame":0,"sampleCount":1,"samples":[sample.clone()]},
            {"frame":1,"sampleCount":0,"samples":[]}]});
        let first_pixels=json!(vec![0.;12]);
        let (prior,receipt)=observe(&policy,&initial,&Value::Null,first_pixels.as_array().unwrap(),&original,[3,2,2,1],[0,0,2],&mut b).unwrap();
        assert_eq!(receipt["recoveredCompositedSourceSamples"],1);
        let mut changed_output=sample;
        changed_output["pixelIndex"]=json!(1);
        changed_output["surfaceOpacity"]=json!(0.25);
        changed_output["pigmentLaws"][0]["value"]=json!([-0.125]);
        let mut resumed=initial.clone();
        resumed["frames"].as_array_mut().unwrap().push(json!({"frame":2,"sampleCount":1,"samples":[changed_output]}));
        let pixels=|last:f64|json!([0.,0.,0.,0.,0.,last,0.,0.,0.,0.,0.,last,0.,0.,0.,0.,0.,last]);
        let actual=pixels(0.375);
        let (_,receipt)=observe(&policy,&resumed,&prior,actual.as_array().unwrap(),&original,[3,3,2,1],[2,2,1],&mut b).unwrap();
        assert_eq!(receipt["actualMaterialReappearancesAfterVisibilityGap"],1);
        assert!(observe(&policy,&resumed,&prior,pixels(0.3125).as_array().unwrap(),&original,[3,3,2,1],[2,2,1],&mut b).is_err());
        resumed["frames"][2]["samples"][0]["completionSample"]=json!([0.,0.,0.]);
        // Both independently recomposited output colors are legitimate; the
        // final false material colour still cannot pass across the gap.
        assert!(observe(&policy,&resumed,&prior,pixels(0.3125).as_array().unwrap(),&original,[3,3,2,1],[2,2,1],&mut b).is_err());
        resumed["frames"][2]["samples"][0]["pigmentLaws"][0]["value"]=json!([1.]);
        let (_,skip)=observe(&policy,&resumed,&prior,pixels(0.625).as_array().unwrap(),&original,[3,3,2,1],[2,2,1],&mut b).unwrap();
        assert_eq!(skip["nonlinearOrNoninvertibleSamplesNotProved"],1);
        assert_eq!(skip["actualMaterialReappearancesAfterVisibilityGap"],0);
    }
}
