//! Actual independent element extraction over source-owned primitive incidence.
//! Generic math/collection code; semantic ownership remains acquired Knowledge.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};
fn rows(v:&Value)->Result<&Vec<Value>>{v.as_array().ok_or_else(||"E_TYPE: actual independent element incidence".into())}
fn index(v:&Value,n:usize)->Result<usize>{let i=usize::try_from(v.as_u64().ok_or("E_TYPE: exact element index")?)?;if i<n{Ok(i)}else{Err("E_RANGE: actual element incidence".into())}}
fn owned(v:&Value,owner:&str)->Result<bool>{let row=rows(v)?;let mut unique=BTreeSet::new();for id in row{let id=id.as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual semantic element owner")?;
    if !unique.insert(id){return Err("E_TYPE: repeated semantic primitive owner".into());}}
    if unique.contains(owner)&&unique.len()!=1{return Err("E_UNIDENTIFIED: shared primitive needs actual independent decomposition".into());}Ok(unique.contains(owner))}
fn annotations(v:&Value,count:usize,owner:&str,b:&mut Budget,c:&AtomicBool)->Result<Vec<usize>>{let rows=rows(v)?;if rows.len()!=count{return Err("E_EVIDENCE: every actual primitive needs acquired ownership incidence".into());}
    let mut selected=Vec::new();for(i,row)in rows.iter().enumerate(){b.charge(row.as_array().map(Vec::len).unwrap_or(1)as u64+1,c)?;if owned(row,owner)?{selected.push(i);}}Ok(selected)}
fn attributes(native:&Value,names:&[&str])->Value{let mut result=serde_json::Map::new();for &name in names{if let Some(value)=native.get(name){result.insert(name.into(),value.clone());}}Value::Object(result)}
fn mesh(native:&Value,owner:&str,b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{let vertices=rows(&native["vertices"])?;let faces=rows(&native["faces"])?;
    if vertices.is_empty()||faces.is_empty(){return Err("E_TYPE: actual nonempty independent geometry".into());}
    for point in vertices{b.charge(3,c)?;if rows(point)?.len()!=3||rows(point)?.iter().any(|v|v.as_f64().is_none_or(|v|!v.is_finite())){return Err("E_TYPE: actual finite native positions".into());}}
    for face in faces{b.charge(3,c)?;let face=rows(face)?;if face.len()!=3{return Err("E_TYPE: actual triangle incidence".into());}let ids=face.iter().map(|i|index(i,vertices.len())).collect::<Result<BTreeSet<_>>>()?;if ids.len()!=3{return Err("E_TOPOLOGY: degenerate actual isolated face".into());}}
    let selected=annotations(&native["faceOwnership"],faces.len(),owner,b,c)?;if selected.is_empty(){return Err("E_EMPTY: no actually owned element surface".into());}
    let mut active=BTreeSet::new();for &face in &selected{for i in rows(&faces[face])?{active.insert(index(i,vertices.len())?);}}
    let source=active.into_iter().collect::<Vec<_>>();let mapping=source.iter().enumerate().map(|(i,j)|(*j,i)).collect::<BTreeMap<_,_>>();
    let mut result=attributes(native,&["frame","units","material","materials","skeleton","morphWeights","name","skin","skinConvention","matrixConvention","transform","space","deformation"]);
    result["vertices"]=json!(source.iter().map(|i|&vertices[*i]).collect::<Vec<_>>());
    result["faces"]=json!(selected.iter().map(|i|rows(&faces[*i]).and_then(|row|row.iter().map(|v|Ok(mapping[&index(v,vertices.len())?])).collect::<Result<Vec<_>>>())).collect::<Result<Vec<_>>>()?);
    result["faceOwnership"]=json!(vec![vec![owner];selected.len()]);
    for name in ["normals","tangents","uv","joints","weights","topologyVertices","uvVertices"]{if let Some(value)=native.get(name){let values=rows(value)?;if !values.is_empty()&&values.len()!=vertices.len(){return Err("E_TYPE: complete isolated native attribute incidence".into());}
        result[name]=if values.is_empty(){json!([])}else{json!(source.iter().map(|i|&values[*i]).collect::<Vec<_>>())};}}
    for name in ["faceLabels","faceMaterials"]{if let Some(value)=native.get(name){
        let values=rows(value)?;if values.len()!=faces.len(){return Err("E_TYPE: complete isolated face attribute incidence".into());}
        b.charge(selected.len()as u64,c)?;result[name]=json!(selected.iter().map(|i|&values[*i]).collect::<Vec<_>>());
    }}
    let attribute=|value:&Value,b:&mut Budget|->Result<Value>{
        let values=rows(value)?;if values.len()!=vertices.len(){return Err("E_TYPE: complete named source vertex attribute set".into());}
        b.charge(source.len()as u64,c)?;Ok(json!(source.iter().map(|i|&values[*i]).collect::<Vec<_>>()))
    };
    for name in ["uvSets","texcoords","colors"]{if let Some(sets)=native.get(name){
        if name=="colors"&&sets.is_array(){result[name]=attribute(sets,b)?;continue;}
        let mut out=serde_json::Map::new();for(key,value)in sets.as_object().ok_or("E_TYPE: actual named vertex attribute incidence")?{
            out.insert(key.clone(),attribute(value,b)?);
        }result[name]=Value::Object(out);
    }}
    if let Some(targets)=native.get("morphTargets"){let mut out=Vec::new();for target in rows(targets)?{let mut row=target.clone();for name in ["positions","normals","tangents"]{if let Some(values)=target.get(name){let values=rows(values)?;if values.len()!=vertices.len(){return Err("E_TYPE: actual isolated morph incidence".into());}row[name]=json!(source.iter().map(|i|&values[*i]).collect::<Vec<_>>());}}out.push(row);}result["morphTargets"]=json!(out);}
    // The complete retained armature is independent coordinate scaffolding.
    // No original scene/mesh/document or byte-resource reference is copied.
    Ok((result,json!({"kind":"actual-face-and-vertex-extraction","sourceVertices":source,"sourceFaces":selected,"sourceVertexCount":vertices.len(),"sourceFaceCount":faces.len()})))
}
fn paths(value:&Value,owner:&str,depth:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Value>>{if depth>128{return Err("E_LIMIT: actual nested illustration depth".into());}
    let mut out=Vec::new();for row in rows(value)?{b.charge(1,c)?;let children=["paths","layers"].into_iter().filter(|name|row.get(*name).is_some()).collect::<Vec<_>>();
        if !children.is_empty(){if children.len()!=1||row.get("resource").is_some()||row.get("commands").is_some()||row.get("clipPath").is_some()||row.get("mask").is_some(){return Err("E_UNIDENTIFIED: actual mixed drawing group needs decomposition".into());}
            let selected=paths(&row[children[0]],owner,depth+1,b,c)?;if !selected.is_empty(){let mut copied=row.clone();copied[children[0]]=json!(selected);out.push(copied);}}
        else if owned(&row["owners"],owner)?{if row.get("resource").is_some()||row.get("clipPath").is_some()||row.get("mask").is_some(){return Err("E_UNIDENTIFIED: actual clipping/raster dependencies need independent materialization".into());}
            if row.get("commands").is_none()&&row.get("points").is_none(){return Err("E_TYPE: actual owned drawing controls".into());}out.push(row.clone());}
    }Ok(out)
}
fn drawing(native:&Value,owner:&str,b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{let mut out=attributes(native,&["width","height","dimensions","frame","units","colorSpace","viewBox"]);let mut count=0;
    for name in ["paths","layers"]{if let Some(value)=native.get(name){let selected=paths(value,owner,0,b,c)?;count+=selected.len();out[name]=json!(selected);}}
    if count==0{return Err("E_EMPTY: no actual independent drawing primitives".into());}out["background"]=json!([0.,0.,0.,0.]);Ok((out,json!({"kind":"actual-native-path-extraction"})))
}
fn raster(native:&Value,owner:&str,b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{let shape=rows(&native["pixels"]["shape"])?;
    if shape.len()!=4||shape[0]!=1||shape[1]!=4||native["sampleDomain"]!="signed-unit"{return Err("E_TYPE: actual independent NCHW signed-unit RGBA raster".into());}
    let height=usize::try_from(shape[2].as_u64().ok_or("E_TYPE: actual image height")?)?;let width=usize::try_from(shape[3].as_u64().ok_or("E_TYPE: actual image width")?)?;
    let count=height.checked_mul(width).filter(|n|*n>0).ok_or("E_LIMIT: actual element raster extent")?;let values=rows(&native["pixels"]["values"])?;
    if count.checked_mul(4)!=Some(values.len()){return Err("E_TYPE: actual complete element RGBA buffer".into());}
    let selected=annotations(&native["pixelOwnership"],count,owner,b,c)?.into_iter().collect::<BTreeSet<_>>();if selected.is_empty(){return Err("E_EMPTY: no actual independent image samples".into());}
    let mut result=attributes(native,&["frame","units","colorSpace","sampleDomain"]);let mut pixels=Vec::with_capacity(values.len());
    for(i,value)in values.iter().enumerate(){b.charge(1,c)?;let scalar=value.as_f64().filter(|n|n.is_finite()&&(-1.0..=1.0).contains(n)).ok_or("E_NUMERIC: actual signed-unit element sample")?;pixels.push(if selected.contains(&(i%count)){scalar}else{-1.});}
    result["pixels"]=json!({"shape":shape,"values":pixels});result["pixelOwnership"]=json!((0..count).map(|i|if selected.contains(&i){vec![owner]}else{Vec::new()}).collect::<Vec<_>>());
    Ok((result,json!({"kind":"actual-separate-rgba-extraction","sourcePixelCount":count,"retainedPixels":selected.len()})))
}
pub(crate) fn isolate(native:&Value,owner:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{let owner=owner.as_str().filter(|v|!v.is_empty()).ok_or("E_SCOPE: actual stable element identity")?;
    let baseline=b.live_bytes;let size=crate::native_program::value_bytes(native,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(size.checked_mul(8).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: actual independent extraction workspace")?)?;
    let result=(||->Result<Value>{let(mut result,mut witness)=if native.get("vertices").is_some(){mesh(native,owner,b,c)?}else if native.get("paths").is_some()||native.get("layers").is_some(){drawing(native,owner,b,c)?}
        else if native.get("pixels").is_some(){raster(native,owner,b,c)?}else{return Err("E_UNIDENTIFIED: actual decoded independent native primitives are absent".into());};
        witness["schema"]=json!("asterion.element-isolation/1");witness["owner"]=json!(owner);witness["bodyGeometryIncluded"]=json!(false);witness["independentEmpiricalIdentity"]=json!("pending");
        result["isolation"]=witness;Ok(result)})();b.live_bytes=baseline;
    if let Ok(value)=&result{b.reserve(crate::native_program::value_bytes(value,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;}result
}
