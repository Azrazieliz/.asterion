//! Bounded real GLB accessor patches for shared E09/E03 source curriculum.
//! This is an original geometry observation, not a reconstruction, authority
//! inference, posed-skin claim or an additional acquisition database.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

type V3=[f64;3];
type M4=[[f64;4];4]; // column-major source convention
fn cap(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: exact spatial index/extent")?)?)}
fn finite(value:&Value)->Result<f64>{value.as_f64().filter(|v|v.is_finite()).ok_or_else(||"E_NUMERIC: valid original geometry coordinate".into())}
fn row<const N:usize>(v:&Value)->Result<[f64;N]>{
    let source=v.as_array().filter(|rows|rows.len()==N).ok_or("E_SHAPE: exact original geometry attribute width")?;
    let mut out=[0.;N];for (dest,value) in out.iter_mut().zip(source){*dest=finite(value)?;}
    Ok(out)
}
fn sub(a:V3,z:V3)->V3{std::array::from_fn(|i|a[i]-z[i])}
fn cross(a:V3,z:V3)->V3{[a[1]*z[2]-a[2]*z[1],a[2]*z[0]-a[0]*z[2],a[0]*z[1]-a[1]*z[0]]}
fn dot(a:V3,z:V3)->f64{a.into_iter().zip(z).map(|(x,y)|x*y).sum()}
fn norm(a:V3)->f64{a[0].hypot(a[1]).hypot(a[2])}
fn portable(x:f64)->Result<f32>{
    if !x.is_finite()||x.abs()>f64::from(f32::MAX){return Err("E_NUMERIC: actual selected spatial tensor exceeds binary32".into());}
    Ok(x as f32)
}
fn mul(a:M4,z:M4)->M4{
    std::array::from_fn(|column|std::array::from_fn(|axis|(0..4).map(|n|a[n][axis]*z[column][n]).sum()))
}
fn point(m:M4,p:V3)->V3{std::array::from_fn(|k|m[0][k]*p[0]+m[1][k]*p[1]+m[2][k]*p[2]+m[3][k])}
fn normal(m:M4,p:V3)->Result<V3>{
    let axis=m.map(|v|[v[0],v[1],v[2]]);
    let cof=[cross(axis[1],axis[2]),cross(axis[2],axis[0]),cross(axis[0],axis[1])];
    let det=dot(axis[0],cof[0]);
    if !det.is_finite()||det.abs()<=1.e-12*norm(axis[0])*norm(axis[1])*norm(axis[2]){
        return Err("E_NUMERIC: decoded active spatial patch normal transform is singular".into());
    }
    let out:V3=std::array::from_fn(|k|(cof[0][k]*p[0]+cof[1][k]*p[1]+cof[2][k]*p[2])/det);
    let scale=norm(out);
    if scale<=0.||!scale.is_finite(){return Err("E_NUMERIC: decoded actual spatial source normal is unresolved".into());}
    Ok(out.map(|v|v/scale))
}

fn source_instance(decoded:&Value,target:usize,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<M4>{
    let nodes=decoded["nodes"].as_array().filter(|v|!v.is_empty()&&v.len()<=maximum)
        .ok_or("E_LIMIT: decoded active original spatial node roster")?;
    let doc=&decoded["document"];
    let scene=doc.get("scene").map(cap).transpose()?.unwrap_or(0);
    let active=doc["scenes"].as_array().and_then(|v|v.get(scene)).and_then(|v|v["nodes"].as_array())
        .filter(|v|!v.is_empty()&&v.len()<=nodes.len()).ok_or("E_SCOPE: original GLB active scene roots")?;
    b.reserve(u64::try_from(nodes.len())?.checked_mul(320).ok_or("E_LIMIT: original scene path workspace")?)?;
    let mut stack=Vec::with_capacity(nodes.len());let mut seen=vec![false;nodes.len()];let mut actual=None;
    let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    for root in active{stack.push((cap(root)?,identity));}
    let mut supplied=stack.len();
    while let Some((id,parent))=stack.pop(){
        b.charge(192,c)?;
        let node=nodes.get(id).filter(|v|v["index"].as_u64()==Some(id as u64)&&v["matrixLayout"]=="column-major")
            .ok_or("E_BINDING: exact active source node coordinate order")?;
        if std::mem::replace(&mut seen[id],true){return Err("E_TOPOLOGY: decoded source graph reuses a single active node path".into());}
        let local=node["matrix"].as_array().filter(|v|v.len()==4).ok_or("E_SHAPE: original node transformation")?;
        let local=[row::<4>(&local[0])?,row::<4>(&local[1])?,row::<4>(&local[2])?,row::<4>(&local[3])?];
        if local[0][3]!=0.||local[1][3]!=0.||local[2][3]!=0.||local[3][3]!=1.{
            return Err("E_EVIDENCE: original GLB active source node is not affine".into());
        }
        let world=mul(parent,local);
        if world.iter().flatten().any(|v|!v.is_finite()){return Err("E_NUMERIC: original active scene transform overflow".into());}
        if id==target{actual=Some(world);}
        let children=node["children"].as_array().ok_or("E_SHAPE: decoded source node children")?;
        supplied=supplied.checked_add(children.len()).filter(|n|*n<=nodes.len()).ok_or("E_TOPOLOGY: complete exact active node path extent")?;
        for child in children{stack.push((cap(child)?,world));}
    }
    actual.ok_or_else(||"E_EVIDENCE: selected geometry is not active in the actual primary GLB scene".into())
}

pub(crate) fn extract(decoded:&Value,selection:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.with_live_scope(|b|{
        if selection["schema"]!="asterion.original-spatial-patch/1"||decoded["sourceSha256"].as_str().is_none_or(|v|v.len()!=64){
            return Err("E_EVIDENCE: actual pinned original geometry patch selection".into());
        }
        let (nv,nf,nn)=(cap(&policy["maximumVertices"])?,cap(&policy["maximumFaces"])?,cap(&policy["maximumNodes"])?);
        if nv<3||nf==0||nn==0||nv>16_777_216{return Err("E_LIMIT: actual spatial patch tensor and exact index extents".into());}
        let (node_no,part_no,first,count)=(cap(&selection["node"])?,cap(&selection["primitive"])?,
            cap(&selection["firstFace"])?,cap(&selection["faceCount"])?);
        if count==0||count>nf{return Err("E_LIMIT: selected full genuine face window exceeds prepared shape".into());}
        let world=source_instance(decoded,node_no,nn,b,c)?;
        let node=&decoded["nodes"][node_no];let mesh=cap(&node["mesh"])?;
        let parts=decoded["parts"].as_array().ok_or("E_SHAPE: decoded original GLB primitives")?;
        b.charge(u64::try_from(parts.len())?.saturating_mul(8),c)?;
        let mut candidates=parts.iter().filter(|p|p["primitive"].as_u64()==Some(part_no as u64)&&p["mesh"].as_u64()==Some(mesh as u64));
        let part=candidates.next().filter(|p|p["mode"]=="Triangles").ok_or("E_EVIDENCE: actual original indexed triangle primitive")?;
        if candidates.next().is_some(){return Err("E_EVIDENCE: ambiguous original primitive selection".into());}
        let positions=part["vertices"].as_array().ok_or("E_SHAPE: decoded original positions")?;
        let vectors=part["normals"].as_array();let tex=part["uv"].as_array();
        let indices=part["indices"].as_array();
        let source_size=indices.map_or(positions.len(),Vec::len);
        let mode=selection["frame"].as_str().ok_or("E_SCOPE: selected geometry acquisition frame")?;
        let world_metric=match mode{
            "original-accessor"=>false,
            "original-active-world-metres"=>{
                if !node["skin"].is_null()||!node["weights"].is_null()||!part["morphWeights"].is_null()||part["morphTargets"].as_array().is_none_or(|v|!v.is_empty()){
                    return Err("E_SCOPE: active metric acquisition cannot mislabel a raw bind accessor as a solved deformed pose".into());
                }
                true
            },
            _=>return Err("E_SCOPE: actual original world or accessor frame is required".into()),
        };
        let end=first.checked_add(count).filter(|n|*n<=source_size/3).ok_or("E_SCOPE: complete selected actual original face span")?;
        if source_size%3!=0||vectors.is_some_and(|v|v.len()!=positions.len())||tex.is_some_and(|v|v.len()!=positions.len()){
            return Err("E_SHAPE: exact original attribute and face incidence".into());
        }
        b.reserve(u64::try_from(nv)?.checked_mul(2560).and_then(|x|x.checked_add(u64::try_from(nf).ok()?.checked_mul(1280)?))
            .ok_or("E_LIMIT: actual spatial tensor, provenance and source incidence buffers")?)?;
        let mut mapped=BTreeMap::new();let mut original=Vec::new();
        let mut vertices=vec![0f32;3*nv];let mut normals=vec![0f32;3*nv];let mut uv=vec![0f32;2*nv];let mut raw_positions=Vec::<V3>::new();
        let mut faces=vec![-100i64;3*nf];let mut vertex_mask=vec![0f32;nv];let mut normal_mask=vec![0f32;nv];
        let mut texture_mask=vec![0f32;nv];let mut face_mask=vec![0f32;nf];let mut area=vec![0f32;nf];
        for (f,face) in (first..end).enumerate(){
            b.charge(224,c)?;
            let mut selected=[0usize;3];
            for k in 0..3{
                let location=3*face+k;
                let id=indices.map_or(Ok(location),|v|cap(&v[location]))?;
                let ordinal=if let Some(&v)=mapped.get(&id){v}else{
                    let ordinal=mapped.len();
                    if ordinal>=nv{return Err("E_LIMIT: actual complete face window cannot fit its requested vertex capacity".into());}
                    let p=row::<3>(positions.get(id).ok_or("E_BINDING: actual original face index escapes its accessor")?)?;
                    let p=if world_metric{point(world,p)}else{p};
                    raw_positions.push(p);
                    for i in 0..3{vertices[3*ordinal+i]=portable(p[i])?;}
                    vertex_mask[ordinal]=1.;
                    if let Some(v)=vectors{
                        let p=row::<3>(&v[id])?;let p=if world_metric{normal(world,p)?}else{p};
                        for i in 0..3{normals[3*ordinal+i]=portable(p[i])?;}
                        normal_mask[ordinal]=1.;
                    }
                    if let Some(values)=tex{
                        let sampled=row::<2>(&values[id])?;
                        for i in 0..2{uv[2*ordinal+i]=portable(sampled[i])?;}
                        texture_mask[ordinal]=1.;
                    }
                    mapped.insert(id,ordinal);original.push(id);ordinal
                };
                selected[k]=ordinal;faces[3*f+k]=i64::try_from(ordinal)?;
            }
            let [a,z,q]=selected.map(|i|raw_positions[i]);
            let resolved=norm(cross(sub(z,a),sub(q,a)))*0.5;
            if resolved <= 0.||!resolved.is_finite(){
                return Err("E_EVIDENCE: original face geometry is degenerate; choose an actual supported training observation".into());
            }
            area[f]=portable(resolved)?;face_mask[f]=1.;
        }
        let tensor=|shape:&[usize],values:Vec<f32>|json!({"shape":shape,"dtype":"f32","values":values});
        let data=json!({"positions":tensor(&[1,nv,3],vertices),"normals":tensor(&[1,nv,3],normals),
            "texcoords":tensor(&[1,nv,2],uv),"topology":{"shape":[1,nf,3],"dtype":"int64","values":faces},
            "faceArea":tensor(&[1,nf],area),"positionValid":tensor(&[1,nv],vertex_mask),"normalValid":tensor(&[1,nv],normal_mask),
            "texcoordValid":tensor(&[1,nv],texture_mask),"faceValid":tensor(&[1,nf],face_mask)});
        Ok(json!({"fields":data,"source":{"originalSha256":decoded["sourceSha256"],"node":node_no,"primitive":part_no,
            "firstOriginalFace":first,"pastLastOriginalFace":end,"originalVertexOrdinals":original,
            "frame":mode,"observedSourceMaterial":part["material"],"valuesPaddedOnlyUnderInvalidMask":true,
            "actualOriginalSkinPresent":!node["skin"].is_null(),"activeSourceNotReconstructed":true,"claimsCanonicalTruth":false}}))
    }).and_then(|out|{
        let size=crate::native_program::value_bytes(&out,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(size)?;b.charge(size.div_ceil(16)+1,c)?;Ok(out)
    })
}

#[cfg(test)]
mod authored_fixture{
    use super::*;
    #[test]
    fn original_glb_children_publish_fixed_tensor_from_measured_accessors_only(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<29);
        let source=json!({"components":[{
            "id":"a","vertices":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],
            "normals":[[0.,0.,1.],[0.,0.,1.],[0.,0.,1.]],"uv":[[0.,0.],[1.,0.],[0.,1.]],"material":0,
            "nodeTransform":{"schema":"asterion.native-component-trs/1","translation":[1.,0.,0.]}},{
            "id":"b","vertices":[[0.,0.,0.],[0.,2.,0.],[0.,0.,2.]],"triangles":[[0,1,2]],"material":0,
            "parentComponent":"a","nodeTransform":{"schema":"asterion.native-component-trs/1","translation":[0.,2.,0.]}}],
            "joints":[],"materials":[{"id":"neutral","base_color":[1.,1.,1.,1.],"metallic":0.,"roughness":1.}]});
        let program=json!({"schema":"asterion.codec/1","format":"glb","input":"media"});
        let encoded=crate::owned_codec::encode(&program,&json!({"media":source}),&mut b,&c).unwrap();
        let decoded=crate::owned_codec::decode(&program,&json!({"bytes":encoded["bytes"]}),&mut b,&c).unwrap();
        let policy=json!({"maximumVertices":4,"maximumFaces":2,"maximumNodes":8});
        let mut selected=json!({"schema":"asterion.original-spatial-patch/1","node":1,"primitive":0,
            "firstFace":0,"faceCount":1,"frame":"original-active-world-metres"});
        let observed=extract(&decoded,&selected,&policy,&mut b,&c).unwrap();
        assert_eq!(observed["source"]["originalSha256"],encoded["sha256"]);
        assert_eq!(observed["fields"]["faceValid"]["values"],json!([1.,0.]));
        assert_eq!(observed["fields"]["topology"]["values"],json!([0,1,2,-100,-100,-100]));
        assert_eq!(observed["fields"]["positions"]["values"],json!([1.,2.,0.,1.,4.,0.,1.,2.,2.,0.,0.,0.]));
        assert_eq!(observed["fields"]["normalValid"]["values"],json!([0.,0.,0.,0.]));
        assert_eq!(observed["fields"]["faceArea"]["values"],json!([2.,0.]));
        selected["faceCount"]=json!(2);
        assert!(extract(&decoded,&selected,&policy,&mut b,&c).is_err());
    }
}
