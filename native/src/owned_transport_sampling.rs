//! Retained radiometric sufficient statistics and deterministic semantic stages.
//! An independent pilot stream selects each pixel's fixed production count.
//! Pilot observations never enter its reported production mean, avoiding the
//! optional-stopping bias of stopping on that same mean's estimated error.
use super::{count,real,reserve,Budget,Result,Rng};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::sync::atomic::AtomicBool;

pub(super) struct Sample{pub value:[f64;3],pub primary:Option<usize>,pub bounces:usize,pub depth_limited:bool}
pub(super) struct Output{
    pub average:Vec<f64>,pub variance:Vec<f64>,pub counts:Vec<usize>,pub checkpoint:Option<Value>,
    pub paths:u64,pub bounces:u64,pub depth_limited:u64,pub pilot_paths:u64,pub stage_paths:u64,pub sampling_complete:bool,pub resumed:bool,
}
struct Adaptive{pilot:usize,minimum:usize,maximum:usize,absolute:f64,relative:f64,multiplier:f64,boundary:usize}
struct Pixel{count:usize,mean:[f64;3],m2:[f64;3],counter:u64,pilot_count:usize,pilot_mean:[f64;3],pilot_m2:[f64;3],pilot_counter:u64,target:usize,first:Option<usize>,boundary:bool}
impl Pixel{fn new()->Self{Self{count:0,mean:[0.;3],m2:[0.;3],counter:0,pilot_count:0,pilot_mean:[0.;3],pilot_m2:[0.;3],pilot_counter:0,target:0,first:None,boundary:false}}}
fn adaptive(program:&Value,samples:usize)->Result<Option<Adaptive>>{
    let Some(value)=program.get("adaptive")else{return Ok(None);};let policy=Adaptive{pilot:count(&value["pilotSamples"])?,minimum:count(&value["minimumSamples"])?,maximum:count(&value["maximumSamples"])?,
        absolute:real(&value["absoluteError"])?,relative:real(&value["relativeError"])?,multiplier:real(&value["errorMultiplier"])?,boundary:count(&value["boundaryMinimumSamples"])?};
    if policy.pilot<2||policy.minimum<2||policy.maximum<policy.minimum||policy.maximum>samples||policy.absolute<0.||policy.relative<0.||policy.multiplier<=0.||policy.boundary<policy.minimum||policy.boundary>policy.maximum{
        return Err("E_TYPE: explicit physical adaptive pilot and production policy".into());}Ok(Some(policy))
}
fn digest_piece(hash:&mut Sha256,value:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let available=b.max_bytes.saturating_sub(b.live_bytes);let(native,encoded)=crate::native_program::canonical_extent(value,available,0)?;
    let bytes=native.checked_mul(2).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: transport binding scratch")?;
    b.reserve(bytes)?;let result=(||->Result<()>{b.charge(native.checked_add(encoded).ok_or("E_LIMIT: transport binding work")?,c)?;let actual=crate::operative::canonical(value)?;
        if actual.len()as u64>encoded{return Err("E_INVARIANT: transport canonical extent".into());}hash.update((actual.len()as u64).to_le_bytes());hash.update(actual);Ok(())})();b.release(bytes);result
}
fn binding(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<String>{
    let mut hash=Sha256::new();hash.update(b"asterion-owned-radiometric-checkpoint-binding-v1\0");digest_piece(&mut hash,program,b,c)?;
    for role in["sceneInput","cameraInput","extentInput"]{let key=program[role].as_str().ok_or("E_TYPE: physical checkpoint source role")?;digest_piece(&mut hash,&inputs[key],b,c)?;}
    digest_piece(&mut hash,&inputs["seed"],b,c)?;Ok(format!("{:x}",hash.finalize()))
}
fn rng(seed:[u8;32],pixel:usize,pilot:bool,counter:u64)->Rng{let mut hash=Sha256::new();hash.update(seed);hash.update((pixel as u64).to_le_bytes());if pilot{hash.update(b"independent-adaptive-pilot-v1");}Rng{seed:hash.finalize().into(),counter}}
fn moments(mean:&mut[f64;3],m2:&mut[f64;3],count:usize,value:[f64;3])->Result<()>{for channel in 0..3{if !value[channel].is_finite(){return Err("E_NUMERIC: radiometric sample overflow".into());}
    let delta=value[channel]-mean[channel];mean[channel]+=delta/count as f64;m2[channel]+=delta*(value[channel]-mean[channel]);
    if !mean[channel].is_finite()||!m2[channel].is_finite()||m2[channel]<0.{return Err("E_NUMERIC: radiometric moments outside their admitted domain".into());}}Ok(())}
fn target(pixel:&Pixel,policy:&Adaptive)->Result<usize>{
    let mut count=policy.minimum;
    for channel in 0..3{let tolerance=policy.absolute+policy.relative*pixel.pilot_mean[channel].abs();let variance=pixel.pilot_m2[channel]/(policy.pilot-1)as f64;
        if !tolerance.is_finite()||!variance.is_finite(){return Err("E_NUMERIC: actual adaptive error planning overflow".into());}
        let wanted=if tolerance==0.{if variance==0.{policy.minimum}else{policy.maximum}}else{
            let scaled=(libm::sqrt(variance)/tolerance)*policy.multiplier;let desired=scaled*scaled;
            if !desired.is_finite()||desired>=policy.maximum as f64{policy.maximum}else{libm::ceil(desired)as usize}};
        count=count.max(wanted);
    }if pixel.boundary{count=count.max(policy.boundary);}Ok(count.min(policy.maximum))
}
fn triple(source:&Value,index:usize)->Result<[f64;3]>{let row=source.as_array().and_then(|rows|rows.get(index)).and_then(Value::as_array).filter(|v|v.len()==3).ok_or("E_TYPE: complete checkpoint channel tuple")?;Ok([real(&row[0])?,real(&row[1])?,real(&row[2])?])}
fn item<'a>(source:&'a Value,key:&str,index:usize)->Result<&'a Value>{source[key].as_array().and_then(|v|v.get(index)).ok_or_else(||"E_TYPE: complete checkpoint pixel column".into())}
pub(super) fn run(program:&Value,inputs:&Value,width:usize,height:usize,samples:usize,seed:[u8;32],b:&mut Budget,c:&AtomicBool,
    mut sample:impl FnMut(usize,&mut Rng,&mut Budget,&AtomicBool)->Result<Sample>)->Result<Output>{
    let policy=adaptive(program,samples)?;let role=program.get("checkpointInput").map(|v|v.as_str().ok_or("E_TYPE: native checkpoint input role")).transpose()?;
    let stage_limit=program.get("maximumSamplesPerStage").map(count).transpose()?;
    if stage_limit.is_some()!=role.is_some()||stage_limit==Some(0){return Err("E_TYPE: bounded radiometric stages require an explicit checkpoint role and positive sample extent".into());}
    if role.is_some_and(|role|role=="seed"||["sceneInput","cameraInput","extentInput"].iter().any(|key|program[*key].as_str()==Some(role))){return Err("E_TYPE: checkpoint role must not replace an actual physical input".into());}
    let pixels=width.checked_mul(height).ok_or("E_LIMIT: radiometric pixel count")?;reserve(b,pixels,std::mem::size_of::<Pixel>())?;
    // Columnar checkpoint values, output means/variances, and their typed
    // construction coexist until the result is returned. The conservative
    // source allocation policy is separate from later measured peak evidence.
    reserve(b,pixels,2048)?;b.reserve(32768)?;let mut states=Vec::new();states.try_reserve_exact(pixels)?;states.resize_with(pixels,Pixel::new);
    let binding=if role.is_some(){Some(binding(program,inputs,b,c)?)}else{None};
    let checkpoint=role.and_then(|key|inputs.get(key)).filter(|value|!value.is_null());let resumed=checkpoint.is_some();
    let(mut paths,mut bounces,mut depth_limited,mut pilot_paths)=(0u64,0u64,0u64,0u64);
    if let Some(state)=checkpoint{
        if state["schema"]!="asterion.radiometric-checkpoint/1"||state["binding"].as_str()!=binding.as_deref()||state["extent"]!=json!([width,height])||state["randomStream"]!="sha256-u52-open-v2"{return Err("E_STALE: radiometric checkpoint is bound to different actual inputs or numerical program".into());}
        for key in["counts","mean","m2","counters","pilotCounts","pilotMean","pilotM2","pilotCounters","targets","firstTriangles","visibilityBoundary"]{if state[key].as_array().map(Vec::len)!=Some(pixels){return Err("E_TYPE: complete radiometric checkpoint column extent".into());}}
        for(index,pixel)in states.iter_mut().enumerate(){b.charge(32,c)?;pixel.count=count(item(state,"counts",index)?)?;pixel.mean=triple(&state["mean"],index)?;pixel.m2=triple(&state["m2"],index)?;
            pixel.counter=item(state,"counters",index)?.as_u64().ok_or("E_TYPE: retained production random counter")?;pixel.pilot_count=count(item(state,"pilotCounts",index)?)?;pixel.pilot_mean=triple(&state["pilotMean"],index)?;pixel.pilot_m2=triple(&state["pilotM2"],index)?;
            pixel.pilot_counter=item(state,"pilotCounters",index)?.as_u64().ok_or("E_TYPE: retained pilot random counter")?;pixel.target=count(item(state,"targets",index)?)?;
            let first=item(state,"firstTriangles",index)?;pixel.first=if first.is_null(){None}else{Some(count(first)?)};pixel.boundary=item(state,"visibilityBoundary",index)?.as_bool().ok_or("E_TYPE: actual retained visibility state")?;
            let pilot_limit=policy.as_ref().map(|p|p.pilot).unwrap_or(0);
            if pixel.count>pixel.target||pixel.target>samples||pixel.pilot_count>pilot_limit||pixel.m2.iter().chain(&pixel.pilot_m2).any(|v|*v<0.)
                ||pixel.counter<pixel.count as u64||pixel.pilot_counter<pixel.pilot_count as u64
                ||pixel.count<=1&&pixel.m2!=[0.;3]||pixel.pilot_count<=1&&(pixel.pilot_m2!=[0.;3]||pixel.boundary)
                ||pixel.count==0&&(pixel.mean!=[0.;3]||pixel.m2!=[0.;3]||pixel.counter!=0)
                ||pixel.pilot_count==0&&(pixel.pilot_mean!=[0.;3]||pixel.pilot_m2!=[0.;3]||pixel.pilot_counter!=0||pixel.boundary||pixel.first.is_some()){
                return Err("E_INCONSISTENT: retained radiometric moments and counters".into());}
            if let Some(policy)=&policy{if pixel.pilot_count<policy.pilot{if pixel.target!=0||pixel.count!=0{return Err("E_INCONSISTENT: production preceded its actual pilot".into());}}
                else if pixel.target!=target(pixel,policy)?{return Err("E_INCONSISTENT: retained target disagrees with actual pilot moments".into());}}
            else if pixel.target!=0&&pixel.target!=samples{return Err("E_INCONSISTENT: fixed native production count".into());}
            paths=paths.checked_add((pixel.count as u64).checked_add(pixel.pilot_count as u64).ok_or("E_LIMIT: radiometric path counts")?).ok_or("E_LIMIT: retained radiometric count")?;
            pilot_paths=pilot_paths.checked_add(pixel.pilot_count as u64).ok_or("E_LIMIT: retained pilot count")?;
        }
        bounces=state["bounces"].as_u64().ok_or("E_TYPE: retained actual bounce count")?;depth_limited=state["depthLimitedPaths"].as_u64().ok_or("E_TYPE: retained depth-limited count")?;
        let maximum=program["maximumBounces"].as_u64().ok_or("E_TYPE: physical maximum bounce count")?;
        if depth_limited>paths||bounces<paths||bounces>paths.checked_mul(maximum).ok_or("E_LIMIT: retained physical bounce bound")?{return Err("E_INCONSISTENT: retained physical path status".into());}
    }
    let tile=if let Some(tile)=program.get("tileExtent"){let values=tile.as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual radiometric tile extent")?;[count(&values[0])?,count(&values[1])?]}else{[width,height]};
    if tile.contains(&0){return Err("E_TYPE: positive radiometric tile extent".into());}let mut stage_paths=0u64;
    'tiles:for ty in(0..height).step_by(tile[1]){for tx in(0..width).step_by(tile[0]){for y in ty..height.min(ty.saturating_add(tile[1])){for x in tx..width.min(tx.saturating_add(tile[0])){
        let index=y*width+x;let pixel=&mut states[index];b.charge(1,c)?;
        if let Some(policy)=&policy{while pixel.pilot_count<policy.pilot{
            if stage_limit.is_some_and(|limit|stage_paths>=limit as u64){break 'tiles;}let mut random=rng(seed,index,true,pixel.pilot_counter);let value=sample(index,&mut random,b,c)?;
            if pixel.pilot_count==0{pixel.first=value.primary;}else if pixel.first!=value.primary{pixel.boundary=true;}
            pixel.pilot_count+=1;pixel.pilot_counter=random.counter;moments(&mut pixel.pilot_mean,&mut pixel.pilot_m2,pixel.pilot_count,value.value)?;
            paths=paths.checked_add(1).ok_or("E_LIMIT: actual path count")?;pilot_paths=pilot_paths.checked_add(1).ok_or("E_LIMIT: actual pilot count")?;stage_paths+=1;
            bounces=bounces.checked_add(value.bounces as u64).ok_or("E_LIMIT: actual bounce count")?;depth_limited=depth_limited.checked_add(u64::from(value.depth_limited)).ok_or("E_LIMIT: incomplete path count")?;
        }if pixel.target==0{pixel.target=target(pixel,policy)?;}}
        else{pixel.target=samples;}
        while pixel.count<pixel.target{
            if stage_limit.is_some_and(|limit|stage_paths>=limit as u64){break 'tiles;}let mut random=rng(seed,index,false,pixel.counter);let value=sample(index,&mut random,b,c)?;
            pixel.count+=1;pixel.counter=random.counter;moments(&mut pixel.mean,&mut pixel.m2,pixel.count,value.value)?;
            paths=paths.checked_add(1).ok_or("E_LIMIT: actual path count")?;stage_paths+=1;bounces=bounces.checked_add(value.bounces as u64).ok_or("E_LIMIT: actual bounce count")?;
            depth_limited=depth_limited.checked_add(u64::from(value.depth_limited)).ok_or("E_LIMIT: actual depth-limited count")?;
        }
    }}}}
    let sampling_complete=states.iter().all(|pixel|pixel.target>=2&&pixel.count==pixel.target);let channels=pixels.checked_mul(3).ok_or("E_LIMIT: radiometric channel extent")?;
    let mut average=vec![0.;channels];let mut variance=vec![0.;channels];let mut counts=Vec::new();counts.try_reserve_exact(pixels)?;
    for(index,pixel)in states.iter().enumerate(){b.charge(8,c)?;counts.push(pixel.count);for channel in 0..3{average[channel*pixels+index]=pixel.mean[channel];
        // Zero here is only storage for an unsampled/one-sample pixel; counts
        // and sampling_complete prohibit presenting it as measured variance.
        if pixel.count>=2{variance[channel*pixels+index]=pixel.m2[channel]/(pixel.count-1)as f64/pixel.count as f64;}}}
    let checkpoint=if let Some(binding)=binding{b.charge((pixels as u64).checked_mul(32).ok_or("E_LIMIT: checkpoint output work")?,c)?;Some(json!({
        "schema":"asterion.radiometric-checkpoint/1","binding":binding,"extent":[width,height],"randomStream":"sha256-u52-open-v2",
        "counts":states.iter().map(|p|p.count).collect::<Vec<_>>(),"mean":states.iter().map(|p|p.mean).collect::<Vec<_>>(),"m2":states.iter().map(|p|p.m2).collect::<Vec<_>>(),"counters":states.iter().map(|p|p.counter).collect::<Vec<_>>(),
        "pilotCounts":states.iter().map(|p|p.pilot_count).collect::<Vec<_>>(),"pilotMean":states.iter().map(|p|p.pilot_mean).collect::<Vec<_>>(),"pilotM2":states.iter().map(|p|p.pilot_m2).collect::<Vec<_>>(),"pilotCounters":states.iter().map(|p|p.pilot_counter).collect::<Vec<_>>(),
        "targets":states.iter().map(|p|p.target).collect::<Vec<_>>(),"firstTriangles":states.iter().map(|p|p.first).collect::<Vec<_>>(),"visibilityBoundary":states.iter().map(|p|p.boundary).collect::<Vec<_>>(),
        "bounces":bounces,"depthLimitedPaths":depth_limited,"samplingComplete":sampling_complete,
        "provenance":"bind-to-authenticated-task-artifact-before-resume; binding-alone-is-not-prior-execution-evidence"
    }))}else{None};
    Ok(Output{average,variance,counts,checkpoint,paths,bounces,depth_limited,pilot_paths,stage_paths,sampling_complete,resumed})
}
