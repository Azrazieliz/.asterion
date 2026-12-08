//! Preserve native renderer triangle selectors through exact face subdivision.
//! This does not invent barycentric, attachment or point-locator correspondence.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

pub(super) fn triangle_bindings(source:&Value,component:usize,children:&[(usize,usize)],b:&mut Budget,c:&AtomicBool)->Result<(Value,Value)>{
    let Some(bindings)=source.get("semanticBindings")else{return Ok((Value::Null,Value::Null))};
    if bindings.is_null(){return Ok((Value::Null,Value::Null));}
    let parts=source["components"].as_array().ok_or("E_BINDING: actual native semantic components")?;
    let chosen=parts.get(component).ok_or("E_BINDING: actual semantic component identity")?;
    let component_id=chosen["id"].as_str().ok_or("E_BINDING: original semantic component identifier")?;
    let node=|part:&Value,index:usize|->Result<usize>{
        Ok(part["node"].as_u64().map(usize::try_from).transpose()?.unwrap_or(index))
    };
    let primitive=|part:&Value|->Result<u64>{Ok(if part["primitive"].is_null(){0}else{
        part["primitive"].as_u64().ok_or("E_BINDING: actual retained native primitive")?
    })};
    let selected_node=node(chosen,component)?;let selected_primitive=primitive(chosen)?;
    let mut siblings=0usize;let mut duplicates=0usize;
    for (index,part) in parts.iter().enumerate(){
        b.charge(16,c)?;
        if node(part,index)?==selected_node{
            siblings+=1;
            if primitive(part)?==selected_primitive{duplicates+=1;}
        }
    }
    if duplicates!=1{return Err("E_BINDING: ambiguous actual semantic node and primitive".into());}
    let bindings=bindings.as_array().filter(|v|v.len()<=65_536).ok_or("E_LIMIT: native semantic binding catalog")?;
    let mut output=Vec::new();let mut changed=0usize;let mut copies=0usize;
    let retain=|value:&Value,b:&mut Budget|->Result<()>{
        let bytes=crate::native_program::value_bytes(value,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.charge(bytes.div_ceil(8)+16,c)?;
        b.reserve(bytes.checked_add(96).ok_or("E_LIMIT: retained semantic selector copy")?)
    };
    for binding in bindings{
        b.charge(16,c)?;
        if output.len()>=65_536{return Err("E_LIMIT: expanded native semantic binding catalog".into());}
        let matched=if binding["node"].is_null(){binding["component"]==component_id}
            else{binding["node"].as_u64()==Some(u64::try_from(selected_node)?)&&
                (binding["primitive"].is_null()||binding["primitive"].as_u64()==Some(selected_primitive))};
        if !matched||binding["triangle"].is_null(){
            retain(binding,b)?;output.push(binding.clone());continue;
        }
        if !binding["node"].is_null()&&binding["primitive"].is_null()&&siblings>1{
            return Err("E_SCOPE: one native face selector currently spans several distinct node primitives".into());
        }
        let old=usize::try_from(binding["triangle"].as_u64().ok_or("E_BINDING: actual native triangle ordinal")?)?;
        let &(first,count)=children.get(old).ok_or("E_BINDING: semantic selector refers to a missing original face")?;
        if count==1&&first==old{
            retain(binding,b)?;output.push(binding.clone());continue;
        }
        if binding["target"].as_str().is_none_or(str::is_empty)||binding.as_object().is_none_or(|keys|
            keys.iter().any(|(k,value)|!value.is_null()&&!matches!(k.as_str(),"component"|"node"|"primitive"|"triangle"|
                "target"|"label"|"authority"|"namespace"|"revision"|"type"|"scope"|"evidence"))){
            return Err("E_SCOPE: a point, attachment or unknown locator cannot be remapped as a whole original face".into());
        }
        let end=first.checked_add(count).ok_or("E_LIMIT: actual remapped semantic triangle interval")?;
        if output.len().checked_add(count).is_none_or(|n|n>65_536){return Err("E_LIMIT: expanded native semantic binding catalog".into());}
        for index in first..end{
            retain(binding,b)?;let mut bound=binding.clone();bound["triangle"]=json!(index);output.push(bound);
        }
        changed+=1;copies+=count;
    }
    if output.len()>65_536{return Err("E_LIMIT: expanded native semantic binding catalog".into());}
    b.reserve(640)?;
    Ok((Value::Array(output),json!({"actualOriginalTriangleSelectorsRemapped":changed,"actualChildSelectorsEmitted":copies,
        "preservedUnselectedSelectors":bindings.len()-changed,"scope":"whole native face incidence, not point or attachment locators"})))
}

#[cfg(test)]
mod future_bound_semantics{
    use super::*;
    #[test]
    fn exact_child_selectors_preserve_the_original_target_authority_and_unaffected_meshes(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<22);
        let mut source=json!({"components":[{"id":"reference"},{"id":"coat","node":7}],
            "semanticBindings":[{"component":"coat","triangle":0,"target":"seam","revision":"r0","authority":"owner"},
                {"node":7,"primitive":0,"triangle":1,"target":"fold"},
                {"component":"reference","triangle":0,"target":"unaltered"},
                {"component":"coat","target":"whole"}]});
        let (new,receipt)=triangle_bindings(&source,1,&[(0,2),(2,1)],&mut b,&c).unwrap();
        assert_eq!(new[0],source["semanticBindings"][0]);
        assert_eq!(new[1],json!({"component":"coat","triangle":1,"target":"seam","revision":"r0","authority":"owner"}));
        assert_eq!(new[2],json!({"node":7,"primitive":0,"triangle":2,"target":"fold"}));
        assert_eq!(new[3],source["semanticBindings"][2]);assert_eq!(new[4],source["semanticBindings"][3]);
        assert_eq!(receipt["actualChildSelectorsEmitted"],3);
        source["semanticBindings"][0]["locator"]=json!({"triangle":0,"barycentric":[0.1,0.8,0.1]});
        assert!(triangle_bindings(&source,1,&[(0,2),(2,1)],&mut b,&c).is_err());
    }
}
