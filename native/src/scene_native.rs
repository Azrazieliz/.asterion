//! Exact material and deformation ingestion for retained native construction.
//! Source component/material/joint objects remain authoritative; no interchange
//! conversion or external renderer checkpoint is required for inspection.
use super::*;

pub(super) fn floats<const N:usize>(value:&Value,c:&AtomicBool)->Result<Vec<[f32;N]>>{
    let rows=value.as_array().ok_or("E_TYPE: native attribute array")?;let mut result=Vec::with_capacity(rows.len());
    for(index,row)in rows.iter().enumerate(){if index%4096==0{check(c)?;}let row=row.as_array().filter(|v|v.len()==N).ok_or("E_SHAPE: native attribute row")?;
        let mut out=[0.;N];for k in 0..N{out[k]=row[k].as_f64().filter(|v|v.is_finite()&&v.abs()<=f32::MAX as f64).ok_or("E_TYPE: finite native attribute")?as f32;}result.push(out);
    }Ok(result)
}
pub(super) fn indices<const N:usize>(value:&Value,c:&AtomicBool)->Result<Vec<[u32;N]>>{
    let rows=value.as_array().ok_or("E_TYPE: native index array")?;let mut result=Vec::with_capacity(rows.len());
    for(index,row)in rows.iter().enumerate(){if index%4096==0{check(c)?;}let row=row.as_array().filter(|v|v.len()==N).ok_or("E_SHAPE: native index row")?;
        let mut out=[0;N];for k in 0..N{out[k]=u32::try_from(row[k].as_u64().ok_or("E_TYPE: native nonnegative index")?)?;}result.push(out);
    }Ok(result)
}
pub(super) struct Textures<'a>{
    pub images:Vec<TextureImage>,pub bytes:usize,pub sources:Vec<Value>,pixels:usize,cache:BTreeMap<String,usize>,
    resolve:&'a dyn Fn(&str,usize,&AtomicBool)->Result<Vec<u8>>,budget:&'a RenderBudget,
}
impl<'a> Textures<'a>{
    pub fn new(resolve:&'a dyn Fn(&str,usize,&AtomicBool)->Result<Vec<u8>>,budget:&'a RenderBudget)->Self{
        Self{images:Vec::new(),bytes:0,sources:Vec::new(),pixels:0,cache:BTreeMap::new(),resolve,budget}
    }
    fn image(&mut self,source:&Value,geometry_bytes:usize,c:&AtomicBool)->Result<usize>{
        let resource=source.as_str().or_else(||source["resource"].as_str());
        let key=if let Some(resource)=resource{format!("resource:{resource}")}else{crate::operative::digest("native-material-pixels",source)?};
        if let Some(index)=self.cache.get(&key){return Ok(*index);}
        let allowance=self.budget.decoded_bytes.checked_sub(geometry_bytes+self.bytes).ok_or("E_LIMIT: native texture memory")?;
        let (width,height,rgba,receipt)=if let Some(resource)=resource{
            let raw=(self.resolve)(resource,self.budget.resource_bytes.min(allowance),c)?;if raw.len()>self.budget.resource_bytes.min(allowance){return Err("E_LIMIT: texture resolver extent".into());}
            let format=image::guess_format(&raw)?;if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg){return Err("E_CAPABILITY: native texture codec".into());}
            let(w,h)=image::ImageReader::with_format(Cursor::new(&raw),format).into_dimensions()?;
            let pixels=(w as usize).checked_mul(h as usize).filter(|n|*n>0&&*n<=self.budget.texture_pixels.saturating_sub(self.pixels)).ok_or("E_LIMIT: native texture dimensions")?;
            if pixels.checked_mul(12).and_then(|n|n.checked_add(raw.len())).is_none_or(|n|n>allowance){return Err("E_LIMIT: native texture decode scratch".into());}
            let mut reader=image::ImageReader::with_format(Cursor::new(&raw),format);let mut limits=image::Limits::default();limits.max_alloc=Some(allowance as u64);reader.limits(limits);
            let image=reader.decode()?.into_rgba8();check(c)?;if image.dimensions()!=(w,h){return Err("E_INTEGRITY: native texture decoded extent".into());}
            (w,h,image.into_raw(),json!({"resource":resource,"sha256":hash(&raw),"width":w,"height":h}))
        }else{
            let rows=source.get("rgba").unwrap_or(source).as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: native texture RGBA rows")?;
            let height=u32::try_from(rows.len())?;let width=u32::try_from(rows[0].as_array().ok_or("E_SHAPE: native texture row")?.len())?;
            let count=(width as usize).checked_mul(height as usize).filter(|n|*n>0&&*n<=self.budget.texture_pixels.saturating_sub(self.pixels)).ok_or("E_LIMIT: native texture pixels")?;
            if count.checked_mul(8).is_none_or(|n|n>allowance){return Err("E_LIMIT: native texture allocation".into());}
            let byte_values=source["dtype"]=="u8";let mut rgba=Vec::with_capacity(count*4);
            for(index,row)in rows.iter().enumerate(){if index%64==0{check(c)?;}let row=row.as_array().filter(|v|v.len()==width as usize).ok_or("E_SHAPE: native texture rectangular rows")?;
                for pixel in row{let pixel=pixel.as_array().filter(|v|v.len()==4).ok_or("E_SHAPE: native texture RGBA pixel")?;
                    for channel in pixel{let v=channel.as_f64().filter(|v|v.is_finite()&&*v>=0.&&*v<=if byte_values{255.}else{1.}).ok_or("E_RANGE: native texture channel")?;rgba.push((v*if byte_values{1.}else{255.}).round()as u8);}
                }
            }(width,height,rgba,json!({"nativePixels":key,"width":width,"height":height}))
        };
        let pixels=width as usize*height as usize;let(mut w,mut h)=(width,height);let mut mip_pixels=0usize;
        while w>1||h>1{w=(w/2).max(1);h=(h/2).max(1);mip_pixels=mip_pixels.checked_add(w as usize*h as usize).ok_or("E_LIMIT: native texture mips")?;}
        let bytes=pixels.checked_mul(4).and_then(|n|n.checked_add(mip_pixels*8)).ok_or("E_LIMIT: native texture memory")?;
        if bytes>allowance{return Err("E_LIMIT: native texture mip memory".into());}
        let base=Level{width,height,rgba:Arc::new(rgba)};let image=TextureImage{linear:mipmaps(base.clone(),false,c)?,srgb:mipmaps(base,true,c)?};
        let index=self.images.len();self.images.push(image);self.sources.push(receipt);self.pixels+=pixels;self.bytes+=bytes;self.cache.insert(key,index);Ok(index)
    }
    fn texture(&mut self,value:&Value,geometry_bytes:usize,c:&AtomicBool)->Result<Texture>{
        let image=self.image(value,geometry_bytes,c)?;let texcoord=u32::try_from(value["texCoord"].as_u64().or_else(||value["uvSet"].as_u64()).unwrap_or(0))?;
        if texcoord>15{return Err("E_LIMIT: native texture coordinates".into());}
        let sampler=&value["sampler"];
        let wrapping=|v:&Value|->Result<gltf::texture::WrappingMode>{use gltf::texture::WrappingMode::*;match v.as_str(){Some("repeat")=>Ok(Repeat),Some("clamp"|"clamp-to-edge")=>Ok(ClampToEdge),Some("mirror"|"mirrored-repeat")=>Ok(MirroredRepeat),None if v.is_null()=>Ok(Repeat),None=>match v.as_u64(){Some(10497)=>Ok(Repeat),Some(33071)=>Ok(ClampToEdge),Some(33648)=>Ok(MirroredRepeat),_=>Err("E_TYPE: native texture wrapping".into())},_=>Err("E_TYPE: native texture wrapping".into())}};
        let min=match sampler["min"].as_str().unwrap_or("linear-mipmap-linear"){
            "nearest"=>gltf::texture::MinFilter::Nearest,"linear"=>gltf::texture::MinFilter::Linear,"nearest-mipmap-nearest"=>gltf::texture::MinFilter::NearestMipmapNearest,
            "linear-mipmap-nearest"=>gltf::texture::MinFilter::LinearMipmapNearest,"nearest-mipmap-linear"=>gltf::texture::MinFilter::NearestMipmapLinear,
            "linear-mipmap-linear"=>gltf::texture::MinFilter::LinearMipmapLinear,_=>return Err("E_TYPE: native minification filter".into()),};
        let mag=match sampler["mag"].as_str().unwrap_or("linear"){"linear"=>gltf::texture::MagFilter::Linear,"nearest"=>gltf::texture::MagFilter::Nearest,_=>return Err("E_TYPE: native magnification filter".into())};
        let offset=value.get("offset").map(|v|serde_json::from_value::<[f32;2]>(v.clone())).transpose()?.unwrap_or([0.;2]);
        let scale=value.get("scale").filter(|v|v.is_array()).map(|v|serde_json::from_value::<[f32;2]>(v.clone())).transpose()?.unwrap_or([1.;2]);
        let angle=value["rotation"].as_f64().unwrap_or(0.)as f32;if offset.iter().chain(scale.iter()).any(|n|!n.is_finite())||!angle.is_finite(){return Err("E_RANGE: native texture transform".into());}
        let(cos,sin)=(angle.cos(),angle.sin());let transform=[[cos*scale[0],-sin*scale[1],offset[0]],[sin*scale[0],cos*scale[1],offset[1]]];
        Ok(Texture{image,texcoord,wrap_s:wrapping(&sampler["wrapS"])?,wrap_t:wrapping(&sampler["wrapT"])?,mag,min,transform})
    }
    pub fn material(&mut self,value:&Value,geometry_bytes:usize,c:&AtomicBool)->Result<Material>{
        let base=value.get("baseColor").or_else(||value.get("base_color")).map(|v|serde_json::from_value::<[f32;4]>(v.clone())).transpose()?.unwrap_or([1.;4]);
        let scalar=|key:&str,default:f32|->Result<f32>{value.get(key).map_or(Ok(default),|v|v.as_f64().filter(|v|v.is_finite()&&(0.0..=1.0).contains(v)).map(|v|v as f32).ok_or_else(||format!("E_RANGE: native material {key}").into()))};
        if base.iter().any(|v|!v.is_finite()||*v<0.||*v>1.){return Err("E_RANGE: native base color".into());}
        let emissive=value.get("emissive").map(|v|serde_json::from_value::<V3>(v.clone())).transpose()?.unwrap_or([0.;3]);if emissive.iter().any(|v|!v.is_finite()||*v<0.){return Err("E_RANGE: native emissive material".into());}
        let base_texture=value.get("baseTexture").or_else(||value.get("texture_rgba")).map(|v|self.texture(v,geometry_bytes,c)).transpose()?;
        let metal_texture=value.get("metallicRoughnessTexture").map(|v|self.texture(v,geometry_bytes,c)).transpose()?;
        let normal_texture=value.get("normalTexture").map(|v|->Result<_>{let scale=v["strength"].as_f64().or_else(||v["scale"].as_f64()).unwrap_or(1.)as f32;if !scale.is_finite()||scale<0.{return Err("E_RANGE: native normal strength".into());}Ok((self.texture(v,geometry_bytes,c)?,scale))}).transpose()?;
        let occlusion_texture=value.get("occlusionTexture").map(|v|->Result<_>{let strength=v["strength"].as_f64().unwrap_or(1.)as f32;if !strength.is_finite()||!(0.0..=1.0).contains(&strength){return Err("E_RANGE: native occlusion strength".into());}Ok((self.texture(v,geometry_bytes,c)?,strength))}).transpose()?;
        let emissive_texture=value.get("emissiveTexture").map(|v|self.texture(v,geometry_bytes,c)).transpose()?;
        let mask=if value["alphaMode"]=="MASK"{Some(scalar("alphaCutoff",0.5)?)}else{None};
        let blend=match value["alphaMode"].as_str(){None=>base[3]<1.,Some("OPAQUE"|"MASK")=>false,Some("BLEND")=>true,_=>return Err("E_TYPE: native alpha mode".into())};
        Ok(Material{base,roughness:scalar("roughness",1.)?,metallic:scalar("metallic",0.)?,emissive,double_sided:value["doubleSided"]==true,
            mask,unlit:value["unlit"]==true,blend,base_texture,metal_texture,normal_texture,occlusion_texture,emissive_texture})
    }
}
