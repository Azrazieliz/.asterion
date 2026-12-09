//! Independent cross-component geometry witness on reopened original GLB
//! editions. The source edit never supplies its own transformed triangles.
use super::{dynamic,position,Asset,NativeAsset,NativeView,RenderBudget,RetainedScene};
use crate::{component::check,native_geometry::Bvh,owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{cell::Cell,collections::BTreeSet,sync::{atomic::AtomicBool,Arc}};

type Face=[usize;3];
type Pair=[Face;2];
pub(crate) struct WorldBoundaryWitness{pub tested:usize,pub pairs:BTreeSet<Pair>,pub triangles:usize,pub edited_components:usize}
pub(crate) fn scoped_world_witness(raw:&[u8],scene:usize,clip:Option<usize>,seconds:f64,targets:&BTreeSet<usize>,pairs:usize,
    b:&mut Budget,c:&AtomicBool)->Result<WorldBoundaryWitness>{
    let result=b.with_live_scope(|b|{
        let mut caps=RenderBudget::default();
        caps.resource_bytes=raw.len();
        caps.decoded_bytes=caps.decoded_bytes.min(usize::try_from(b.max_bytes.saturating_sub(b.live_bytes))?);
        caps.fragment_work=caps.fragment_work.min(b.max_work.saturating_sub(b.work));
        let observed=Cell::new(0);
        let source=NativeAsset::load_observed(raw,&json!({"scene":scene}),json!({}),&caps,c,&observed);
        b.charge(observed.get(),c)?;let source=source?;
        if source.describe()["renderSupported"]!=true{
            return Err("E_CAPABILITY: independent original scene guard requires all active actual surface primitives".into());
        }
        let original=source.resident_bytes()?;b.reserve(original)?;
        let mut bounds=caps;
        bounds.fragment_work=bounds.fragment_work.min(b.max_work.saturating_sub(b.work));
        if let Some(clip)=clip{
            let clock=&source.describe()["animation"]["clips"][clip];
            let start=clock["start"].as_f64().ok_or("E_CLOCK: actual guarded clip start is absent")?;
            let end=clock["end"].as_f64().ok_or("E_CLOCK: actual guarded clip end is absent")?;
            if !seconds.is_finite()||seconds<start||seconds>end{
                return Err("E_CLOCK: guarded source time is outside independently reopened actual clip".into());
            }
        }
        let input=json!({"time":seconds,"animation":clip,"loopAnimation":false});
        let view=NativeView::from_value(&input)?;
        let work=Cell::new(0);
        let asset=if source.asset.rig.is_some(){
            let posed=dynamic::evaluate_observed_optics(&source.asset,&view,&bounds,c,&work,None,&mut None,&mut []);
            b.charge(work.get(),c)?;Arc::new(posed?)
        }else{
            if clip.is_some(){return Err("E_SCOPE: exact guarded pose requests an animation absent from this reopened scene".into());}
            Arc::clone(&source.asset)
        };
        if source.asset.rig.is_some(){let mut retained=RetainedScene(0);retained.asset(&asset)?;b.reserve(retained.0)?;}
        observe(&asset,targets,pairs,b,c)
    })?;
    b.reserve(u64::try_from(result.pairs.len())?.checked_mul(160).and_then(|n|n.checked_add(128))
        .ok_or("E_LIMIT: retained observer world geometry witnesses")?)?;
    Ok(result)
}
fn observe(asset:&Asset,targets:&BTreeSet<usize>,pairs:usize,b:&mut Budget,c:&AtomicBool)->Result<WorldBoundaryWitness>{
    let mut count=0usize;let mut visited=BTreeSet::new();
    for instance in &asset.instances{
        b.charge(64,c)?;
        if targets.contains(&instance.node){b.reserve(64)?;visited.insert(instance.node);}
        count=count.checked_add(instance.geometry.triangles.len()).ok_or("E_LIMIT: actual posed original edit triangle extent")?;
    }
    if visited!=*targets||count==0||pairs==0{return Err("E_BINDING: exact edited object not instantiated in the independently reopened original scene".into());}
    // Each face retains its stable original node/primitive/face address.
    // Different node instances have disjoint topology even if they share
    // the same original local mesh accessor. No cross-object welding.
    b.reserve(u64::try_from(count)?.checked_mul(208).and_then(|n|n.checked_add(4096))
        .ok_or("E_LIMIT: bounded independently reopened complete world triangle universe")?)?;
    let mut geometry=Vec::new();let mut labels=Vec::new();let mut domains=Vec::new();let mut indices=Vec::new();
    geometry.try_reserve_exact(count)?;labels.try_reserve_exact(count)?;
    domains.try_reserve_exact(count)?;indices.try_reserve_exact(count)?;
    for instance in &asset.instances{
        for (face,indexed) in instance.geometry.triangles.iter().enumerate(){
            b.charge(128,c)?;
            let label=[instance.node,instance.primitive,face];
            let points=indexed.map(|index|position(instance.world,instance.geometry.positions[index as usize]).map(f64::from));
            let vertex=geometry.len().checked_mul(3).ok_or("E_LIMIT: exact original scene corner identities")?;
            if vertex.checked_add(2).is_none(){return Err("E_LIMIT: actual independent triangle corner address".into());}
            geometry.push(points);labels.push(label);indices.push([vertex,vertex+1,vertex+2]);
            let domain=if targets.contains(&instance.node){instance.node.checked_add(1).ok_or("E_LIMIT: original edited node id")?}else{0};
            domains.push(domain);
        }
    }
    check(c)?;
    let tree=Bvh::build(count,8,|i|Ok(geometry[i]),b,c)?;
    let outcome=tree.cross_surface_intersections(&indices,&domains,pairs,pairs,b,c);
    b.release(tree.resident_bytes());drop(tree);
    let (tested,witnesses)=outcome?;
    if witnesses.len()>=pairs{return Err("E_LIMIT: complete active cross-component world guard found too many exact intersections".into());}
    b.reserve(u64::try_from(witnesses.len())?.checked_mul(160).ok_or("E_LIMIT: exact world guard witnesses")?)?;
    let mut actual=BTreeSet::new();
    for [a,z] in witnesses{b.charge(96,c)?;let mut pair=[labels[a],labels[z]];pair.sort();actual.insert(pair);}
    Ok(WorldBoundaryWitness{tested,pairs:actual,triangles:count,edited_components:visited.len()})
}
