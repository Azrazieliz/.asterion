//! Independent planar contact proof for the actual retained QP Hermite path.
//! Use directed Bernstein control hulls, not approximate stationary roots.
use super::{bytes,continuous::bernstein_cell,copy,cycle,interval::Range,real,size,vector,Budget,Result,Value};
use serde_json::json;
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

struct Row{source:Value,coefficients:BTreeMap<usize,Range>,right:Range,equal:bool}

fn add_coefficient(row:&mut BTreeMap<usize,Range>,index:usize,value:Range,b:&mut Budget)->Result<()>{
    if value.low==0.&&value.high==0.{return Ok(());}
    if !row.contains_key(&index){b.reserve(112)?;}
    row.entry(index).and_modify(|total|*total=total.add(value)).or_insert(value);
    Ok(())
}
fn pair(value:&Value)->Result<[f64;2]>{
    let fields=value.as_array().filter(|x|x.len()==2).ok_or("E_BINDING: original planar two-axis coordinate")?;
    Ok([real(&fields[0])?,real(&fields[1])?])
}
fn label(value:&Value)->Result<&str>{
    value.as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or_else(||"E_BINDING: actual original planar region or contact identity".into())
}
fn original_rows(inputs:&Value,n:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Row>>{
    let regions=inputs["regions"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: actual original artwork region incidence")?;
    let contacts=inputs["contacts"].as_array().ok_or("E_BINDING: actual original artwork contact catalog")?;
    b.reserve(bytes(regions.len(),256)?.checked_add(bytes(contacts.len(),128)?).ok_or("E_LIMIT: original artwork incidence")?)?;
    let mut domain=BTreeMap::new();let mut rows=Vec::new();let mut offset=0usize;
    for region in regions{
        b.charge(32,c)?;
        let id=label(&region["id"])?;
        let points=region["positions"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: original artwork positions")?;
        let next=offset.checked_add(points.len().checked_mul(2).ok_or("E_LIMIT: actual original artwork coordinate domain")?)
            .ok_or("E_LIMIT: actual original artwork coordinate prefix")?;
        if next>n{return Err("E_BINDING: original region domain exceeds actual produced planar phase".into());}
        if domain.insert(id,(offset,points.len())).is_some(){return Err("E_BINDING: duplicate original planar region".into());}
        let mut seen=BTreeSet::new();
        for raw in region["anchors"].as_array().ok_or("E_BINDING: original artwork anchors")?{
            b.charge(64,c)?;b.reserve(1152)?;
            let point=size(raw)?;
            let original=pair(points.get(point).ok_or("E_BINDING: exact local original anchor point")?)?;
            if !seen.insert(point){return Err("E_BINDING: duplicate original artwork anchor".into());}
            for axis in 0..2{
                let mut coefficients=BTreeMap::new();
                add_coefficient(&mut coefficients,offset+2*point+axis,Range::exact(1.),b)?;
                rows.push(Row{source:json!({"region":id,"anchor":point,"axis":axis}),coefficients,right:Range::exact(original[axis]),equal:true});
            }
        }
        offset=next;
    }
    if offset!=n{return Err("E_BINDING: incomplete original physical planar phase domain".into());}
    let mut identities=BTreeSet::new();
    for contact in contacts{
        b.charge(48,c)?;
        let id=label(&contact["id"])?;
        if !identities.insert(id){return Err("E_BINDING: duplicate original artwork contact".into());}
        let equal=match contact["kind"].as_str(){Some("attachment")=>true,Some("halfspace")=>false,
            _=>return Err("E_TYPE: actual native original planar attachment or halfspace".into())};
        let offset=pair(&contact["offset"])?;
        let normal=if equal{[0.,0.]}else{let normal=pair(&contact["normal"])?;
            if normal==[0.,0.]{return Err("E_BINDING: original planar contact needs its nonzero oriented normal".into());}
            normal};
        for axis in 0..if equal{2}else{1}{
            b.reserve(1024)?;
            let mut coefficients=BTreeMap::new();
            for (side,sign) in [("left",1.),("right",-1.)]{
                let participant=&contact[side];
                if side=="right"&&participant.is_null(){continue;}
                let id=label(&participant["region"])?;
                let &(base,count)=domain.get(id).ok_or("E_BINDING: original planar contact references an unknown region")?;
                let members=participant["points"].as_array().filter(|v|!v.is_empty()).ok_or("E_BINDING: original weighted contact points")?;
                for member in members{
                    b.charge(64,c)?;
                    let point=size(&member["point"])?;
                    if point>=count{return Err("E_BINDING: original contact point exceeds its exact local region".into());}
                    let weight=Range::exact(sign*real(&member["weight"])?);
                    if equal{add_coefficient(&mut coefficients,base+2*point+axis,weight,b)?;}
                    else{for (i,&orientation) in normal.iter().enumerate(){
                        add_coefficient(&mut coefficients,base+2*point+i,weight.mul(Range::exact(orientation)),b)?;
                    }}
                }
            }
            let right=if equal{Range::exact(offset[axis])}else{
                Range::exact(normal[0]).mul(Range::exact(offset[0])).add(Range::exact(normal[1]).mul(Range::exact(offset[1])))
            };
            let source=if equal{json!({"contact":id,"axis":axis})}else{json!({"contact":id})};
            rows.push(Row{source,coefficients,right,equal});
        }
    }
    Ok(rows)
}

fn project(row:&Row,state:&[f64],position:bool,b:&mut Budget,c:&AtomicBool)->Result<Range>{
    let mut value=if position{Range::exact(0.).sub(row.right)}else{Range::exact(0.)};
    for (&index,&coefficient) in &row.coefficients{
        b.charge(24,c)?;
        let coordinate=state.get(index).copied().ok_or("E_BINDING: original planar projection leaves actual produced phase")?;
        value=value.add(coefficient.mul(Range::exact(coordinate)));
    }
    Ok(value)
}
fn classify(range:Range,tolerance:f64,equal:bool)->(bool,bool){
    if !range.defined{return (false,false);}
    let proved=range.low>=-tolerance&&(!equal||range.high<=tolerance);
    let violated=range.high< -tolerance||equal&&range.low>tolerance;
    (proved,violated)
}
fn observe(controls:[Range;4],row:&Row,tolerance:f64,depth:usize,min:f64,left:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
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
    Ok(json!({"source":copy(&row.source,b,c)?,"kind":if row.equal{"equal"}else{"halfspace"},
        "passed":complete,"state":if complete{"proved"}else if witness.is_null(){"unresolved"}else{"violating"},
        "directedGapBoundsPixels":complete.then_some([low,high]),"counterexample":witness,"inspectedCells":visits}))
}

pub(super) fn verify(program:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let times=inputs["times"].as_array().filter(|v|v.len()>=2).ok_or("E_CLOCK: complete retained artwork times")?;
    let frames=inputs["frames"].as_array().filter(|v|v.len()==times.len()).ok_or("E_BINDING: exact retained artwork path extent")?;
    let n=frames[0]["coordinates"].as_array().filter(|v|!v.is_empty()).ok_or("E_SHAPE: actual planar coordinates")?.len();
    let bounds=&program["continuous"];
    let maximum=size(&bounds["maximumIntervals"])?;let depth=size(&bounds["maximumDepth"])?;
    let min=real(&bounds["minimumParameterWidth"])?;
    let tolerance=real(&program["artworkContactTolerancePixels"])?;
    if maximum==0||depth==0||depth>53||!(0.<min&&min<=1.)||tolerance<=0.{
        return Err("E_SCOPE: signed directed artwork contact tolerance and proof grant".into());
    }
    b.reserve(bytes(times.len(),1024)?)?;
    let rows=original_rows(inputs,n,b,c)?;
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
        b.charge(bytes(n,4)?,c)?;
        let q0=vector(&frames[i]["coordinates"],n,b)?;let v0=vector(&frames[i]["velocity"],n,b)?;
        let q1=vector(&frames[i+1]["coordinates"],n,b)?;let v1=vector(&frames[i+1]["velocity"],n,b)?;
        b.reserve(bytes(rows.len(),1024)?)?;
        let mut obligations=Vec::new();obligations.try_reserve_exact(rows.len())?;
        let mut passed=true;let mut cells=maximum;
        for row in &rows{
            let observed=b.with_live_scope(|b|->Result<Value>{
                let g0=project(row,&q0,true,b,c)?;
                let g1=project(row,&q1,true,b,c)?;
                let r0=project(row,&v0,false,b,c)?;
                let r1=project(row,&v1,false,b,c)?;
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
            "regions":[{"id":"panel","positions":[[0.125,0.]],"anchors":[]}],
            "contacts":[{"id":"shut-panel","kind":"halfspace","left":{"region":"panel","points":[{"point":0,"weight":1.}]},
                "right":null,"normal":[1.,0.],"offset":[0.,0.]}]});
        let result=verify(&program,&inputs,&mut b,&c).unwrap();
        assert_eq!(result["passed"],false);
        assert_eq!(result["intervals"][0]["obligations"][0]["state"],"violating");
        inputs["frames"][0]["velocity"][0]=json!(1.);
        inputs["frames"][1]["velocity"][0]=json!(-1.);
        assert_eq!(verify(&program,&inputs,&mut b,&c).unwrap()["passed"],true);
        inputs["contacts"][0]["left"]["points"][0]["point"]=json!(1);
        assert!(verify(&program,&inputs,&mut b,&c).is_err());
    }
}
