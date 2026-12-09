//! Exact original-resolution region statistics without a full decoded raster.
//! All samples come through the already authorized authenticated tile reader.
//! Weighted order statistics preserve the complete empirical distribution;
//! neither downsampling nor approximate histogram bins are used.
use super::{condition,positive,extent};
use crate::{operative::Budget,Result};
use serde_json::{json,Value};
use std::collections::BTreeMap;

const ENTRY_BYTES:u64=128;
const RUN_BYTES:u64=192;
const UNASSIGNED:usize=usize::MAX;

struct Region{
    hist:[BTreeMap<u64,u64>;5],
    runs:Vec<[u64;2]>,
    count:u64,
}
impl Region{
    fn new()->Self{Self{hist:std::array::from_fn(|_|BTreeMap::new()),runs:Vec::new(),count:0}}
}
fn admit(held:&mut u64,n:u64,cap:u64)->Result<()>{
    *held=held.checked_add(n).filter(|v|*v<=cap).ok_or("E_RESOURCE_EXHAUSTED: exact region statistics and source support")?;
    Ok(())
}
fn add(hist:&mut BTreeMap<u64,u64>,value:f64,held:&mut u64,cap:u64,b:&mut Budget<'_>)->Result<()>{
    if !value.is_finite()||!(0.0..=1.0).contains(&value){return Err("E_TYPE: finite measured source code value".into());}
    let key=if value==0.0{0}else{value.to_bits()};
    b.charge(u64::from(usize::BITS-(hist.len().max(1)).leading_zeros())*2+1,0)?;
    if let Some(count)=hist.get_mut(&key){*count=count.checked_add(1).ok_or("E_LIMIT: source sample count")?;}
    else{admit(held,ENTRY_BYTES,cap)?;hist.insert(key,1);}
    Ok(())
}
fn quantile(values:&[(f64,u64)],count:u64,p:f64,b:&mut Budget<'_>)->Result<Option<f64>>{
    if count==0{return Ok(None);}
    let position=p*(count-1)as f64;
    let lower=position.floor()as u64;
    let upper=lower.saturating_add(1).min(count-1);
    let mut offset=0u64;let mut left=None;let mut right=None;
    for &(value,n) in values{
        b.charge(1,0)?;
        let end=offset.checked_add(n).ok_or("E_LIMIT: weighted sample extent")?;
        if lower>=offset&&lower<end{left=Some(value);}
        if upper>=offset&&upper<end{right=Some(value);break;}
        offset=end;
    }
    let left=left.ok_or("E_INTEGRITY: missing lower observed sample")?;
    let right=right.ok_or("E_INTEGRITY: missing upper observed sample")?;
    Ok(Some(left+(right-left)*(position-lower as f64)))
}
fn robust(hist:&BTreeMap<u64,u64>,probabilities:&[f64],cap:u64,b:&mut Budget<'_>)->Result<Value>{
    let bytes=(hist.len()as u64).checked_mul(64).ok_or("E_LIMIT: weighted statistic workspace")?;
    if bytes>cap{return Err("E_RESOURCE_EXHAUSTED: exact weighted statistic workspace".into());}
    let mut values=Vec::new();values.try_reserve_exact(hist.len())?;
    let mut count=0u64;
    for (&key,&n) in hist{b.charge(1,0)?;values.push((f64::from_bits(key),n));count=count.checked_add(n).ok_or("E_LIMIT: statistic count")?;}
    let median=quantile(&values,count,0.5,b)?;
    let mut quantiles=Vec::new();quantiles.try_reserve_exact(probabilities.len())?;
    for &p in probabilities{quantiles.push(quantile(&values,count,p,b)?);}
    let deviation=if let Some(median)=median{
        let work=(values.len()as u64).checked_mul(u64::from(usize::BITS-values.len().max(1).leading_zeros())+2).ok_or("E_LIMIT: weighted deviation ordering")?;
        b.charge(work,0)?;
        for (v,_) in &mut values{*v=(*v-median).abs();}
        values.sort_unstable_by(|a,b|a.0.total_cmp(&b.0));
        quantile(&values,count,0.5,b)?
    }else{None};
    Ok(json!({"count":count,"median":median,"quantiles":quantiles,"medianAbsoluteDeviation":deviation}))
}
fn finite(v:&Value,low:f64,high:f64)->Result<f64>{
    v.as_f64().filter(|n|n.is_finite()&&*n>=low&&*n<=high).ok_or_else(||"E_TYPE: source measurement policy".into())
}
fn source_code(v:&Value)->Result<f64>{
    let code=v.as_u64().filter(|n|*n<=65535).ok_or("E_INTEGRITY: expanded native source code")?;
    // The acquired E08 code-value measurement convention is normalized
    // decoded RGBA8, not linear-light radiance and not a resized RGB sample.
    let encoded=((code+128)/257)as u8;
    let signed=f32::from(encoded)/127.5-1.0;
    Ok((f64::from(signed)+1.0)/2.0)
}
fn cell(x:u64,source:u64,mask:u64)->Result<usize>{
    Ok(usize::try_from(((u128::from(x)*2+1)*u128::from(mask))/(u128::from(source)*2))?)
}
pub(crate) fn measure<'b>(q:&Value,info:&Value,b:&mut Budget<'b>,
    mut read:impl FnMut(u64,u64,&mut Budget<'b>)->Result<Vec<u8>>)->Result<Value>{
    b.check()?;
    let maximum=positive(q,"maximumPixels")?;
    let [mh,mw]=extent::<2>(&q["maskShape"],"mask height and width")?;
    if mh==0||mw==0{return Err("E_TYPE: positive mask shape".into());}
    let mask_count=u64::from(mh)*u64::from(mw);
    if mask_count>maximum{return Err("E_LIMIT: mask extent".into());}
    let cores=q["cores"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual disjoint region cores")?;
    if cores.len()as u64>positive(q,"maximumRegions")?{return Err("E_LIMIT: measured regions".into());}
    let minimum=positive(q,"minimumPixels")?;
    let opacity=finite(&q["opacityThreshold"],0.0,1.0)?;
    let chromatic=finite(&q["minimumChromaticSum"],0.0,3.0)?;
    if chromatic<=0.0{return Err("E_TYPE: positive chromatic support".into());}
    let p=q["quantiles"].as_array().filter(|p|!p.is_empty()).ok_or("E_TYPE: quantile positions")?;
    let total=b.limits.memory_bytes;
    let input=crate::native_program::value_bytes(q,total,0)?;
    let input_cost=input.checked_mul(2).ok_or("E_LIMIT: measurement input")?;
    let available=total.checked_sub(input_cost).ok_or("E_RESOURCE_EXHAUSTED: measurement input")?;
    let tile_cap=available/2;
    let statistic_cap=available/4;
    let result_cap=available-statistic_cap-tile_cap;
    let mut held=0;
    let region_cost=(cores.len()as u64).checked_mul(1024).ok_or("E_LIMIT: region state")?;
    let result_base=(cores.len()as u64).checked_mul((p.len()as u64).checked_mul(512).and_then(|v|v.checked_add(8192)).ok_or("E_LIMIT: statistic result shape")?).ok_or("E_LIMIT: statistic result shape")?;
    admit(&mut held,mask_count.checked_mul(8).ok_or("E_LIMIT: region map")?,statistic_cap)?;
    admit(&mut held,region_cost,statistic_cap)?;
    admit(&mut held,(p.len()as u64).checked_mul(16).ok_or("E_LIMIT: quantile positions")?,statistic_cap)?;
    if result_base>result_cap||tile_cap<1<<20{return Err("E_RESOURCE_EXHAUSTED: disjoint tile, exact statistics, and output grants".into());}
    let mut probabilities=Vec::new();probabilities.try_reserve_exact(p.len())?;
    for v in p{let n=finite(v,0.0,1.0)?;if probabilities.last().is_some_and(|last|*last>=n){return Err("E_TYPE: ordered distinct quantile positions".into());}probabilities.push(n);}
    let mut owners=Vec::new();owners.try_reserve_exact(usize::try_from(mask_count)?)?;
    owners.resize(usize::try_from(mask_count)?,UNASSIGNED);
    for (region,core) in cores.iter().enumerate(){
        let mut previous=None;
        for v in core.as_array().ok_or("E_TYPE: exact eroded region support")?{
            b.charge(1,0)?;
            let index=v.as_u64().filter(|i|*i<mask_count).ok_or("E_SCOPE: region core index")?;
            if previous.is_some_and(|p|p>=index)||owners[index as usize]!=UNASSIGNED{return Err("E_CONFLICT: region cores overlap or are not ordered".into());}
            owners[index as usize]=region;previous=Some(index);
        }
    }
    let mut regions=Vec::new();regions.try_reserve_exact(cores.len())?;
    for _ in cores{regions.push(Region::new());}
    let mut tile_q=json!({"codec":q["codec"],"maximumPixels":maximum,"maximumSourceBytes":q["maximumSourceBytes"],
        "conditioningChannels":4,"mode":"exact-source-tile","origin":[0,0],"conditioningExtent":[1,1],"window":null});
    let probe=b.with_memory_cap(tile_cap,|b|condition(&tile_q,info,b,&mut read))?;
    let w=positive(&probe["native"],"width")?;let h=positive(&probe["native"],"height")?;
    let pixels=w.checked_mul(h).filter(|n|*n<=maximum).ok_or("E_LIMIT: complete original pixel extent")?;
    let digest=probe["sourceSha256"].clone();
    if digest!=info["sha256"]||q["sourceSha256"]!=digest||q["sourceExtent"]!=json!([h,w]){
        return Err("E_INTEGRITY: measurement source identity or extent changed".into());
    }
    let depth=probe["native"]["sourceBitDepth"].clone();drop(probe);
    // Wide sources are processed in one-row horizontal stripes. Narrow
    // sources admit multiple complete rows per tile. The resulting runs are
    // globally ordered, exact, and independent of chosen tile dimensions.
    let tile_pixels=(tile_cap/4096).max(1).min(pixels);
    let tw=w.min(tile_pixels);
    let th=if tw==w{(tile_pixels/tw).max(1).min(h)}else{1};
    let mut run_cost=0u64;
    let mut y=0;
    while y<h{
        let ch=th.min(h-y);let mut x=0;
        while x<w{
            b.check()?;
            let cw=tw.min(w-x);let n=usize::try_from(cw*ch)?;
            tile_q["origin"]=json!([x,y]);tile_q["conditioningExtent"]=json!([cw,ch]);
            let tile=b.with_memory_cap(tile_cap,|b|condition(&tile_q,info,b,&mut read))?;
            if tile["sourceSha256"]!=digest||tile["native"]["width"]!=w||tile["native"]["height"]!=h||
                tile["native"]["conditioning"]["validExtent"]!=json!([cw,ch])||
                tile["sourcePixels"]["shape"]!=json!([1,4,ch,cw]){
                return Err("E_INTEGRITY: original region tile identity or coverage".into());
            }
            let values=tile["sourcePixels"]["values"].as_array().filter(|v|v.len()==4*n).ok_or("E_INTEGRITY: exact source tile codes")?;
            for dy in 0..ch{
                let my=cell(y+dy,h,u64::from(mh))?;
                for dx in 0..cw{
                    b.charge(1,0)?;
                    let mx=cell(x+dx,w,u64::from(mw))?;
                    let owner=owners[my*mw as usize+mx];
                    if owner==UNASSIGNED{continue;}
                    let i=usize::try_from(dy*cw+dx)?;
                    if source_code(&values[3*n+i])?<opacity{continue;}
                    let row=&mut regions[owner];
                    let index=(y+dy)*w+x+dx;
                    if let Some(last)=row.runs.last_mut().filter(|last|last[1]==index){last[1]+=1;}
                    else{
                        admit(&mut held,RUN_BYTES,statistic_cap)?;
                        admit(&mut run_cost,RUN_BYTES,result_cap-result_base)?;
                        row.runs.try_reserve(1)?;row.runs.push([index,index+1]);
                    }
                    row.count=row.count.checked_add(1).ok_or("E_LIMIT: region sample count")?;
                    let rgb=[source_code(&values[i])?,source_code(&values[n+i])?,source_code(&values[2*n+i])?];
                    for j in 0..3{add(&mut row.hist[j],rgb[j],&mut held,statistic_cap,b)?;}
                    let sum=rgb[0]+rgb[1]+rgb[2];
                    if sum>=chromatic{
                        for j in 0..2{add(&mut row.hist[3+j],rgb[j]/sum,&mut held,statistic_cap,b)?;}
                    }
                }
            }
            drop(tile);x+=cw;
        }
        y+=ch;
    }
    drop(owners);
    let mut rows=Vec::new();rows.try_reserve_exact(regions.len())?;
    for (region,row) in regions.into_iter().enumerate(){
        let mut statistics=Vec::with_capacity(5);
        for hist in &row.hist{statistics.push(robust(hist,&probabilities,tile_cap,b)?);}
        rows.push(json!({"region":region,"sourcePixelCount":row.count,"sourcePixelRuns":row.runs,
            "color":{"space":"actual-decoded-code-values","sampleConvention":"normalized-decoded-rgba8",
            "sourceBitDepth":depth,"quantilePositions":probabilities,"channels":&statistics[..3],"chromaticity":&statistics[3..],
            "status":if row.count>=minimum{"observed-inferred"}else{"insufficient-evidence"}}}));
    }
    b.check()?;
    Ok(json!({"sourceSha256":digest,"sourceExtent":[h,w],"regions":rows,"completeOriginalCoverage":true,
        "fullDecodedRasterRetained":false,"supportEncoding":"sorted-half-open-source-pixel-runs",
        "originalResourcePreserved":true}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn weighted_quantile_preserves_repeated_samples(){
        let cancel=std::sync::atomic::AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:100000,read_bytes:100000,output_bytes:100000,memory_bytes:100000,depth:64,branches:100000},&cancel);
        let values=[(0.0,1),(0.5,2),(1.0,1)];
        assert_eq!(quantile(&values,4,0.25,&mut b).unwrap(),Some(0.375));
        assert_eq!(quantile(&values,4,0.5,&mut b).unwrap(),Some(0.5));
        assert_eq!(quantile(&values,4,0.75,&mut b).unwrap(),Some(0.625));
    }
}
