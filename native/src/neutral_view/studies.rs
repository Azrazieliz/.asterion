//! A study displays its actual independently retained examples. The study
//! record is never treated as if it were an audio/image resource itself.
use super::*;

pub(super) fn applicable(card:&Value)->bool{
    matches!(card["medium"].as_str(),Some("study"|"audio-study"|"animation-study"|"mechanism-study"|"evolution"))&&
        ["comparisons","examples","demonstrations"].iter().any(|key|card["native"][*key].as_array().is_some_and(|rows|!rows.is_empty()))
}
fn examples(value:&Value)->Option<&Vec<Value>>{value["demonstrations"].as_array().filter(|rows|!rows.is_empty()).or_else(||value["examples"].as_array())}
fn count(value:&Value)->Result<usize>{
    value["comparisons"].as_array().map_or(0,Vec::len).checked_add(examples(value).map_or(0,Vec::len))
        .filter(|count|*count>0&&*count<=100_000).ok_or_else(||"E_LIMIT: actual native study entries".into())
}
struct Entry<'a>{left:&'a Value,right:Option<&'a Value>,pair:Option<&'a Value>}
fn entry(value:&Value,index:usize)->Result<Entry<'_>>{
    let comparisons=value["comparisons"].as_array();let pairs=comparisons.map_or(0,Vec::len);
    if index<pairs{let pair=&comparisons.ok_or("E_TYPE: study comparisons")?[index];
        let left=pair.get("reference").or_else(||pair.get("before")).ok_or("E_INCOMPLETE: actual comparison reference")?;
        let right=pair.get("generated").or_else(||pair.get("after")).ok_or("E_INCOMPLETE: actual comparison construction")?;
        Ok(Entry{left,right:Some(right),pair:Some(pair)})
    }else{Ok(Entry{left:examples(value).and_then(|rows|rows.get(index-pairs)).ok_or("E_RANGE: native study entry")?,right:None,pair:None})}
}
fn identity<'a>(reference:&'a Value,snapshot:&Value)->Result<&'a str>{
    if reference.get("namespace").is_some_and(|value|value!=&snapshot["namespace"])||reference.get("revision").is_some_and(|value|value!=&snapshot["revision"]){
        return Err("E_SCOPE: study reference needs its own exact granted native view".into());
    }
    reference.as_str().or_else(||reference["object"].as_str()).ok_or_else(||"E_TYPE: actual study object reference".into())
}
fn selected_index(s:&NativeSession,id:&str)->usize{
    if s.view_state["studyOwner"]==id{s.view_state["studyIndex"].as_u64().unwrap_or(0)as usize}else{0}
}
fn audio(card:&Value)->bool{card["medium"]=="audio"||card["native"]["mime"].as_str().is_some_and(|value|value.starts_with("audio/"))}
fn aligned_offset(pair:&Value)->Result<Option<f64>>{
    let Some(value)=pair["alignment"].get("offsetSeconds")else{return Ok(None);};
    let seconds=if let Some(seconds)=value.as_f64(){seconds}else{
        let ratio:crate::operative::contracts::Rational=serde_json::from_value(value.clone())?;ratio.validate()?;ratio.numerator as f64/ratio.denominator as f64};
    if !seconds.is_finite()||seconds.abs()>9_007_199_254_740.{return Err("E_RANGE: native comparison clock alignment".into());}Ok(Some(seconds))
}
fn child(s:&NativeSession,snapshot:&Value,reference:&Value,f:&mut Frame,r:[f32;4],expanded:bool,depth:usize,
    grant:&media::Grant<'_>,held:u64,c:&AtomicBool,caption:&str,pair:Option<(usize,&str,bool,&str)>)->Result<()>{
    let id=identity(reference,snapshot)?;let card=card_for(snapshot,id,grant)?;
    let bytes=value_memory(&[&card])?;let _card=grant.hold(bytes)?;let retained=held.checked_add(bytes).ok_or("E_LIMIT: study child retention")?;
    let ui=Ui{session:s,grant,held:retained,cancel:c};
    let title=reference["label"].as_str().or_else(||card["title"].as_str()).filter(|value|!value.is_empty()).unwrap_or(caption);
    ui.text(f,r[0],r[1]+18.,16.,caption,ACCENT,r[2],Face::Serif)?;
    ui.button(f,[r[0],r[1]+26.,r[2],30.],title,select_action(snapshot,id),false)?;
    let mut top=r[1]+66.;
    if let Some((index,side,aligned,study))=pair.filter(|_|audio(&card)){
        let mut listen=action(snapshot,"mediaCompare");listen["object"]=json!(study);listen["index"]=json!(index);listen["side"]=json!(side);
        listen["matchTime"]=json!(false);
        ui.button(f,[r[0],top,r[2]*0.48,30.],"Listen",listen.clone(),s.view_state["media"]==id&&s.view_state["playing"]==true)?;
        if aligned{listen["matchTime"]=json!(true);ui.button(f,[r[0]+r[2]*0.52,top,r[2]*0.48,30.],"Compare here",listen,false)?;}
        top+=40.;
    }
    if r[1]+r[3]-top>=if audio(&card){120.}else{32.}{draw_content_at(s,snapshot,&card,f,[r[0],top,r[2],r[1]+r[3]-top],expanded,depth+1,grant,retained,c)?;}
    Ok(())
}
pub(super) fn draw(s:&NativeSession,snapshot:&Value,card:&Value,f:&mut Frame,r:[f32;4],expanded:bool,depth:usize,
    grant:&media::Grant<'_>,held:u64,c:&AtomicBool)->Result<()>{
    check(c)?;grant.charge(1)?;
    let id=card["id"].as_str().ok_or("E_TYPE: study identity")?;let value=&card["native"];let total=count(value)?;
    let index=selected_index(s,id);let selected=entry(value,index)?;let ui=Ui{session:s,grant,held,cancel:c};
    if r[2]<220.||r[3]<155.{return ui.button(f,[r[0],r[1],r[2],34.],"Open actual study",select_action(snapshot,id),false);}
    let width=(r[2]-96.)*0.5;
    for(next,title,x)in[(index.checked_sub(1),"Previous",r[0]),(index.checked_add(1).filter(|next|*next<total),"Next",r[0]+r[2]-width)]{
        if let Some(next)=next{let mut q=action(snapshot,"viewStudy");q["object"]=json!(id);q["index"]=json!(next);ui.button(f,[x,r[1],width,30.],title,q,false)?;}
    }
    ui.text(f,r[0]+width+8.,r[1]+20.,13.,&format!("{} / {}",index+1,total),MUTED,80.,Face::Sans)?;
    let mut top=r[1]+42.;
    if let Some(brief)=value["brief"].as_str().or_else(||value["description"].as_str()){
        top+=ui.paragraph(f,[r[0],top,r[2],44.],brief,13.,INK)?.min(44.)+10.;
    }
    let remaining=(r[1]+r[3]-top).max(1.);
    if let Some(right)=selected.right{
        let aligned=selected.pair.map(aligned_offset).transpose()?.flatten().is_some();
        let pair=if r[2]>=680.{[[r[0],top,(r[2]-20.)*0.5,remaining],[r[0]+(r[2]+20.)*0.5,top,(r[2]-20.)*0.5,remaining]]}
            else{[[r[0],top,r[2],(remaining-20.)*0.5],[r[0],top+(remaining+20.)*0.5,r[2],(remaining-20.)*0.5]]};
        child(s,snapshot,selected.left,f,pair[0],expanded,depth,grant,held,c,"Reference",Some((index,"reference",aligned,id)))?;
        child(s,snapshot,right,f,pair[1],expanded,depth,grant,held,c,"Construction",Some((index,"candidate",aligned,id)))?;
    }else{child(s,snapshot,selected.left,f,[r[0],top,r[2],remaining],expanded,depth,grant,held,c,"Actual example",None)?;}
    Ok(())
}
pub(super) fn request(s:&NativeSession,snapshot:&Value,q:&Value,method:&str,grant:&media::Grant<'_>,held:u64,state:&mut Value,c:&AtomicBool)->Result<Value>{
    let id=q["object"].as_str().ok_or("E_TYPE: selected study")?;let card=card_for(snapshot,id,grant)?;
    let bytes=value_memory(&[&card])?;let _card=grant.hold(bytes)?;let held=held.checked_add(bytes).ok_or("E_LIMIT: study request retention")?;
    if !applicable(&card){return Err("E_TYPE: this native object is not an operative study".into());}
    let index=usize::try_from(q["index"].as_u64().ok_or("E_TYPE: actual study entry index")?)?;let total=count(&card["native"])?;
    if index>=total{return Err("E_RANGE: actual native study entry".into());}let selected=entry(&card["native"],index)?;
    let left=identity(selected.left,snapshot)?;
    if method=="viewStudy"{
        // Resolve selected examples before exposing a new view state. Broken
        // references and absent authority never become a blank demonstration.
        object(snapshot,left)?;if let Some(right)=selected.right{object(snapshot,identity(right,snapshot)?)?;}
        state["studyOwner"]=json!(id);state["studyIndex"]=json!(index);state["detailScroll"]=json!(0);
        return Ok(json!({"study":id,"index":index,"count":total,"reference":left,"candidate":selected.right.map(|value|identity(value,snapshot)).transpose()?,"revision":snapshot["revision"]}));
    }
    let right=identity(selected.right.ok_or("E_TYPE: paired audio comparison required")?,snapshot)?;
    let target=match q["side"].as_str(){Some("reference")=>left,Some("candidate")=>right,_=>return Err("E_TYPE: native comparison side".into())};
    let info=media_info(s,snapshot,target,None,grant,held,c)?;let _info=grant.hold(value_memory(&[&info])?)?;
    if info["playable"]!=true||info["medium"]!="audio"{return Err("E_CAPABILITY: actual playable comparison audio required".into());}
    let mut time=0u64;
    if q["matchTime"]==true{
        let offset=aligned_offset(selected.pair.ok_or("E_TYPE: actual comparison pair")?)?.ok_or("E_UNAVAILABLE: no actual correspondence between these audio clocks")?;
        let from=state["media"].as_str().ok_or("E_CONTEXT: play one of the paired sources before matching its position")?;
        if from!=left&&from!=right{return Err("E_CONTEXT: current audio is outside the selected pair".into());}
        let source=media_info(s,snapshot,from,None,grant,held,c)?;let _source=grant.hold(value_memory(&[&source])?)?;
        let duration=source["durationMs"].as_u64().filter(|n|*n>0).ok_or("E_TYPE: actual source duration")?;
        let current=state["timeMs"].as_u64().unwrap_or(0);
        let current=if state["mediaLoop"]==true{current%duration}else{current};
        if current>=duration{return Err("E_RANGE: current comparison position is beyond its source".into());}
        let mapped=current as f64+if from==target{0.}else if target==right{offset*1000.}else{-offset*1000.};
        if !mapped.is_finite()||mapped<0.||mapped>=info["durationMs"].as_u64().ok_or("E_TYPE: actual comparison duration")?as f64{
            return Err("E_RANGE: current source interval has no aligned counterpart".into());
        }time=mapped.floor()as u64;
    }
    let generation=state["mediaGeneration"].as_u64().unwrap_or(0).checked_add(1).ok_or("E_LIMIT: comparison media generation")?;
    check(c)?;state["media"]=json!(target);state["timeMs"]=json!(time);state["tick"]=json!(time/50);
    state["mediaGeneration"]=json!(generation);state["mediaLoop"]=json!(false);state["playing"]=json!(true);
    state["studyOwner"]=json!(id);state["studyIndex"]=json!(index);
    Ok(json!({"study":id,"index":index,"object":target,"timeMs":time,"aligned":q["matchTime"]==true,"revision":snapshot["revision"]}))
}
