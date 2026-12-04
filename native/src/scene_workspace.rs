//! Document-authored native workspace. Layout, named operations and all bindings
//! are data. A host installs this runtime once; it is not specialized per document.
use super::*;
use crate::{canonical,executor::Environment,persistence::ident};
use std::{collections::BTreeSet,sync::atomic::Ordering};

const BASE:Rgb=[16,22,30];
const PANEL:Rgb=[25,33,43];
const EDGE:Rgb=[50,62,76];
const TEXT:Rgb=[230,234,240];
const QUIET:Rgb=[151,163,181];
const ACCENT:Rgb=[117,208,190];
const GAP:f32=10.;
fn check(c:&AtomicBool)->Result<()>{
    if c.load(Ordering::Relaxed){Err("E_CANCELLED".into())}else{Ok(())}
}
fn label<'a>(v:&'a Value,k:&str)->Result<&'a str>{
    string(v,k).and_then(|s|if s.trim().is_empty()||s.len()>300{Err("E_LIMIT: workspace label".into())}else{Ok(s)})
}
fn addr<'a>(v:&'a Value,k:&str)->Result<&'a str>{
    let s=string(v,k)?;
    if !s.split_once('/').is_some_and(|(a,b)|ident(a)&&ident(b)){return Err("E_SCOPE: workspace address".into());}
    Ok(s)
}
fn binding(v:&Value)->Result<()>{
    addr(v,"source")?;
    if let Some(path)=v.get("path"){
        if !path.as_str().is_some_and(|p|p.len()<=1024&&(p=="/value"||p.starts_with("/value/"))){return Err("E_SCOPE: workspace value path".into());}
    }
    Ok(())
}
fn arguments(v:&Value)->Result<()>{
    if v.get("inputs").is_some_and(|v|!v.is_object()){return Err("E_TYPE: workspace inputs".into());}
    if let Some(b)=v.get("bindings"){
        for (k,v) in b.as_object().filter(|x|x.len()<=64).ok_or("E_LIMIT: workspace bindings")?{
            if !ident(k){return Err("E_TYPE: parameter".into());}binding(v)?;
        }
    }
    if v.get("clock").is_some_and(|x|!x.as_str().is_some_and(ident)){return Err("E_TYPE: clock parameter".into());}
    Ok(())
}
fn validate_node(n:&Value,ids:&mut BTreeSet<String>,count:&mut usize,depth:usize)->Result<()>{
    *count+=1;
    if *count>256||depth>12{return Err("E_LIMIT: workspace tree".into());}
    let id=string(n,"id")?;
    if !ident(id)||!ids.insert(id.to_owned()){return Err("E_TYPE: duplicate workspace node".into());}
    if n.get("weight").is_some_and(|v|!v.as_u64().is_some_and(|a|(1..=16).contains(&a)))||
        n.get("minHeight").is_some_and(|v|!v.as_u64().is_some_and(|a|(42..=1000).contains(&a))){
        return Err("E_RANGE: workspace geometry".into());
    }
    let kind=string(n,"type")?;
    // The validator, renderer and action resolver must traverse exactly the
    // same authored tree. A leaf must never smuggle in unvalidated controls.
    if !matches!(kind,"row"|"column")&&n.get("children").is_some(){
        return Err("E_TYPE: workspace leaf cannot contain children".into());
    }
    match kind{
        "row"|"column"=>{
            for child in n["children"].as_array().filter(|a|(1..=12).contains(&a.len())).ok_or("E_LIMIT: workspace children")?{
                validate_node(child,ids,count,depth+1)?;
            }
        }
        "text"=>{label(n,"title")?;if !n["text"].as_str().is_some_and(|v|v.len()<=16384){return Err("E_LIMIT: workspace text".into());}}
        "binding"=>{
            label(n,"title")?;binding(n)?;
            if let Some(r)=n.get("range"){
                let lo=r["min"].as_i64().ok_or("E_TYPE: range")?;
                let hi=r["max"].as_i64().ok_or("E_TYPE: range")?;
                let step=r.get("step").map_or(Some(1),Value::as_i64).ok_or("E_TYPE: step")?;
                if lo>hi||step<1||lo.unsigned_abs()>9_007_199_254_740_991||hi.unsigned_abs()>9_007_199_254_740_991{return Err("E_RANGE: workspace binding".into());}
            }
        }
        "tool"=>{label(n,"title")?;addr(n,"source")?;arguments(n)?;if let Some(out)=n.get("output"){binding(out)?;}}
        "viewport"=>{
            label(n,"title")?;
            if !matches!(n["projection"].as_str(),Some("mesh"|"series"|"text"|"records")){return Err("E_CAPABILITY: workspace projection".into());}
            if n["live"]==true{addr(n,"source")?;arguments(n)?;}
            else if n.get("source").is_some(){binding(n)?;}
            else if !n["from"].as_str().is_some_and(ident){return Err("E_TYPE: workspace result source".into());}
        }
        "relations"=>{label(n,"title")?;addr(n,"source")?;}
        "timeline"=>{
            label(n,"title")?;let end=n["duration"].as_u64().filter(|v|(1..=1_000_000).contains(v)).ok_or("E_LIMIT: timeline")?;
            for stage in n["stages"].as_array().filter(|a|(1..=12).contains(&a.len())).ok_or("E_LIMIT: timeline stages")?{
                label(stage,"title")?;
                if !stage["tick"].as_u64().is_some_and(|t|t<=end){return Err("E_RANGE: timeline stage".into());}
            }
        }
        _=>return Err("E_CAPABILITY: workspace node".into()),
    }
    Ok(())
}
pub(crate) fn validate(v:&Value)->Result<()>{
    if v["version"]!=1{return Err("E_COMPATIBILITY: workspace version".into());}
    label(v,"title")?;
    if v.get("navigation").is_some_and(|v|!matches!(v.as_str(),Some("tabs"|"sidebar"))){return Err("E_CAPABILITY: workspace navigation".into());}
    let mut ids=BTreeSet::new();let mut count=0;
    for s in v["sections"].as_array().filter(|a|(1..=12).contains(&a.len())).ok_or("E_LIMIT: workspace sections")?{
        let id=string(s,"id")?;
        if !ident(id)||!ids.insert(id.to_owned()){return Err("E_TYPE: workspace section identity".into());}
        label(s,"title")?;validate_node(&s["layout"],&mut ids,&mut count,0)?;
    }
    Ok(())
}
// Validate supported authored profiles without imposing presentation semantics on storage.
pub(crate) fn validate_authored(o:&Value)->Result<()> {
    if o["type"]=="core:representation"&&o["value"]["kind"]=="workspace"&&o["value"]["version"]==1 {
        validate(&o["value"])?;
    }
    Ok(())
}
pub(crate) fn current(s:&Session)->Result<Option<Value>>{
    if s.selected.is_empty(){return Ok(None);}
    let o=s.package.object(&s.revision,&s.selected)?;
    if o["type"]=="core:representation"&&o["value"]["kind"]=="workspace"{validate(&o["value"])?;Ok(Some(o["value"].clone()))}else{Ok(None)}
}
fn sections(v:&Value)->Result<&Vec<Value>>{v["sections"].as_array().ok_or_else(||"E_TYPE: sections".into())}
fn active<'a>(s:&Session,v:&'a Value)->Result<&'a Value>{sections(v)?.get(s.workspace_section).ok_or_else(||"E_SCOPE: section".into())}
fn nodes<'a>(n:&'a Value,all:&mut Vec<&'a Value>){
    all.push(n);
    if matches!(n["type"].as_str(),Some("row"|"column")){
        if let Some(children)=n["children"].as_array(){for c in children{nodes(c,all);}}
    }
}
fn node<'a>(s:&Session,v:&'a Value,id:&str)->Result<&'a Value>{
    let mut all=vec![];nodes(&active(s,v)?["layout"],&mut all);
    all.into_iter().find(|n|n["id"]==id).ok_or_else(||"E_SCOPE: inactive workspace control".into())
}
fn read(env:&Environment,n:&Value)->Result<(Value,Value)>{
    let o=env.resolve(env.root_id(),addr(n,"source")?)?;
    let path=n["path"].as_str().unwrap_or("/value");
    let val=o.pointer(path).ok_or("E_DEFINITION: workspace value")?.clone();
    Ok((o,val))
}
fn text(v:&Value)->Result<String>{match v{Value::String(s)=>Ok(s.clone()),Value::Number(_)|Value::Bool(_)=>Ok(v.to_string()),_=>Err("E_TYPE: scalar".into())}}
fn writable(s:&Session)->bool{s.writable&&s.root==s.revision&&s.branch=="main"}
fn edit_info(s:&Session,n:&Value)->Result<Value>{
    s.require_root_write()?;
    if !writable(s)||n["editable"]!=true||n["type"]!="binding"{return Err("E_AUTHORITY: workspace edit".into());}
    let (owner,id)=addr(n,"source")?.split_once('/').ok_or("E_SCOPE")?;
    let (o,v)=read(&s.env()?,n)?;
    if owner!=s.manifest["id"]||o["authority"]!="editable"||o["type"]=="core:operator"{return Err("E_AUTHORITY: independent or protected object".into());}
    text(&v)?;
    Ok(json!({"workspace":true,"node":n["id"],"target":id,"path":n["path"].as_str().unwrap_or("/value"),"value":v,"label":n["title"],"revision":s.revision}))
}
fn validate_value(n:&Value,old:&Value,next:&Value)->Result<()>{
    if std::mem::discriminant(old)!=std::mem::discriminant(next){return Err("E_TYPE: binding value kind".into());}
    if let Some(r)=n.get("range"){
        let val=next.as_i64().ok_or("E_TYPE: integer value")?;
        if val<r["min"].as_i64().ok_or("E_TYPE")?||val>r["max"].as_i64().ok_or("E_TYPE")?{return Err("E_RANGE: workspace value".into());}
    }
    if next.as_str().is_some_and(|s|s.len()>16384){return Err("E_LIMIT: text value".into());}
    Ok(())
}
fn restore(s:&mut Session,id:&str,section:usize,scroll:u32,tick:u32)->Result<()>{
    s.select(id)?;s.workspace_section=section;s.workspace_scroll=scroll;s.tick=tick;Ok(())
}
fn modify(s:&mut Session,mut plan:Value,c:&AtomicBool)->Result<Value>{
    let (id,section,scroll,tick,active,playing)=(s.selected.clone(),s.workspace_section,s.workspace_scroll,s.tick,s.active,s.playing);
    plan["expected"]=json!(s.revision);
    let r=crate::semantic::modify(s,&plan,c)?;
    if r["committed"]==true{restore(s,&id,section,scroll,tick)?;s.active=active;s.playing=playing;}
    Ok(r)
}
fn set_value(s:&mut Session,n:&Value,next:Value,q:&Value,c:&AtomicBool)->Result<Value>{
    let info=edit_info(s,n)?;
    validate_value(n,&info["value"],&next)?;
    if info["value"]==next{return Ok(json!({"committed":false,"unchanged":true,"revision":s.revision}));}
    let mut plan=json!({"method":if q["method"]=="contextPreview"||q["previewOnly"]==true{"semanticPreview"}else{"semanticModify"},
        "changes":[{"target":info["target"],"path":info["path"],"before":info["value"],"value":next}],
        "postconditions":n.get("postconditions").cloned().unwrap_or(json!([]))});
    if let Some(p)=q.get("preview"){plan["preview"]=p.clone();}
    modify(s,plan,c)
}
fn inputs(s:&Session,n:&Value)->Result<Value>{
    let mut args=n.get("inputs").cloned().unwrap_or(json!({}));let env=s.env()?;
    if let Some(b)=n["bindings"].as_object(){for(k,v)in b{args[k]=read(&env,v)?.1;}}
    if let Some(k)=n["clock"].as_str(){args[k]=json!(s.tick);}
    Ok(args)
}
fn run(s:&mut Session,n:&Value,c:&AtomicBool)->Result<Value>{
    if n["type"]!="tool"{return Err("E_TYPE: workspace tool".into());}
    let (owner,id)=addr(n,"source")?.split_once('/').ok_or("E_SCOPE")?;
    if owner!=s.manifest["id"]{return Err("E_SCOPE: tool must be locally declared".into());}
    let out=if let Some(b)=n.get("output"){
        s.require_root_write()?;
        let (p,k)=addr(b,"source")?.split_once('/').ok_or("E_SCOPE")?;
        let (o,value)=read(&s.env()?,b)?;
        if p!=s.manifest["id"]||o["authority"]!="editable"||o["type"]!="core:data"{return Err("E_AUTHORITY: tool destination".into());}
        Some((k.to_owned(),b["path"].as_str().unwrap_or("/value").to_owned(),value))
    }else{None};
    let args=inputs(s,n)?;
    let receipt=crate::compute::request(s,&json!({"method":"invokeTool","id":id,"inputs":args}),c)?;
    let result=receipt["computation"]["result"].clone();
    if canonical(&result)?.len()>2<<20{return Err("E_LIMIT: workspace result".into());}
    let mut revision=json!(s.revision);
    if let Some((id,path,before))=out{
        if before!=result{
            if std::mem::discriminant(&before)!=std::mem::discriminant(&result){return Err("E_TYPE: tool output kind".into());}
            let r=modify(s,json!({"method":"semanticModify","changes":[{"target":id,"path":path,"before":before,"value":result}],
                "postconditions":n.get("postconditions").cloned().unwrap_or(json!([]))}),c)?;
            revision=r["revision"].clone();
        }
    }
    s.workspace_results.insert(string(n,"id")?.to_owned(),result.clone());
    Ok(json!({"result":result,"revision":revision,"execution":receipt}))
}
pub(crate) fn request(s:&mut Session,q:&Value,c:&AtomicBool)->Result<Value>{
    check(c)?;
    let v=current(s)?.ok_or("E_SCOPE: no workspace")?;
    let method=string(q,"method")?;
    if method=="workspaceDescribe"{return Ok(json!({"workspace":v,"section":s.workspace_section,"scroll":s.workspace_scroll,"results":s.workspace_results,"revision":s.revision}));}
    if !s.reading||q["expected"]!=s.revision{return Err("E_CONFLICT: stale workspace".into());}
    match method{
        "workspaceSection"=>{
            let at=q["section"].as_u64().filter(|i|*i<sections(&v).map_or(0,|s|s.len())as u64).ok_or("E_SCOPE: section")?;
            s.workspace_section=at as usize;s.workspace_scroll=0;s.context=Value::Null;s.playing=false;
            Ok(json!({"section":at}))
        }
        "workspaceScroll"|"workspacePan"=>{
            s.workspace_scroll=q["offset"].as_u64().filter(|n|*n<=65536).ok_or("E_RANGE: scroll")? as u32;
            Ok(json!({"scroll":s.workspace_scroll}))
        }
        "workspaceOrbit"=>{
            let n=node(s,&v,string(q,"node")?)?;
            if n["type"]!="viewport"||n["projection"]!="mesh"{return Err("E_SCOPE: orbit".into());}
            let direction=q["direction"].as_i64().filter(|d|*d==1||*d== -1).ok_or("E_TYPE: orbit direction")?;
            s.yaw=(s.yaw+direction as f32*0.25).rem_euclid(std::f32::consts::TAU);
            Ok(json!({"rotated":true}))
        }
        "workspaceSeek"=>{
            let n=node(s,&v,string(q,"node")?)?;
            if n["type"]!="timeline"{return Err("E_SCOPE: timeline".into());}
            s.tick=q["tick"].as_u64().filter(|t|*t<=n["duration"].as_u64().unwrap_or(0)).ok_or("E_RANGE: tick")? as u32;
            Ok(json!({"tick":s.tick}))
        }
        "workspaceActivate"=>{
            let n=node(s,&v,string(q,"node")?)?;
            if n["type"]!="viewport"||n["live"]!=true{return Err("E_SCOPE: live viewport".into());}
            // Check execution once before activating. Live rendering never gains a Wasm grant.
            s.env()?.run_with(addr(n,"source")?,&inputs(s,n)?,0,false,c)?;
            s.active=true;Ok(json!({"active":true}))
        }
        "workspaceSelect"=>{
            let n=node(s,&v,string(q,"node")?)?;
            let context=edit_info(s,n)?;s.context=context.clone();
            Ok(json!({"context":context}))
        }
        "workspaceAdjust"=>{
            let n=node(s,&v,string(q,"node")?)?;
            let info=edit_info(s,n)?;
            let r=&n["range"];
            let d=q["direction"].as_i64().filter(|d|*d==1||*d== -1).ok_or("E_TYPE: step")?;
            let step=r.get("step").map_or(Some(1),Value::as_i64).ok_or("E_TYPE: step")?;
            let lo=r["min"].as_i64().ok_or("E_TYPE: min")?;let hi=r["max"].as_i64().ok_or("E_TYPE: max")?;
            let next=info["value"].as_i64().ok_or("E_TYPE: integer")?.saturating_add(d.saturating_mul(step)).clamp(lo,hi);
            set_value(s,n,json!(next),q,c)
        }
        "contextPreview"|"contextModify"=>{
            if s.context["revision"]!=s.revision{return Err("E_CONFLICT: selection".into());}
            let n=node(s,&v,string(&s.context,"node")?)?;
            set_value(s,n,q.get("value").ok_or("E_TYPE: value")?.clone(),q,c)
        }
        "workspaceRun"=>{let n=node(s,&v,string(q,"node")?)?;run(s,n,c)}
        "workspaceCommandPrompt"=>{
            s.require_root_write()?;
            Ok(json!({"commandPrompt":{"revision":s.revision,"hint":"Set a labelled value to a new value, or increase/decrease it by a number. Labels resolve across this workspace."}}))
        }
        "workspaceCommand"|"contextCommand"=>{
            s.require_root_write()?;
            let request=string(q,"text")?.trim();
            let (verb,rest)=request.split_once(' ').ok_or("E_SEMANTIC: use set, increase or decrease")?;
            let (label,value)=rest.rsplit_once(match verb{"set"=>" to ","increase"|"decrease"=>" by ",_=>return Err("E_SEMANTIC: unsupported request".into())}).ok_or("E_SEMANTIC: label and value required")?;
            let mut matching=vec![];
            for section in sections(&v)?{
                let mut all=vec![];nodes(&section["layout"],&mut all);
                for n in all{if n["type"]=="binding"&&n["title"].as_str().is_some_and(|x|x.eq_ignore_ascii_case(label.trim())){matching.push(n);}}
            }
            if matching.len()!=1{return Err("E_AMBIGUOUS: workspace label".into());}
            let n=matching[0];let info=edit_info(s,n)?;
            let next=if verb=="set"{match &info["value"]{Value::String(_)=>json!(value),Value::Bool(_)=>json!(value.parse::<bool>()?),Value::Number(_)=>json!(value.parse::<i64>()?),_=>return Err("E_TYPE: scalar".into())}}
                else{let d=value.parse::<i64>()?;if d<0{return Err("E_RANGE: magnitude".into());}
                    let old=info["value"].as_i64().ok_or("E_TYPE: integer")?;
                    json!(if verb=="increase"{old.checked_add(d)}else{old.checked_sub(d)}.ok_or("E_LIMIT")?)};
            set_value(s,n,next,q,c)
        }
        "workspaceUndo"|"workspaceRedo"=>{
            let (id,section,scroll,tick)=(s.selected.clone(),s.workspace_section,s.workspace_scroll,s.tick);
            let r=presentation::request(s,&json!({"method":if method=="workspaceUndo"{"readerUndo"}else{"readerRedo"},"expected":s.revision}),c)?;
            restore(s,&id,section,scroll,tick)?;Ok(r)
        }
        _=>Err("E_CAPABILITY: workspace request".into())
    }
}
fn horizontal(n:&Value,w:f32)->bool{n["type"]=="row"&&w>=n["breakpoint"].as_u64().unwrap_or(620).clamp(260,1800)as f32}
fn weight(n:&Value)->f32{n["weight"].as_u64().unwrap_or(1)as f32}
fn stretch(n:&Value)->f32{
    if let Some(v)=n["weight"].as_u64(){return v as f32;}
    if matches!(n["type"].as_str(),Some("viewport"|"row"|"column"|"relations"|"text")){1.}else{0.}
}
fn preferred(n:&Value,w:f32)->f32{
    if let Some(children)=n["children"].as_array(){
        if horizontal(n,w){
            let span=(w-GAP*(children.len()-1)as f32).max(1.);let total=children.iter().map(weight).sum::<f32>();
            children.iter().map(|n|preferred(n,span*weight(n)/total)).fold(0.,f32::max)
        }else{children.iter().map(|n|preferred(n,w)).sum::<f32>()+GAP*(children.len()-1)as f32}
    }else{
        n["minHeight"].as_u64().unwrap_or(match n["type"].as_str(){
            Some("viewport")=>if w<500.{280}else{400},Some("binding")=>88,Some("tool")=>92,Some("timeline")=>116,Some("relations")=>220,_=>112})as f32
    }
}
fn fitted(f:&mut Frame,r:[f32;4],title:&str,nominal:f32,min:f32,color:Rgb,center:bool){
    use typography::Face;
    if r[2]<5.||r[3]<5.{return;}
    let measured=typography::measured(title,nominal,Face::Sans).max(1.);
    let size=(nominal*(r[2]/measured).min(1.)).max(min).min(r[3]);
    let mut visible=title.to_owned();
    if typography::measured(title,size,Face::Sans)>r[2]{
        visible.clear();
        for ch in title.chars(){
            let candidate=format!("{visible}{ch}...");
            if typography::measured(&candidate,size,Face::Sans)>r[2]{break;}
            visible.push(ch);
        }
        visible.push_str("...");
    }
    let width=typography::measured(&visible,size,Face::Sans);
    let x=if center{r[0]+(r[2]-width).max(0.)/2.}else{r[0]};
    typography::draw(f,x,r[1]+(r[3]+size*0.70)/2.,size,&visible,color,(r[0]+r[2]-x).max(0.),Face::Sans);
}
fn button(f:&mut Frame,r:[f32;4],title:&str,action:Value,selected:bool){
    if r[2]<12.||r[3]<12.{return;}
    f.rect(r,if selected{[45,77,79]}else{[34,45,57]});
    // Draw the arithmetic symbols directly: font subsets need not contain them.
    let color=if selected{ACCENT}else{TEXT};
    if matches!(title,"-"|"+"){
        let x=r[0]+r[2]/2.;let y=r[1]+r[3]/2.;
        f.rect([x-5.,y-0.7,10.,1.4],color);
        if title=="+"{f.rect([x-0.7,y-5.,1.4,10.],color);}
    }else{
        fitted(f,[r[0]+6.,r[1]+2.,(r[2]-12.).max(1.),r[3]-4.],title,13.,10.,color,true);
    }
    f.semantic(r,"button",title,Some(action.clone()));f.hits.push(Hit{rect:r,action});
}
fn action(s:&Session,n:&Value,method:&str)->Value{json!({"method":method,"node":n["id"],"expected":s.revision})}
fn words(f:&mut Frame,x:f32,y:f32,w:f32,h:f32,t:&str,color:Rgb){
    use typography::Face;
    for(i,line)in typography::lines(t,14.,w,Face::Sans).into_iter().take((h/20.).max(0.)as usize).enumerate(){
        typography::draw(f,x,y+14.+i as f32*20.,14.,&line,color,w,Face::Sans);
    }
}
fn projection(s:&Session,f:&mut Frame,n:&Value,r:[f32;4],c:&AtomicBool)->Result<()>{
    let data=if n["live"]==true{
        if !s.active{
            button(f,[r[0]+8.,r[1]+8.,(r[2]-16.).min(220.),36.],"Activate live view",action(s,n,"workspaceActivate"),false);
            return Ok(());
        }
        s.env()?.run_with(addr(n,"source")?,&inputs(s,n)?,0,false,c)?["result"].clone()
    }else if n.get("source").is_some(){read(&s.env()?,n)?.1}
    else if let Some(v)=s.workspace_results.get(string(n,"from")?){v.clone()}
    else{words(f,r[0]+12.,r[1]+12.,r[2]-24.,r[3]-24.,"Run the associated operation to display its result.",QUIET);return Ok(());};
    let [x,y,w,h]=r;
    if w<24.||h<24.{return Ok(());}
    match string(n,"projection")?{
        "mesh"=>{
            if data["vertices"].as_array().is_some_and(|a|a.is_empty()){words(f,x+12.,y+12.,w-24.,h-24.,"No constructed surface yet.",QUIET);return Ok(());}
            let inner=[x,y,w,(h-42.).max(10.)];f.rect(inner,[40,48,61]);
            display_mesh(f,&data,inner,s.yaw)?;
            for(i,d)in [-1,1].into_iter().enumerate(){let mut a=action(s,n,"workspaceOrbit");a["direction"]=json!(d);
                let bw=((w-24.)/2.).min(108.).max(12.);
                button(f,[x+8.+i as f32*(bw+8.),y+h-35.,bw,30.],if d<0{"Rotate left"}else{"Rotate right"},a,false);}
            f.semantic(inner,"image",string(n,"title")?,None);
        }
        "series"=>{
            let a=data.as_array().filter(|a|(2..=65536).contains(&a.len())).ok_or("E_TYPE: series")?;
            let nums=a.iter().map(|v|v.as_i64().ok_or("E_TYPE: samples")).collect::<std::result::Result<Vec<_>,_>>()?;
            let lo=*nums.iter().min().ok_or("E_TYPE")? as f64;let hi=*nums.iter().max().ok_or("E_TYPE")? as f64;
            let plot=[x+10.,y+18.,(w-20.).max(1.),(h-34.).max(1.)];
            for i in 0..5{f.rect([plot[0],plot[1]+plot[3]*i as f32/4.,plot[2],1.],EDGE);}
            let pts=nums.iter().enumerate().map(|(i,v)|[plot[0]+plot[2]*i as f32/(nums.len()-1)as f32,plot[1]+plot[3]*(1.-((*v as f64-lo)/(hi-lo).max(1.))as f32)]).collect::<Vec<_>>();
            f.path(&pts,ACCENT,false);f.semantic(r,"chart",&format!("{} samples, minimum {lo}, maximum {hi}",nums.len()),None);
        }
        "text"=>{let t=text(&data)?;words(f,x+10.,y+8.,w-20.,h-16.,&t,TEXT);f.semantic(r,"text",&t,None);}
        "records"=>{
            let rows=data.as_array().ok_or("E_TYPE: records")?;
            let cols=n["columns"].as_array().filter(|a|(1..=6).contains(&a.len())).ok_or("E_TYPE: columns")?;
            let cw=w/cols.len()as f32;
            for(j,k)in cols.iter().enumerate(){f.text(x+j as f32*cw+5.,y+17.,12.,k.as_str().ok_or("E_TYPE")?,ACCENT,cw-10.);}
            let limit=((h-48.)/25.).max(0.)as usize;
            for(i,row)in rows.iter().take(limit).enumerate(){
                let yy=y+27.+i as f32*25.;let mut summary=vec![];
                for(j,k)in cols.iter().enumerate(){let k=k.as_str().ok_or("E_TYPE")?;let val=text(&row[k])?;
                    f.text(x+j as f32*cw+5.,yy+17.,13.,&val,TEXT,cw-10.);summary.push(format!("{k}: {val}"));}
                f.rect([x,yy+24.,w,1.],EDGE);f.semantic([x,yy,w,25.],"text",&summary.join(", "),None);
            }
            if limit<rows.len(){f.text(x+5.,y+h-7.,11.,&format!("{} of {} records visible",limit,rows.len()),QUIET,w-10.);}
        }
        _=>return Err("E_CAPABILITY: projection".into()),
    }
    Ok(())
}
fn leaf(s:&Session,f:&mut Frame,n:&Value,c:&AtomicBool)->Result<()>{
    let(w,h)=(f.pixels.width()as f32,f.pixels.height()as f32);
    f.pixels.fill(Color::from_rgba8(PANEL[0],PANEL[1],PANEL[2],255));
    let title=string(n,"title")?;
    if w<32.||h<36.{return Ok(());}
    fitted(f,[12.,6.,w-24.,26.],title,15.,11.,TEXT,false);
    f.semantic([12.,6.,w-24.,26.],"heading",title,None);
    f.rect([12.,34.,w-24.,1.],EDGE);
    match string(n,"type")?{
        "text"=>{let t=string(n,"text")?;words(f,12.,43.,w-24.,h-46.,t,QUIET);f.semantic([12.,40.,w-24.,h-42.],"text",t,None);}
        "binding"=>{
            let val=read(&s.env()?,n)?.1;let t=text(&val)?;
            let edit=edit_info(s,n).is_ok();
            if edit&&n.get("range").is_some()&&w>=150.{
                let width=42.;let mut a=action(s,n,"workspaceAdjust");a["direction"]=json!(-1);
                button(f,[w-102.,42.,width,34.], "-",a,false);
                let mut a=action(s,n,"workspaceAdjust");a["direction"]=json!(1);
                button(f,[w-54.,42.,width,34.], "+",a,false);
                let r=[12.,40.,(w-126.).max(20.),38.];f.text(r[0],r[1]+25.,21.,&t,ACCENT,r[2]);
                let a=action(s,n,"workspaceSelect");f.semantic(r,"button",&format!("Edit {title}: {t}"),Some(a.clone()));f.hits.push(Hit{rect:r,action:a});
            }else if edit{button(f,[12.,42.,w-24.,34.],&format!("{t}  ·  Edit"),action(s,n,"workspaceSelect"),false);}
            else{f.text(12.,66.,20.,&t,ACCENT,w-24.);f.semantic([12.,40.,w-24.,36.],"text",&format!("{title}: {t}"),None);}
        }
        "tool"=>{
            if n.get("output").is_some()&&!writable(s){words(f,12.,43.,w-24.,h-46.,"Edit a copy to save generated results.",QUIET);}
            else{button(f,[12.,42.,w-24.,36.],n["label"].as_str().unwrap_or("Run operation"),action(s,n,"workspaceRun"),true);}
        }
        "viewport"=>projection(s,f,n,[12.,41.,w-24.,(h-51.).max(1.)],c)?,
        "relations"=>{
            let env=s.env()?;let o=env.resolve(env.root_id(),addr(n,"source")?)?;
            for(i,edge)in o["refs"].as_array().ok_or("E_TYPE: relations")?.iter().take(((h-48.)/48.).max(0.)as usize).enumerate(){
                let yy=43.+i as f32*48.;
                let target=env.resolve(env.root_id(),string(edge,"target")?)?;
                let title=target["value"]["title"].as_str().or(target["title"].as_str()).unwrap_or("Related knowledge");
                let relation=edge["label"].as_str().unwrap_or("Related to");
                f.rect([15.,yy,2.,35.],ACCENT);f.text(25.,yy+12.,11.,relation,QUIET,w-37.);
                f.text(25.,yy+30.,14.,title,TEXT,w-37.);
                f.semantic([15.,yy,w-30.,39.],"text",&format!("{relation}: {title}"),None);
            }
        }
        "timeline"=>{
            let duration=n["duration"].as_u64().ok_or("E_TYPE")?;let tick=u64::from(s.tick).min(duration);
            let span=(w-24.).max(1.);
            f.rect([12.,54.,span,3.],EDGE);f.rect([12.,54.,span*tick as f32/duration as f32,3.],ACCENT);
            let stages=n["stages"].as_array().ok_or("E_TYPE")?;let cw=span/stages.len()as f32;
            for(i,stage)in stages.iter().enumerate(){
                let mut a=action(s,n,"workspaceSeek");a["tick"]=stage["tick"].clone();
                button(f,[12.+i as f32*cw,70.,(cw-3.).max(1.),30.],string(stage,"title")?,a,stage["tick"]==tick);
            }
        }
        _=>return Err("E_CAPABILITY: leaf".into()),
    }
    Ok(())
}
fn intersect(r:[f32;4],bounds:[f32;4])->Option<[f32;4]>{
    let x=r[0].max(bounds[0]);let y=r[1].max(bounds[1]);let right=(r[0]+r[2]).min(bounds[0]+bounds[2]);let bottom=(r[1]+r[3]).min(bounds[1]+bounds[3]);
    if right>x&&bottom>y{Some([x,y,right-x,bottom-y])}else{None}
}
fn draw(s:&Session,f:&mut Frame,n:&Value,r:[f32;4],c:&AtomicBool)->Result<()>{
    check(c)?;
    let [x,y,w,h]=r;
    let bounds=[0.,0.,f.pixels.width()as f32,f.pixels.height()as f32];
    if intersect(r,bounds).is_none(){return Ok(());}
    if let Some(children)=n["children"].as_array(){
        if horizontal(n,w){
            let total=children.iter().map(weight).sum::<f32>();let span=(w-GAP*(children.len()-1)as f32).max(1.);let mut xx=x;
            for child in children{let cw=span*weight(child)/total;draw(s,f,child,[xx,y,cw,h],c)?;xx+=cw+GAP;}
        }else{
            let base=children.iter().map(|n|preferred(n,w)).sum::<f32>()+GAP*(children.len()-1)as f32;
            let extra=(h-base).max(0.);let total=children.iter().map(stretch).sum::<f32>();let mut yy=y;
            for child in children{let ch=preferred(child,w)+extra*stretch(child)/total.max(1.);draw(s,f,child,[x,yy,w,ch],c)?;yy+=ch+GAP;}
        }
        return Ok(());
    }
    let tw=w.floor().max(1.)as u32;let th=h.floor().max(1.)as u32;
    if tw.checked_mul(th).is_none_or(|n|n>4_194_304){return Err("E_LIMIT: workspace tile".into());}
    let mut tile=Frame{pixels:Pixmap::new(tw,th).ok_or("E_LIMIT")?,hits:vec![],semantics:vec![],diagnostic:None};
    if let Err(e)=leaf(s,&mut tile,n,c){
        tile.text(12.,60.,13.,"This component is unavailable.",QUIET,w-24.);
        if f.diagnostic.is_none(){f.diagnostic=Some(e.to_string());}
    }
    f.pixels.draw_pixmap(x.round()as i32,y.round()as i32,tile.pixels.as_ref(),&tiny_skia::PixmapPaint::default(),Transform::identity(),None);
    for mut hit in tile.hits{hit.rect[0]+=x;hit.rect[1]+=y;if let Some(r)=intersect(hit.rect,bounds){hit.rect=r;f.hits.push(hit);}}
    for mut node in tile.semantics{node.rect[0]+=x;node.rect[1]+=y;if let Some(r)=intersect(node.rect,bounds){node.rect=r;if f.semantics.len()<1024{f.semantics.push(node);}}}
    Ok(())
}
pub(super) fn render(s:&Session,v:&Value,width:u32,height:u32,c:&AtomicBool)->Result<Frame>{
    let (w,h)=(width as f32,height as f32);
    let mut f=Frame{pixels:Pixmap::new(width,height).ok_or("E_LIMIT")?,hits:vec![],semantics:vec![],diagnostic:None};
    f.pixels.fill(Color::from_rgba8(BASE[0],BASE[1],BASE[2],255));
    fitted(&mut f,[14.,5.,(w-120.).max(100.),34.],string(v,"title")?,21.,12.,TEXT,false);
    f.semantic([14.,6.,(w-120.).max(100.),32.],"heading",string(v,"title")?,None);
    button(&mut f,[w-100.,8.,88.,32.],"Inspect",json!({"method":"presentation","mode":"inspect"}),false);
    let ss=sections(v)?;
    let sidebar=v["navigation"]=="sidebar"&&w>=720.&&h>=ss.len() as f32*38.+75.;
    let nav_w=if sidebar{170.}else{0.};
    let columns=if w<560.{ss.len().min(3)}else{ss.len().min(8)};
    let nav_rows=if sidebar{0}else{ss.len().div_ceil(columns)};
    // Compress navigation vertically only in very short windows. All section
    // targets remain inside the navigation surface.
    let nav_step=if nav_rows>0{38f32.min(((h-112.)/nav_rows as f32).max(16.))}else{38.};
    let top=if sidebar{51.}else{51.+nav_rows as f32*nav_step};
    for(i,sec)in ss.iter().enumerate(){
        let cell=if sidebar{[10.,55.+i as f32*38.,nav_w-18.,33.]}
            else{let cw=(w-24.)/columns as f32;[12.+(i%columns)as f32*cw,47.+(i/columns)as f32*nav_step,cw-5.,(nav_step-4.).max(12.)]};
        button(&mut f,cell,string(sec,"title")?,json!({"method":"workspaceSection","section":i,"expected":s.revision}),i==s.workspace_section);
    }
    let bx=nav_w+12.;let bw=(w-bx-12.).max(1.);let bh=(h-top-56.).max(1.);
    let root=&active(s,v)?["layout"];
    let content=preferred(root,bw).max(bh);let max=(content-bh).ceil().max(0.).min(65536.)as u32;let scroll=s.workspace_scroll.min(max);
    let mut body=Frame{pixels:Pixmap::new(bw.floor()as u32,bh.floor()as u32).ok_or("E_LIMIT")?,hits:vec![],semantics:vec![],diagnostic:None};
    body.pixels.fill(Color::from_rgba8(BASE[0],BASE[1],BASE[2],255));
    body.hits.push(Hit{rect:[0.,0.,bw,bh],action:json!({"method":"workspacePan","expected":s.revision,"offset":scroll,"max":max})});
    draw(s,&mut body,root,[0.,-(scroll as f32),bw,content],c)?;
    f.pixels.draw_pixmap(bx as i32,top as i32,body.pixels.as_ref(),&tiny_skia::PixmapPaint::default(),Transform::identity(),None);
    for mut hit in body.hits{hit.rect[0]+=bx;hit.rect[1]+=top;f.hits.push(hit);}
    for mut n in body.semantics{n.rect[0]+=bx;n.rect[1]+=top;f.semantics.push(n);}
    f.diagnostic=body.diagnostic;
    let y=h-44.;
    if writable(s){
        let undo=s.manifest["parent"].is_string();let redo=!s.reader_redo.is_empty();
        let available=(w-24.-if max>0{76.}else{0.}).max(80.);
        let history=(undo as u32+redo as u32) as f32;
        let small=if available<270.{42.}else{56.};
        let main=(available-history*(small+5.)).min(210.).max(30.);
        button(&mut f,[12.,y,main,34.],"Request modification",json!({"method":"workspaceCommandPrompt","expected":s.revision}),false);
        let mut x=12.+main+5.;
        if undo{button(&mut f,[x,y,small,34.],"Undo",json!({"method":"workspaceUndo","expected":s.revision}),false);x+=small+5.;}
        if redo{button(&mut f,[x,y,small,34.],"Redo",json!({"method":"workspaceRedo","expected":s.revision}),false);}
    }
    if max>0{
        if scroll>0{button(&mut f,[w-82.,y,32.,34.],"↑",json!({"method":"workspaceScroll","expected":s.revision,"offset":scroll.saturating_sub((bh*0.7)as u32)}),false);}
        if scroll<max{button(&mut f,[w-46.,y,34.,34.],"↓",json!({"method":"workspaceScroll","expected":s.revision,"offset":scroll.saturating_add((bh*0.7)as u32).min(max)}),false);}
    }
    Ok(f)
}
