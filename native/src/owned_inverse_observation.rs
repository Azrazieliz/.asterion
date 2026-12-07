//! Actual source-code observations, calibrated noise, and disjoint evidence.
use super::{count,finite,positive,real,reserve,Budget,Evaluation,Policy,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn triple(value:&Value)->Result<[f64;3]>{let row=value.as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual sensor channel extent")?;Ok([real(&row[0])?,real(&row[1])?,real(&row[2])?])}
fn linear(value:f64,encoding:&str)->Result<f64>{if !(0. ..=1.).contains(&value){return Err("E_TYPE: original decoded image code domain".into());}
    match encoding{"linear"=>Ok(value),"sRGB"=>Ok(if value<=0.04045{value/12.92}else{libm::pow((value+0.055)/1.055,2.4)}),_=>Err("E_UNSUPPORTED: uncalibrated source transfer function".into())}}
pub(super) fn admit<'a>(program:&Value,value:&'a Value,b:&mut Budget,c:&AtomicBool)->Result<&'a [Value]>{
    let rows=value.as_array().filter(|v|v.len()>=2&&v.len()<=program["policy"]["maximumViews"].as_u64().unwrap_or(0)as usize).ok_or("E_EVIDENCE: actual fit and held-out source observations")?;
    let maximum=count(&program["policy"]["maximumMeasurements"])?;let maximum_pixels=count(&program["policy"]["maximumObservationPixels"])?;
    reserve(b,rows.len(),512)?;let mut sources=BTreeSet::new();let mut fit=0;let mut held_out=0;let mut measurements=0usize;
    let calibration=&program["calibration"];if calibration["schema"]!="asterion.radiometric-calibration/1"||calibration["evidence"].as_array().is_none_or(|v|v.is_empty()){
        return Err("E_EVIDENCE: actual owned acquired radiometric calibration".into());}
    let _=positive(&calibration["minimumVariance"])?;let low=real(&calibration["clippedLow"])?;let high=real(&calibration["clippedHigh"])?;
    if !(0. ..1.).contains(&low)||high>1.||high<=low{return Err("E_TYPE: calibrated sensor clipping interval".into());}
    for field in ["blackOffset","readNoiseVariance","shotNoiseCoefficient"]{let channel=triple(&calibration[field])?;
        if field!="blackOffset"&&channel.iter().any(|v|*v<0.){return Err("E_TYPE: nonnegative actual noise law".into());}}
    let matrix=calibration["sensorToLinear"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: acquired sensor color transform")?;
    for row in matrix{let _=triple(row)?;}let _=linear(0.5,calibration["encoding"].as_str().ok_or("E_TYPE: source transfer function")?)?;
    for observation in rows{b.charge(1,c)?;let hash=observation["sourceSha256"].as_str().filter(|v|v.len()==64&&v.bytes().all(|c|c.is_ascii_digit()||matches!(c,b'a'..=b'f'))).ok_or("E_TYPE: exact original source digest")?;
        if !sources.insert(hash){return Err("E_EVIDENCE: duplicate originals cannot cross or inflate the calibration partitions".into());}
        match observation["partition"].as_str(){Some("fit")=>fit+=1,Some("held-out")=>held_out+=1,_=>return Err("E_TYPE: preassigned actual evidence partition".into())}
        if observation["calibrationId"]!=calibration["id"]||observation["sourceBound"]!=true||observation["resampled"]!=false{
            return Err("E_EVIDENCE: inverse observations require exact decoded originals and their actual calibration binding".into());}
        let shape=observation["pixels"]["shape"].as_array().filter(|v|v.len()==4&&v[0]==1&&v[1]==3).ok_or("E_TYPE: original RGB NCHW observation")?;
        let width=count(&shape[3])?;let height=count(&shape[2])?;let pixels=width.checked_mul(height).filter(|v|*v>0&&*v<=maximum_pixels).ok_or("E_LIMIT: original calibrated image extent")?;
        if width>count(&program["transport"]["maximumExtent"][0])?||height>count(&program["transport"]["maximumExtent"][1])?{return Err("E_LIMIT: calibrated originals exceed the actual transport extent".into());}
        let values=observation["pixels"]["values"].as_array().filter(|v|v.len()==pixels*3).ok_or("E_TYPE: complete original sensor samples")?;
        let mask=observation["mask"].as_array().filter(|v|v.len()==pixels).ok_or("E_TYPE: exact original observation mask")?;
        for value in mask{if value.as_bool().is_none(){return Err("E_TYPE: Boolean source observation mask".into());}}
        for value in values{b.charge(1,c)?;let value=real(value)?;if !(-1. ..=1.).contains(&value){return Err("E_TYPE: actual decoded signed source code value".into());}}
        measurements=measurements.checked_add(values.len()).ok_or("E_LIMIT: actual inverse sample count")?;
        if measurements>maximum{return Err("E_LIMIT: total calibrated observations".into());}
    }
    if fit==0||held_out==0{return Err("E_EVIDENCE: source-disjoint calibration fit and held-out originals are both required".into());}Ok(rows)
}

pub(super) fn accumulate(program:&Value,observation:&Value,rendered:&Value,exposure:f64,p:&Policy,result:&mut Evaluation,b:&mut Budget,c:&AtomicBool)->Result<()>{
    if exposure<=0.||!exposure.is_finite(){return Err("E_TYPE: actual positive sensor exposure".into());}
    let calibration=&program["calibration"];let encoding=calibration["encoding"].as_str().ok_or("E_TYPE: calibrated original transfer")?;
    let matrix=[triple(&calibration["sensorToLinear"][0])?,triple(&calibration["sensorToLinear"][1])?,triple(&calibration["sensorToLinear"][2])?];
    let black=triple(&calibration["blackOffset"])?;let read=triple(&calibration["readNoiseVariance"])?;let shot=triple(&calibration["shotNoiseCoefficient"])?;
    let minimum=positive(&calibration["minimumVariance"])?;let low=real(&calibration["clippedLow"])?;let high=real(&calibration["clippedHigh"])?;
    let values=observation["pixels"]["values"].as_array().ok_or("E_TYPE: original values")?;let pixels=values.len()/3;
    if rendered["radiance"]["shape"]!=observation["pixels"]["shape"]||rendered["varianceOfMean"]["shape"]!=observation["pixels"]["shape"]{
        return Err("E_TYPE: actual rendered and original sensor coordinate correspondence".into());}
    let predicted=rendered["radiance"]["values"].as_array().filter(|v|v.len()==values.len()).ok_or("E_TYPE: actual complete forward transport")?;
    let variances=rendered["varianceOfMean"]["values"].as_array().filter(|v|v.len()==values.len()).ok_or("E_TYPE: actual transport sample variance")?;
    let mask=observation["mask"].as_array().ok_or("E_TYPE: original mask")?;let mut used=0usize;let before=(result.loss,result.squared,result.excluded);
    let mut largest=(0.,0usize,0usize);let mut maximum_mc=0f64;
    for pixel in 0..pixels{for channel in 0..3{b.charge(32,c)?;let code=(real(&values[channel*pixels+pixel])?+1.)*0.5;
        if mask[pixel]!=true||code<=low||code>=high{result.excluded=result.excluded.checked_add(1).ok_or("E_LIMIT: excluded observation count")?;continue;}
        let observed=linear(code,encoding)?;let noise=finite(read[channel]+shot[channel]*(observed-black[channel]).max(0.)+minimum)?;
        let mut prediction=black[channel];let mut deviation=0.;for source in 0..3{let coefficient=matrix[channel][source]*exposure;
            prediction=finite(prediction+coefficient*real(&predicted[source*pixels+pixel])?)?;
            let variance=real(&variances[source*pixels+pixel])?;if variance<0.{return Err("E_NUMERIC: negative actual Monte Carlo variance".into());}
            // Same-wavelength sensor channels can covary. The triangle bound
            // is valid without pretending these channels are independent.
            deviation=finite(deviation+coefficient.abs()*libm::sqrt(variance))?;
        }
        let residual=finite((prediction-observed)/libm::sqrt(noise))?;let absolute=residual.abs();
        let loss=if absolute<=p.huber{0.5*residual*residual}else{p.huber*(absolute-0.5*p.huber)};
        result.loss=finite(result.loss+loss)?;result.squared=finite(result.squared+residual*residual)?;result.maximum=result.maximum.max(absolute);
        let mc=finite(deviation*deviation/noise)?;result.monte_carlo=result.monte_carlo.max(mc);maximum_mc=maximum_mc.max(mc);
        if used==0||absolute>largest.0{largest=(absolute,pixel,channel);}
        result.measurements=result.measurements.checked_add(1).ok_or("E_LIMIT: inverse measurement count")?;used+=1;
    }}
    if used<count(&program["policy"]["minimumViewMeasurements"])?{return Err("E_EVIDENCE: actual view has insufficient unsaturated calibrated measurements".into());}
    result.views=result.views.checked_add(1).ok_or("E_LIMIT: inverse view count")?;
    let width=count(&observation["pixels"]["shape"][3])?;
    result.per_view.push(json!({"sourceSha256":observation["sourceSha256"],"partition":observation["partition"],"measurements":used,
        "excludedMeasurements":result.excluded-before.2,"robustMeanLoss":(result.loss-before.0)/used as f64,
        "standardizedRms":libm::sqrt((result.squared-before.1)/used as f64),"maximumMonteCarloVarianceRatio":maximum_mc,
        "maximumResidual":{"standardizedAbsolute":largest.0,"x":largest.1%width,"y":largest.1/width,"channel":largest.2},
        "scope":"actual unresampled, selected, opaque and unsaturated original samples"}));Ok(())
}
