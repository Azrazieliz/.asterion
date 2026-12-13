//! Observe an actual signed production result. The preview branch shares the
//! producer invocation and output digest with sealed review, but has no truth,
//! evaluator key, quality authority, canonical write or third-party dependency.
use super::*;

pub(super) fn structure(session:&NativeSession,profile:u8,b:&mut Budget<'_>)->Result<String>{
    let exports=&session.source.reader.manifest().manifest.exports;
    let op=match profile{
        1|2=>"produce/image",3=>"produce/geometry",4=>"produce/animation",
        5=>"produce/sound",6=>"produce/voice",9=>"produce/knowledge-proposal",
        8=>{
            let mut rows=exports.keys().filter(|k|k.starts_with("owned/")&&k.ends_with("/perception"));
            let op=rows.next().ok_or("E_INCOMPLETE: signed perception operation")?;
            if rows.next().is_some(){return Err("E_AMBIGUOUS: perception operation".into())}
            op.as_str()
        },
        _=>return Err("E_TYPE: scoped observation operation".into())
    };
    if !exports.contains_key(op){return Err("E_INCOMPLETE: missing signed scoped production operation".into())}
    let mut parts=BTreeMap::new();
    for (name,export) in exports{
        if name!=op&&!name.starts_with("owned/")&&name!="asterion.request.decode"{continue}
        let id=export.object.to_string();
        let m=session.source.record("mechanisms",&id,b)?.ok_or("E_INCOMPLETE: signed operation definition")?;
        let source=session.source.record("objects",operative::field(&m["payload"],"program")?,b)?.ok_or("E_INCOMPLETE: scoped graph")?;
        let graph=&source["payload"];
        let mut cuts=Vec::new();
        for pointer in ["","/forward","/encoder","/field"]{
            let Some(g)=graph.pointer(pointer)else{continue};
            let mut parameters=BTreeMap::new();
            if let Some(map)=g["parameters"].as_object(){
                for (key,value) in map{b.charge(96,0)?;parameters.insert(key,json!([value["shape"],value["dtype"],value["owned_name"]]));}
            }
            let signature=json!([pointer,g["version"],g["inputs"],g["outputs"],g["nodes"],g["tokenizer"],g["body"],
                g["integration"],g["owned_architecture"],parameters]);
            cuts.push(operative::digest_metered("phone-production-cut/1",&signature,&mut |n|b.charge(n,0))?);
        }
        let entry=json!([m["payload"]["contract"],m["payload"]["bodySha256"],cuts]);
        parts.insert(name,operative::digest_metered("phone-production-structure/1",&entry,&mut |n|b.charge(n,0))?);
    }
    operative::digest_metered("phone-production-architecture/1",&json!([profile,op,parts]),&mut |n|b.charge(n,0))
}

// Use the existing checked scanline decoder rather than allocating an entire
// RGBA bitmap at the producer's resolution. Verify the actual compressed bytes,
// not producer-supplied measurements, a thumbnail, or a proposed digest alone.
fn illustration(r:&Value,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<(Vec<u8>,(u32,u32))>{
    use sha2::{Digest as HashDigest,Sha256};
    let artifact=&array(&r["artifacts"],1)?[0];
    if artifact["mime"]!="image/png"{return Err("E_TYPE: completed PNG required".into())}
    let data=array(&artifact["bytes"],observation_capacity(b,8)?)?;
    let mut bytes=Vec::new();bytes.try_reserve_exact(data.len())?;
    for chunk in data.chunks(8192){
        b.charge(chunk.len()as u64*8,0)?;
        for v in chunk{bytes.push(u8::try_from(v.as_u64().ok_or("E_TYPE: PNG octet")?)?);}
    }
    if artifact["sha256"]!=format!("{:x}",Sha256::digest(&bytes)){return Err("E_INTEGRITY: rendered PNG".into())}
    let remaining=b.limits.memory_bytes.checked_sub(bytes.len()as u64).ok_or("E_LIMIT: PNG workspace")?;
    let work=b.limits.work.saturating_sub(b.work);
    let maximum=usize::try_from(work/4)?;
    let mut numeric=crate::owned_inference::Budget::new(remaining,work);
    let result=crate::owned_video::decode_png_conditioning(&bytes,maximum,None,[32,32],&mut numeric,cancel);
    b.record_observed(numeric.work,0,false)?;
    let (image,extent,_)=result?;
    if extent.0<2||extent.1<2||image.dimensions()!=(32,32){return Err("E_SHAPE: completed image raster".into())}
    Ok((image.into_raw(),extent))
}
pub(super) fn visual(r:&Value,target:&Value,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
    let (pixels,(width,height))=illustration(r,b,cancel)?;
    let rgba=operative::field(target,"rgba")?;
    if rgba.len()!=8192||!rgba.is_ascii(){return Err("E_SHAPE: independent RGBA grid".into())}
    let mut truth=[0u8;4096];
    for (i,v) in truth.iter_mut().enumerate(){*v=u8::from_str_radix(&rgba[2*i..2*i+2],16)?;}
    let mut channels=[0.;3];let mut edge=0.;let mut worst=0f64;
    let mut translucent=0usize;let mut light=0.;let mut chroma=0.;
    let linear=|x:u8|{let v=f64::from(x)/255.;if v<=0.04045{v/12.92}else{libm::pow((v+0.055)/1.055,2.4)}};
    for i in 0..1024{
        b.charge(256,0)?;
        if truth[i*4+3]!=255{return Err("E_EVIDENCE: opaque independent reference".into())}
        if pixels[i*4+3]!=255{translucent+=1;}
        let delta=std::array::from_fn::<_,3,_>(|k|linear(pixels[i*4+k])-linear(truth[i*4+k]));
        let y=0.2126*delta[0]+0.7152*delta[1]+0.0722*delta[2];
        light+=y.abs();
        for k in 0..3{
            let at=i*4+k;
            let difference=|z:usize|(f64::from(pixels[z])-f64::from(truth[z]))/255.;
            let d=difference(at);
            channels[k]+=d.abs();worst=worst.max(d.abs());
            chroma+=(delta[k]-y).abs()/2.;
            if i%32>0{edge+=(d-difference(at-4)).abs();}
            if i>=32{edge+=(d-difference(at-128)).abs();}
        }
    }
    Ok(json!({"red":channels[0]/1024.,"green":channels[1]/1024.,"blue":channels[2]/1024.,
        "rgbError":channels.iter().sum::<f64>()/3072.,"edgeError":edge/(2.*3.*2.*31.*32.),
        "luminanceError":light/1024.,"chromaError":chroma/3072.,"worstPixel":worst,
        "translucent":translucent,"width":width,"height":height}))
}
fn rgb(r:u8,g:u8,b:u8)->u32{u32::from_be_bytes([255,r,g,b])}
fn signed(v:f64)->u8{((v+1.)*127.5).clamp(0.,255.).round() as u8}
pub(super) fn preview(profile:u8,r:&Value,b:&mut Budget<'_>,cancel:&AtomicBool)->Result<Value>{
    let p=&r["objects"][1]["payload"];
    let result=match profile{
        1|2=>{
            let (bytes,(w,h))=illustration(r,b,cancel)?;
            let pixels=bytes.chunks_exact(4).map(|v|u32::from_be_bytes([v[3],v[0],v[1],v[2]])).collect::<Vec<_>>();
            json!({"summary":format!("{} × {} · 32 × 32 reference preview",w,h),"pixels":pixels,"width":32,"height":32})
        },
        3=>{
            let vertices=array(&p["asset"]["vertices"],observation_capacity(b,512)?)?;
            let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
            for v in vertices{b.charge(32,0)?;for axis in 0..3{let n=number(&v[axis])?;lo[axis]=lo[axis].min(n);hi[axis]=hi[axis].max(n);}}
            let extent=std::array::from_fn::<_,3,_>(|k|hi[k]-lo[k]);
            let scale=extent.iter().copied().fold(0.,f64::max);
            if scale<=1e-12{return Err("E_GEOMETRY: collapsed preview".into())}
            let faces=array(&p["asset"]["faces"],observation_capacity(b,512)?)?;
            let mut pixels=vec![rgb(17,21,30);128*128];
            let point=|v:&Value|->Result<[i32;2]>{
                let index=usize::try_from(v.as_u64().ok_or("E_TYPE: surface vertex index")?)?;
                let row=vertices.get(index).ok_or("E_SHAPE: surface vertex index")?;
                let axis=|k:usize|->Result<f64>{Ok((number(&row[k])?-lo[k])/scale)};
                Ok([(6.+94.*axis(0)?+20.*axis(2)?)as i32,(120.-94.*axis(1)?-20.*axis(2)?)as i32])
            };
            for f in faces{
                for k in 0..3{
                    let a=point(&f[k])?;let z=point(&f[(k+1)%3])?;
                    let n=(a[0]-z[0]).abs().max((a[1]-z[1]).abs()).max(1);
                    b.charge(n as u64*32,0)?;
                    for step in 0..=n{
                        let at=|axis:usize|(a[axis]+step*(z[axis]-a[axis])/n).clamp(0,127)as usize;
                        pixels[at(1)*128+at(0)]=rgb(104,224,205);
                    }
                }
            }
            json!({"summary":format!("{} vertices · {} faces · proportions {:.3} : {:.3} : {:.3}",
                vertices.len(),faces.len(),extent[0]/scale,extent[1]/scale,extent[2]/scale),"pixels":pixels,"width":128,"height":128})
        },
        4=>{
            let (shape,frames)=tensor(&p["rawFrames"],5,observation_capacity(b,112)?)?;
            let (n,h,w)=(shape[2],shape[3],shape[4]);
            if shape[1]<3||n<3{return Err("E_SHAPE: motion frames".into())}
            let mut pixels=Vec::new();pixels.try_reserve_exact(3*48*48)?;
            for y in 0..48{b.charge(48*3*32,0)?;for t in [0,n/2,n-1]{for x in 0..48{
                let offset=(t*h+y*h/48)*w+x*w/48;
                let channel=|k:usize|signed(frames[offset+k*n*h*w]);
                pixels.push(rgb(channel(0),channel(1),channel(2)));
            }}}
            json!({"summary":format!("First, middle and last of {n} frames · {w} × {h}"),"pixels":pixels,"width":144,"height":48})
        },
        5|6=>{
            let (shape,out)=tensor(&p["audio"],3,observation_capacity(b,160)?)?;
            let n=if profile==6{usize::try_from(p["timeline"]["end"].as_u64().ok_or("E_SHAPE: vocal crop")?)?}else{shape[2]};
            let rate=r["objects"][0]["payload"]["sampleRate"].as_u64().filter(|n|(4000..=192000).contains(n)).ok_or("E_TYPE: produced clock")?;
            if n==0||n>shape[2]||shape[1]!=2{return Err("E_SHAPE: stereo preview".into())}
            // A bounded audition only. Neither crop nor down-conversion enters
            // the independent observer, which sees native precision and extent.
            let count=n.min(usize::try_from(rate)?).min(observation_capacity(b,512)?);
            let mut pcm=Vec::new();pcm.try_reserve_exact(2*count)?;
            for i in 0..count{b.charge(16,0)?;for channel in 0..2{
                pcm.push((out[channel*shape[2]+i].clamp(-1.,1.)*32767.).round()as i16);
            }}
            json!({"summary":format!("Stereo · {rate} Hz · {n} frames. Audition: {count} frames."),"sampleRate":rate,"pcm":pcm})
        },
        8=>{
            let (shape,masks)=tensor(&r["outputs"]["mask_logits"],4,observation_capacity(b,96)?)?;
            let (h,w)=(shape[2],shape[3]);let mut pixels=Vec::new();
            let (width,height)=(w.min(128),h.min(128));
            pixels.try_reserve_exact(width*height)?;
            for y in 0..height{b.charge((width*shape[1])as u64*32,0)?;for x in 0..width{
                let at=(y*h/height)*w+x*w/width;
                let peak=(0..shape[1]).map(|k|masks[k*h*w+at]).fold(f64::NEG_INFINITY,f64::max);
                let support=1./(1.+libm::exp(-peak.clamp(-60.,60.)));
                pixels.push(rgb((255.*support)as u8,(227.*support)as u8,(120.-80.*support)as u8));
            }}
            json!({"summary":format!("Foreground support · {w} × {h} · bright = stronger. No identity decision."),"width":width,"height":height,"pixels":pixels})
        },
        9=>{
            let nodes=array(&p["typedTree"]["nodes"],observation_capacity(b,768)?)?;
            let mut facts=Vec::new();
            for node in nodes{b.charge(96,0)?;
                if let Some(value)=node.get("value").filter(|v|v.is_string()||v.is_number()||v.is_boolean()){
                    let label=value.as_str().map(|s|s.chars().take(128).collect::<String>()).unwrap_or_else(||value.to_string());
                    facts.push(label);if facts.len()==32{break}
                }
            }
            json!({"summary":format!("{} proposal nodes · preview only, not saved Knowledge\n{}",nodes.len(),facts.join(" · "))})
        },
        _=>return Err("E_SCOPE: unavailable operation preview".into())
    };
    Ok(result)
}
