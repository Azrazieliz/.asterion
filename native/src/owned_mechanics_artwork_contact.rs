//! Independent planar contact proof for the actual retained QP Hermite path.
//! Use directed Bernstein control hulls, not approximate stationary roots.
use super::{bytes,continuous::bernstein_cell,copy,cycle,interval::Range,real,size,vector,Budget,Result,Value};
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

struct Row<'a>{source:&'a Value,id:&'a str,coefficients:Vec<f64>,right:f64,equal:bool}

fn project(coefficients:&[f64],state:&[f64],offset:f64,b:&mut Budget,c:&AtomicBool)->Result<Range>{
    let mut value=Range::exact(-offset);
    for (&coefficient,&coordinate) in coefficients.iter().zip(state){
        b.charge(16,c)?;
        if coefficient!=0.{value=value.add(Range::exact(coefficient).mul(Range::exact(coordinate)));}
    }
    Ok(value)
}
fn classify(range:Range,tolerance:f64,equal:bool)->(bool,bool){
    if !range.defined{return (false,false);}
    let proved=range.low>=-tolerance&&(!equal||range.high<=tolerance);
    let violated=range.high< -tolerance||equal&&range.low>tolerance;
    (proved,violated)
}
fn observe(controls:[Range;4],row:&Row<'_>,tolerance:f64,depth:usize,min:f64,left:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let mut pending=Vec::new();
    b.reserve(bytes(depth+2,32)?)?;
    pending.try_reserve_exact(depth+2)?;
    pending.push((0.,1.,0usize));
    let (mut end,mut unresolved,mut visits)=(0.,false,0usize);
    let (mut low,mut high)=(f64::INFINITY,f64::NEG_INFINITY);
    let mut witness=Value::Null;
    while let Some((a,z,tier))=pending.pop(){
        b.charge(96,c)?;
        if a!=end||z<=a{return Err("E_INVARIANT: directed artwork contact partition lost native clock coverage".into());}
        if *left==0{unresolved=true;break;}
        *left-=1;visits+=1;
        let cell=bernstein_cell(controls,Range::interval(a,z));
        let (proved,violated)=classify(cell,tolerance,row.equal);
        let middle=a+(z-a)*0.5;
        if violated{
            witness=json!({"parameter":[a,z],"gapBoundsPixels":[cell.low,cell.high]});
            break;
        }
        if !proved{
            // A definite interior point can reject the path even when the
            // full hull also includes valid states on either side.
            let point=bernstein_cell(controls,Range::exact(middle));
            if classify(point,tolerance,row.equal).1{
                witness=json!({"parameter":[middle,middle],"gapBoundsPixels":[point.low,point.high]});
                break;
            }
            if tier<depth&&z-a>min&&middle>a&&middle<z{
                pending.push((middle,z,tier+1));pending.push((a,middle,tier+1));continue;
            }
            unresolved=true;
        }
        if cell.defined{low=low.min(cell.low);high=high.max(cell.high);}
        end=z;
    }
    let complete=end==1.&&!unresolved&&witness.is_null();
    Ok(json!({"id":row.id,"source":copy(row.source,b,c)?,"kind":if row.equal{"equal"}else{"halfspace"},
        "passed":complete,"state":if complete{"proved"}else if witness.is_null(){"unresolved"}else{"violating"},
        "directedGapBoundsPixels":complete.then_some([low,high]),"counterexample":witness,"inspectedCells":visits}))
}

pub(super) fn verify(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let times=inputs["times"].as_array().filter(|v|v.len()>=2).ok_or("E_CLOCK: complete retained artwork times")?;
    let frames=inputs["frames"].as_array().filter(|v|v.len()==times.len()).ok_or("E_BINDING: exact retained artwork path extent")?;
    let data=inputs["constraints"].as_array().ok_or("E_BINDING: complete actual artwork static constraints")?;
    let n=frames[0]["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: actual planar coordinates")?.len();
    let bounds=&program["continuous"];
    let maximum=size(&bounds["maximumIntervals"])?;let depth=size(&bounds["maximumDepth"])?;
    let min=real(&bounds["minimumParameterWidth"])?;
    let tolerance=real(&program["artworkContactTolerancePixels"])?;
    if maximum==0||depth==0||depth>53||!(0.<min&&min<=1.)||tolerance<=0.{
        return Err("E_SCOPE: signed directed artwork contact tolerance and proof grant".into());
    }
    b.reserve(bytes(data.len(),320)?.checked_add(bytes(times.len(),1024)?).ok_or("E_LIMIT: actual artwork contact evidence")?)?;
    let mut unique=BTreeSet::new();
    let mut rows=Vec::new();rows.try_reserve_exact(data.len())?;
    for value in data{
        b.charge(32,c)?;
        let source=&value["source"];
        let id=value["id"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_BINDING: retained artwork contact identity")?;
        if !unique.insert(id)||source["contact"].is_null()&&source["anchor"].is_null()||real(&value["velocity"])?!=0.{
            return Err("E_BINDING: actual static source artwork contact row".into());
        }
        let equal=match value["kind"].as_str(){Some("equal")=>true,Some("halfspace")=>false,
            _=>return Err("E_TYPE: actual retained planar attachment or halfspace".into())};
        let coefficients=vector(&value["coefficients"],n,b)?;
        rows.push(Row{source,id,coefficients,right:real(&value["right"])?,equal});
    }
    let mut intervals=Vec::new();intervals.try_reserve_exact(times.len()-1)?;
    let mut all_passed=true;
    for i in 0..times.len()-1{
        let start=&times[i];let end=&times[i+1];
        let (_,projected)=cycle::clock_projection(start,end)?;
        let a=super::interval::rational_clock_key(cycle::rational(start)?);
        let z=super::interval::rational_clock_key(cycle::rational(end)?);
        let exact=z.sub(a);
        if !exact.defined{return Err("E_CLOCK: finite native planar interval enclosure".into());}
        let third=Range::interval(exact.low.min(projected),exact.high.max(projected)).div(Range::exact(3.));
        let cursor=b.live_bytes;
        let q0=vector(&frames[i]["coordinates"],n,b)?;let v0=vector(&frames[i]["velocity"],n,b)?;
        let q1=vector(&frames[i+1]["coordinates"],n,b)?;let v1=vector(&frames[i+1]["velocity"],n,b)?;
        b.charge(bytes(n,4)?,c)?;
        b.reserve(bytes(rows.len(),1024)?)?;
        let mut obligations=Vec::new();obligations.try_reserve_exact(rows.len())?;
        let mut passed=true;let mut cells=maximum;
        for row in &rows{
            let observed=b.with_live_scope(|b|->Result<Value>{
                let g0=project(&row.coefficients,&q0,row.right,b,c)?;
                let g1=project(&row.coefficients,&q1,row.right,b,c)?;
                let r0=project(&row.coefficients,&v0,0.,b,c)?;
                let r1=project(&row.coefficients,&v1,0.,b,c)?;
                observe([g0,g0.add(r0.mul(third)),g1.sub(r1.mul(third)),g1],row,tolerance,depth,min,&mut cells,b,c)
            })?;
            let retained=super::held(&observed,b,c)?;b.reserve(retained)?;
            passed&=observed["passed"]==true;obligations.push(observed);
        }
        all_passed&=passed;
        let record=json!({"start":start,"end":end,"obligations":obligations,"passed":passed});
        drop((q0,v0,q1,v1));b.live_bytes=cursor;
        let retained=super::held(&record,b,c)?;b.reserve(retained)?;
        intervals.push(record);
    }
    Ok(json!({"intervals":intervals,"passed":all_passed,"tolerance":tolerance,
        "comparison":"independent-directed-bernstein-hulls-of-actual-planar-hermite-contact",
        "scope":"all-source-static-artwork-attachments-and-directed-contacts",
        "sampledPredicateSubstitution":false,"physicalModelValidity":"not-established-by-planar-contact-algebra"}))
}

#[cfg(test)]
mod future_fixtures{
    use super::*;
    #[test]
    fn complete_directed_planar_contact_finds_penetration_between_passing_output_frames(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<26);
        let program=json!({"continuous":{"maximumIntervals":64,"maximumDepth":12,"minimumParameterWidth":0.00001},"artworkContactTolerancePixels":0.001});
        let mut inputs=json!({"times":[{"numerator":0,"denominator":1},{"numerator":1,"denominator":1}],
            "frames":[{"coordinates":[0.125,0.],"velocity":[-1.,0.]},{"coordinates":[0.125,0.],"velocity":[1.,0.]}],
            "constraints":[{"source":{"contact":"shut-panel"},"id":"pinned-contact","kind":"halfspace",
                "coefficients":[1.,0.],"right":0.,"velocity":0.}]});
        let result=verify(&program,&inputs,&mut b,&c).unwrap();
        assert_eq!(result["passed"],false);
        assert_eq!(result["intervals"][0]["obligations"][0]["state"],"violating");
        inputs["frames"][0]["velocity"][0]=json!(1.);
        inputs["frames"][1]["velocity"][0]=json!(-1.);
        assert_eq!(verify(&program,&inputs,&mut b,&c).unwrap()["passed"],true);
    }
}
