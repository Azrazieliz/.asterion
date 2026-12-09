//! Materialize editable image-native paths without a source raster or 3D.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

#[derive(Clone,Copy,Debug,PartialEq)]
struct Pose{x:f64,y:f64,angle:f64,opacity:f64}
const REST:Pose=Pose{x:0.,y:0.,angle:0.,opacity:1.};
#[derive(Clone,Copy)]
struct Action{layer:usize,pivot:[f64;2],start:usize,reach:usize,release:usize,end:usize,target:Pose,terminal:Pose}
fn number(v:&Value)->Result<f64>{v.as_f64().filter(|n|n.is_finite()).ok_or_else(||"E_TYPE: finite editable vector value".into())}
fn usize_value(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: nonnegative vector frame")?)?)}
fn pair(v:&Value)->Result<[f64;2]>{
    let a=v.as_array().filter(|a|a.len()==2).ok_or("E_TYPE: editable path coordinate")?;
    Ok([number(&a[0])?,number(&a[1])?])
}
fn pose(v:&Value,max_shift:f64,frames:usize)->Result<Pose>{
    let p=Pose{x:number(&v["offset"]["x"])?,y:number(&v["offset"]["y"])?,
        angle:number(&v["angle"])?,opacity:number(&v["opacity"])?};
    if p.x.hypot(p.y)>max_shift||p.angle.abs()>360.*frames as f64||!(0. ..=1.).contains(&p.opacity){
        return Err("E_SCOPE: authored planar displacement, rotation or opacity".into());}
    Ok(p)
}
fn sample(action:&Action,t:usize)->Pose{
    fn between(t:usize,a:usize,z:usize,p:Pose,q:Pose)->Pose{
        let u=(t-a)as f64/(z-a)as f64;let s=u*u*(3.-2.*u);
        let v=|x:f64,y:f64|x+(y-x)*s;
        Pose{x:v(p.x,q.x),y:v(p.y,q.y),angle:v(p.angle,q.angle),opacity:v(p.opacity,q.opacity)}
    }
    if t<=action.start{REST}else if t<action.reach{between(t,action.start,action.reach,REST,action.target)}
    else if t<=action.release{action.target}else if t<action.end{
        between(t,action.release,action.end,action.target,action.terminal)
    }else{action.terminal}
}
fn static_vector(value:&Value,depth:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    b.charge(1,c)?;
    if !value.is_object()||depth>32||["registeredBitmap","resource","sha256","mime","bytes","raster"].iter().any(|key|value.get(key).is_some_and(|v|!v.is_null())){
        return Err("E_SCOPE: vector producer cannot omit or synthesize raster/composite layers".into());}
    if let Some(children)=value.get("layers"){
        for child in children.as_array().ok_or("E_TYPE: editable vector layer tree")?{static_vector(child,depth+1,b,c)?;}
    }
    Ok(())
}
fn transform(element:&mut Value,apply:&dyn Fn([f64;2])->[f64;2],b:&mut Budget,c:&AtomicBool)->Result<()>{
    fn point(value:&mut Value,apply:&dyn Fn([f64;2])->[f64;2])->Result<()>{
        let p=apply(pair(value)?);
        if p.iter().any(|x|!x.is_finite()||x.abs()>1e8){return Err("E_RANGE: animated vector path coordinate".into());}
        *value=json!(p);Ok(())
    }
    if let Some(commands)=element.get_mut("commands"){for command in commands.as_array_mut().ok_or("E_TYPE: editable vector commands")?{
        b.charge(8,c)?;
        for key in ["point","control","control1","control2"]{if let Some(value)=command.get_mut(key){point(value,apply)?;}}
    }}
    for key in ["points","polygon"]{if let Some(points)=element.get_mut(key){
        for value in points.as_array_mut().ok_or("E_TYPE: editable vector polygon")?{b.charge(2,c)?;point(value,apply)?;}
    }}
    Ok(())
}
fn render(source:&Value,actions:&[Action],frame:usize,b:&mut Budget,c:&AtomicBool)->Result<image::RgbaImage>{
    let source_bytes=crate::native_program::value_bytes(source,b.max_bytes,0)?;
    b.reserve(source_bytes.checked_mul(2).ok_or("E_LIMIT: editable frame scratch")?)?;
    b.charge(source_bytes.div_ceil(16),c)?;
    let mut value=source.clone();
    for action in actions{
        b.charge(1,c)?;
        let p=sample(action,frame);if p==REST{continue;}
        let layer=&mut value["layers"][action.layer];
        let alpha=layer.get("opacity").map(number).transpose()?.unwrap_or(1.);
        layer["opacity"]=json!(alpha*p.opacity);
        if (p.x,p.y,p.angle)==(0.,0.,0.){continue;}
        let (s,co)=p.angle.rem_euclid(360.).to_radians().sin_cos();let [cx,cy]=action.pivot;
        let apply=|[x,y]:[f64;2]|[co*(x-cx)-s*(y-cy)+cx+p.x,s*(x-cx)+co*(y-cy)+cy+p.y];
        for field in ["regions","paths"]{if let Some(parts)=layer.get_mut(field){
            for part in parts.as_array_mut().ok_or("E_TYPE: animated vector elements")?{transform(part,&apply,b,c)?;}
        }}
    }
    let allowance=b.max_work.saturating_sub(b.work);b.charge(allowance,c)?;
    let mut observed=0;
    let pixels=crate::neutral_view::rasterize_illustration_observed(&value,None,
        &|_,_,_|Err("E_PERMISSION: vector animation cannot read raster resources".into()),
        c,b.max_bytes.saturating_sub(b.live_bytes),allowance,&mut observed);
    b.settle_admitted_work(allowance,observed)?;
    let (pixels,peak)=pixels?; b.reserve(peak)?;
    Ok(pixels)
}

pub(crate) fn run(program:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let source=&input["source"];
    let frames=usize_value(&program["frames"])?;let w=usize_value(&program["width"])?;let h=usize_value(&program["height"])?;
    let max_shift=number(&program["maximumDisplacement"])?;
    let parts=source["parts"].as_array().ok_or("E_TYPE: independent E01 parts roster")?;
    let layers=source["layers"].as_array().filter(|x|!x.is_empty()&&x.len()<=10_000).ok_or("E_TYPE: editable E01 vector layers")?;
    if frames<2||w==0||h==0||max_shift<=0.||usize_value(&source["width"])?!=w||usize_value(&source["height"])?!=h
        ||source["nativeConstruction"]["schema"]!="asterion.analytic-drawing-state/1"||!parts.is_empty(){
        return Err("E_SCOPE: independently authored E01 vector construction at the selected E04 canvas extent".into());
    }
    static_vector(source,0,b,c)?;
    b.reserve((layers.len() as u64).checked_mul(128).ok_or("E_LIMIT: editable layer index")?)?;
    let mut ids=BTreeSet::new();
    for layer in layers{
        b.charge(1,c)?;
        let id=layer["id"].as_str().filter(|id|!id.is_empty()).ok_or("E_TYPE: editable E01 layer identity")?;
        if !ids.insert(id){return Err("E_IDENTITY: duplicate editable E01 layer".into());}
    }
    let max_actions=usize_value(&program["maximumActions"])?;
    let steps=input["actions"].as_array().filter(|a|!a.is_empty()&&a.len()<=max_actions)
        .ok_or("E_LIMIT: vector action population")?;
    b.reserve((steps.len() as u64).checked_mul(4096).ok_or("E_LIMIT: vector action memory")?)?;
    let mut active=BTreeSet::new();let mut actions=Vec::with_capacity(steps.len());let mut timeline=Vec::with_capacity(steps.len());
    for row in steps{
        b.charge(1,c)?;
        let index=if let Some(id)=row["layer"].as_str(){
            {
                b.charge(layers.len() as u64,c)?;
                layers.iter().position(|layer|layer["id"]==id).ok_or("E_REFERENT: editable vector layer identity")?
            }
        }else{usize_value(&row["layer"])?.checked_sub(1).ok_or("E_REFERENT: first editable layer is 1")?};
        let layer=layers.get(index).ok_or("E_REFERENT: editable vector layer index")?;
        if layer["independentPlanar"]!=true||layer.get("transform").is_some_and(|x|!x.is_null())
            ||layer["layers"].as_array().is_some_and(|x|!x.is_empty())||!active.insert(index){
            return Err("E_SCOPE: one authored law per independent untransformed editable E01 layer".into());}
        let start=usize_value(&row["start"])?;let reach=usize_value(&row["reach"])?;
        let release=usize_value(&row["release"])?;let end=usize_value(&row["end"])?;
        let target=pose(&row["target"],max_shift,frames)?;let terminal=pose(&row["terminal"],max_shift,frames)?;
        if !(start<reach&&reach<=release&&release<end&&end<=frames)||target==REST&&terminal==REST{
            return Err("E_SCOPE: ordered nonempty authored reach, release and return interval".into());
        }
        let pivot=if let Some(value)=row.get("pivot"){pair(value)?}else if target.angle==0.&&terminal.angle==0.{[0.,0.]}else{
            let anchor=["regions","paths"].into_iter().flat_map(|field|layer[field].as_array().into_iter().flatten())
                .find_map(|part|part["commands"].as_array().and_then(|rows|rows.first())
                    .filter(|command|command["op"]=="move").map(|command|&command["point"]))
                .ok_or("E_REFERENT: native move anchor is needed for an unqualified vector rotation")?;
            pair(anchor)?
        };
        actions.push(Action{layer:index,pivot,start,reach,release,end,target,terminal});
        timeline.push(json!({"layer":layer["id"],"sourceOrder":index,"pivotPx":pivot,"start":start,"reach":reach,
            "release":release,"end":end,"target":row["target"],"terminal":row["terminal"],
            "interpolation":"cubic-ease-value-and-zero-knot-derivative","transform":"rigid-in-original-canvas-px"}));
    }
    let area=w.checked_mul(h).ok_or("E_LIMIT: vector frame area")?;
    let samples=area.checked_mul(frames).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: vector animation tensor")?;
    b.reserve((samples as u64).checked_mul(64).ok_or("E_LIMIT: retained vector samples")?)?;
    let mut media=vec![Value::Null;samples];
    b.reserve((frames as u64+1).checked_mul(256).ok_or("E_LIMIT: vector frame receipts")?)?;
    let mut hashes=Vec::<String>::new();
    for k in 0..=frames{
        let hash=b.with_live_scope(|b|{
            let image=render(source,&actions,k,b,c)?;
            let nbytes=image.as_raw().len();
            if nbytes!=area*4{return Err("E_INTEGRITY: actual vector renderer extent".into());}
            let mut sha=Sha256::new();
            for (block_i,block) in image.as_raw().chunks(16*1024).enumerate(){
                b.charge((block.len() as u64).checked_mul(2).ok_or("E_LIMIT: raster observation work")?,c)?;
                sha.update(block);
                if k<frames{for (offset,px) in block.chunks_exact(4).enumerate(){
                    let i=block_i*4096+offset;
                    for channel in 0..4{media[(channel*frames+k)*area+i]=json!(f64::from(px[channel])/127.5-1.);}
                }}
            }
            Ok(format!("{:x}",sha.finalize()))
        })?;
        hashes.push(hash);
    }
    let terminal=hashes.pop().ok_or("E_INVARIANT: vector terminal observation")?;
    let closed=hashes[0]==terminal&&actions.iter().all(|a|a.terminal==REST);
    b.charge(samples as u64,c)?;
    let media=Value::Array(media);
    let mut result=json!({"media":{"shape":[1,4,frames,h,w]},"timeline":timeline,
        "observation":{"closed":closed,"nativeRasterDigests":hashes,"terminalRasterDigest":terminal,
            "scope":"same-native-vector-renderer-actual-start-and-terminal-pixels; independent export decode pending",
            "digestCodec":"raw-straight-rgba8-row-major-sha256","terminalFrameEmitted":false}});
    result["media"]["values"]=media;Ok(result)
}

#[cfg(test)]
mod future {
    use super::*;

    fn vector_fixture() -> (Value, Value) {
        let shape=|id:&str,x:i32,paint:&str|json!({"id":id,"independentPlanar":true,"regions":[{
            "commands":[{"op":"move","point":[x,3]},{"op":"line","point":[x+5,3]},
                {"op":"cubic","control1":[x+5,4],"control2":[x+5,7],"point":[x+5,8]},
                {"op":"line","point":[x,8]},{"op":"close"}],"fill":paint,"closed":true}],"paths":[]});
        let source=json!({"width":24,"height":16,"background":"#000000","parts":[],
            "nativeConstruction":{"schema":"asterion.analytic-drawing-state/1"},
            "layers":[shape("moving-ink",1,"#f00000"),shape("retained-ink",15,"#00f000")]});
        let program=json!({"frames":4,"width":24,"height":16,"maximumActions":2,"maximumDisplacement":20.});
        (source,program)
    }

    #[test]
    fn newly_entering_vector_paint_reaches_native_samples_and_unselected_original_stays_identical() -> Result<()> {
        let (source,program)=vector_fixture();
        let u=json!({"source":source,"actions":[{"layer":"moving-ink","start":0,"reach":1,"release":2,"end":4,
            "target":{"offset":{"x":8,"y":0},"angle":0,"opacity":1},"terminal":{"offset":{"x":0,"y":0},"angle":0,"opacity":1}}]});
        let mut budget=Budget::new(16<<20,16<<20);
        let image=run(&program,&u,&mut budget,&AtomicBool::new(false))?;
        let values=image["media"]["values"].as_array().ok_or("rendered native samples")?;
        let pixel=|channel:usize,frame:usize,x:usize,y:usize|values[(channel*4+frame)*24*16+y*24+x].as_f64().unwrap_or(f64::NAN);
        assert_eq!(image["media"]["shape"],json!([1,4,4,16,24]));
        assert!(pixel(0,0,2,5)>0.8&&pixel(0,1,2,5)<-0.9);
        assert!(pixel(0,1,10,5)>0.8&&pixel(0,0,10,5)<-0.9);
        assert!(pixel(1,0,16,5)>0.8);
        for k in 1..4{assert_eq!(pixel(1,k,16,5),pixel(1,0,16,5));}
        assert_eq!(image["timeline"][0]["layer"],"moving-ink");
        assert_eq!(image["observation"]["closed"],true);
        assert_eq!(image["observation"]["terminalRasterDigest"],image["observation"]["nativeRasterDigests"][0]);
        assert_eq!(u["source"]["layers"][0]["regions"][0]["commands"][2]["control2"],json!([6,7]));
        Ok(())
    }

    #[test]
    fn held_end_does_not_get_repeated_even_when_the_edited_layer_is_hidden() -> Result<()> {
        let (mut source,program)=vector_fixture();
        source["layers"][0]["visible"]=json!(false);
        let u=json!({"source":source,"actions":[{"layer":1,"start":0,"reach":1,"release":2,"end":4,
            "target":{"offset":{"x":8,"y":0},"angle":0,"opacity":1},"terminal":{"offset":{"x":8,"y":0},"angle":0,"opacity":1}}]});
        let image=run(&program,&u,&mut Budget::new(16<<20,16<<20),&AtomicBool::new(false))?;
        assert_eq!(image["observation"]["closed"],false);
        assert_eq!(image["observation"]["terminalRasterDigest"],image["observation"]["nativeRasterDigests"][0]);
        Ok(())
    }
}
