//! Fixed derivative surfaces in the existing native viewer. Every visible card,
//! selection and action is resolved from the same pinned objects as native calls.
//! This module is a renderer/interaction binding, never a creative authority.
use crate::{native_session::NativeSession,operative::Snapshot,scene::{Frame,Hit,typography::{self,Face}},
    scene_asset::{NativeAsset,NativeView,RenderBudget},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet,VecDeque},sync::{Arc,atomic::{AtomicBool,Ordering}}};
use tiny_skia::{Color,Pixmap};
#[path="neutral_view/media.rs"]mod media;
#[path="neutral_view/knowledge.rs"]mod knowledge;

/// Deterministic independent raster projection of retained native 2D
/// construction. All external layer bytes must be supplied by the invoking
/// file's scoped resolver; this kernel has no host-path or network authority.
pub fn rasterize_illustration(native:&Value,extent:Option<[u32;2]>,resolve:&dyn Fn(&str,usize,&AtomicBool)->Result<Vec<u8>>,cancel:&AtomicBool)->Result<image::RgbaImage>{
    media::rasterize_illustration(native,extent,resolve,cancel)
}
pub fn rasterize_illustration_bounded(native:&Value,extent:Option<[u32;2]>,resolve:&dyn Fn(&str,usize,&AtomicBool)->Result<Vec<u8>>,cancel:&AtomicBool,
    maximum_memory:u64,maximum_work:u64)->Result<(image::RgbaImage,u64,u64)>{
    media::rasterize_illustration_bounded(native,extent,resolve,cancel,maximum_memory,maximum_work)
}

const BG:[u8;3]=[16,25,30];const CARD:[u8;3]=[24,36,42];const LINE:[u8;3]=[47,65,70];
const INK:[u8;3]=[232,236,230];const MUTED:[u8;3]=[154,172,174];const ACCENT:[u8;3]=[132,215,193];
const ERROR:[u8;3]=[237,179,137];
/// Disposable decoded image cache. Pins and exact native content are part of
/// every key; eviction never changes a file-owned representation or authority.
#[derive(Default)]
pub struct NativeMediaCache{images:VecDeque<(String,Arc<image::RgbaImage>)>,bytes:usize}
impl NativeMediaCache{
    /// Count actual backing capacities, index slots and Arc/header overhead.
    /// The eviction byte counter covers pixels only and is not a memory grant.
    pub fn resident_bytes(&self)->Result<u64>{let mut bytes=(std::mem::size_of::<Self>()as u64)
        .checked_add((self.images.capacity()as u64).checked_mul(std::mem::size_of::<(String,Arc<image::RgbaImage>)>()as u64).ok_or("E_RESOURCE_EXHAUSTED: media cache index extent")?)
        .and_then(|n|n.checked_add(64)).ok_or("E_RESOURCE_EXHAUSTED: media cache index memory")?;
        for(key,image)in &self.images{bytes=bytes.checked_add(key.capacity()as u64).and_then(|n|n.checked_add(image.as_raw().capacity()as u64))
            .and_then(|n|n.checked_add(std::mem::size_of::<image::RgbaImage>()as u64+192)).ok_or("E_RESOURCE_EXHAUSTED: media cache retained memory")?;}
        Ok(bytes)
    }
    pub fn clear(&mut self){self.images.clear();self.bytes=0;}
    fn get(&mut self,key:&str)->Option<Arc<image::RgbaImage>>{
        let at=self.images.iter().position(|(id,_)|id==key)?;let entry=self.images.remove(at)?;let value=Arc::clone(&entry.1);self.images.push_back(entry);Some(value)
    }
    fn insert(&mut self,key:String,value:Arc<image::RgbaImage>){
        let bytes=value.as_raw().len();const LIMIT:usize=128<<20;
        if bytes>LIMIT{return;}
        while self.bytes.saturating_add(bytes)>LIMIT||self.images.len()>=32{if let Some((_,old))=self.images.pop_front(){self.bytes=self.bytes.saturating_sub(old.as_raw().len());}else{break;}}
        self.bytes+=bytes;self.images.push_back((key,value));
    }
}
fn check(c:&AtomicBool)->Result<()>{if c.load(Ordering::Acquire){Err("E_CANCELLED: native view".into())}else{Ok(())}}
fn body(v:&Value)->&Value{v.get("payload").or_else(||v.get("value")).or_else(||v.get("native")).unwrap_or(v)}
fn object<'a>(snapshot:&'a Value,id:&str)->Result<&'a Value>{snapshot["objects"].get(id).ok_or_else(||format!("E_UNAVAILABLE: native object {id}").into())}
fn label(v:&Value)->&str{v["title"].as_str().or_else(||v["name"].as_str()).or_else(||v["label"].as_str()).unwrap_or("")}
fn selected(s:&NativeSession)->Option<&str>{s.view_state["selected"].as_str().or_else(||s.view_state["selected"]["object"].as_str())}
fn action(snapshot:&Value,method:&str)->Value{json!({"method":method,"expected":snapshot["revision"],"namespace":snapshot["namespace"]})}
fn select_action(snapshot:&Value,id:&str)->Value{let mut q=action(snapshot,"viewSelect");q["object"]=json!(id);q}
fn guard(s:&NativeSession,q:&Value)->Result<()>{
    if q.get("expected").or_else(||q.get("revision")).is_some_and(|p|p!=s.source.revision()){
        return Err("E_REVISION_CONFLICT: view selection changed revision".into());
    }
    if q.get("namespace").is_some_and(|p|p!=s.source.namespace()){return Err("E_SCOPE: view namespace".into());}Ok(())
}
fn view_snapshot(s:&NativeSession,c:&AtomicBool)->Result<Value>{
    let mut snapshot=s.snapshot(c)?;
    if snapshot["profile"]=="K03"{
        if let Some(version)=s.view_state["version"].as_str(){
            let resolved=crate::knowledge_native::theme_resolve(&snapshot,&json!({"version":version}))?;
            if resolved["state"]!="resolved"{return Err("E_CONFLICT: selected Theme version".into());}
            if let Some(content)=resolved.get("content"){snapshot["content"]=content.clone();}
            if let Some(objects)=resolved["objects"].as_object(){for(id,value)in objects{snapshot["objects"][id]=value.clone();}}
            snapshot["selectedVersion"]=json!(version);snapshot["resolvedTheme"]=resolved;
        }
    }Ok(snapshot)
}
fn describe(snapshot:&Value)->Result<Value>{crate::derivatives::describe(snapshot,&json!({"method":"derivativeDescribe"}))}
fn card_for(snapshot:&Value,id:&str)->Result<Value>{
    Ok(crate::derivatives::select(snapshot,&json!({"method":"derivativeSelect","object":id}))?["content"].clone())
}
fn is_mesh(snapshot:&Value,card:&Value)->bool{
    let native=&card["native"];
    card["medium"]=="mesh"||native["format"]=="glb"||native["mime"]=="model/gltf-binary"||native["vertices"].is_array()||native["positions"].is_array()||native["parts"].as_array().or_else(||native["components"].as_array()).is_some_and(|p|p.iter().any(|v|v["vertices"].is_array()||v["positions"].is_array()))||
        media::resource_id(native).ok().is_some_and(|id|body(&snapshot["resources"][id])["mime"]=="model/gltf-binary")
}
fn is_image(snapshot:&Value,card:&Value)->bool{
    let native=&card["native"];
    matches!(card["medium"].as_str(),Some("illustration"|"animation"|"animation-study"))||native["frames"].is_array()||native["paths"].is_array()||native["regions"].is_array()||native["layers"].is_array()||native["mime"].as_str().is_some_and(|s|s.starts_with("image/"))||
        media::resource_id(native).ok().is_some_and(|id|body(&snapshot["resources"][id])["mime"].as_str().is_some_and(|s|s.starts_with("image/")))
}

fn value_memory(values:&[&Value])->Result<u64>{values.iter().try_fold(0u64,|sum,value|sum.checked_add(crate::native_program::value_bytes(value,u64::MAX,0)?).ok_or_else(||"E_RESOURCE_EXHAUSTED: retained view projection".into()))}
fn frame_memory(f:&Frame)->Result<u64>{let mut bytes=(f.pixels.data().len()as u64).checked_add(std::mem::size_of::<Frame>()as u64+256).ok_or("E_LIMIT: retained viewport")?;
    let mut add=|value:u64|->Result<()>{bytes=bytes.checked_add(value).ok_or("E_RESOURCE_EXHAUSTED: native frame interaction memory")?;Ok(())};
    add((f.hits.capacity()as u64).checked_mul(std::mem::size_of::<Hit>()as u64).ok_or("E_LIMIT: native hit capacity")?)?;
    for hit in &f.hits{add(value_memory(&[&hit.action])?)?;}
    add((f.semantics.capacity()as u64).checked_mul(std::mem::size_of::<crate::scene::AccessibleNode>()as u64).ok_or("E_LIMIT: native accessibility capacity")?)?;
    for node in &f.semantics{add(node.label.capacity()as u64+64)?;if let Some(action)=&node.action{add(value_memory(&[action])?)?;}}
    if let Some(message)=&f.diagnostic{add(message.capacity()as u64+64)?;}Ok(bytes)
}
fn available(s:&NativeSession,held:u64)->Result<u64>{s.available_memory()?.checked_sub(held).filter(|n|*n>=65536).ok_or_else(||"E_RESOURCE_EXHAUSTED: native viewer live context and caches".into())}
fn asset(s:&NativeSession,snapshot:&Value,id:&str,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<(String,Arc<NativeAsset>,RenderBudget)>{
    check(c)?;let native=body(object(snapshot,id)?);let budget=RenderBudget::from_value(s.view_state.get("sceneBudget"))?;
    let resource=media::resource_id(native).ok();let key=format!("{}:{id}:{}",s.source.revision(),resource.unwrap_or("native-explicit-mesh"));
    if let Some(found)=s.scene_cache.borrow().find(&key){return Ok((key,found,budget));}
    s.scene_cache.borrow_mut().clear();let _cap=grant.cap(available(s,held)?)?;
    let mut descriptor_bytes=value_memory(&[native])?.checked_add(32768).ok_or("E_LIMIT: native descriptor memory")?;
    if let Some(values)=native["semanticBindings"].as_array(){for binding in values{let target=binding["target"].as_str().ok_or("E_TYPE: semantic target")?;let record=object(snapshot,target)?;
        descriptor_bytes=descriptor_bytes.checked_add(value_memory(&[binding,&record["authority"],&record["type"],&snapshot["revision"],&snapshot["namespace"]])?)
            .and_then(|n|n.checked_add(4096)).ok_or("E_LIMIT: native binding expansion")?;}}
    let _descriptor=grant.hold(descriptor_bytes.checked_mul(2).ok_or("E_LIMIT: native descriptor construction")?)?;
    let(native_extent,encoded)=crate::native_program::canonical_extent(object(snapshot,id)?,grant.memory(),0)?;
    if native_extent.checked_mul(2).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).is_none_or(|n|n>grant.memory()){return Err("E_RESOURCE_EXHAUSTED: native view identity scratch".into());}
    grant.charge(encoded.checked_mul(4).ok_or("E_LIMIT: native view identity work")?)?;
    let mut descriptor=native.clone();let mut bindings=Vec::new();
    if let Some(values)=native["semanticBindings"].as_array(){
        for binding in values{
            let target=binding["target"].as_str().ok_or("E_TYPE: semantic target")?;
            let record=object(snapshot,target)?;let mut bound=binding.clone();
            bound["revision"]=snapshot["revision"].clone();bound["namespace"]=snapshot["namespace"].clone();
            bound["type"]=record["type"].clone();bound["authority"]=record["authority"].clone();bindings.push(bound);
        }
    }
    descriptor["semanticBindings"]=json!(bindings);
    let origin=json!({"address":id,"revision":snapshot["revision"],"namespace":snapshot["namespace"],"objectHash":crate::operative::digest("native-view-object",object(snapshot,id)?)?});
    let preparation_work=grant.work_remaining()/2;let read_work=grant.work_remaining()-preparation_work;let reads=grant.work_cap(read_work)?;
    let result=if let Some(resource)=resource{let raw=grant.all(resource,budget.resource_bytes,c)?;let _raw=grant.hold(raw.capacity()as u64+64)?;
        let mut bounded=budget.clone();bounded.decoded_bytes=bounded.decoded_bytes.min(usize::try_from(grant.memory())?);
        bounded.fragment_work=bounded.fragment_work.min(preparation_work);
        Arc::new(NativeAsset::load(&raw,&descriptor,origin,&bounded,c)?)
    }else{let mut bounded=budget.clone();bounded.decoded_bytes=bounded.decoded_bytes.min(usize::try_from(grant.memory())?);
        bounded.fragment_work=bounded.fragment_work.min(preparation_work);
        Arc::new(NativeAsset::from_mesh_resources(&descriptor,origin,&bounded,&|id,limit,c|grant.scoped_all(id,limit,c),c)?)};
    drop(reads);grant.charge(result.preparation_work())?;
    if result.resident_bytes()?>grant.memory(){return Err("E_RESOURCE_EXHAUSTED: actual decoded native asset retention".into());}
    s.scene_cache.borrow_mut().retain(key.clone(),Arc::clone(&result));
    Ok((key,result,budget))
}
fn mesh_frame(s:&NativeSession,grant:&media::Grant<'_>,held:u64,key:&str,asset:&NativeAsset,w:u32,h:u32,view:&NativeView,mut budget:RenderBudget,c:&AtomicBool)->Result<Arc<crate::scene_asset::NativeRendered>>{
    if let Some(frame)=s.scene_cache.borrow().find_frame(key,w,h,view)?{available(s,held)?;grant.charge(1)?;return Ok(frame);}
    s.scene_cache.borrow_mut().clear_frame();let extra=available(s,held)?;let source=asset.resident_bytes()?;
    budget.decoded_bytes=budget.decoded_bytes.min(usize::try_from(extra.checked_add(source).ok_or("E_LIMIT: native frame admission")?)?);
    budget.fragment_work=budget.fragment_work.min(grant.work_remaining());
    let rendered=s.scene_cache.borrow_mut().frame(key,asset,w,h,view,&budget,c)?;grant.charge(rendered.fragment_work())?;
    if available(s,held).is_err(){s.scene_cache.borrow_mut().clear_frame();return Err("E_RESOURCE_EXHAUSTED: actual native frame retention".into());}Ok(rendered)
}
fn view(s:&NativeSession,q:&Value)->Result<NativeView>{
    let mut state=s.view_state.clone();
    for key in ["yaw","pitch","zoom","mode","uvSet","sectionAxis","sectionPosition","isolation","feature","time","animation","loopAnimation"]{
        if let Some(value)=q.get(key){state[key]=value.clone();}
    }
    if q.get("animation").is_none()&&q["object"].is_string()&&q["object"]!=s.view_state["media"]{state["animation"]=Value::Null;state["time"]=json!(0);}
    if q.get("time").is_none()&&state["animation"].is_u64(){state["time"]=json!(s.view_state["animationStart"].as_f64().unwrap_or(0.)+s.view_state["timeMs"].as_u64().unwrap_or_else(||s.view_state["tick"].as_u64().unwrap_or(0).saturating_mul(50)) as f64/1000.);}
    if state["feature"].is_null(){state["feature"]=s.view_state["selected"]["feature"].clone();}
    NativeView::from_value(&state)
}
fn frame(w:u32,h:u32)->Result<Frame>{
    if w==0||h==0||u64::from(w)*u64::from(h)>8_388_608{return Err("E_LIMIT: native viewport".into());}
    let mut pixels=Pixmap::new(w,h).ok_or("E_LIMIT: native viewport allocation")?;pixels.fill(Color::from_rgba8(BG[0],BG[1],BG[2],255));
    Ok(Frame{pixels,hits:Vec::new(),semantics:Vec::new(),diagnostic:None})
}
fn text(f:&mut Frame,x:f32,y:f32,size:f32,value:&str,color:[u8;3],width:f32,face:Face){
    if width>0.&&y>=-size&&y<f.pixels.height() as f32+size{typography::draw(f,x,y,size,value,color,width,face);}
}
fn paragraph(f:&mut Frame,r:[f32;4],value:&str,size:f32,color:[u8;3])->f32{
    let mut y=r[1]+size;
    for line in typography::lines(value,size,r[2],Face::Sans){if y>r[1]+r[3]{break;}text(f,r[0],y,size,&line,color,r[2],Face::Sans);y+=size*1.48;}
    y-r[1]+8.
}
fn button(f:&mut Frame,r:[f32;4],label:&str,q:Value,active:bool){
    f.rect(r,if active{[44,69,72]}else{[31,47,53]});text(f,r[0]+12.,r[1]+r[3]*0.64,14.,label,if active{INK}else{ACCENT},r[2]-22.,Face::Sans);
    f.semantic(r,"button",label,Some(q.clone()));f.hits.push(Hit{rect:r,action:q});
}
fn error(f:&mut Frame,r:[f32;4],message:&str){
    paragraph(f,[r[0]+16.,r[1]+16.,r[2]-32.,r[3]-32.],message,14.,ERROR);
    f.semantic(r,"status",message,None);
}
fn visible(f:&Frame,r:[f32;4])->bool{r[1]+r[3]>90.&&r[1]<f.pixels.height() as f32-36.}
fn image_rect(image:&image::RgbaImage,r:[f32;4],state:&Value)->[f32;4]{
    let zoom=state["imageZoom"].as_f64().unwrap_or(1.).clamp(0.1,20.) as f32;
    let scale=(r[2]/image.width() as f32).min(r[3]/image.height() as f32)*zoom;
    let w=image.width() as f32*scale;let h=image.height() as f32*scale;
    [r[0]+(r[2]-w)*0.5+state["imagePanX"].as_f64().unwrap_or(0.) as f32,
        r[1]+(r[3]-h)*0.5+state["imagePanY"].as_f64().unwrap_or(0.) as f32,w,h]
}
fn blit(f:&mut Frame,rgba:&[u8],w:u32,h:u32,r:[f32;4],clip:[f32;4],c:&AtomicBool)->Result<()>{
    if w==0||h==0||rgba.len()!=w as usize*h as usize*4||r[2]<=0.||r[3]<=0.{return Err("E_INTEGRITY: native raster extent".into());}
    let fw=f.pixels.width();let fh=f.pixels.height();
    let left=r[0].max(clip[0]).max(0.).ceil() as u32;let right=(r[0]+r[2]).min(clip[0]+clip[2]).min(fw as f32).floor().max(0.) as u32;
    let top=r[1].max(clip[1]).max(0.).ceil() as u32;let bottom=(r[1]+r[3]).min(clip[1]+clip[3]).min(fh as f32).floor().max(0.) as u32;
    let dst=f.pixels.data_mut();
    for y in top..bottom{if y%32==0{check(c)?;}for x in left..right{
        let sx=(((x as f32+0.5-r[0])/r[2]*w as f32)-0.5).clamp(0.,w as f32-1.);
        let sy=(((y as f32+0.5-r[1])/r[3]*h as f32)-0.5).clamp(0.,h as f32-1.);
        let (ix,iy)=(sx.floor() as u32,sy.floor() as u32);let (fx,fy)=(sx-ix as f32,sy-iy as f32);
        let taps=[(ix,iy,(1.-fx)*(1.-fy)),((ix+1).min(w-1),iy,fx*(1.-fy)),(ix,(iy+1).min(h-1),(1.-fx)*fy),((ix+1).min(w-1),(iy+1).min(h-1),fx*fy)];
        // Native media and scene rasters have straight alpha. Interpolate
        // premultiplied samples so hidden RGB at transparent edges cannot
        // bleed into the visible artwork; tiny-skia keeps that representation.
        let mut sample=[0.;4];for(tx,ty,weight)in taps{let at=((ty*w+tx)*4)as usize;let alpha=rgba[at+3]as f32/255.;
            for k in 0..3{sample[k]+=rgba[at+k]as f32*alpha*weight;}sample[3]+=rgba[at+3]as f32*weight;}
        let at=((y*fw+x)*4) as usize;let alpha=sample[3]/255.;for k in 0..3{dst[at+k]=(sample[k]+dst[at+k] as f32*(1.-alpha)).round().clamp(0.,255.) as u8;}
        dst[at+3]=(sample[3]+dst[at+3]as f32*(1.-alpha)).round().clamp(0.,255.)as u8;
    }}Ok(())
}
fn draw_image(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],expanded:bool,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    let live=held.checked_add(frame_memory(f)?).ok_or("E_LIMIT: image viewport retention")?;let _cap=grant.cap(available(s,live)?)?;
    let time_ms=s.view_state["timeMs"].as_u64().unwrap_or_else(||s.view_state["tick"].as_u64().unwrap_or(0).saturating_mul(50));
    let animated=matches!(card["medium"].as_str(),Some("animation"|"animation-study"))||card["native"]["frames"].is_array()||s.view_state["media"]==card["id"];
    let(native_bytes,encoded)=crate::native_program::canonical_extent(&card["native"],grant.memory(),0)?;
    if native_bytes.checked_mul(2).and_then(|n|n.checked_add(encoded.checked_mul(2)?)).is_none_or(|n|n>grant.memory()){return Err("E_RESOURCE_EXHAUSTED: image source identity scratch".into());}
    grant.charge(encoded.checked_mul(4).ok_or("E_LIMIT: image source hash work")?)?;
    let key=format!("{}:{}:{}:{}",s.source.revision(),card["id"],crate::operative::digest("native-image-view",&card["native"] )?,if animated{time_ms}else{0});
    let cached=s.media_cache.borrow_mut().get(&key);
    let image=if let Some(image)=cached{image}else{let image=Arc::new(media::image_granted(grant,&card["native"],time_ms,c)?);
        if (image.as_raw().capacity()as u64).checked_add(key.capacity()as u64+4096).is_none_or(|n|n>available(s,live).unwrap_or(0)){return Err("E_RESOURCE_EXHAUSTED: decoded native image retention".into());}
        s.media_cache.borrow_mut().insert(key,Arc::clone(&image));image};
    let state=if expanded{&s.view_state}else{&Value::Null};let image_bounds=image_rect(&image,r,state);
    blit(f,image.as_raw(),image.width(),image.height(),image_bounds,r,c)?;
    let mut q=action(snapshot,"imagePick");q["object"]=card["id"].clone();q["imageRect"]=json!(image_bounds);q["imageExtent"]=json!([image.width(),image.height()]);
    q["pan"]=json!(expanded);q["imagePanX"]=state["imagePanX"].as_f64().unwrap_or(0.).into();q["imagePanY"]=state["imagePanY"].as_f64().unwrap_or(0.).into();
    f.hits.push(Hit{rect:r,action:q});f.semantic(r,"image",card["title"].as_str().unwrap_or("Native illustration"),Some(select_action(snapshot,card["id"].as_str().ok_or("E_TYPE: illustration object")?)));
    if let Some(feature)=s.view_state["selected"]["feature"].as_str(){
        for binding in image_bindings(snapshot,card["id"].as_str().ok_or("E_TYPE: image ID")?,&card["native"])?{
            if binding["feature"]!=feature{continue;}
            let locator=&binding["locator"];let points=locator["points"].as_array().or_else(||locator["polygon"].as_array());
            if let Some(points)=points{
                let normalized=locator["coordinateSpace"]=="normalized";
                let mut mapped=Vec::new();for p in points.iter().take(16384){let [x,y]:[f32;2]=serde_json::from_value(p.clone())?;
                    mapped.push([image_bounds[0]+x*image_bounds[2]/if normalized{1.}else{image.width() as f32},image_bounds[1]+y*image_bounds[3]/if normalized{1.}else{image.height() as f32}]);}
                if let Some(first)=mapped.first().copied(){mapped.push(first);}f.path(&mapped,ACCENT,false);
            }
        }
    }Ok(())
}
fn draw_mesh(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    let live=held.checked_add(frame_memory(f)?).ok_or("E_LIMIT: mesh viewport retention")?;
    let id=card["id"].as_str().ok_or("E_TYPE: mesh object")?;let (key,asset,budget)=asset(s,snapshot,id,grant,live,c)?;let view=view(s,&json!({"object":id}))?;
    let w=r[2].floor().max(1.) as u32;let h=r[3].floor().max(1.) as u32;
    let rendered=mesh_frame(s,grant,live,&key,&asset,w,h,&view,budget,c)?;
    blit(f,rendered.rgba(),w,h,[r[0],r[1],w as f32,h as f32],r,c)?;
    let mut q=action(snapshot,"scenePick");q["object"]=json!(id);q["width"]=json!(w);q["height"]=json!(h);q["view"]=view.value();q["orbit"]=json!(true);
    f.hits.push(Hit{rect:r,action:q});f.semantic(r,"image","Interactive native mesh",Some(select_action(snapshot,id)));Ok(())
}
fn palette(snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4])->Result<f32>{
    let mut y=r[1];let value=body(&card["palette"]);let swatches=value.as_array().or_else(||value["swatches"].as_array()).or_else(||value["colors"].as_array());
    if let Some(swatches)=swatches{let width=(r[2]/swatches.len().clamp(1,8) as f32).min(160.);let mut x=r[0];
        for (i,swatch) in swatches.iter().enumerate(){if i>0&&x+width>r[0]+r[2]+1.{x=r[0];y+=45.;}
            let rgb=if let Some(v)=swatch["rgb"].as_array(){if v.len()<3{return Err("E_TYPE: palette color".into());}std::array::from_fn(|k|v[k].as_u64().unwrap_or(256).min(256) as u16)}else{
                let hex=swatch["hex"].as_str().or_else(||swatch["color"].as_str()).ok_or("E_TYPE: palette color")?.trim_start_matches('#');
                if hex.len()!=6{return Err("E_TYPE: palette color".into());}let mut rgb=[0u16;3];for k in 0..3{rgb[k]=u16::from_str_radix(&hex[k*2..k*2+2],16)?;}rgb};
            if rgb.iter().any(|v|*v>255){return Err("E_TYPE: palette channel".into());}f.rect([x,y,width-8.,16.],rgb.map(|v|v as u8));
            let title=label(swatch);text(f,x,y+34.,12.,title,MUTED,width-8.,Face::Sans);
            if let Some(feature)=swatch["feature"].as_str().or_else(||swatch["target"].as_str()){
                let mut q=select_action(snapshot,card["id"].as_str().ok_or("E_TYPE: card identity")?);q["feature"]=json!(feature);
                f.hits.push(Hit{rect:[x,y,width-8.,40.],action:q.clone()});f.semantic([x,y,width-8.,40.],"button",title,Some(q));
            }x+=width;
        }y+=45.;
    }
    let legend=body(&card["legend"]);
    if let Some(value)=legend.as_str().or_else(||legend["text"].as_str()){y+=paragraph(f,[r[0],y,r[2],r[3]-(y-r[1])],value,12.,MUTED);}
    else if let Some(entries)=legend.as_array().or_else(||legend["entries"].as_array()){
        for entry in entries.iter().take(64){let value=entry["text"].as_str().or_else(||entry["description"].as_str()).unwrap_or_else(||label(entry));
            if y+16.>r[1]+r[3]{break;}y+=paragraph(f,[r[0],y,r[2],48.],value,12.,MUTED);}
    }Ok(y-r[1])
}
fn content_text(value:&Value)->Option<&str>{value.as_str().or_else(||value["text"].as_str()).or_else(||value["description"].as_str()).or_else(||value["summary"].as_str())}
fn identity(snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4])->Result<()>{
    let v=&card["native"];let mut y=r[1];
    for (field,title) in [("name","Name"),("species","Species"),("transformation","Identity"),("series","Series"),("taxonomyIds","Canonical identifiers"),
        ("personality","Personality"),("lore","Lore"),("powers","Powers"),("status","Status")]{
        if v[field].is_null(){continue;}let display=if let Some(s)=v[field].as_str(){s.to_owned()}else if let Some(a)=v[field].as_array(){a.iter().filter_map(|v|v.as_str().or_else(||v["label"].as_str())).collect::<Vec<_>>().join(", ")}else{continue};
        if y+38.>r[1]+r[3]{break;}text(f,r[0],y+12.,11.,title,ACCENT,r[2],Face::Sans);y+=18.;y+=paragraph(f,[r[0],y,r[2],72.],&display,14.,INK);
    }
    if let Some(samples)=card["voiceSamples"].as_array(){
        if !samples.is_empty(){text(f,r[0],y+18.,16.,"Voice",INK,r[2],Face::Serif);y+=30.;}
        for sample in samples{if y+38.>r[1]+r[3]{break;}let mut q=action(snapshot,"mediaSelect");q["object"]=sample["id"].clone();q["playing"]=json!(true);
            button(f,[r[0],y,r[2],32.],sample["title"].as_str().unwrap_or("Attributed recording"),q,false);y+=40.;}
    }Ok(())
}
fn information(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    if r[2]<1.||r[3]<1.{return Ok(());}
    let active=held.checked_add(frame_memory(f)?).ok_or("E_LIMIT: contextual panel outer memory")?;let _cap=grant.cap(available(s,active)?)?;
    let panel_bytes=(r[2].ceil()as u64).checked_mul(r[3].ceil()as u64).and_then(|n|n.checked_mul(4)).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: contextual panel memory")?;
    let _panel=grant.hold(panel_bytes)?;
    let state=&snapshot["viewState"];let id=&card["id"];
    let scrollable=id==&state["selected"]["object"]||id==&state["selected"]["feature"]||id==&state["graphFocus"];
    let field=if id==&state["graphFocus"]{"graphDetailScroll"}else{"detailScroll"};
    let offset=if scrollable{state[field].as_f64().unwrap_or(0.).max(0.)as f32}else{0.};
    let mut panel=frame(r[2].ceil()as u32,r[3].ceil()as u32)?;panel.pixels.fill(Color::from_rgba8(CARD[0],CARD[1],CARD[2],255));
    let height=knowledge::draw(snapshot,card,&mut panel,r[2],offset,grant,c)?;
    let interaction=frame_memory(&panel)?.saturating_sub(panel.pixels.data().len()as u64);
    let _interactions=grant.hold(interaction.checked_mul(2).and_then(|n|n.checked_add(32768)).ok_or("E_LIMIT: contextual hit transfer memory")?)?;
    if scrollable{let mut q=action(snapshot,"viewPan");q["area"]=json!(field);q["offset"]=json!(offset);q["max"]=json!((height-r[3]).max(0.));panel.hits.insert(0,Hit{rect:[0.,0.,r[2],r[3]],action:q});}
    else if height>r[3]{let mut q=select_action(snapshot,id.as_str().ok_or("E_TYPE: context object")?);q["pane"]=json!("knowledge");button(&mut panel,[0.,(r[3]-36.).max(0.),r[2],34.],"Read complete knowledge",q,false);}
    blit(f,panel.pixels.data(),panel.pixels.width(),panel.pixels.height(),r,r,c)?;
    let clip=|b:[f32;4]|->[f32;4]{let left=b[0].max(0.);let top=b[1].max(0.);let right=(b[0]+b[2]).min(r[2]);let bottom=(b[1]+b[3]).min(r[3]);[r[0]+left,r[1]+top,(right-left).max(0.),(bottom-top).max(0.)]};
    for mut hit in panel.hits{hit.rect=clip(hit.rect);if hit.rect[2]>0.&&hit.rect[3]>0.{f.hits.push(hit);}}
    for mut node in panel.semantics{node.rect=clip(node.rect);if node.rect[2]>0.&&node.rect[3]>0.{f.semantics.push(node);}}Ok(())
}
fn audio_card(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    let _cap=grant.cap(available(s,held.checked_add(frame_memory(f)?).ok_or("E_LIMIT: audible viewport retention")?)?)?;
    let id=card["id"].as_str().ok_or("E_TYPE: audible object")?;let info=media::info_granted(grant,snapshot,id,c)?;
    let duration=info["durationMs"].as_u64().ok_or("E_TYPE: audible duration")?;
    let playing=s.view_state["playing"]==true&&s.view_state["media"]==id;
    let mut q=action(snapshot,"mediaSelect");q["object"]=json!(id);q["playing"]=json!(!playing);
    button(f,[r[0],r[1]+8.,100.,36.],if playing{"Pause"}else{"Play"},q,playing);
    text(f,r[0]+116.,r[1]+32.,14.,&format!("{}:{:02}",duration/60_000,(duration/1000)%60),MUTED,r[2]-120.,Face::Sans);
    // Timeline segments are authored musical/phonetic intervals, not a
    // decorative waveform unrelated to the sound.
    let segments=card["native"]["segments"].as_array().or_else(||card["native"]["structure"].as_array());
    let timeline=[r[0],r[1]+64.,r[2],54.];f.rect(timeline,[19,30,36]);
    if let Some(segments)=segments{for segment in segments{
        let start=segment["startMs"].as_u64().ok_or("E_TYPE: interval start")?;let end=segment["endMs"].as_u64().ok_or("E_TYPE: interval end")?;
        if start>=end||end>duration{return Err("E_INTEGRITY: musical or phonetic interval".into());}
        let x=timeline[0]+start as f32/duration.max(1) as f32*timeline[2];let width=(end-start) as f32/duration.max(1) as f32*timeline[2];
        f.rect([x,timeline[1],width-1.,timeline[3]],[45,65,70]);text(f,x+4.,timeline[1]+31.,12.,label(segment),INK,width-8.,Face::Sans);
        let mut q=action(snapshot,"mediaSeek");q["object"]=json!(id);q["milliseconds"]=json!(start);
        f.hits.push(Hit{rect:[x,timeline[1],width,timeline[3]],action:q});
    }}
    let cursor=s.view_state["timeMs"].as_u64().unwrap_or_else(||s.view_state["tick"].as_u64().unwrap_or(0).saturating_mul(50));
    let cursor=if s.view_state["mediaLoop"]==true{cursor%duration.max(1)}else{cursor.min(duration.saturating_sub(1))};
    if s.view_state["media"]==id{f.rect([timeline[0]+cursor as f32/duration.max(1) as f32*timeline[2],timeline[1],2.,timeline[3]],ACCENT);}
    let mut scrub=action(snapshot,"mediaScrub");scrub["object"]=json!(id);scrub["durationMs"]=json!(duration);f.hits.push(Hit{rect:timeline,action:scrub});
    if let Some(attribution)=card["native"]["attribution"].as_str(){paragraph(f,[r[0],r[1]+132.,r[2],r[3]-132.],attribution,13.,MUTED);}
    Ok(())
}
fn draw_content(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],expanded:bool,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    draw_content_at(s,snapshot,card,f,r,expanded,0,grant,held,c)
}
fn draw_content_at(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],expanded:bool,depth:usize,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    if depth>32{return Err("E_LIMIT: representation reference depth".into());}
    let medium=card["medium"].as_str().unwrap_or("native");let v=&card["native"];
    if is_mesh(snapshot,card){return draw_mesh(s,snapshot,card,f,r,grant,held,c);}
    if matches!(medium,"audio"|"audio-study")||v["audio"].is_object(){return audio_card(s,snapshot,card,f,r,grant,held,c);}
    if medium=="identity"{return identity(snapshot,card,f,r);}
    if medium=="independent-asset"{
        let gap=16.;let half=(r[2]-gap)*0.5;
        draw_image(s,snapshot,&card["illustration"],f,[r[0],r[1],half,r[3]-84.],expanded,grant,held,c)?;
        palette(snapshot,&card["illustration"],f,[r[0],r[1]+r[3]-76.,half,76.])?;
        return draw_mesh(s,snapshot,&card["mesh"],f,[r[0]+half+gap,r[1],half,r[3]],grant,held,c);
    }
    if is_image(snapshot,card){
        let palette_height=if card["palette"].is_null()&&card["legend"].is_null(){0.}else{84.};
        draw_image(s,snapshot,card,f,[r[0],r[1],r[2],(r[3]-palette_height).max(1.)],expanded,grant,held,c)?;
        if palette_height>0.{palette(snapshot,card,f,[r[0],r[1]+r[3]-palette_height+8.,r[2],palette_height-8.])?;}
        return Ok(());
    }
    if matches!(medium,"taxonomy"|"relations")||v["nodes"].is_array()||v["nodes"].is_object(){return graph(s,snapshot,card,f,r,&s.view_state,grant,held,c);}
    if v["representation"].as_str().is_some(){
        let id=v["representation"].as_str().ok_or("E_TYPE: representation")?;
        if id==card["id"].as_str().unwrap_or(""){return Err("E_INTEGRITY: self-referential representation".into());}
        let child=card_for(snapshot,id)?;let retained=held.checked_add(value_memory(&[&child])?).ok_or("E_LIMIT: referenced representation retention")?;
        return draw_content_at(s,snapshot,&child,f,r,expanded,depth+1,grant,retained,c);
    }
    information(s,snapshot,card,f,r,grant,held,c)
}
fn card(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    if !visible(f,r){return Ok(());}check(c)?;f.rect(r,CARD);
    let id=card["id"].as_str().ok_or("E_TYPE: native card ID")?;let title=card["title"].as_str().unwrap_or("");
    let q=select_action(snapshot,id);f.hits.push(Hit{rect:r,action:q.clone()});f.semantic(r,"group",title,Some(q));
    let temporal=matches!(card["medium"].as_str(),Some("animation"|"animation-study"));
    text(f,r[0]+18.,r[1]+29.,18.,title,INK,r[2]-if temporal{140.}else{36.},Face::Serif);
    if temporal{let mut q=action(snapshot,"mediaSelect");q["object"]=json!(id);q["playing"]=json!(s.view_state["media"]!=id||s.view_state["playing"]!=true);
        button(f,[r[0]+r[2]-110.,r[1]+10.,94.,30.],if s.view_state["media"]==id&&s.view_state["playing"]==true{"Pause"}else{"Play"},q,false);}
    if card["medium"]=="theme-version"{let version=card["native"]["version"].as_str().or_else(||card["native"]["id"].as_str()).unwrap_or(id);
        let mut q=action(snapshot,"viewVersion");q["version"]=json!(version);button(f,[r[0]+r[2]-130.,r[1]+10.,114.,30.],"Open version",q,false);}
    let inner=[r[0]+16.,r[1]+48.,r[2]-32.,r[3]-64.];
    if let Err(e)=draw_content(s,snapshot,card,f,inner,false,grant,held,c){if c.load(Ordering::Acquire){return Err(e);}error(f,inner,&e.to_string());}
    Ok(())
}

fn graph(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],state:&Value,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    let value=&card["native"];let raw=&value["nodes"];
    let remaining=available(s,held.checked_add(frame_memory(f)?).ok_or("E_LIMIT: graph viewport memory")?)?;let mut index_bytes=2048u64;
    let mut admit=|id:&str|->Result<()>{index_bytes=index_bytes.checked_add(id.len()as u64+512).filter(|n|*n<=remaining/2).ok_or("E_RESOURCE_EXHAUSTED: graph index and visible selection memory")?;grant.charge(1)};
    // The graph indexes source objects by reference; it does not duplicate
    // complete native meshes, taxonomies or evidence into a UI authority.
    let mut nodes=BTreeMap::new();if let Some(m)=raw.as_object(){for(id,v)in m{admit(id)?;nodes.insert(id.clone(),v);}}
    else if let Some(a)=raw.as_array(){for v in a{let id=v["id"].as_str().ok_or("E_TYPE: graph node identity")?;admit(id)?;if nodes.insert(id.into(),v).is_some(){return Err("E_IDENTITY: duplicate graph node".into());}}}
    // A relation workspace can contain authoritative semantic object handles
    // directly, without copying those objects into a visual graph authority.
    let edges=value["edges"].as_array().or_else(||value["relations"].as_array()).or_else(||card["relations"].as_array()).map(Vec::as_slice).unwrap_or(&[]);
    for edge in edges{grant.charge(1)?;
        for key in ["from","to","subject","target"]{if let Some(id)=edge[key].as_str(){if let Ok(record)=object(snapshot,id){if !nodes.contains_key(id){admit(id)?;nodes.insert(id.into(),body(record));}}}}
        for target in edge["ports"].as_object().into_iter().flat_map(|m|m.values()){if let Some(id)=target.as_str().or_else(||target["object"].as_str()){if let Ok(record)=object(snapshot,id){if !nodes.contains_key(id){admit(id)?;nodes.insert(id.into(),body(record));}}}}
    }
    if nodes.is_empty(){return Err("E_INCOMPLETE: graph contains no native nodes".into());}
    if nodes.len()>100_000||edges.len()>200_000{return Err("E_LIMIT: graph workspace extent".into());}
    let focus=state["graphFocus"].as_str();let search=state["graphSearch"].as_str().unwrap_or("").to_lowercase();
    let mut display=BTreeSet::new();
    for(id,node)in &nodes{
        if !search.is_empty()&&!format!("{} {}",label(node),id).to_lowercase().contains(&search){continue;}
        if focus.is_none()||focus==Some(id.as_str())||node["parent"]==focus.unwrap_or("")||node["parents"].as_array().is_some_and(|a|a.iter().any(|v|v==focus.unwrap_or(""))){display.insert(id.clone());}
    }
    if let Some(focus)=focus{for edge in edges{if edge["from"]==focus{if let Some(id)=edge["to"].as_str(){admit(id)?;display.insert(id.into());}}if edge["to"]==focus{if let Some(id)=edge["from"].as_str(){admit(id)?;display.insert(id.into());}}}}
    let offset=state["graphOffset"].as_u64().unwrap_or(0) as usize;
    let list_width=if focus.is_some()&&r[2]>=620.{r[2]*0.42}else{r[2]};
    let mut search_request=action(snapshot,"viewMenu");search_request["kind"]=json!("search");search_request["object"]=card["id"].clone();
    button(f,[r[0],r[1],list_width,30.],if search.is_empty(){"Search native knowledge"}else{&search},search_request,false);
    let mut y=r[1]+42.;
    if let Some(focus)=focus{let mut q=action(snapshot,"viewGraph");q["focus"]=Value::Null;button(f,[r[0],y,list_width,30.],"All branches",q,false);y+=42.;
        if let Some(node)=nodes.get(focus){text(f,r[0],y+16.,15.,label(node),INK,list_width,Face::Serif);y+=26.;}}
    let detail_below=focus.is_some()&&r[2]<620.;let list_height=if detail_below{r[3]*0.44}else{r[3]-42.};
    let rows=((list_height-(y-r[1])-38.)/56.).floor().max(1.) as usize;let shown=display.iter().skip(offset).take(rows).collect::<Vec<_>>();
    grant.charge((rows as u64).checked_mul((nodes.len()+edges.len())as u64).ok_or("E_LIMIT: graph visible relationship work")?)?;
    for id in shown{let Some(node)=nodes.get(id)else{continue;};let has_children=nodes.values().any(|n|n["parent"]==id.as_str())||edges.iter().any(|e|e["from"]==id.as_str());
        let mut q=action(snapshot,"viewGraph");q["focus"]=json!(id);q["object"]=card["id"].clone();q["node"]=json!(id);
        button(f,[r[0],y,list_width,42.],label(node),q,focus==Some(id.as_str()));
        if has_children{text(f,r[0]+list_width-26.,y+27.,16.,"›",ACCENT,18.,Face::Sans);}y+=54.;
    }
    if offset+rows<display.len(){let mut q=action(snapshot,"viewGraph");q["offset"]=json!(offset+rows);button(f,[r[0],r[1]+list_height-32.,list_width,30.],"More",q,false);}
    if let Some(id)=focus{if let Some(node)=nodes.get(id){
        let detail=if detail_below{[r[0],r[1]+list_height+18.,r[2],r[3]-list_height-18.]}else{[r[0]+list_width+24.,r[1],r[2]-list_width-24.,r[3]]};
        let mut selected=if object(snapshot,id).is_ok(){card_for(snapshot,id)?}else{json!({"id":id,"native":node,"title":label(node),"actions":{}})};
        selected["native"]["relations"]=json!(edges.iter().filter(|e|e["from"]==id||e["to"]==id||e["subject"]==id||e["target"]==id||e["ports"].as_object().is_some_and(|p|p.values().any(|v|v==id||v["object"]==id))).collect::<Vec<_>>());
        if let Some(representation)=node["representation"].as_str(){
            if representation!=card["id"].as_str().unwrap_or("")&&representation!=id{
                let visual=card_for(snapshot,representation)?;
                if matches!(visual["medium"].as_str(),Some("illustration"|"mesh"|"audio"|"animation")){
                    let mut retained=held.checked_add(value_memory(&[&selected,&visual])?).ok_or("E_LIMIT: graph selection retention")?;
                    retained=retained.checked_add(index_bytes).ok_or("E_LIMIT: graph index retention")?;
                    draw_content_at(s,snapshot,&visual,f,[detail[0],detail[1],detail[2],detail[3]*0.55],false,1,grant,retained,c)?;
                    information(s,snapshot,&selected,f,[detail[0],detail[1]+detail[3]*0.60,detail[2],detail[3]*0.40],grant,retained,c)?;
                }else{let retained=held.checked_add(index_bytes).and_then(|n|n.checked_add(value_memory(&[&selected,&visual]).ok()?)).ok_or("E_LIMIT: graph context retention")?;information(s,snapshot,&selected,f,detail,grant,retained,c)?;}
            }else{let retained=held.checked_add(index_bytes).and_then(|n|n.checked_add(value_memory(&[&selected]).ok()?)).ok_or("E_LIMIT: graph context retention")?;information(s,snapshot,&selected,f,detail,grant,retained,c)?;}
        }else{let retained=held.checked_add(index_bytes).and_then(|n|n.checked_add(value_memory(&[&selected]).ok()?)).ok_or("E_LIMIT: graph context retention")?;information(s,snapshot,&selected,f,detail,grant,retained,c)?;}
    }}
    Ok(())
}

fn expanded(s:&NativeSession,snapshot:&Value,id:&str,f:&mut Frame,grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    let selected=crate::derivatives::select(snapshot,&json!({"object":id,"feature":s.view_state["selected"]["feature"]}))?;let card=&selected["content"];
    let w=f.pixels.width() as f32;let h=f.pixels.height() as f32;let mut back=action(snapshot,"viewSelect");back["object"]=Value::Null;
    button(f,[24.,100.,84.,32.],"Back",back,false);text(f,124.,124.,22.,card["title"].as_str().unwrap_or(""),INK,w-148.,Face::Serif);
    let side=if w>=900.{300.}else{0.};let content=[24.,150.,w-48.-side-if side>0.{20.}else{0.},h-212.];f.rect(content,CARD);
    let inner=[content[0]+12.,content[1]+12.,content[2]-24.,content[3]-24.];
    let mut context=card.clone();context["native"]=selected["context"].clone();
    if !selected["featureRecord"].is_null(){context["native"]=selected["featureRecord"]["native"].clone();context["id"]=selected["featureRecord"]["id"].clone();}
    if let Some(feature)=s.view_state["selected"]["feature"].as_str(){if let Ok(record)=object(snapshot,feature){context["native"]=body(record).clone();context["id"]=json!(feature);}}
    let knowledge=s.view_state["detailPane"]=="knowledge";
    context["featureRelations"]=selected["featureRelations"].clone();context["correspondence"]=selected["correspondence"].clone();
    let retained=held.checked_add(value_memory(&[&selected,&context])?).ok_or("E_LIMIT: expanded native selection retention")?;
    let result=if knowledge{information(s,snapshot,&context,f,inner,grant,retained,c)}else{draw_content(s,snapshot,card,f,inner,true,grant,retained,c)};
    if let Err(e)=result{if c.load(Ordering::Acquire){return Err(e);}error(f,inner,&e.to_string());}
    let has_view=is_mesh(snapshot,card)||is_image(snapshot,card)||matches!(card["medium"].as_str(),Some("audio"|"audio-study"|"independent-asset"));
    let narrow=w<340.;let menu_width=if narrow{(w-58.)*0.5}else{112.};
    if has_view{let mut menu=action(snapshot,"viewMenu");menu["object"]=json!(id);button(f,[24.,h-62.,menu_width,28.],if narrow{"View"}else{"View options"},menu,false);}
    let mut details=select_action(snapshot,id);details["feature"]=s.view_state["selected"]["feature"].clone();details["pane"]=json!(if knowledge{"representation"}else{"knowledge"});
    let details_x=if has_view{34.+menu_width}else{24.};button(f,[details_x,h-62.,(w-details_x-24.).min(150.),28.],if narrow{if knowledge{"Content"}else{"Details"}}else if knowledge{"Representation"}else{"Knowledge"},details,knowledge);
    if side>0.{
        let side_rect=[w-24.-side,150.,side,h-212.];f.rect(side_rect,CARD);
        text(f,side_rect[0]+18.,side_rect[1]+30.,18.,"Selection",INK,side-36.,Face::Serif);
        information(s,snapshot,&context,f,[side_rect[0]+18.,side_rect[1]+52.,side-36.,side_rect[3]*0.60],grant,retained,c)?;
        let mut y=side_rect[1]+side_rect[3]*0.67;
        for related in selected["related"].as_array().into_iter().flatten().take(8){
            let Some(id)=related["id"].as_str()else{continue;};if y+34.>side_rect[1]+side_rect[3]{break;}
            button(f,[side_rect[0]+18.,y,side-36.,30.],label(&related["native"]),select_action(snapshot,id),false);y+=38.;
        }
    }
    Ok(())
}

pub fn render(s:&NativeSession,w:u32,h:u32,c:&AtomicBool)->Result<Frame>{
    if w<260||h<200{return Err("E_LIMIT: native interface viewport".into());}
    let scale=s.view_state["textScale"].as_u64().unwrap_or(100)as f64/100.;
    if !scale.is_finite()||!(0.75..=2.).contains(&scale){return Err("E_RANGE: native interface scale".into());}
    if (scale-1.).abs()<f64::EPSILON{return render_layout(s,w,h,c);}
    let logical=[(f64::from(w)/scale).ceil()as u32,(f64::from(h)/scale).ceil()as u32];
    let mut source=render_layout(s,logical[0],logical[1],c)?;
    let source_bytes=frame_memory(&source)?;
    let output_bytes=u64::from(w).checked_mul(u64::from(h)).and_then(|n|n.checked_mul(4)).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: scaled viewport memory")?;
    if output_bytes>available(s,source_bytes)?{return Err("E_RESOURCE_EXHAUSTED: simultaneous source and scaled viewport memory".into());}
    let mut result=frame(w,h)?;
    blit(&mut result,source.pixels.data(),logical[0],logical[1],[0.,0.,w as f32,h as f32],[0.,0.,w as f32,h as f32],c)?;
    let factor=[w as f32/logical[0]as f32,h as f32/logical[1]as f32];
    for mut hit in source.hits.drain(..){hit.rect=[hit.rect[0]*factor[0],hit.rect[1]*factor[1],hit.rect[2]*factor[0],hit.rect[3]*factor[1]];hit.action["inputScale"]=json!(factor);result.hits.push(hit);}
    for mut node in source.semantics.drain(..){node.rect=[node.rect[0]*factor[0],node.rect[1]*factor[1],node.rect[2]*factor[0],node.rect[3]*factor[1]];result.semantics.push(node);}
    result.diagnostic=source.diagnostic;Ok(result)
}
fn render_layout(s:&NativeSession,w:u32,h:u32,c:&AtomicBool)->Result<Frame>{
    let snapshot=view_snapshot(s,c)?;let descriptor=describe(&snapshot)?;
    if descriptor["humanFacing"]==false{return Err("E_MACHINE_ONLY: Identification Taxonomy exposes native queries and operations".into());}
    let held=value_memory(&[&snapshot,&descriptor])?;let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;
    if u64::from(w).checked_mul(u64::from(h)).and_then(|n|n.checked_mul(4)).and_then(|n|n.checked_add(65536)).is_none_or(|n|n>available(s,held).unwrap_or(0)){return Err("E_RESOURCE_EXHAUSTED: native layout framebuffer".into());}
    let mut f=frame(w,h)?;let width=w as f32;let height=h as f32;
    let sections=descriptor["sections"].as_array().ok_or("E_PROFILE: fixed sections")?;
    let current=if let Some(id)=s.view_state["section"].as_str(){sections.iter().position(|v|v["id"]==id).ok_or("E_SCOPE: derivative section")?}else{s.view_state["section"].as_u64().unwrap_or(0) as usize};
    let section=sections.get(current).ok_or("E_SCOPE: derivative section")?;
    let title=descriptor["title"].as_str().unwrap_or("Asterion");
    let scroll=s.view_state["scroll"].as_f64().unwrap_or(0.).max(0.) as f32;
    let mut pan=action(&snapshot,"viewPan");pan["offset"]=json!(scroll);f.hits.push(Hit{rect:[0.,94.,width,height-130.],action:pan});
    if let Some(id)=selected(s){expanded(s,&snapshot,id,&mut f,&grant,held,c)?;}
    else{
        let cards=section["cards"].as_array().ok_or("E_PROFILE: native cards")?;let mut y=112.-scroll;let gap=20.;let available=width-48.;
        if descriptor["profile"]=="K01"{
            let model=cards.iter().find(|c|c["role"]=="character.model");let identity=cards.iter().find(|c|c["role"]=="character.identity");
            if width>=700.{let left=available*0.60;let row=480.;
                if let Some(card_value)=model{card(s,&snapshot,card_value,&mut f,[24.,y,left-gap*0.5,row],&grant,held,c)?;}
                if let Some(card_value)=identity{card(s,&snapshot,card_value,&mut f,[24.+left+gap*0.5,y,available-left-gap*0.5,row],&grant,held,c)?;}y+=row+gap;
            }else{for card_value in [model,identity].into_iter().flatten(){let row=if card_value["medium"]=="identity"{440.}else{420.};card(s,&snapshot,card_value,&mut f,[24.,y,available,row],&grant,held,c)?;y+=row+gap;}}
            for roles in [["character.canonical","character.clinical"],["character.details",""],["character.clothing","character.weapons"],["character.equipment",""]]{
                let group=cards.iter().filter(|v|roles.iter().any(|r|!r.is_empty()&&v["role"]==*r)).collect::<Vec<_>>();
                let columns=if width>=700.{2}else{1};let cw=(available-gap*(columns-1) as f32)/columns as f32;
                for (i,card_value) in group.iter().enumerate(){card(s,&snapshot,card_value,&mut f,[24.+(i%columns) as f32*(cw+gap),y+(i/columns) as f32*540.,cw,520.],&grant,held,c)?;}
                y+=group.len().div_ceil(columns) as f32*540.;
            }
        }else{
            // Section order and role multiplicity come from the validated
            // profile. Large complete works lead; specific systems and studies
            // expand into their native workspace rather than an inspector grid.
            for card_value in cards{
                let medium=card_value["medium"].as_str().unwrap_or("");let row=match medium{
                    "illustration"|"animation"|"animation-study"|"mesh"|"result"=>520.,"audio"|"audio-study"=>240.,
                    "taxonomy"=>620.,"relations"|"theme-system"=>420.,"production"=>380.,_=>340.};
                card(s,&snapshot,card_value,&mut f,[24.,y,available,row],&grant,held,c)?;y+=row+gap;
            }
        }
        let missing=descriptor["missing"].as_array().ok_or("E_PROFILE: missing role projection")?;
        if !missing.is_empty(){let message=format!("Incomplete native content: {}",missing.iter().filter_map(|v|v["role"].as_str()).collect::<Vec<_>>().join(", "));
            if y<height-40.{error(&mut f,[24.,y,available,100.],&message);}f.diagnostic=Some(message);}
        if let Some(hit)=f.hits.iter_mut().find(|h|h.action["method"]=="viewPan"){hit.action["max"]=json!((y+scroll-height+72.).max(0.));}
    }
    // Persistent header is painted last and owns its input extent.
    f.rect([0.,0.,width,94.],BG);f.rect([24.,93.,width-48.,1.],LINE);
    f.hits.push(Hit{rect:[0.,0.,width,94.],action:json!({"method":"viewState"})});
    text(&mut f,24.,35.,24.,title,INK,width-48.,Face::Serif);let mut x=24.;
    let navigation_width=sections.iter().map(|section|(typography::measured(section["title"].as_str().unwrap_or(""),14.,Face::Sans)+26.).max(80.)+8.).sum::<f32>();
    if navigation_width>width-48.{let mut q=action(&snapshot,"viewMenu");q["kind"]=json!("sections");button(&mut f,[24.,52.,width-48.,30.],section["title"].as_str().unwrap_or("Sections"),q,true);}
    else{for (i,section) in sections.iter().enumerate(){let label=section["title"].as_str().unwrap_or("");let bw=(typography::measured(label,14.,Face::Sans)+26.).max(80.);
        let mut q=action(&snapshot,"viewSection");q["section"]=section["id"].clone();button(&mut f,[x,52.,bw,30.],label,q,i==current);x+=bw+8.;}}
    f.rect([0.,height-34.,width,34.],BG);f.hits.push(Hit{rect:[0.,height-34.,width,34.],action:json!({"method":"viewState"})});
    let mut q=action(&snapshot,"conversationPrompt");q["selection"]=s.view_state["selected"].clone();q["version"]=s.view_state["version"].clone();
    button(&mut f,[24.,height-30.,(width-48.).min(280.),26.],"Ask about or change this file",q,false);
    Ok(f)
}

/// Object-specific raster used by the same browser/native host frame endpoint.
pub fn render_object(s:&NativeSession,q:&Value,w:u32,h:u32,c:&AtomicBool)->Result<Frame>{
    guard(s,q)?;let snapshot=view_snapshot(s,c)?;let id=q["object"].as_str().ok_or("E_TYPE: frame object")?;
    let card=card_for(&snapshot,id)?;let held=value_memory(&[&snapshot,&card,q])?;let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;
    if u64::from(w).checked_mul(u64::from(h)).and_then(|n|n.checked_mul(4)).and_then(|n|n.checked_add(65536)).is_none_or(|n|n>available(s,held).unwrap_or(0)){return Err("E_RESOURCE_EXHAUSTED: native object framebuffer".into());}
    let mut f=frame(w,h)?;let r=[0.,0.,w as f32,h as f32];
    if is_mesh(&snapshot,&card){
        let live=held.checked_add(frame_memory(&f)?).ok_or("E_LIMIT: object framebuffer retention")?;
        let(key,asset,budget)=asset(s,&snapshot,id,&grant,live,c)?;let view=view(s,q)?;
        let rendered=mesh_frame(s,&grant,live,&key,&asset,w,h,&view,budget,c)?;
        blit(&mut f,rendered.rgba(),w,h,r,r,c)?;
    }else{draw_content(s,&snapshot,&card,&mut f,r,true,&grant,held,c)?;}
    Ok(f)
}

fn image_bindings(snapshot:&Value,id:&str,native:&Value)->Result<Vec<Value>>{
    let mut values=Vec::new();
    for v in native["semanticBindings"].as_array().into_iter().flatten(){
        let feature=v["target"].as_str().or_else(||v["feature"].as_str()).ok_or("E_TYPE: image semantic binding")?;
        values.push(json!({"feature":feature,"locator":v["locator"],"scope":v["scope"],"evidence":v["evidence"]}));
    }
    for edge in snapshot["data"]["character"]["correspondences"].as_array().into_iter().flatten(){if edge["representation"]==id{values.push(edge.clone());}}
    for region in native["regions"].as_array().into_iter().flatten(){if let Some(feature)=region["feature"].as_str(){
        values.push(json!({"feature":feature,"locator":{"kind":"polygon","points":region.get("points").or_else(||region.get("polygon")),"coordinateSpace":"pixels"},"scope":region["scope"],"evidence":region["evidence"]}));
    }}
    if values.len()>65536{return Err("E_LIMIT: image correspondence count".into());}Ok(values)
}

fn media_info(s:&NativeSession,snapshot:&Value,id:&str,animation:Option<u64>,c:&AtomicBool)->Result<Value>{
    let card=card_for(snapshot,id)?;
    if is_mesh(snapshot,&card){
        let held=value_memory(&[snapshot])?;let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;
        let(_,asset,_)=asset(s,snapshot,id,&grant,held,c)?;let index=usize::try_from(animation.or_else(||s.view_state["animation"].as_u64()).unwrap_or(0))?;
        let clips=asset.describe()["animation"]["clips"].as_array().ok_or("E_UNAVAILABLE: native animated mesh clips")?;
        let clip=clips.get(index).ok_or("E_RANGE: native animation clip")?;
        let seconds=clip["end"].as_f64().ok_or("E_TYPE: animation end")?-clip["start"].as_f64().ok_or("E_TYPE: animation start")?;
        if !seconds.is_finite()||seconds<=0.{return Err("E_RANGE: native animation duration".into());}
        return Ok(json!({"object":id,"revision":snapshot["revision"],"playable":true,"medium":"animation","animation":index,"startSeconds":clip["start"],
            "durationMs":(seconds*1000.).ceil()as u64,"clips":clips}));
    }
    media::info(s,snapshot,id,c)
}
fn view_menu(s:&NativeSession,snapshot:&Value,q:&Value,c:&AtomicBool)->Result<Value>{
    let kind=q["kind"].as_str().unwrap_or("representation");
    if kind=="sections"{let descriptor=describe(snapshot)?;let options=descriptor["sections"].as_array().ok_or("E_PROFILE: sections")?.iter().map(|section|{let mut request=action(snapshot,"viewSection");request["section"]=section["id"].clone();json!({"label":section["title"],"request":request})}).collect::<Vec<_>>();
        return Ok(json!({"nativeMenu":{"title":"Sections","revision":snapshot["revision"],"options":options}}));}
    let id=q["object"].as_str().or_else(||selected(s)).ok_or("E_TYPE: menu object")?;
    let card=card_for(snapshot,id)?;
    if kind=="search"{
        return Ok(json!({"nativeSearchPrompt":{"title":"Find native knowledge","revision":snapshot["revision"],"object":id,
            "value":s.view_state["graphSearch"],"selection":s.view_state["selected"]}}));
    }
    let mut options=Vec::new();
    if is_mesh(snapshot,&card){
        let held=value_memory(&[snapshot])?;let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;let(_,asset,_)=asset(s,snapshot,id,&grant,held,c)?;
        for mode in asset.describe()["viewerModes"].as_array().into_iter().flatten(){let mut request=action(snapshot,"viewMode");request["mode"]=mode.clone();
            options.push(json!({"label":match mode.as_str(){Some("surface")=>"Surface and materials",Some("topology")=>"Triangle topology",Some("uv")=>"Texture coordinates",_=>"Cross-section"},"request":request}));}
        for(factor,label)in [(0.8,"Zoom out"),(1.25,"Zoom in")]{let mut request=action(snapshot,"viewOrbit");request["zoom"]=json!((s.view_state["zoom"].as_f64().unwrap_or(1.)*factor).clamp(0.1,20.));options.push(json!({"label":label,"request":request}));}
        if s.view_state["selected"]["node"].is_u64(){let mut request=action(snapshot,"viewIsolate");request["isolation"]=json!([{"node":s.view_state["selected"]["node"],"primitive":s.view_state["selected"]["primitive"]}]);options.push(json!({"label":"Isolate selected surface","request":request}));}
        if s.view_state["isolation"].as_array().is_some_and(|a|!a.is_empty()){let mut request=action(snapshot,"viewIsolate");request["isolation"]=json!([]);options.push(json!({"label":"Show complete object","request":request}));}
        for(axis,label)in [("x","Cut across X"),("y","Cut across Y"),("z","Cut across Z")]{let mut request=action(snapshot,"viewMode");request["mode"]=json!("cross-section");request["sectionAxis"]=json!(axis);options.push(json!({"label":label,"request":request}));}
        for(position,label)in [(0.25,"Cut at 25%"),(0.5,"Cut at 50%"),(0.75,"Cut at 75%")]{let mut request=action(snapshot,"viewMode");request["mode"]=json!("cross-section");request["sectionPosition"]=json!(position);options.push(json!({"label":label,"request":request}));}
        for clip in asset.describe()["animation"]["clips"].as_array().into_iter().flatten(){let mut request=action(snapshot,"mediaSelect");request["object"]=json!(id);request["animation"]=clip["index"].clone();request["playing"]=json!(true);
            options.push(json!({"label":format!("Play {}",clip["name"].as_str().unwrap_or("authored animation")),"request":request}));}
    }else if is_image(snapshot,&card){
        for(zoom,label)in [(0.5,"Half fit"),(1.,"Fit illustration"),(2.,"2× detail"),(4.,"4× detail"),(8.,"8× detail")]{let mut request=action(snapshot,"viewImage");request["imageZoom"]=json!(zoom);request["imagePanX"]=json!(0);request["imagePanY"]=json!(0);options.push(json!({"label":label,"request":request}));}
        if media::info(s,snapshot,id,c).is_ok_and(|v|v["playable"]==true){let mut request=action(snapshot,"mediaSelect");request["object"]=json!(id);request["playing"]=json!(s.view_state["playing"]!=true);
            options.push(json!({"label":if s.view_state["playing"]==true{"Pause"}else{"Play"},"request":request}));}
    }else if card["medium"]=="independent-asset"{
        for(key,label)in [("illustration","Explore illustration"),("mesh","Explore model")]{if let Some(id)=card[key]["id"].as_str(){options.push(json!({"label":label,"request":select_action(snapshot,id)}));}}
    }else if matches!(card["medium"].as_str(),Some("audio"|"audio-study")){
        let info=media::info(s,snapshot,id,c)?;if info["playable"]==true{let mut request=action(snapshot,"mediaSelect");request["object"]=json!(id);request["playing"]=json!(s.view_state["media"]!=id||s.view_state["playing"]!=true);
            options.push(json!({"label":if s.view_state["media"]==id&&s.view_state["playing"]==true{"Pause"}else{"Play"},"request":request}));}
    }
    Ok(json!({"nativeMenu":{"title":"Explore representation","revision":snapshot["revision"],"options":options}}))
}
fn in_polygon(p:[f64;2],points:&[[f64;2]])->bool{
    if points.len()<3{return false;}let mut inside=false;let mut j=points.len()-1;
    for i in 0..points.len(){let a=points[i];let b=points[j];if (a[1]>p[1])!=(b[1]>p[1])&&p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]{inside=!inside;}j=i;}inside
}
fn image_pick(s:&mut NativeSession,snapshot:&Value,q:&Value)->Result<Value>{
    let id=q["object"].as_str().ok_or("E_TYPE: illustration object")?;let native=body(object(snapshot,id)?);
    let extent:[f64;2]=serde_json::from_value(q["imageExtent"].clone())?;
    let rect:[f64;4]=serde_json::from_value(q["imageRect"].clone())?;
    let x=q["x"].as_f64().ok_or("E_TYPE: image point")?;let y=q["y"].as_f64().ok_or("E_TYPE: image point")?;
    if !extent.iter().chain(rect.iter()).chain([&x,&y]).all(|n|n.is_finite())||extent.iter().any(|n|*n<=0.)||rect[2]<=0.||rect[3]<=0.{return Err("E_RANGE: image viewport".into());}
    let point=[(x-rect[0])/rect[2]*extent[0],(y-rect[1])/rect[3]*extent[1]];
    if point[0]<0.||point[1]<0.||point[0]>=extent[0]||point[1]>=extent[1]{return Ok(json!({"selection":null}));}
    let mut matches=Vec::new();
    for binding in image_bindings(snapshot,id,native)?{
        let locator=&binding["locator"];let point=if locator["coordinateSpace"]=="normalized"{[point[0]/extent[0],point[1]/extent[1]]}else{point};
        let hit=match locator["kind"].as_str(){
            Some("polygon"|"region")=>{let points=locator["points"].as_array().or_else(||locator["polygon"].as_array()).ok_or("E_TYPE: native region polygon")?;
                if points.len()>16384{return Err("E_LIMIT: native region extent".into());}let points=points.iter().map(|p|serde_json::from_value::<[f64;2]>(p.clone()).map_err(Into::into)).collect::<Result<Vec<_>>>()?;
                if points.iter().flatten().any(|p|!p.is_finite()){return Err("E_TYPE: native region coordinates".into());}in_polygon(point,&points)},
            Some("rectangle")=>{let b:[f64;4]=serde_json::from_value(locator["bounds"].clone())?;b.iter().all(|n|n.is_finite())&&point[0]>=b[0]&&point[1]>=b[1]&&point[0]<=b[0]+b[2]&&point[1]<=b[1]+b[3]},
            Some("point")=>{let p:[f64;2]=serde_json::from_value(locator["point"].clone())?;let radius=locator["tolerance"].as_f64().unwrap_or(0.);radius>=0.&&radius.is_finite()&&(point[0]-p[0]).hypot(point[1]-p[1])<=radius},
            _=>false,
        };if hit{matches.push(binding);}
    }
    let selection=json!({"object":id,"namespace":snapshot["namespace"],"revision":snapshot["revision"],"point":point,
        "feature":if matches.len()==1{matches[0]["feature"].clone()}else{Value::Null}});
    s.view_state["selected"]=selection.clone();
    Ok(json!({"selection":selection,"matches":matches,"state":if matches.len()>1{"ambiguous"}else if matches.is_empty(){"native-point-unbound"}else{"resolved"}}))
}

pub fn request(s:&mut NativeSession,q:&Value,c:&AtomicBool)->Result<Value>{
    guard(s,q)?;check(c)?;let method=q["method"].as_str().ok_or("E_TYPE: view operation")?;
    let snapshot=view_snapshot(s,c)?;
    match method{
        "sceneDescribe"=>{let id=q["object"].as_str().or_else(||selected(s)).ok_or("E_TYPE: mesh object")?;let held=value_memory(&[&snapshot,q])?;
            let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;let(_,asset,_)=asset(s,&snapshot,id,&grant,held,c)?;
            if value_memory(&[asset.describe()])?>available(s,held)?{return Err("E_RESOURCE_EXHAUSTED: native scene description projection".into());}Ok(asset.describe().clone())},
        "scenePick"=>{
            let id=q["object"].as_str().or_else(||selected(s)).ok_or("E_TYPE: mesh object")?.to_owned();
            let width=u32::try_from(q["width"].as_u64().ok_or("E_TYPE: viewport width")?)?;let height=u32::try_from(q["height"].as_u64().ok_or("E_TYPE: viewport height")?)?;
            let pixel=|name:&str,extent:u32|->Result<u32>{let value=q[name].as_f64().filter(|n|n.is_finite()&&*n>=0.&&*n<extent as f64).ok_or("E_RANGE: pixel coordinate")?;Ok(value.floor() as u32)};
            let mut result={let held=value_memory(&[&snapshot,q])?;let grant=media::Grant::new(s,available(s,held)?,s.host_limits.work,c)?;
                let(key,asset,budget)=asset(s,&snapshot,&id,&grant,held,c)?;let view=view(s,q.get("view").unwrap_or(q))?;
                let frame=mesh_frame(s,&grant,held,&key,&asset,width,height,&view,budget,c)?;asset.pick(&frame,pixel("x",width)?,pixel("y",height)?,c)?};
            result["object"]=json!(id);result["revision"]=snapshot["revision"].clone();result["feature"]=Value::Null;
            if !result["selection"].is_null(){let bindings=result["selection"]["semanticBindings"].as_array().ok_or("E_TYPE: selection bindings")?;
                let feature=if bindings.len()==1{bindings[0]["target"].clone()}else{Value::Null};
                result["feature"]=feature.clone();s.view_state["selected"]=json!({"object":id,"namespace":snapshot["namespace"],"revision":snapshot["revision"],
                    "node":result["selection"]["node"],"primitive":result["selection"]["primitive"],"triangle":result["selection"]["triangle"],
                    "feature":feature});
            }Ok(result)
        },
        "imagePick"=>image_pick(s,&snapshot,q),
        "viewSection"=>{let descriptor=describe(&snapshot)?;let id=q["section"].as_str().ok_or("E_TYPE: section")?;
            if !descriptor["sections"].as_array().is_some_and(|a|a.iter().any(|v|v["id"]==id)){return Err("E_SCOPE: derivative section".into());}
            s.view_state["section"]=json!(id);s.view_state["selected"]=Value::Null;s.view_state["scroll"]=json!(0);Ok(s.view_state.clone())},
        "viewSelect"=>{if q["object"].is_null(){s.view_state["selected"]=Value::Null;return Ok(s.view_state.clone());}
            let result=crate::derivatives::select(&snapshot,q)?;let mut handle=result["selection"].clone();for key in ["feature","node","frame","time"]{if let Some(value)=q.get(key){handle[key]=value.clone();}}
            if let Some(pane)=q.get("pane"){if !matches!(pane.as_str(),Some("representation"|"knowledge")){return Err("E_TYPE: selection pane".into());}s.view_state["detailPane"]=pane.clone();}
            if s.view_state["selected"]!=handle{s.view_state["detailScroll"]=json!(0);s.view_state["imagePanX"]=json!(0);s.view_state["imagePanY"]=json!(0);}
            s.view_state["selected"]=handle;Ok(result)},
        "viewOrbit"|"viewMode"|"viewIsolate"=>{let validated=view(s,q)?;let value=validated.value();
            for key in ["yaw","pitch","zoom","mode","uvSet","sectionAxis","sectionPosition","isolation","feature","time","animation","loopAnimation"]{s.view_state[key]=value[key].clone();}Ok(s.view_state.clone())},
        "viewImage"=>{for key in ["imageZoom","imagePanX","imagePanY"]{if let Some(value)=q.get(key){let number=value.as_f64().filter(|n|n.is_finite()&&n.abs()<1_000_000.).ok_or("E_RANGE: image view")?;
                if key=="imageZoom"&&!(0.1..=20.).contains(&number){return Err("E_RANGE: image zoom".into());}s.view_state[key]=json!(number);}}Ok(s.view_state.clone())},
        "viewScroll"=>{let offset=q["offset"].as_f64().filter(|n|n.is_finite()&&*n>=0.&&*n<=10_000_000.).ok_or("E_RANGE: view scroll")?;
            let field=match q["area"].as_str(){None|Some("scroll")=>"scroll",Some("detailScroll")=>"detailScroll",Some("graphDetailScroll")=>"graphDetailScroll",_=>return Err("E_SCOPE: scroll panel".into())};
            s.view_state[field]=json!(offset);Ok(s.view_state.clone())},
        "viewGraph"=>{if let Some(value)=q.get("focus"){if !value.is_null()&&value.as_str().is_none(){return Err("E_TYPE: graph focus".into());}s.view_state["graphFocus"]=value.clone();s.view_state["graphOffset"]=json!(0);s.view_state["graphDetailScroll"]=json!(0);}
            if let Some(value)=q.get("search"){if value.as_str().is_none_or(|v|v.len()>4096){return Err("E_LIMIT: graph search".into());}s.view_state["graphSearch"]=value.clone();}
            if let Some(value)=q.get("offset"){if value.as_u64().is_none_or(|v|v>100_000){return Err("E_LIMIT: graph page".into());}s.view_state["graphOffset"]=value.clone();}
            Ok(s.view_state.clone())},
        "viewVersion"=>{let id=q["version"].as_str().ok_or("E_TYPE: Theme version")?;let result=crate::knowledge_native::theme_resolve(&snapshot,&json!({"version":id}))?;
            if result["state"]!="resolved"{return Err("E_CONFLICT: Theme version resolution".into());}s.view_state["version"]=json!(id);s.view_state["selected"]=Value::Null;s.view_state["section"]=json!("overview");Ok(result)},
        "viewMenu"=>view_menu(s,&snapshot,q,c),
        "mediaInfo"=>media_info(s,&snapshot,q["object"].as_str().ok_or("E_TYPE: media object")?,None,c),
        "mediaWaveform"=>media::waveform(s,&snapshot,q,c),
        "mediaSelect"=>{let id=q["object"].as_str().ok_or("E_TYPE: media object")?;
            let animation=q.get("animation").map(|v|v.as_u64().ok_or("E_TYPE: animation clip index")).transpose()?;
            let info=media_info(s,&snapshot,id,animation,c)?;
            if info["playable"]!=true{return Err("E_CAPABILITY: selected media is not playable".into());}
            if s.view_state["media"]!=id{s.view_state["tick"]=json!(0);s.view_state["timeMs"]=json!(0);s.view_state["mediaGeneration"]=json!(s.view_state["mediaGeneration"].as_u64().unwrap_or(0).checked_add(1).ok_or("E_LIMIT: media generation")?);}
            s.view_state["media"]=json!(id);s.view_state["playing"]=json!(q["playing"]!=false);
            if !info["animation"].is_null(){s.view_state["animation"]=info["animation"].clone();s.view_state["animationStart"]=info["startSeconds"].clone();}
            s.view_state["mediaLoop"]=q.get("loop").cloned().unwrap_or(json!(info["medium"]=="animation"));Ok(info)},
        "mediaSeek"=>{let id=q["object"].as_str().or_else(||s.view_state["media"].as_str()).ok_or("E_TYPE: media object")?.to_owned();let info=media_info(s,&snapshot,&id,None,c)?;
            let time=q["milliseconds"].as_u64().ok_or("E_TYPE: media time")?;if time>=info["durationMs"].as_u64().ok_or("E_TYPE: duration")?{return Err("E_RANGE: media time".into());}
            s.view_state["media"]=json!(id);s.view_state["tick"]=json!(time/50);s.view_state["timeMs"]=json!(time);
            s.view_state["mediaGeneration"]=json!(s.view_state["mediaGeneration"].as_u64().unwrap_or(0).checked_add(1).ok_or("E_LIMIT: media generation")?);Ok(s.view_state.clone())},
        "audio"=>media::audio(s,&snapshot,q,c),
        "toggle"=>{if s.view_state["media"].is_null(){return Err("E_UNAVAILABLE: no selected playable media".into());}s.view_state["playing"]=json!(s.view_state["playing"]!=true);Ok(s.view_state.clone())},
        "tick"=>{let tick=q["tick"].as_u64().filter(|v|*v<=u32::MAX as u64).ok_or("E_RANGE: media tick")?;s.view_state["tick"]=json!(tick);s.view_state["timeMs"]=json!(tick*50);Ok(s.view_state.clone())},
        "textScale"=>{let percent=q["percent"].as_u64().filter(|v|(75..=200).contains(v)).ok_or("E_RANGE: text scale")?;s.view_state["textScale"]=json!(percent);Ok(s.view_state.clone())},
        "viewOperation"=>{let id=q["object"].as_str().ok_or("E_TYPE: operation object")?;let card=card_for(&snapshot,id)?;let name=q["action"].as_str().ok_or("E_TYPE: action name")?;
            let binding=card["actions"].get(name).filter(|v|v["state"]=="bound").ok_or("E_UNAVAILABLE: native action binding")?;
            Ok(json!({"operationRequest":{"method":"nativeInvoke","operation":binding["operation"],"inputs":binding["binding"]["inputs"],"expected":snapshot["revision"]},"declaration":binding["declaration"]}))},
        _=>Err("E_OPERATION: native view method".into()),
    }
}
