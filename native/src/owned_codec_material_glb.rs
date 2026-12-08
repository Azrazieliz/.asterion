//! An independently reopened conventional profile for scoped native PBR
//! factor animation. Standard pointer channels never erase the verified
//! mechanical scene or imply that another renderer matches its pixels.
use super::{glb_times,mechanical_glb,number,padded,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

const EXT:&str="KHR_animation_pointer";
fn unsupported(reason:&'static str)->Box<dyn std::error::Error>{Box::new(mechanical_glb::Unavailable(reason))}
fn index(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_EXPORT: conventional material animation index")?)?)}
fn rows(v:&Value)->Result<&[Value]>{v.as_array().map(Vec::as_slice).ok_or_else(||"E_EXPORT: conventional material animation extent".into())}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Factor{Metallic,Roughness,Color,Opacity,Emissive,UvOffset}
impl Factor{
    fn suffix(self)->&'static str{match self{
        Self::Metallic=>"/pbrMetallicRoughness/metallicFactor",Self::Roughness=>"/pbrMetallicRoughness/roughnessFactor",
        Self::Color|Self::Opacity=>"/pbrMetallicRoughness/baseColorFactor",
        Self::Emissive=>"/emissiveFactor",
        Self::UvOffset=>"/pbrMetallicRoughness/baseColorTexture/extensions/KHR_texture_transform/offset",
    }}
    fn width(self)->usize{match self{Self::Color|Self::Opacity=>4,Self::Emissive=>3,Self::UvOffset=>2,_=>1}}
    fn ty(self)->&'static str{match self.width(){4=>"VEC4",3=>"VEC3",2=>"VEC2",_=>"SCALAR"}}
}
fn output_shape(row:&Value)->Result<(usize,Factor,&str)>{
    let keys=row.as_object().ok_or("E_TYPE: actual native material record")?;
    if keys.len()!=5||!["component","material","property","interpolation","values"].iter().all(|k|keys.contains_key(*k)){
        return Err("E_TYPE: exact native material animation fields".into());
    }
    let factor=match row["property"].as_str(){
        Some("metallic-factor")=>Factor::Metallic,Some("roughness-factor")=>Factor::Roughness,
        Some("base-color-linear-rgb")=>Factor::Color,Some("blend-opacity")=>Factor::Opacity,
        Some("emissive-linear-rgb")=>Factor::Emissive,Some("base-color-uv-offset")=>Factor::UvOffset,
        _=>return Err(unsupported("the conventional alternate has no matching material property")),
    };
    let interpolation=match row["interpolation"].as_str(){
        Some("linear")=>"LINEAR",Some("smooth-c1")=>"CUBICSPLINE",
        _=>return Err("E_TYPE: actual linear or smooth native factor interpolation".into()),
    };
    Ok((index(&row["material"])?,factor,interpolation))
}
pub(super) fn check_profile(source:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let tracks=rows(&source["timeline"]["materialChannels"]["channels"])?;
    if tracks.is_empty(){return Err("E_TYPE: actual nonempty material animation".into());}
    for track in tracks{b.charge(32,c)?;output_shape(track)?;}
    Ok(())
}
fn material_factor(factor:Factor,material:&Value)->Result<(f64,[f64;4])>{
    let unlit=!material["extensions"]["KHR_materials_unlit"].is_null();
    if matches!(factor,Factor::Metallic|Factor::Roughness|Factor::Emissive)&&unlit{
        return Err(unsupported("the material curve needs an actual lit renderer path"));
    }
    if matches!(factor,Factor::Metallic|Factor::Roughness|Factor::Color|Factor::Opacity)
        &&!material["pbrMetallicRoughness"].is_object(){
        return Err(unsupported("the material curve needs an actual conventional PBR factor object"));
    }
    if factor==Factor::Opacity&&material["alphaMode"]!="BLEND"{
        return Err(unsupported("native varying opacity needs actual conventional alpha blending"));
    }
    if factor==Factor::UvOffset&&(!material.pointer("/pbrMetallicRoughness/baseColorTexture/extensions/KHR_texture_transform")
        .is_some_and(Value::is_object)){
        return Err(unsupported("native UV offset needs an existing portable base-texture transform"));
    }
    let strength=if factor==Factor::Emissive{
        material.pointer("/extensions/KHR_materials_emissive_strength/emissiveStrength").map(number).transpose()?.unwrap_or(1.)
    }else{1.};
    if strength<=0.||strength>f64::from(f32::MAX){
        return Err(unsupported("the actual emissive-strength response is not a finite positive scale"));
    }
    let mut base=[1.;4];
    if matches!(factor,Factor::Color|Factor::Opacity){
        if let Some(value)=material.pointer("/pbrMetallicRoughness/baseColorFactor"){
            let rgba=rows(value)?;
            if rgba.len()!=4{return Err("E_SHAPE: actual conventional base color factor".into());}
            for (dst,src) in base.iter_mut().zip(rgba){*dst=number(src)?;}
        }
    }
    Ok((strength,base))
}
fn extension_list(base:&Value,track:&Value,field:&str)->Result<Value>{
    let mut list=base[field].as_array().cloned().unwrap_or_default();
    if list.iter().any(|name|name==EXT){
        return Err("E_CONFLICT: base GLB already claims a pointer animation authority".into());
    }
    list.push(json!(EXT));
    if rows(&track["channels"])?.iter().any(|row|row["property"]=="base-color-uv-offset"){
        let texture="KHR_texture_transform";
        if !base["extensionsUsed"].as_array().is_some_and(|v|v.iter().any(|v|v==texture)){
            return Err(unsupported("the source texture transform is not declared in the portable asset"));
        }
        if !list.iter().any(|v|v==texture){list.push(json!(texture));}
    }
    if rows(&track["channels"])?.iter().any(|row|row["property"]=="emissive-linear-rgb"
        &&row["material"].as_u64().and_then(|i|usize::try_from(i).ok()).is_some_and(|i|
        !base["materials"][i]["extensions"]["KHR_materials_emissive_strength"].is_null())){
        let emission="KHR_materials_emissive_strength";
        if !base["extensionsUsed"].as_array().is_some_and(|v|v.iter().any(|v|v==emission)){
            return Err(unsupported("the source native emission scaling is not declared in the portable asset"));
        }
        if !list.iter().any(|v|v==emission){list.push(json!(emission));}
    }
    Ok(Value::Array(list))
}
fn key_values(factor:Factor,row:&Value,strength:f64,base:[f64;4])->Result<[f64;4]>{
    let values=rows(row)?;
    let (begin,width)=match factor{Factor::Color=>(0,3),Factor::Opacity=>(3,1),_ =>(0,factor.width())};
    if values.len()!=width{return Err("E_SHAPE: actual typed material key".into());}
    let mut result=base;
    for (i,key) in values.iter().enumerate(){
        let value=number(key)?;
        let projected=value/strength;
        if factor==Factor::UvOffset{
            if projected.abs()>f64::from(f32::MAX){return Err("E_RANGE: actual portable UV offset".into());}
        }else if !(0.0..=1.0).contains(&projected){
            return Err(unsupported("the actual material factor does not fit the conventional normalized domain"));
        }
        result[begin+i]=projected;
    }
    Ok(result)
}
#[derive(Clone,Copy)]
struct Incidence{mesh:usize,uses:usize}
fn occurrence(doc:&Value,row:&Value,slot:usize,b:&mut Budget,c:&AtomicBool)->Result<Incidence>{
    let wanted=row["component"].as_str().filter(|s|!s.is_empty()).ok_or("E_BINDING: targeted owned material component")?;
    rows(&doc["materials"])?.get(slot).ok_or("E_BINDING: actual animated conventional material")?;
    let meshes=rows(&doc["meshes"])?;
    let mut matched=None;let mut uses=0usize;
    for node in rows(&doc["nodes"])?{
        b.charge(32,c)?;
        let Some(mesh)=node.get("mesh") else{continue};
        let mesh=index(mesh)?;
        let geometry=meshes.get(mesh).ok_or("E_EXPORT: actual material component mesh")?;
        let mut active=false;
        for primitive in rows(&geometry["primitives"])?{
            b.charge(16,c)?;
            if primitive["material"].as_u64()==Some(slot as u64){active=true;}
        }
        if active{
            uses+=1;
            if node["name"]==wanted&&matched.replace(mesh).is_some(){
                return Err("E_BINDING: actual native material component is ambiguous".into());
            }
        }
    }
    let mesh=matched.ok_or("E_BINDING: actual native material target is absent")?;
    // The existing mechanical encoder uses an independent mesh for every
    // component. Refuse an underlying instanced mesh instead of retargeting
    // another node that happens to refer to the same primitive.
    let mut same_mesh=0;
    for node in rows(&doc["nodes"])?{b.charge(8,c)?;if node["mesh"].as_u64()==Some(mesh as u64){same_mesh+=1;}}
    if same_mesh!=1{return Err(unsupported("conventional animated component geometry unexpectedly shares an underlying mesh"));}
    Ok(Incidence{mesh,uses})
}
type Slots=std::collections::BTreeMap<(usize,usize),usize>;
fn target_slot(base:&Value,doc:&mut Value,slots:&mut Slots,row:&Value,source:usize,b:&mut Budget,c:&AtomicBool)->Result<usize>{
    let Incidence{mesh,uses}=occurrence(base,row,source,b,c)?;
    if uses==1{return Ok(source);}
    if let Some(slot)=slots.get(&(mesh,source)){return Ok(*slot);}
    let material=&base["materials"][source];
    let extent=crate::native_program::value_bytes(material,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(extent.checked_mul(4).ok_or("E_LIMIT: scoped conventional animation material copy")?)?;
    b.charge(extent,c)?;
    let catalog=doc["materials"].as_array_mut().ok_or("E_EXPORT: actual conventional material catalog")?;
    let slot=catalog.len();catalog.push(material.clone());
    let mut moved=0usize;
    let primitives=doc["meshes"][mesh]["primitives"].as_array_mut().ok_or("E_EXPORT: actual scoped conventional faces")?;
    for primitive in primitives{
        b.charge(16,c)?;
        if primitive["material"].as_u64()==Some(source as u64){primitive["material"]=json!(slot);moved+=1;}
    }
    if moved==0{return Err("E_EXPORT: no actual primitive incidence to scope material animation".into());}
    slots.insert((mesh,source),slot);
    Ok(slot)
}
fn parsed(bytes:&[u8])->Result<gltf::binary::Glb<'_>>{
    let total=bytes.get(8..12).ok_or("E_EXPORT: truncated pointer GLB header")?;
    if usize::try_from(u32::from_le_bytes(total.try_into()?))?!=bytes.len()||bytes.len()%4!=0{
        return Err("E_EXPORT: actual complete pointer GLB container extent".into());
    }
    Ok(gltf::binary::Glb::from_slice(bytes)?)
}
fn serialize(doc:&Value,bin:&[u8],tail:&[u8],b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let mut json=serde_json::to_vec(doc)?;padded(&mut json,b' ');
    let data=bin.len().checked_add(tail.len()).ok_or("E_LIMIT: pointer GLB buffer extent")?;
    let length=28usize.checked_add(json.len()).and_then(|v|v.checked_add(data)).ok_or("E_LIMIT: pointer GLB length")?;
    b.reserve(u64::try_from(length)?)?;
    b.charge(u64::try_from(length)?,c)?;
    let mut out=Vec::new();out.try_reserve_exact(length)?;
    out.extend_from_slice(b"glTF");
    for word in [2,u32::try_from(length)?,u32::try_from(json.len())?,0x4e4f534a]{out.extend_from_slice(&word.to_le_bytes());}
    out.extend_from_slice(&json);
    for word in [u32::try_from(data)?,0x004e4942]{out.extend_from_slice(&word.to_le_bytes());}
    out.extend_from_slice(bin);out.extend_from_slice(tail);
    Ok(out)
}
fn samples<'a>(doc:&Value,bin:&'a[u8],access:&Value,expected:usize,kind:&str,width:usize,start:usize,b:&mut Budget,c:&AtomicBool)->Result<&'a[u8]>{
    b.charge(128,c)?;
    let accessor=rows(&doc["accessors"])?.get(index(access)?).ok_or("E_EXPORT: actual curve accessor")?;
    if accessor["componentType"]!=5126||accessor["type"]!=kind||index(&accessor["count"])?!=expected
        ||accessor.get("sparse").is_some()||accessor.get("normalized").is_some()||accessor.get("byteOffset").is_some(){
        return Err("E_EXPORT: exact conventional float curve accessor".into());
    }
    let view=rows(&doc["bufferViews"])?.get(index(&accessor["bufferView"])?).ok_or("E_EXPORT: actual curve view")?;
    let offset=index(&view["byteOffset"])?;let length=expected.checked_mul(width).and_then(|v|v.checked_mul(4)).ok_or("E_LIMIT: conventional curve bytes")?;
    if offset<start||offset%4!=0||view["buffer"]!=0||view.get("byteStride").is_some()||index(&view["byteLength"])?!=length{
        return Err("E_EXPORT: conventional curve view does not bind appended samples".into());
    }
    bin.get(offset..offset.checked_add(length).ok_or("E_LIMIT: conventional curve range")?).ok_or_else(||"E_EXPORT: truncated curve buffer".into())
}
fn f32_at(bytes:&[u8],n:usize)->f32{
    let start=n*4;
    f32::from_le_bytes([bytes[start],bytes[start+1],bytes[start+2],bytes[start+3]])
}
/// Read actual pointers and samples back from final bytes. Native smooth C1
/// interpolation is a cubic with zero tangents, so coefficients of the
/// actual Hermite and native Bernstein bases agree apart from key rounding.
fn verify(source:&Value,base:&Value,original_bin:&[u8],finished:&[u8],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let blob=parsed(finished)?;
    let raw=blob.bin.as_deref().ok_or("E_EXPORT: actual animated material buffer")?;
    b.charge(u64::try_from(original_bin.len())?,c)?;
    if !raw.starts_with(original_bin){return Err("E_EXPORT: material extension modified verified base payloads".into());}
    let mut doc:Value=serde_json::from_slice(&blob.json)?;
    if index(&doc["buffers"][0]["byteLength"])?!=raw.len(){return Err("E_EXPORT: actual animated material buffer length".into());}
    let source_track=&source["timeline"]["materialChannels"];
    let key=rows(&source["timeline"]["times"])?;
    let input=rows(&source_track["channels"])?;
    let base_animation=&base["animations"][0];
    let position=rows(&base_animation["channels"])?.len();
    let base_samplers=rows(&base_animation["samplers"])?.len();
    let channels=rows(&doc["animations"][0]["channels"])?;
    let samplers=rows(&doc["animations"][0]["samplers"])?;
    if channels.len()!=position+input.len()||samplers.len()!=base_samplers+input.len(){
        return Err("E_EXPORT: actual conventional animated material channels are incomplete".into());
    }
    for field in ["extensionsRequired","extensionsUsed"]{
        if doc[field]!=extension_list(base,source_track,field)?{
            return Err("E_EXPORT: actual animated material extension declarations differ from the verified base".into());
        }
    }
    for field in ["accessors","bufferViews"]{
        if rows(&doc[field])?.len()!=rows(&base[field])?.len()+input.len()+1{
            return Err("E_EXPORT: actual material animation appended unexpected accessors or ranges".into());
        }
    }
    let mut max_error=0f64;
    let mut claimed=BTreeSet::new();
    let mut copies=Slots::new();
    let mut expected_splits=BTreeSet::new();
    for (i,(channel,expected)) in channels[position..].iter().zip(input).enumerate(){
        b.charge(256,c)?;
        let (source_slot,field,mode)=output_shape(expected)?;
        let incidence=occurrence(base,expected,source_slot,b,c)?;
        let slot=if incidence.uses==1{source_slot}else{
            let original_catalog=rows(&base["materials"])?.len();
            let next=original_catalog.checked_add(copies.len()).ok_or("E_LIMIT: independent conventional material slot count")?;
            let slot=*copies.entry((incidence.mesh,source_slot)).or_insert(next);
            if doc["materials"].get(slot)!=base["materials"].get(source_slot){
                return Err("E_EXPORT: independently scoped material copy changed its original content".into());
            }
            expected_splits.insert((incidence.mesh,source_slot,slot));
            slot
        };
        let final_incidence=occurrence(&doc,expected,slot,b,c)?;
        if final_incidence.mesh!=incidence.mesh||final_incidence.uses!=1{
            return Err("E_EXPORT: actual animated material slot escaped its retained component scope".into());
        }
        let target=&channel["target"];
        let pointer=format!("/materials/{slot}{}",field.suffix());
        if target.get("node").is_some()||target["path"]!="pointer"||target["extensions"][EXT]["pointer"]!=pointer
            ||index(&channel["sampler"])?!=base_samplers+i||!claimed.insert(pointer){
            return Err("E_EXPORT: actual material target differs from the native property incidence".into());
        }
        let sampler=&samplers[base_samplers+i];
        if sampler["interpolation"]!=mode{return Err("E_EXPORT: actual material interpolation changed".into());}
        let clock=samples(&doc,raw,&sampler["input"],key.len(),"SCALAR",1,original_bin.len(),b,c)?;
        let slots=if mode=="LINEAR"{1}else{3};
        let width=field.width();
        let output=samples(&doc,raw,&sampler["output"],key.len().checked_mul(slots).ok_or("E_LIMIT: material curve count")?,
            field.ty(),width,original_bin.len(),b,c)?;
        let (strength,base_values)=material_factor(field,&doc["materials"][slot])?;
        let values=rows(&expected["values"])?;
        if values.len()!=key.len(){return Err("E_EXPORT: native material keys disagree with their timeline".into());}
        let mut previous=None;
        for (j,key) in key.iter().enumerate(){
            let time=f32_at(clock,j);
            if previous.is_some_and(|p|p>=time)||!mechanical_glb::exact_clock_key(key,time,b,c)?{
                return Err("E_EXPORT: actual pointer channel shifted native rational time".into());
            }
            previous=Some(time);
            let expected=key_values(field,&values[j],strength,base_values)?;
            for k in 0..width{
                let actual=f32_at(output,(j*slots+if slots==3{1}else{0})*width+k);
                let native=expected[k];
                if actual.to_bits()!=(native as f32).to_bits()||
                    (slots==3&&(f32_at(output,j*3*width+k)!=0.||f32_at(output,(j*3+2)*width+k)!=0.)){
                    return Err("E_EXPORT: actual material key or cubic tangent is not the native law".into());
                }
                let error=if field==Factor::Emissive{
                    use crate::owned_mechanics::interval::Range;
                    let authored=number(&values[j][k])?;
                    let difference=Range::exact(f64::from(actual)).mul(Range::exact(strength)).sub(Range::exact(authored));
                    if !difference.defined{return Err("E_EXPORT: actual emitted factor error could not be bounded".into());}
                    difference.low.abs().max(difference.high.abs())
                }else{(native-f64::from(actual)).abs()};
                max_error=max_error.max(error);
            }
        }
    }
    // Eliminate only independently expected scoped copies. Every exact
    // index partition must still agree after reversing that material remap.
    for (mesh,source,slot) in expected_splits{
        let original=rows(&base["meshes"][mesh]["primitives"])?;
        let actual=doc["meshes"][mesh]["primitives"].as_array_mut().ok_or("E_EXPORT: actual scoped conventional primitives")?;
        if actual.len()!=original.len(){return Err("E_EXPORT: scoped material changed primitive topology".into());}
        for (one,before) in actual.iter_mut().zip(original){
            b.charge(16,c)?;
            if before["material"].as_u64()==Some(source as u64){
                if one["material"].as_u64()!=Some(slot as u64){return Err("E_EXPORT: a source primitive missed its scoped animated material copy".into());}
                one["material"]=json!(source);
            }
        }
    }
    let catalog=doc["materials"].as_array_mut().ok_or("E_EXPORT: actual final material catalog")?;
    let original_count=rows(&base["materials"])?.len();
    if catalog.len()!=original_count+copies.len(){return Err("E_EXPORT: unbound material data appended to animated GLB".into());}
    catalog.truncate(original_count);
    // Prove all pre-existing scene data, accessors and animation channels
    // are identical to the already reopened non-pointer conventional base.
    for field in ["channels","samplers"]{
        let prefix=rows(&base_animation[field])?.len();
        doc["animations"][0][field].as_array_mut().ok_or("E_EXPORT: actual base animation arrays")?.truncate(prefix);
    }
    for field in ["accessors","bufferViews"]{
        doc[field].as_array_mut().ok_or("E_EXPORT: actual base GLB arrays")?.truncate(rows(&base[field])?.len());
    }
    doc["buffers"][0]["byteLength"]=base["buffers"][0]["byteLength"].clone();
    for field in ["extensionsUsed","extensionsRequired"]{
        if let Some(value)=base.get(field){doc[field]=value.clone();}
        else{doc.as_object_mut().ok_or("E_EXPORT: actual base GLB document")?.remove(field);}
    }
    if &doc!=base{return Err("E_EXPORT: material animation modified previously verified scene data".into());}
    Ok(json!({"requiredExtension":EXT,"actualChannels":input.len(),"exactClock":true,
        "decodedFullIntervalAbsoluteFactorErrorBound":if max_error==0.{0.}else{f64::from_bits(max_error.to_bits()+1)},
        "preservedVerifiedMechanicalScene":true,"independentlyScopedMaterialCopies":copies.len(),
        "foreignRendererLightingOrPixelsVerified":false}))
}

pub(super) fn extend(source:&Value,core:&[u8],b:&mut Budget,c:&AtomicBool)->Result<(Vec<u8>,Value)>{
    let baseline=b.live_bytes;
    let result=(||->Result<_>{
        let blob=parsed(core)?;
        let bin=blob.bin.as_deref().ok_or("E_EXPORT: verified base GLB binary")?;
        let native=&source["timeline"]["materialChannels"];
        let key=rows(&source["timeline"]["times"])?;
        let declared=rows(&native["times"])?;
        let tracks=rows(&native["channels"])?;
        if native["schema"]!="asterion.native-material-timeline/1"||native.as_object().is_none_or(|v|v.len()!=3)
            ||key.len()<2||key.len()!=declared.len()||tracks.is_empty(){
            return Err("E_TYPE: actual complete material animation and source clock".into());
        }
        let workspace=u64::try_from(blob.json.len())?.checked_mul(24)
            .and_then(|v|v.checked_add(u64::try_from(tracks.len()).ok()?.checked_mul(6144)?))
            .and_then(|v|v.checked_add(u64::try_from(key.len()).ok()?.checked_mul(u64::try_from(tracks.len()).ok()?.checked_mul(84)?.checked_add(32)?)?))
            .and_then(|v|v.checked_add(32768)).ok_or("E_LIMIT: pointer GLB source and verifier workspace")?;
        b.reserve(workspace)?;b.charge(u64::try_from(blob.json.len())?.checked_mul(4).ok_or("E_LIMIT: material scene reopen work")?,c)?;
        let base:Value=serde_json::from_slice(&blob.json)?;
        let mut doc=base.clone();
        let times=glb_times(&source["timeline"]["times"])?;
        for ((key,declared),time) in key.iter().zip(declared).zip(times.iter().copied()){
            if !mechanical_glb::exact_clock_key(key,time,b,c)?||!mechanical_glb::exact_clock_key(declared,time,b,c)?{
                return Err(unsupported("native material and GLB must agree on every exact clock key"));
            }
        }
        let mut tail=Vec::new();
        let append=|doc:&mut Value,tail:&mut Vec<u8>,samples:&[f32],kind:&str,width:usize,clock:bool|->Result<usize>{
            let views=doc["bufferViews"].as_array_mut().ok_or("E_EXPORT: actual base buffer views")?;
            let first=bin.len().checked_add(tail.len()).ok_or("E_LIMIT: exact appended material view offset")?;
            let length=samples.len().checked_mul(4).ok_or("E_LIMIT: pointer channel samples")?;
            let view=views.len();views.push(json!({"buffer":0,"byteOffset":first,"byteLength":length}));
            tail.try_reserve_exact(length)?;
            for value in samples{tail.extend_from_slice(&value.to_le_bytes());}
            let accessors=doc["accessors"].as_array_mut().ok_or("E_EXPORT: actual base accessors")?;
            let i=accessors.len();let mut accessor=json!({"bufferView":view,"componentType":5126,"count":samples.len()/width,"type":kind});
            if clock{accessor["min"]=json!([samples[0]]);accessor["max"]=json!([samples[samples.len()-1]]);}
            accessors.push(accessor);Ok(i)
        };
        let clock=append(&mut doc,&mut tail,&times,"SCALAR",1,true)?;
        let mut claimed=BTreeSet::new();
        let mut scoped=Slots::new();
        for row in tracks{
            let (original,field,mode)=output_shape(row)?;
            let slot=target_slot(&base,&mut doc,&mut scoped,row,original,b,c)?;
            if !claimed.insert((slot,field.suffix())){
                return Err(unsupported("separate native color and opacity paths need a unified conventional RGBA curve"));
            }
            let (strength,base_values)=material_factor(field,&base["materials"][original])?;
            let width=field.width();
            let keys=rows(&row["values"])?;
            if keys.len()!=times.len(){return Err("E_SHAPE: material factors must cover the entire actual clock".into());}
            let sample_count=keys.len().checked_mul(width).and_then(|v|v.checked_mul(if mode=="LINEAR"{1}else{3}))
                .ok_or("E_LIMIT: conventional factor sample extent")?;
            let mut projected=Vec::new();projected.try_reserve_exact(sample_count)?;
            for key in keys{
                b.charge(32,c)?;
                let range=key_values(field,key,strength,base_values)?.map(|v|v as f32);
                if mode!="LINEAR"{projected.extend_from_slice(&[0.;4][..width]);}
                projected.extend_from_slice(&range[..width]);
                if mode!="LINEAR"{projected.extend_from_slice(&[0.;4][..width]);}
            }
            let output=append(&mut doc,&mut tail,&projected,field.ty(),width,false)?;
            let pointer=format!("/materials/{slot}{}",field.suffix());
            let samplers=doc["animations"][0]["samplers"].as_array_mut().ok_or("E_EXPORT: actual animation samplers")?;
            let sampler=samplers.len();samplers.push(json!({"input":clock,"output":output,"interpolation":mode}));
            let channels=doc["animations"][0]["channels"].as_array_mut().ok_or("E_EXPORT: actual animation channels")?;
            let mut target=json!({"path":"pointer","extensions":{}});
            target["extensions"][EXT]=json!({"pointer":pointer});
            channels.push(json!({"sampler":sampler,"target":target}));
        }
        for field in ["extensionsUsed","extensionsRequired"]{doc[field]=extension_list(&base,native,field)?;}
        doc["buffers"][0]["byteLength"]=json!(bin.len().checked_add(tail.len()).ok_or("E_LIMIT: actual GLB material buffers")?);
        let final_bytes=serialize(&doc,bin,&tail,b,c)?;
        let observation=verify(source,&base,bin,&final_bytes,b,c)?;
        Ok((final_bytes,observation))
    })();
    b.live_bytes=baseline;
    if let Ok((bytes,observation))=&result{
        let retained=u64::try_from(bytes.capacity())?.checked_add(crate::native_program::value_bytes(observation,
            b.max_bytes.saturating_sub(b.live_bytes),0)?).ok_or("E_LIMIT: retained animated GLB and witness")?;
        b.reserve(retained)?;
    }
    result
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn mechanically_verified_glb_keeps_actual_independent_roughness_keys_and_tangents()->Result<()>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let a=json!({"numerator":0,"denominator":1});let z=json!({"numerator":1,"denominator":1});
        let mut mesh=json!({"joints":[{"id":"wheel","translation":[0.,0.,0.],
            "rotationAxisLift":{"schema":"asterion.native-joint-axis-lift/1","axis":2,"maximumAbsRadians":7.}}],
            "matrixConvention":"row-major","skinConvention":"world-joint-times-inverse-bind","componentCoordinates":"bind-world",
            "components":[{"id":"surface","material":0,"vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]]}],
            "materials":[{"id":"paint","base_color":[1.,1.,1.,1.],"metallic":0.,"roughness":0.75}],
            "inverse_bind_matrices":[[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]],
            "timeline":{"channels":[],"cloth":[],"times":[a,z],"duration":z,
                "materialChannels":{"schema":"asterion.native-material-timeline/1","times":[a,z],"channels":[
                    {"component":"surface","material":0,"property":"roughness-factor","interpolation":"smooth-c1","values":[[0.75],[0.25]]}]},
                "coordinatePath":{
                    "schema":"asterion.mechanical-coordinate-trajectory/1","interpolation":"cubic-hermite",
                    "states":[{"coordinates":[1.5],"velocity":[2.5]},{"coordinates":[4.],"velocity":[2.5]}],
                    "bindings":[{"kind":"joint","id":"wheel","path":"rotation-axis-lift","axis":2,"frame":"local","unit":"rad","maximumAbsRadians":7.}],
                    "segments":[{"startTime":0.,"dt":1.,"sourceClock":{"start":a,"end":z,"units":"s"}}]}}});
        let (actual,witness)=super::super::glb(&mesh,&mut b,&c)?;
        assert_eq!(witness["materialFactorCurveObservation"]["actualChannels"],1);
        assert_eq!(witness["materialFactorCurveObservation"]["decodedFullIntervalAbsoluteFactorErrorBound"],0.0);
        let mut original=mesh.clone();original["timeline"]["materialChannels"]=Value::Null;
        let (core,_)=super::super::glb(&original,&mut b,&c)?;
        let base=parsed(&core)?;
        let base_doc:Value=serde_json::from_slice(&base.json)?;
        let base_bin=base.bin.as_deref().ok_or("fixture core GLB buffer")?;
        let reopened=parsed(&actual)?;
        let mut altered:Value=serde_json::from_slice(&reopened.json)?;
        let binary=reopened.bin.as_deref().ok_or("fixture animated GLB buffer")?;
        let material=rows(&base_doc["animations"][0]["channels"])?.len();
        altered["animations"][0]["channels"][material]["target"]["extensions"][EXT]["pointer"]=
            json!("/materials/0/pbrMetallicRoughness/metallicFactor");
        let escaped=serialize(&altered,binary,&[],&mut b,&c)?;
        assert!(verify(&mesh,&base_doc,base_bin,&escaped,&mut b,&c).is_err());
        let mut corrupted=binary.to_vec();
        let tangent=corrupted.len()-4;
        corrupted[tangent..].copy_from_slice(&0.125f32.to_le_bytes());
        let decoded:Value=serde_json::from_slice(&reopened.json)?;
        let edited=serialize(&decoded,&corrupted,&[],&mut b,&c)?;
        assert!(verify(&mesh,&base_doc,base_bin,&edited,&mut b,&c).is_err());
        let mut shared=mesh["components"][0].clone();shared["id"]=json!("unrelated");
        mesh["components"].as_array_mut().unwrap().push(shared);
        let (shared,witness)=super::super::glb(&mesh,&mut b,&c)?;
        assert_eq!(witness["materialFactorCurveObservation"]["independentlyScopedMaterialCopies"],1);
        let shared=parsed(&shared)?;
        let document:Value=serde_json::from_slice(&shared.json)?;
        assert_eq!(document["meshes"][0]["primitives"][0]["material"],1);
        assert_eq!(document["meshes"][1]["primitives"][0]["material"],0);
        assert_eq!(document["materials"][0],document["materials"][1]);
        mesh["timeline"]["materialChannels"]["channels"]=json!([
            {"component":"surface","material":0,"property":"base-color-linear-rgb",
                "interpolation":"linear","values":[[0.5,0.25,1.],[0.25,1.,0.5]]},
            {"component":"surface","material":0,"property":"emissive-linear-rgb",
                "interpolation":"smooth-c1","values":[[0.,0.25,0.],[0.25,0.,0.5]]}]);
        let (renderable,witness)=super::super::glb(&mesh,&mut b,&c)?;
        assert_eq!(witness["materialFactorCurveObservation"]["actualChannels"],2);
        let reopened=parsed(&renderable)?;
        let document:Value=serde_json::from_slice(&reopened.json)?;
        let last=rows(&document["accessors"])?;
        assert_eq!(last[last.len()-1]["type"],"VEC3");
        assert_eq!(last[last.len()-2]["type"],"VEC4");
        Ok(())
    }
}
