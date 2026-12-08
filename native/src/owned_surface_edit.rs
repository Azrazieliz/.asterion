//! E03 local edit law: derive interior geometry from native face semantics,
//! guard the true boundary and carry every untouched native atom unchanged.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

fn rows<'a>(v:&'a Value,k:&str)->Result<&'a[Value]>{
    Ok(v[k].as_array().ok_or("E_TYPE: actual scoped surface array")?)
}
fn id<'a>(v:&'a Value,key:&str)->Result<&'a str>{
    // lifetime reborrows the value independently of the schema key
    v[key].as_str().filter(|s|!s.is_empty()).ok_or_else(||"E_TYPE: exact scoped surface identity".into())
}
fn vertex(v:&Value,n:usize)->Result<usize>{
    let i=usize::try_from(v.as_u64().ok_or("E_TYPE: actual scoped surface vertex")?)?;
    if i>=n{Err("E_RANGE: scoped native surface incidence".into())}else{Ok(i)}
}
fn build(asset:&Value,scope:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<Vec<bool>>>{
    let mut requested=BTreeMap::new();
    for row in rows(scope,"regions")?{
        b.charge(32,c)?;
        let name=id(row,"component")?;
        let labels=if row["faceLabels"].is_null(){None}else{
            let mut labels=BTreeSet::new();
            for label in rows(row,"faceLabels")?{
                let key=label.as_str().filter(|s|!s.is_empty()).ok_or("E_TYPE: actual semantic surface label")?;
                b.charge(u64::try_from(key.len())?.checked_add(8).ok_or("E_LIMIT: scoped label work")?,c)?;
                if !labels.insert(key){return Err("E_SCOPE: duplicate selected surface label".into());}
            }
            if labels.is_empty(){return Err("E_SCOPE: local surface edit has no selected face label".into());}
            Some(labels)
        };
        if requested.insert(name,labels).is_some(){return Err("E_SCOPE: duplicate region component".into());}
    }
    if requested.is_empty(){return Err("E_SCOPE: actual E03 edit target required".into());}
    let mut seen=BTreeSet::new();
    let mut domains=Vec::new();
    for part in rows(asset,"components")?{
        let name=id(part,"id")?;let n=rows(part,"vertices")?.len();
        let indices=rows(part,"triangles")?;
        let labels=rows(part,"faceLabels")?;
        if indices.len()!=labels.len()||!seen.insert(name){return Err("E_INTEGRITY: exact native part/label incidence required".into());}
        let mut inside=vec![false;n];let mut outside=vec![false;n];
        if let Some(selected)=requested.remove(name){
            let mut matched=BTreeSet::new();
            for (face,label) in indices.iter().zip(labels){
                let label=label.as_str().ok_or("E_TYPE: exact face label on retained geometry")?;
                let chosen=selected.as_ref().is_none_or(|set|set.contains(label));
                if chosen{matched.insert(label);}
                let face=face.as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual face vertices for scoped edit")?;
                b.charge(u64::try_from(label.len())?.checked_add(32).ok_or("E_LIMIT: scoped face work")?,c)?;
                for atom in face{
                    let i=vertex(atom,n)?;
                    if chosen{inside[i]=true;}else{outside[i]=true;}
                }
            }
            if selected.as_ref().is_some_and(|expected|expected!=&matched){
                return Err("E_SCOPE: requested face labels are absent from actual topology".into());
            }
        }
        let mut editable=inside.into_iter().zip(outside).map(|(i,o)|i&&!o).collect::<Vec<_>>();
        // UV duplicates share the same topological vertex. If any alias
        // belongs to a protected region, none of its aliases may move.
        let topo=rows(part,"topologyVertices")?;
        if topo.len()!=n{return Err("E_INTEGRITY: touched surface lacks complete native topology correspondence".into());}
        let mut locked=BTreeSet::new();
        for (i,key) in topo.iter().enumerate(){b.charge(8,c)?;
            if !editable[i]{locked.insert(key.as_u64().ok_or("E_TYPE: actual topological index")?);}
        }
        for (i,key) in topo.iter().enumerate(){b.charge(8,c)?;if locked.contains(&key.as_u64().ok_or("E_TYPE: actual topological index")?){editable[i]=false;}}
        domains.push(editable);
    }
    if !requested.is_empty()||!domains.iter().flatten().any(|v|*v){
        return Err("E_SCOPE: no actual native interior vertices in selected surface regions".into());
    }
    Ok(domains)
}

fn material_edits(source:&Value,scope:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let regions=rows(scope,"regions")?;
    let edits=rows(scope,"materialEdits")?;
    let parts=rows(source,"components")?;
    let materials=rows(source,"materials")?;
    if regions.is_empty()||edits.len()!=regions.len()||edits.len()>parts.len(){
        return Err("E_SCOPE: one material correction per selected complete component".into());
    }
    let mut allowance=BTreeSet::new();
    for region in regions{
        b.charge(16,c)?;
        if !region["faceLabels"].is_null()||!allowance.insert(id(region,"component")?){
            return Err("E_SCOPE: per-component material correction cannot silently broaden a face-label cut".into());
        }
    }
    let mut index=BTreeMap::new();
    for (i,part) in parts.iter().enumerate(){
        b.charge(16,c)?;
        if index.insert(id(part,"id")?,i).is_some(){return Err("E_INTEGRITY: exact native component identity".into());}
    }
    let mut result=source.clone();
    let mut receipts=Vec::new();
    let unit=|v:&Value|v.as_f64().filter(|v|v.is_finite()&&(0. ..=1.).contains(v)).is_some();
    for edit in edits{
        b.charge(64,c)?;
        let name=id(edit,"component")?;
        if !allowance.remove(name){return Err("E_SCOPE: unauthorized or repeated material component".into());}
        let part=*index.get(name).ok_or("E_SCOPE: unknown actual material component")?;
        let original=usize::try_from(parts[part]["material"].as_u64().ok_or("E_TYPE: actual original material identity")?)?;
        let material=materials.get(original).ok_or("E_SCOPE: actual original material index")?;
        let extent=crate::native_program::value_bytes(material,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.charge(extent,c)?;b.reserve(extent.checked_mul(3).and_then(|v|v.checked_add(2048)).ok_or("E_LIMIT: local material derivative")?)?;
        let mut copied=material.clone();let object=edit.as_object().ok_or("E_TYPE: scoped native material edit object")?;
        for (key,value) in object{
            let native=match key.as_str(){
                "component"=>continue,
                "baseColor" if value.as_array().is_some_and(|v|v.len()==4&&v.iter().all(unit))=>"base_color",
                "metallic"|"roughness" if unit(value)=>key.as_str(),
                _=>return Err("E_TYPE: only explicitly admitted finite base color, metallic and roughness may change".into()),
            };
            copied[native]=value.clone();
        }
        if &copied==material{return Err("E_SCOPE: material correction must change a selected material field".into());}
        // Append a private copy for this component so other users of the old
        // index retain the exact same shared material and texture bindings.
        let catalog=result["materials"].as_array_mut().ok_or("E_TYPE: native material catalog")?;
        let new_index=catalog.len();catalog.push(copied);
        result["components"][part]["material"]=json!(new_index);
        receipts.push(json!({"component":name,"priorMaterial":original,"material":new_index}));
    }
    Ok(json!({"asset":result,"changedVertices":0,"materialChanges":receipts,
        "untargetedState":"exactly-retained","authority":"pinned-prior-native-surface"}))
}

pub fn apply(request:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let source=&request["source"];let scope=&request["scope"];
    if scope["schema"]!="asterion.surface-correction/1"{return Err("E_TYPE: admitted local E03 surface correction schema".into());}
    let size=crate::native_program::value_bytes(source,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let extra=crate::native_program::value_bytes(scope,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(size.checked_mul(4).and_then(|n|n.checked_add(extra.checked_mul(2)?)).and_then(|n|n.checked_add(8192))
        .ok_or("E_LIMIT: scoped surface working trees")?)?;
    if scope["mode"]=="material"{
        if !request["proposal"].is_null(){return Err("E_SCOPE: localized material revision does not import a geometry proposal".into());}
        return material_edits(source,scope,b,c);
    }
    if !scope["mode"].is_null()&&scope["mode"]!="geometry"{return Err("E_TYPE: exact scoped surface operation mode".into());}
    let domains=build(source,scope,b,c)?;
    let parts=rows(source,"components")?;
    let proposal=&request["proposal"];
    if proposal.is_null(){
        let mut protected=Vec::new();let mut seams=Vec::new();
        for(part,domain)in parts.iter().zip(&domains){
            let name=id(part,"id")?;
            let mut aliases=BTreeMap::<u64,Vec<usize>>::new();
            for ((index,allow),identity) in domain.iter().enumerate().zip(rows(part,"topologyVertices")?){
                b.charge(32,c)?;
                aliases.entry(identity.as_u64().ok_or("E_TYPE: actual topological index")?).or_default().push(index);
                if !allow{protected.push(json!({"component":name,"vertex":index}));}}
            for group in aliases.values().filter(|g|g.len()>1){
                b.charge(u64::try_from(group.len())?.checked_mul(16).ok_or("E_LIMIT: retained UV seams")?,c)?;
                seams.push(group.iter().map(|j|json!({"component":name,"vertex":j})).collect::<Vec<_>>());
            }
        }
        return Ok(json!({"protected":protected,"seams":seams,"selectedCount":domains.iter().flatten().filter(|v|**v).count()}));
    }
    let revised=rows(proposal,"components")?;
    if revised.len()!=parts.len(){return Err("E_SCOPE: a local edit cannot alter the independent component universe".into());}
    b.charge(size,c)?;let mut result=source.clone();
    let mut changed=0usize;
    let independent=scope["requireIndependentlyObservedVertices"]==true;
    let point_support=if independent{Some(rows(request,"pointSupport")?)}else{None};
    for (i,((before,after),editable))in parts.iter().zip(revised).zip(&domains).enumerate(){
        if before["id"]!=after["id"]{return Err("E_SCOPE: local edit cannot change component identity or order".into());}
        let support=if let Some(source)=point_support{
            b.charge(u64::try_from(source.len())?.checked_mul(16).ok_or("E_LIMIT: actual scoped ray result lookup")?,c)?;
            let mut matching=source.iter().filter(|entry|entry["component"]==before["id"]);
            let selected=matching.next().ok_or("E_EVIDENCE: selected geometry has no independent point support result")?;
            if matching.next().is_some(){return Err("E_EVIDENCE: ambiguous selected geometry ray proof".into());}
            let support=rows(selected,"vertices")?;
            if support.len()!=editable.len(){return Err("E_EVIDENCE: incomplete scoped surface point support".into());}
            Some(support)
        }else{None};
        for key in ["vertices","normals"]{
            let prior=rows(before,key)?;let new=rows(after,key)?;
            if prior.len()!=editable.len()||new.len()!=editable.len(){return Err("E_SCOPE: exact local vertex and normal incidence required".into());}
            for (j,can_edit) in editable.iter().enumerate(){
                b.charge(32,c)?;
                let a=prior[j].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual original surface vector")?;
                let z=new[j].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual fitted surface vector")?;
                if !can_edit{
                    if key=="vertices"&&a.iter().zip(z).any(|(x,y)|x.as_f64()!=y.as_f64()){
                        return Err("E_SCOPE: actual fitter changed an unaffected native position".into());
                    }
                    // Unchanged surface normals remain byte-for-byte, even
                    // if the geometric fit recomputed a whole normal array.
                    continue;
                }
                if z.iter().any(|v|v.as_f64().is_none_or(|x|!x.is_finite())){return Err("E_NUMERIC: finite edited surface vector".into());}
                if key=="vertices"&&a.iter().zip(z).any(|(x,y)|x.as_f64()!=y.as_f64()){
                    if support.is_some_and(|rows|rows[j]["vertex"].as_u64()!=Some(j as u64)||rows[j]["state"]!="heldout-point-supported"){
                        return Err("E_EVIDENCE: scoped geometry revision changes a point without independently held-out geometric support".into());
                    }
                    changed+=1;
                }
                result["components"][i][key][j]=new[j].clone();
            }
        }
    }
    Ok(json!({"asset":result,"changedVertices":changed,"untargetedState":"exactly-retained","authority":"pinned-prior-native-surface"}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_label_local_edit_protects_shared_boundary_and_unchanged_material_structure(){
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<22);
        let source=json!({"components":[{"id":"cloth","vertices":[[0,0,0],[1,0,0],[0,1,0],[0,-1,0]],
            "normals":[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],"triangles":[[0,1,2],[1,0,3]],
            "faceLabels":["hem","bodice"],"topologyVertices":[0,1,2,3],"material":7}],"joints":[{"id":"root"}]});
        let scope=json!({"schema":"asterion.surface-correction/1","regions":[{"component":"cloth","faceLabels":["hem"]}]});
        let scope_output=apply(&json!({"source":source,"scope":scope,"proposal":null}),&mut b,&cancel).unwrap();
        assert_eq!(scope_output["protected"],json!([{"component":"cloth","vertex":0},{"component":"cloth","vertex":1},{"component":"cloth","vertex":3}]));
        let mut fitted=source.clone();
        fitted["components"][0]["vertices"][2][2]=json!(0.1);
        fitted["components"][0]["normals"][0][1]=json!(0.1);
        fitted["components"][0]["material"]=json!(2);
        let edited=apply(&json!({"source":source,"scope":scope,"proposal":fitted}),&mut b,&cancel).unwrap();
        assert_eq!(edited["changedVertices"],1);
        assert_eq!(edited["asset"]["components"][0]["normals"][0],json!([0,0,1]));
        assert_eq!(edited["asset"]["components"][0]["material"],7);
        fitted["components"][0]["vertices"][0][2]=json!(0.1);
        assert!(apply(&json!({"source":source,"scope":scope,"proposal":fitted}),&mut b,&cancel).is_err());
    }

    #[test]
    fn component_material_correction_does_not_change_other_users_of_the_same_material(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<22);
        let source=json!({"components":[{"id":"cloth","material":0,"vertices":[[0,0,0]]},
            {"id":"strap","material":0,"vertices":[[1,0,0]]}],
            "materials":[{"base_color":[1.,1.,1.,1.],"metallic":0.,"roughness":0.6,"detailPin":"preserved"}]});
        let mut request=json!({"source":source,"proposal":null,"scope":{"schema":"asterion.surface-correction/1","mode":"material",
            "regions":[{"component":"cloth","faceLabels":null}],"materialEdits":[{"component":"cloth","roughness":0.2}]}});
        let output=apply(&request,&mut b,&c).unwrap();
        assert_eq!(output["asset"]["components"][0]["material"],1);
        assert_eq!(output["asset"]["components"][1],request["source"]["components"][1]);
        assert_eq!(output["asset"]["materials"][0],request["source"]["materials"][0]);
        assert_eq!(output["asset"]["materials"][1]["detailPin"],"preserved");
        request["scope"]["regions"][0]["faceLabels"]=json!(["hem"]);
        assert!(apply(&request,&mut b,&c).is_err());
    }

}
