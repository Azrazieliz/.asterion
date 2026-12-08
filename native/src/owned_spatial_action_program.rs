//! Independently observe authored graph-ordered spatial actions. A
//! program can repeat actions or observe different contacts concurrently;
//! they are verified on the same actual native mechanical trajectory.
use super::{anchor,boundary,bytes,clock_projection,controls,distance_json,nonlinear,norm2,observe_transformed_segment,prove,relative,
    shape,threshold,Gate,Budget,Range,Result,Value,ZERO};
use serde_json::json;
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};
struct Plan<'a>{actions:&'a[Value],precedence:&'a[Value]}
fn plan(value:&Value,maximum:usize)->Result<Plan<'_>>{
    if !shape(value,&["schema","id","actions","precedence"])||value["schema"]!="asterion.spatial-anchor-action-program/1"
        ||value["id"].as_str().is_none_or(str::is_empty){
        return Err("E_TYPE: actual typed spatial action program and precedence relations".into());
    }
    let actions=value["actions"].as_array().filter(|v|!v.is_empty()&&v.len()<=maximum)
        .ok_or("E_SCOPE: actual finite authored spatial action catalog")?;
    let count=actions.len().checked_mul(actions.len()).ok_or("E_LIMIT: actual spatial action precedence extent")?;
    let precedence=value["precedence"].as_array().filter(|v|v.len()<=count).ok_or("E_SCOPE: actual authored spatial action precedence")?;
    Ok(Plan{actions,precedence})
}
fn window(action:&Value,times:&[Value],b:&mut Budget,c:&AtomicBool)->Result<(usize,usize)>{
    if !(shape(action,&["id","kind","actor","target","window","distance"])||
        shape(action,&["id","kind","actor","target","window","distance","solverConstraint"]))||action["id"].as_str().is_none_or(str::is_empty)
        ||!shape(&action["window"],&["start","end"])||!shape(&action["distance"],&["nearMetres","farMetres"]){
        return Err("E_TYPE: actual typed spatial action, bound material anchors and exact window".into());
    }
    if let Some(solver)=action.get("solverConstraint").filter(|v|!v.is_null()){
        let kind=action["kind"].as_str().ok_or("E_TYPE: actual action kind")?;
        let moving=matches!(kind,"approach"|"separate");
        let fields=if moving{shape(solver,&["schema","marginMetres","residualScale","looseMetres"])}
            else{shape(solver,&["schema","marginMetres","residualScale"])};
        let margin=super::real(&solver["marginMetres"])?;
        let near=super::real(&action["distance"]["nearMetres"])?;
        let far=super::real(&action["distance"]["farMetres"])?;
        let upper=matches!(kind,"hold"|"approach");
        let separation=if upper{near-margin}else{far+margin};
        if !fields||solver["schema"]!="asterion.spatial-distance-solver-authority/1"||
            !matches!(kind,"hold"|"clear"|"approach"|"separate")||margin<=0.||super::real(&solver["residualScale"])?<=0.||
            near<=0.||far<=near||!separation.is_finite()||
            (upper&&(separation<=0.||separation>=near))||(!upper&&separation<=far){
            return Err("E_TYPE: actual authorized spatial distance solver envelope".into());
        }
        if moving{
            let loose=super::real(&solver["looseMetres"])?;
            if (upper&&loose<=far)||(!upper&&(loose<=0.||loose>=near)){
                return Err("E_TYPE: actual relaxed starting envelope for spatial motion".into());
            }
        }
    }
    let start=boundary(times,&action["window"]["start"],b,c)?;
    let end=boundary(times,&action["window"]["end"],b,c)?;
    if start>=end{return Err("E_CLOCK: actual spatial action interval is empty or reversed".into());}
    Ok((start,end))
}
pub(super) fn extent(value:&Value,times:&[Value],maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<(usize,usize)>{
    let plan=plan(value,maximum)?;let mut start=times.len();let mut end=0;
    for action in plan.actions{
        let (a,z)=window(action,times,b,c)?;start=start.min(a);end=end.max(z);
    }
    Ok((start,end))
}
pub(super) fn observe(value:&Value,geometry:&Value,times:&[Value],states:&[Value],cubic:bool,depth:u32,min:f64,maximum:usize,
    program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let baseline=b.live_bytes;
    let result=(||->Result<_>{
        let Plan{actions,precedence}=plan(value,maximum)?;
        b.reserve(bytes(actions.len(),8192)?.checked_add(bytes(precedence.len(),512)?).ok_or("E_LIMIT: actual spatial action observation")?)?;
        let mut schedules=BTreeMap::new();let mut ordered=Vec::new();ordered.try_reserve_exact(actions.len())?;
        for action in actions{
            b.charge(16,c)?;
            let id=action["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_SCOPE: unique actual spatial action identity")?;
            let timing=window(action,times,b,c)?;
            if schedules.insert(id,timing).is_some(){return Err("E_SCOPE: repeated spatial action identity".into());}
            ordered.push(timing);
        }
        let mut certified_links=Vec::new();let mut used=BTreeSet::new();let mut complete=true;
        for link in precedence{
            b.charge(48,c)?;
            if !shape(link,&["before","after"]){return Err("E_SCOPE: actual spatial precedence edge".into());}
            let a=link["before"].as_str().ok_or("E_SCOPE: retained predecessor action")?;
            let z=link["after"].as_str().ok_or("E_SCOPE: retained successor action")?;
            let before=schedules.get(a).ok_or("E_BINDING: unknown predecessor action")?;
            let after=schedules.get(z).ok_or("E_BINDING: unknown successor action")?;
            if !used.insert((a,z)){return Err("E_SCOPE: repeated retained action precedence edge".into());}
            let passed=before.1<=after.0;
            complete&=passed;
            certified_links.push(json!({"before":a,"after":z,"ordered":passed,
                "predecessorEnd":&times[before.1],"successorStart":&times[after.0]}));
        }
        let mut observed=Vec::new();
        for (request,(start,end)) in actions.iter().zip(ordered){
            let live=b.live_bytes;
            let kind=request["kind"].as_str().ok_or("E_TYPE: actual spatial action kind")?;
            let gate=match kind{"approach"=>Gate::Closing,"separate"=>Gate::Opening,"hold"=>Gate::Hold,"clear"=>Gate::Clear,
                _=>return Err("E_TYPE: unsupported spatial action relation".into())};
            if request["actor"]["component"]==request["target"]["component"]&&request["actor"]["triangle"]==request["target"]["triangle"]{
                return Err("E_SCOPE: actual spatial action needs separate bound material faces".into());
            }
            let a=anchor(&request["actor"],geometry,program,b,c)?;
            let z=anchor(&request["target"],geometry,program,b,c)?;
            let band=threshold(&request["distance"]["nearMetres"],&request["distance"]["farMetres"],depth,min,maximum)?;
            let mut first=ZERO;let mut last=ZERO;let mut covered=true;let mut visited=0usize;
            for step in start..end{
                b.charge(512,c)?;
                let (time,dt)=clock_projection(&times[step],&times[step+1])?;
                let (initial,final_,proof,count)=if nonlinear(&a)||nonlinear(&z){
                    observe_transformed_segment(&a,&z,&states[step],&states[step+1],time,dt,cubic,gate,&band,program,b,c)?
                }else{
                    let curve=relative(controls(&a,&states[step],&states[step+1],dt,cubic)?,
                        controls(&z,&states[step],&states[step+1],dt,cubic)?);
                    let (proof,count)=prove(&curve,gate,&band,b,c)?;
                    (norm2(curve[0]),norm2(curve[3]),proof,count)
                };
                if step==start{first=initial;}last=final_;
                covered&=proof;visited=visited.checked_add(count).ok_or("E_LIMIT: actual spatial action subdivisions")?;
            }
            let endpoints=first.defined&&last.defined&&match gate{
                Gate::Closing=>first.low>band.far.high&&last.high<band.near.low,
                Gate::Opening=>first.high<band.near.low&&last.low>band.far.high,
                Gate::Hold=>first.high<band.near.low&&last.high<band.near.low,
                Gate::Clear=>first.low>band.far.high&&last.low>band.far.high,
            };
            complete&=endpoints&&covered;
            let proof=json!({"id":request["id"],"kind":kind,"state":if endpoints&&covered{"proved"}else{"unresolved"},
                "clock":{"start":&times[start],"end":&times[end],"units":"s"},"solverIntervals":end-start,
                "visitedSubcells":visited,"endpointsProved":endpoints,"fullIntervalPredicateProved":covered,
                "startDistanceSquaredMetres":distance_json(first),"endDistanceSquaredMetres":distance_json(last)});
            b.live_bytes=live;
            let retained=super::super::held(&proof,b,c)?;b.reserve(retained.checked_add(128).ok_or("E_LIMIT: actual action proof row")?)?;
            observed.push(proof);
        }
        Ok(json!({"id":value["id"],"complete":complete,"observed":observed,"observedPrecedence":certified_links,
            "model":"variable-native-spatial-action-graph","contactLoadOrGraspProved":false}))
    })();
    b.live_bytes=baseline;
    if let Ok(value)=&result{let retained=super::super::held(value,b,c)?;b.reserve(retained)?;}
    result
}
