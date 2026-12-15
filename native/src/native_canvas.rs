//! Progressive image synthesis through an existing signed E01/E02. The
//! host supplies exact source windows, never parameters or graph programs.
use super::*;
#[path="native_scene_review.rs"] mod scene_review;
use sha2::{Digest as _,Sha256};

fn axis(v:&Value,max:usize)->Result<usize>{
    v.as_u64().filter(|x|*x>0&&*x<=max as u64).map(|x|x as usize).ok_or_else(||"E_SHAPE: canvas axis".into())
}
fn extent(v:&Value)->Result<[usize;3]>{
    let s=v.as_array().filter(|a|a.len()==4&&a[0]==1).ok_or("E_SHAPE: canvas NCHW")?;
    Ok([axis(&s[1],4096)?,axis(&s[2],4096)?,axis(&s[3],4096)?])
}
fn sample(x:&Value)->Result<f64>{
    x.as_f64().filter(|v|v.is_finite()).ok_or_else(||"E_NUMERIC: canvas value".into())
}
pub(super) fn bytes(raw:&str,n:usize)->Result<Vec<u8>>{
    if !raw.is_ascii()||raw.len()!=n*2{return Err("E_SHAPE: canvas input extent".into())}
    raw.as_bytes().chunks_exact(2).map(|v|Ok(u8::from_str_radix(std::str::from_utf8(v)?,16)?)).collect()
}
pub(super) fn gaussian(seed:&Sha256,c:usize,x:usize,y:usize)->f64{
    let mut hash=seed.clone();
    for v in [c,x,y]{hash.update((v as u64).to_le_bytes())}
    let h=hash.finalize();
    let unit=|i:usize|(u32::from_le_bytes([h[i],h[i+1],h[i+2],h[i+3]]) as f64+0.5)/4294967296.;
    libm::sqrt(-2.*libm::log(unit(0)))*libm::cos(std::f64::consts::TAU*unit(4))
}
impl NativeSession{
    pub(super) fn canvas_program(&self,op:&str,b:&mut Budget<'_>)->Result<Value>{
        let id=self.source.reader.manifest().manifest.exports.get(op).ok_or("E_INCOMPLETE: signed image operation")?.object.to_string();
        let m=self.source.record("mechanisms",&id,b)?.ok_or("E_INCOMPLETE: image mechanism")?;
        if m["payload"]["acquisitionState"]!="trained_candidate"{return Err("E_UNAVAILABLE: need an acquired image head".into())}
        let pid=operative::field(&m["payload"],"program")?;
        let mut p=self.source.record("objects",pid,b)?.ok_or("E_INCOMPLETE: image graph")?;
        Ok(p["payload"].take())
    }
    pub(super) fn canvas(&self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let manifest=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!manifest.dependencies.is_empty()||
            !matches!(manifest.profile,Some(Profile::Executable(1|2))){
            return Err("E_PERMISSION: current self-contained signed image intelligence required".into())
        }
        let mut choices=manifest.exports.keys().filter_map(|s|s.strip_prefix("owned/")?.strip_suffix("/flow-source"));
        let label=choices.next().ok_or("E_UNAVAILABLE: missing acquired regional flow")?;
        if choices.next().is_some(){return Err("E_AMBIGUOUS: regional image head".into())}
        let op=|name:&str|format!("owned/{label}/{name}");
        let [channels,h,w]=extent(&self.canvas_program(&op("source-encode"),b)?["inputs"]["media"]["shape"])?;
        let flow=self.canvas_program(&op("flow-source"),b)?;
        let inputs=&flow["field"]["inputs"];
        let [lc,lh,lw]=extent(&inputs["state"]["shape"])?;
        let slots=axis(&inputs["native"]["shape"][1],65536)?;
        let dim=axis(&inputs["native"]["shape"][2],65536)?;
        drop(flow);
        if !matches!(channels,3|4)||w.min(h)<8||w*h>65536||lc*lh*lw>1048576||dim*slots>1048576{
            return Err("E_CAPACITY: regional flow needs a usable 8+ pixel learned grid and bounded working set".into())
        }
        let config=json!({"width":w,"height":h,"channels":channels,"latent":[lw,lh],"revision":self.source.revision(),
            "reviewResources":{"schema":"asterion.canvas-review-resources/1",
                "maximumWorkingBytes":self.available_memory()?.min(b.limits.memory_bytes)/2,
                "maximumWork":b.limits.work.saturating_sub(b.work)/2,
                "fixedBytes":scene_review::FIXED_BYTES,"sceneBytesPerPixel":scene_review::SCENE_PIXEL_BYTES,
                "sceneBytesPerItem":scene_review::SCENE_ITEM_BYTES,"rasterBytesPerPixel":scene_review::RASTER_PIXEL_BYTES,
                "sceneBaseWorkPerPixel":512,"scenePartWorkPerPixel":256,"sceneLinkWorkPerPixel":32}});
        if q["mode"]=="inspect"{return Ok(config)}
        if q["mode"]=="reviewRaster"{
            let workspace=scene_review::raster_workspace(q)?;
            if workspace>b.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: exact raster window review grant".into())}
            let _held=self.reserve_external(workspace)?;
            let mut answer=scene_review::inspect_raster(q,b)?;
            answer["revision"]=json!(self.source.revision());b.output(&answer)?;return Ok(answer)
        }
        if q["mode"]=="review"{
            let workspace=scene_review::workspace(q)?;
            if workspace>b.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: original-resolution scene review grant".into())}
            let _held=self.reserve_external(workspace)?;
            let mut answer=scene_review::inspect(q,b)?;
            answer["revision"]=json!(self.source.revision());
            b.output(&answer)?;return Ok(answer)
        }
        let stage=q["mode"].as_str().ok_or("E_TYPE: canvas mode")?;
        let overview=matches!(stage,"layout"|"contextProbe"|"flowProbe"|"decodeProbe");
        if !overview&&q["mode"]!="refine"{return Err("E_TYPE: canvas mode".into())}
        // An extended frame only describes global coordinates. It cannot
        // change the acquired tensor grid, output buffer or compute meter.
        let (cw,ch)=if let Some(frame)=q.get("progressiveFrame"){
            if !matches!(stage,"layout"|"refine")||frame["schema"]!="asterion.progressive-frame/1"||
                frame["window"]!=json!([w,h])||frame["revision"]!=self.source.revision(){
                return Err("E_SCOPE: progressive frame requires exact tile and producer".into())
            }
            let limit=i32::MAX as usize/4;
            let (fw,fh)=(axis(&frame["width"],limit)?,axis(&frame["height"],limit)?);
            if fw.checked_mul(fh).is_none_or(|v|v>limit){return Err("E_LIMIT: decoded RGBA address extent".into())}
            (axis(&q["width"],fw)?,axis(&q["height"],fh)?)
        }else{(axis(&q["width"],8192)?,axis(&q["height"],8192)?)};
        let x=q["x"].as_u64().filter(|n|*n<cw as u64).ok_or("E_FRAME: window x")? as usize;
        let y=q["y"].as_u64().filter(|n|*n<ch as u64).ok_or("E_FRAME: window y")? as usize;
        let n=w*h;
        let reserve=(n*channels*240+lc*lh*lw*192+slots*dim*192+1048576)as u64;
        let _held=self.reserve_external(reserve)?;
        b.charge((n*1024+lc*lh*lw*2048+slots*dim*12)as u64,0)?;
        let call=|name:&str,input:Value,b:&mut Budget<'_>|->Result<Value>{
            let mut r=self.invoke_metered(&json!({"operation":op(name),"inputs":input}),b,cancel.clone())?;
            self.check_output_retention(&r["dependencies"],"export",&cancel)?;
            if r["namespace"]!=self.source.namespace()||r["revision"]!=self.source.revision(){
                return Err("E_STALE: canvas producer changed".into())
            }
            Ok(r["result"].take())
        };
        // Controlled component substitution across separately admitted
        // revisions. Intermediate activations are ephemeral, never weights.
        // Each call has the same output lease and shape checks as layout.
        let emit=|key:&str,data:Value,b:&mut Budget<'_>|->Result<Value>{
            let mut answer=json!({"revision":self.source.revision(),"qualityAccepted":false});
            answer[key]=data;
            b.output(&answer)?;
            Ok(answer)
        };
        let mut source=None;
        let state=if stage=="decodeProbe"{
            let state=&q["state"];
            if state["shape"]!=json!([1,lc,lh,lw])||state["values"].as_array().is_none_or(|a|a.len()!=lc*lh*lw){
                return Err("E_SHAPE: intervention latent".into())
            }
            state.clone()
        }else{
        let text=operative::field(q,"instruction")?;
        if text.trim().is_empty(){return Err("E_TYPE: empty image instruction".into())}
        let mut brief=if stage=="flowProbe"{
            q["brief"].clone()
        }else{call("context",json!({"text":text}),b)?};
        let t=axis(&brief["context"]["shape"][1],slots)?;
        if brief["context"]["shape"]!=json!([1,t,dim])||brief["mask"]["shape"]!=json!([1,1,1,t]){
            return Err("E_SHAPE: visual context".into())
        }
        for (port,stride,shape) in [("context",dim,json!([1,slots,dim])),("mask",1,json!([1,1,1,slots]))]{
            let v=brief[port]["values"].as_array_mut().filter(|v|v.len()==t*stride).ok_or("E_SHAPE: acquired text features")?;
            v.resize(slots*stride,json!(0));brief[port]["shape"]=shape;
        }
        if stage=="contextProbe"{return emit("brief",brief,b)}
        let seed=bytes(operative::field(q,"seed")?,32)?;
        let mut key=Sha256::new();
        key.update(b"asterion.canvas-noise/1");key.update(seed);
        key.update((cw as u64).to_le_bytes());key.update((ch as u64).to_le_bytes());
        // Coordinates use numerator units of the latent lattice, including
        // origins between cells. Bilinear noise is variance-normalized.
        let mut noise=Vec::with_capacity(lc*lh*lw);
        let (sx,sy)=(x as u64*lw as u64,y as u64*lh as u64);
        let fx=(sx%w as u64)as f64/w as f64;let fy=(sy%h as u64)as f64/h as f64;
        let (ox,oy)=(usize::try_from(sx/w as u64)?,usize::try_from(sy/h as u64)?);
        if ox.checked_add(lw).is_none()||oy.checked_add(lh).is_none(){
            return Err("E_LIMIT: latent lattice coordinate extent".into())
        }
        for c in 0..lc{for j in 0..lh{
            b.check()?;
            for i in 0..lw{
                let u=ox+i;let v=oy+j;
                let mut a=0.;let mut z=0.;
                for (dx,s) in [(0,1.-fx),(1,fx)]{for (dy,r) in [(0,1.-fy),(1,fy)]{
                    if s*r>0.{a+=s*r*gaussian(&key,c,u+dx,v+dy);z+=(s*r).powi(2);}
                }}
                noise.push((a/libm::sqrt(z)) as f32);
            }
        }}
        let mut args=json!({"native":brief["context"],"native_mask":brief["mask"],
            "state":{"shape":[1,lc,lh,lw],"values":noise},"time":{"shape":[1],"values":[0]}});
        drop(brief);drop(noise);
        if !overview{
            let rgba=bytes(operative::field(q,"rgba")?,n*4)?;
            let values=(0..channels).flat_map(|k|rgba.chunks_exact(4).map(move|p|(p[k]as f32/127.5)-1.)).collect::<Vec<_>>();
            let mut encoded=call("source-encode",json!({"media":{"shape":[1,channels,h,w],"values":values}}),b)?;
            args["source"]=encoded["outputs"]["latent"].take();
            if args["source"]["shape"]!=json!([1,lc,lh,lw]){return Err("E_SHAPE: encoded parent".into())}
            source=Some(rgba);
        }
        let mut evolved=call(if overview{"flow"}else{"flow-source"},args,b)?;
        let state=evolved["outputs"]["state"].take();
        if stage=="flowProbe"{return emit("state",state,b)}
        state
        };
        let mut decoded=call("decode",json!({"latent":state}),b)?;
        let raw=decoded["outputs"]["media"].take();
        if raw["shape"]!=json!([1,channels,h,w]){return Err("E_SHAPE: actual decoded region".into())}
        let planned=crate::visual_transfer::apply_in_frame(raw,&q["knowledge"],overview,b)?;
        let v=planned["values"].as_array().filter(|v|v.len()==channels*n).ok_or("E_SHAPE: decoded region samples")?;
        // Lift the parent in its original spatial frame using a K04
        // predictor admitted on distinct works. Never synthesize a tile
        // border from replicated samples. The overlap owns its interior.
        let mut lift=None;
        if !overview{
            for rule in q["knowledge"].as_array().ok_or("E_TYPE: canvas rules")?{
                if rule["profile"]=="K04"{
                    if let Some(raw)=rule.pointer("/structure/field/lift"){
                        let filters:crate::visual_lift::Predictor=serde_json::from_value(raw.clone())?;
                        if !filters.check(){return Err("E_INTEGRITY: detail kernel".into())}
                        lift=Some(filters);
                    }
                }
            }
        }
        // Region supports are in normalized global coordinates. A focus
        // relationship allocates a detail budget continuously across tile
        // boundaries and never changes the low-frequency light field.
        let mut focus=Vec::new();
        if let Some(plan)=q.get("composition"){
            let parts=plan["parts"].as_array().filter(|v|v.len()<=12).ok_or("E_LIMIT: composition")?;
            for e in plan["links"].as_array().filter(|v|v.len()<=32).ok_or("E_LIMIT: composition edges")?{
                let weights:&[(usize,f64)]=match e[1].as_str(){
                    Some("focus")=>&[(0,0.16),(2,-0.18)],
                    Some("path")=>&[(0,0.18),(2,0.04),(3,-0.14)],
                    _=>continue
                };
                for &(idx,gain) in weights{
                    let point=e[idx].as_u64().and_then(|i|parts.get(i as usize)).ok_or("E_RANGE: focus endpoint")?;
                    if point.is_null(){continue}
                    let u=sample(&point["center"][0])?;let v=sample(&point["center"][1])?;
                    let area=sample(&point["area"])?;
                    if [u,v,area].iter().any(|t|!(0.0..=1.0).contains(t)){return Err("E_RANGE: composition".into())}
                    focus.push((u,v,area.max(0.005),gain));
                }
            }
        }
        b.charge(n as u64*focus.len()as u64*36,0)?;
        let mut out=String::with_capacity(n*8);let mut innovation=0.;
        let hex=b"0123456789abcdef";
        for i in 0..n{
            if i%1024==0{b.check()?}
            let px=((x+i%w)as f64+0.5)/cw as f64;
            let py=((y+i/w)as f64+0.5)/ch as f64;
            let gain=focus.iter().fold(0.5f64,|sum,&(u,v,a,g)|
                sum+g/(1.+4.*((px-u).powi(2)+(py-v).powi(2))/a)).clamp(0.24,0.74);
            let prediction=source.as_ref().zip(lift.as_ref()).and_then(|(parent,filter)|{
                let (u,z)=(i%w,i/w);
                if u==0||z==0||u+1==w||z+1==h{return None}
                let at=|dx:isize,dy:isize|{
                    let j=4*((z as isize+dy)as usize*w+(u as isize+dx)as usize);
                    (0.2126*parent[j]as f64+0.7152*parent[j+1]as f64+0.0722*parent[j+2]as f64)/255.
                };
                let center=at(0,0);
                let radius=[at(-1,0),at(1,0),at(0,-1),at(0,1)].into_iter().map(|x|(x-center).abs()).fold(0.,f64::max);
                filter.predict(at).map(|p|255.*p.clamp(-radius,radius))
            });
            for c in 0..4{
                let mut value=if c<channels{(sample(&v[c*n+i])?.clamp(-1.,1.)+1.)*127.5}else{255.};
                if let Some(parent)=&source{
                    let original=parent[i*4+c]as f64;
                    if c==3||parent[i*4+3]==0{value=original}else{
                        // Replace only the high-frequency residual. Existing
                        // low-frequency placement and illumination come from
                        // the same whole-image plan for all windows.
                        let (u,z)=(i%w,i/w);
                        let mut mean=0.;let mut old=0.;
                        for (dy,wy) in [(-2isize,1.),(-1,4.),(0,6.),(1,4.),(2,1.)]{
                            for (dx,wx) in [(-2isize,1.),(-1,4.),(0,6.),(1,4.),(2,1.)]{
                                let j=(z as isize+dy).clamp(0,h as isize-1)as usize*w+(u as isize+dx).clamp(0,w as isize-1)as usize;
                                mean+=wy*wx*(sample(&v[c*n+j])?.clamp(-1.,1.)+1.)*127.5/256.;
                                old+=wy*wx*parent[4*j+c]as f64/256.;
                            }
                        }
                        // Give the learned structural residual and the
                        // signed source-conditioned proposal equal influence.
                        let delta=(value-mean)-(original-old)+prediction.unwrap_or(0.);
                        value=original+delta*gain;
                        innovation+=delta*delta;
                    }
                }
                let code=value.round().clamp(0.,255.)as usize;
                out.push(hex[code>>4]as char);out.push(hex[code&15]as char);
            }
        }
        let answer=json!({"revision":self.source.revision(),"rgba":out,"width":w,"height":h,
            "detailChangeRms":libm::sqrt(innovation/(3*n)as f64),"qualityAccepted":false});
        b.output(&answer)?;Ok(answer)
    }
}
