//! Generic, bounded structural and continuous mechanism induction.
//! E09 supplies the signed observation scope, not executable candidate guesses.
//! Selection data never changes fitted coefficients. This kernel emits ordinary
//! native.program ASTs, not an interpreter, model wrapper or accepted claim.
use super::{numeric,value_bytes};
use crate::{operative::{self,Budget,contracts::{self,Contract,Truth}},Result};
use serde_json::{json,Map,Value};
use std::collections::{BTreeMap,BTreeSet};

const MAX_SAMPLES:usize=256;
const MAX_FIELDS:usize=48;
const MAX_CANDIDATES:usize=768;
const BEAM:usize=12;
const DEPTH:usize=4;
const MAX_JOIN_ATTEMPTS:usize=128;
const MAX_ROW_PORTS:usize=16;
const MAX_PAIRED_ROWS:usize=4096;

// Ports are measurement semantics declared by the same pinned source as
// the enclosing field. Equality of incidental IDs or scalar values is
// insufficient to propose a semantic join across unrelated types.
#[derive(Clone)]
struct RowPort<'a>{path:&'a str,kind:&'a str,semantic:&'a str,unit:&'a Value}
fn row_ports(v:&Value)->Result<Vec<RowPort<'_>>>{
    let Some(rows)=v.get("rowPorts")else{return Ok(Vec::new());};
    let rows=rows.as_array().filter(|v|v.len()<=MAX_ROW_PORTS).ok_or("E_LIMIT: induction row ports")?;
    let mut seen=BTreeSet::new();
    rows.iter().map(|r|{
        let path=operative::field(r,"path")?;
        let kind=operative::field(r,"kind")?;
        let semantic=operative::field(r,"semanticType")?;
        let unit=r.get("unit").ok_or("E_TYPE: row port unit")?;
        if (!path.is_empty()&&!path.starts_with('/'))||path.len()>512||
            !seen.insert(path)||semantic.is_empty()||!matches!(kind,"string"|"integer"|"number"|"boolean"){
            return Err("E_TYPE: exact typed relation port".into());
        }
        Ok(RowPort{path,kind,semantic,unit})
    }).collect()
}
fn compatible_ports(a:&RowPort<'_>,b:&RowPort<'_>)->bool{
    a.kind==b.kind&&a.semantic==b.semantic&&a.unit==b.unit
}
fn port_value<'a>(row:&'a Value,port:&RowPort<'_>)->Result<&'a Value>{
    let value=row.pointer(port.path).ok_or("E_EVIDENCE: missing measured relation port")?;
    let valid=match port.kind{"string"=>value.is_string(),"integer"=>value.is_i64()||value.is_u64(),
        "number"=>numeric(value).is_ok(),"boolean"=>value.is_boolean(),_=>false};
    if !valid{return Err("E_TYPE: relation port violates measured type".into());}Ok(value)
}

#[derive(Clone)]
struct Field<'a>{path:&'a str,kind:&'a str,semantic:&'a str,unit:&'a Value,tolerance:f64,row_ports:Vec<RowPort<'a>>}
struct Sample<'a>{input:&'a Value,output:&'a Value,selection:bool,id:&'a str,root:&'a str}

fn fields(v:&Value,output:bool)->Result<Vec<Field<'_>>>{
    let rows=v.as_array().filter(|v|!v.is_empty()&&v.len()<=MAX_FIELDS).ok_or("E_LIMIT: induction field scope")?;
    let mut seen=BTreeSet::new();
    rows.iter().map(|r|{
        let path=operative::field(r,"path")?;
        let kind=operative::field(r,"kind")?;
        let semantic=operative::field(r,"semanticType")?;
        let unit=r.get("unit").ok_or("E_TYPE: explicit induction unit")?;
        let tolerance=if output&&kind=="number"{numeric(&r["tolerance"])?}else{0.0};
        if !path.starts_with('/')||path.len()>512||!seen.insert(path)||semantic.is_empty()||
            !matches!(kind,"number"|"integer"|"string"|"boolean"|"object"|"array"|"null")||tolerance<0.0{
            return Err("E_TYPE: bounded and uniquely typed induction field".into());
        }
        let row_ports=row_ports(r)?;
        if kind!="array"&&!row_ports.is_empty(){return Err("E_TYPE: row ports require a native collection".into());}
        Ok(Field{path,kind,semantic,unit,tolerance,row_ports})
    }).collect()
}
fn same_type(a:&Field<'_>,b:&Field<'_>)->bool{a.kind==b.kind&&a.semantic==b.semantic&&a.unit==b.unit}
fn typed<'a>(v:&'a Value,f:&Field<'_>)->Result<&'a Value>{
    let x=v.pointer(f.path).ok_or("E_EVIDENCE: missing measured induction field")?;
    let ok=match f.kind{"number"=>numeric(x).is_ok(),"integer"=>x.is_i64()||x.is_u64(),"string"=>x.is_string(),
        "boolean"=>x.is_boolean(),"object"=>x.is_object(),"array"=>x.is_array(),"null"=>x.is_null(),_=>false};
    if !ok{return Err("E_TYPE: induction sample violates its source type".into());}Ok(x)
}
fn input(path:&str)->Value{json!({"op":"input","path":path})}
fn constant(v:Value)->Value{json!({"op":"const","value":v})}
fn ar(op:&str,args:Vec<Value>)->Value{json!({"op":"arithmetic","operator":op,"args":args})}

#[derive(Clone)]
struct Candidate{expr:Value,values:Vec<f64>,fit:f64,complexity:usize}
fn error(values:&[f64],target:&[f64],samples:&[Sample<'_>],selection:bool)->f64{
    // Max error preserves individual counterexamples instead of letting an
    // average conceal failure. No normalization using selection observations.
    let mut maximum=0.0f64;
    for ((v,t),s) in values.iter().zip(target).zip(samples){
        if s.selection!=selection{continue;}
        let residual=(v-t).abs();if !residual.is_finite(){return f64::INFINITY;}maximum=maximum.max(residual);
    }maximum
}
fn order(a:&Candidate,b:&Candidate)->std::cmp::Ordering{
    a.fit.total_cmp(&b.fit).then(a.complexity.cmp(&b.complexity))
}
fn offer(beam:&mut Vec<Candidate>,expr:Value,values:Vec<f64>,complexity:usize,target:&[f64],samples:&[Sample<'_>]){
    // Do not filter the training frontier on unseen selection predictions.
    if values.iter().zip(samples).any(|(v,s)|!s.selection&&!v.is_finite()){return;}
    let fit=error(&values,target,samples,false);
    if !fit.is_finite()||beam.iter().any(|c|c.expr==expr){return;}
    let c=Candidate{expr,values,fit,complexity};
    let pos=beam.partition_point(|other|order(other,&c).is_le());
    if pos<BEAM{beam.insert(pos,c);if beam.len()>BEAM{beam.pop();}}
}
fn regression(x:&[f64],y:&[f64],s:&[Sample<'_>])->Option<(f64,f64)>{
    // Centered scalar least squares; only the fit partition is consumed.
    let mut n=0.0;let mut mx=0.0;let mut my=0.0;
    for ((x,y),s) in x.iter().zip(y).zip(s){if !s.selection{n+=1.0;mx+=(*x-mx)/n;my+=(*y-my)/n;}}
    let(mut xx,mut xy)=(0.0,0.0);
    for ((x,y),s) in x.iter().zip(y).zip(s){if !s.selection{xx+=(*x-mx)*(*x-mx);xy+=(*x-mx)*(*y-my);}}
    if !xx.is_finite()||xx<=0.0{return None;}
    let a=xy/xx;let b=my-a*mx;if a.is_finite()&&b.is_finite(){Some((a,b))}else{None}
}
fn numeric_law(out:&Field<'_>,ins:&[Field<'_>],samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<(Value,Value,bool)>{
    let target=samples.iter().map(|s|numeric(typed(s.output,out)?)).collect::<Result<Vec<_>>>()?;
    let varying=target.iter().zip(samples).filter(|(_,s)|!s.selection).map(|(v,_)|*v).collect::<Vec<_>>();
    let variable=varying.iter().any(|v|*v!=varying[0]);
    let mut base=Vec::new();let mut dimensionless=Vec::new();
    for field in ins{
        if field.kind!="number"{continue;}
        budget.charge(samples.len()as u64,0)?;
        let values=samples.iter().map(|s|numeric(typed(s.input,field)?)).collect::<Result<Vec<_>>>()?;
        if same_type(field,out){base.push((input(field.path),values.clone()));}
        if field.unit==&json!("1"){dimensionless.push((input(field.path),values));}
    }
    let mut beam=Vec::new();let mut attempted=0usize;
    // The constant baseline competes with the discovered mechanisms. If the
    // fit observations do not vary, do not claim an identified variable law.
    let first=varying[0];offer(&mut beam,constant(json!(first)),vec![first;samples.len()],1,&target,samples);
    for (expr,values) in &base{
        budget.charge(samples.len()as u64,0)?;
        offer(&mut beam,expr.clone(),values.clone(),1,&target,samples);
    }
    for _ in 0..DEPTH{
        budget.check()?;let previous=beam.clone();let before=attempted;
        for c in &previous{
            if attempted>=MAX_CANDIDATES{break;}
            attempted+=1;budget.branch()?;budget.charge(samples.len()as u64*4,0)?;
            if let Some((a,b))=regression(&c.values,&target,samples){
                let expr=ar("add",vec![ar("mul",vec![constant(json!(a)),c.expr.clone()]),constant(json!(b))]);
                let values=c.values.iter().map(|x|a*x+b).collect();
                offer(&mut beam,expr,values,c.complexity+4,&target,samples);
            }
            for (right,values) in &base{
                for op in ["add","sub","min","max"]{
                    if attempted>=MAX_CANDIDATES{break;}
                    attempted+=1;budget.branch()?;budget.charge(samples.len()as u64,0)?;
                    let predicted=c.values.iter().zip(values).map(|(a,b)|match op{"add"=>a+b,"sub"=>a-b,"min"=>a.min(*b),_=>a.max(*b)}).collect();
                    offer(&mut beam,ar(op,vec![c.expr.clone(),right.clone()]),predicted,c.complexity+2,&target,samples);
                }
            }
            for (right,values) in &dimensionless{
                for op in ["mul","div"]{
                    if attempted>=MAX_CANDIDATES{break;}
                    attempted+=1;budget.branch()?;budget.charge(samples.len()as u64,0)?;
                    let predicted=c.values.iter().zip(values).map(|(a,b)|if op=="mul"{a*b}else{a/b}).collect();
                    offer(&mut beam,ar(op,vec![c.expr.clone(),right.clone()]),predicted,c.complexity+2,&target,samples);
                }
            }
        }
        if before==attempted||attempted>=MAX_CANDIDATES{break;}
    }
    // Freeze the fit-only ranked frontier before reading selection labels.
    // Selection may falsify or distinguish hypotheses, never refit them.
    let mut candidates=Vec::new();
    for c in beam{
        budget.charge(samples.len()as u64,0)?;
        let selection=error(&c.values,&target,samples,true);
        candidates.push((c,selection));
    }
    candidates.sort_by(|(a,ae),(b,be)|ae.total_cmp(be).then(order(a,b)));
    let (best,selection)=candidates.iter().find(|(c,e)|c.fit<=out.tolerance&&*e<=out.tolerance)
        .ok_or("E_UNIDENTIFIED: continuous fragment has no supported law within the observed tolerance")?;
    if best.fit>out.tolerance||*selection>out.tolerance{
        return Err("E_UNIDENTIFIED: continuous fragment has no supported law within the observed tolerance".into());
    }
    let alternatives=candidates.iter().filter(|(c,e)|c.fit<=out.tolerance&&*e<=out.tolerance)
        .map(|(c,e)|json!({"body":c.expr,"fitMaximumError":c.fit,"selectionMaximumError":e})).collect::<Vec<_>>();
    let rejected=candidates.iter().filter(|(c,e)|c.fit>out.tolerance||*e>out.tolerance).map(|(c,e)|{
        let counterexamples=samples.iter().zip(c.values.iter().zip(&target)).filter(|(_, (v,t))|!(*v-*t).is_finite()||(*v-*t).abs()>out.tolerance)
            .map(|(s,(v,t))|json!({"observation":s.id,"root":s.root,"partition":if s.selection{"selection"}else{"fit"},
                "residual":if (v-t).is_finite(){json!(v-t)}else{Value::Null}})).collect::<Vec<_>>();
        json!({"body":c.expr,"fitMaximumError":if c.fit.is_finite(){json!(c.fit)}else{Value::Null},
            "selectionMaximumError":if e.is_finite(){json!(e)}else{Value::Null},"counterexamples":counterexamples})
    }).collect::<Vec<_>>();
    let residuals=samples.iter().zip(best.values.iter().zip(&target)).map(|(s,(v,t))|
        json!({"observation":s.id,"root":s.root,"partition":if s.selection{"selection"}else{"fit"},"residual":v-t})).collect::<Vec<_>>();
    Ok((best.expr.clone(),json!({"path":out.path,"kind":"continuous","attempted":attempted,"fitMaximumError":best.fit,
        "selectionMaximumError":selection,"tolerance":out.tolerance,"alternatives":alternatives,"rejected":rejected,"residuals":residuals,
        "uncertainty":if !variable{"unidentified-variable-response"}else{"bounded-observational-law-not-causal-proof"}}),variable))
}

// Induce variable-size typed relational fragments from fitting works only.
// A graph represented by native vertex/edge rows can learn selection and
// endpoint/attribute transformation without freezing observed graph sizes.
// The exact held-out selection works falsify the resulting ordinary AST.
fn variable_path(name:&str,path:&str)->Value{
    if path.is_empty(){json!({"op":"var","name":name})}
    else{json!({"op":"get","value":{"op":"var","name":name},"path":path})}
}
fn row_value(path:&str)->Value{variable_path("measuredRow",path)}
fn row_paths(value:&Value,prefix:&str,paths:&mut Vec<String>,budget:&mut Budget<'_>,depth:u32)->Result<()>{
    budget.charge(1,0)?;
    if paths.len()>=64||depth>budget.limits.depth.min(8){return Ok(());}
    paths.push(prefix.into());
    if let Some(fields)=value.as_object(){for(k,v)in fields{
        row_paths(v,&format!("{prefix}/{}",escape(k)),paths,budget,depth+1)?;
    }}Ok(())
}
// Least-general native output construction from aligned measured rows.
// The second row is optional; the same abstraction engine serves unary
// transformations and multi-source relational constructions without
// copying source rows or turning graph identifiers into fitted constants.
type AlignedRow<'a>=(&'a Value,Option<&'a Value>,&'a Value);
fn row_abstraction(pairs:&[AlignedRow<'_>],budget:&mut Budget<'_>,depth:u32)->Result<Option<Value>>{
    budget.branch()?;
    if pairs.is_empty()||depth>budget.limits.depth.min(8){return Ok(None);}
    let(first_left,first_right,first_output)=pairs[0];
    for (column,first,name) in [(0,Some(first_left),"measuredRow"),(1,first_right,"joinedRow")]{
        let Some(first)=first else{continue;};
        let mut paths=Vec::new();row_paths(first,"",&mut paths,budget,0)?;
        for path in paths{
            budget.charge(pairs.len()as u64,0)?;
            if pairs.iter().all(|(left,right,output)|{
                let row=if column==0{Some(*left)}else{*right};
                row.and_then(|row|row.pointer(&path))==Some(*output)
            }){return Ok(Some(variable_path(name,&path)));}
        }
    }
    budget.charge(pairs.len()as u64,0)?;
    if pairs.iter().all(|(_,_,output)|*output==first_output){return Ok(Some(constant(first_output.clone())));}
    if let Some(fields)=first_output.as_object(){
        let mut result=Map::new();
        if pairs.iter().any(|(_,_,v)|v.as_object().is_none_or(|o|o.len()!=fields.len()||o.keys().ne(fields.keys()))){return Ok(None);}
        for key in fields.keys(){
            let children=pairs.iter().map(|(left,right,output)|(*left,*right,&output[key])).collect::<Vec<_>>();
            let Some(expr)=row_abstraction(&children,budget,depth+1)?else{return Ok(None);};
            result.insert(key.clone(),expr);
        }return Ok(Some(json!({"op":"record","fields":result})));
    }
    if let Some(items)=first_output.as_array(){
        if pairs.iter().any(|(_,_,v)|v.as_array().is_none_or(|a|a.len()!=items.len())){return Ok(None);}
        let mut result=Vec::new();for index in 0..items.len(){
            let children=pairs.iter().map(|(left,right,output)|(*left,*right,&output[index])).collect::<Vec<_>>();
            let Some(expr)=row_abstraction(&children,budget,depth+1)?else{return Ok(None);};result.push(expr);
        }return Ok(Some(json!({"op":"array","items":result})));
    }
    Ok(None)
}
fn relational_laws(field:&Field<'_>,out:&Field<'_>,samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<Vec<Value>>{
    if field.kind!="array"||out.kind!="array"||!same_type(field,out){return Ok(Vec::new());}
    let mut observations=Vec::new();let mut exemplars=Vec::new();
    for sample in samples.iter().filter(|s|!s.selection){
        let inputs=typed(sample.input,field)?.as_array().ok_or("E_TYPE: relational input")?;
        let outputs=typed(sample.output,out)?.as_array().ok_or("E_TYPE: relational output")?;
        if inputs.len()>256||outputs.len()>512{return Ok(Vec::new());}
        budget.charge((inputs.len()+outputs.len())as u64+1,0)?;
        exemplars.extend(inputs.iter().take(64usize.saturating_sub(exemplars.len())));
        observations.push((inputs,outputs));
    }
    if exemplars.is_empty(){return Ok(Vec::new());}
    let mut conditions=vec![(None,Value::Null,false)];
    let mut paths=Vec::new();row_paths(exemplars[0],"",&mut paths,budget,0)?;
    for path in paths{
        if path.is_empty()||conditions.len()>=128{continue;}
        let mut distinct=Vec::new();
        for row in &exemplars{
            budget.charge(1,0)?;
            let Some(v)=row.pointer(&path).filter(|v|v.is_boolean()||v.is_string()||v.is_null()||v.is_number())else{continue;};
            if !distinct.contains(v)&&distinct.len()<8{distinct.push(v.clone());}
        }
        // Only propose predicates whose measured path exists throughout fit.
        if observations.iter().any(|(rows,_)|rows.iter().any(|row|row.pointer(&path).is_none())){continue;}
        for value in distinct{
            for negate in [false,true]{
                if conditions.len()>=128{break;}
                conditions.push((Some(path.clone()),value.clone(),negate));
            }
        }
    }
    let mut candidates=Vec::new();
    for (path,value,negate) in conditions{
        budget.branch()?;
        let mut paired=Vec::new();let mut admissible=true;
        for (inputs,outputs) in &observations{
            budget.charge(inputs.len()as u64+1,0)?;
            let selected=inputs.iter().filter(|row|path.as_ref().is_none_or(|p|(row.pointer(p)==Some(&value))!=negate)).collect::<Vec<_>>();
            if selected.len()!=outputs.len(){admissible=false;break;}
            paired.extend(selected.into_iter().zip(outputs.iter()).map(|(left,output)|(left,None,output)));
            if paired.len()>4096{admissible=false;break;}
        }
        if !admissible||paired.is_empty(){continue;}
        let Some(body)=row_abstraction(&paired,budget,0)?else{continue;};
        let collection=if let Some(path)=path{json!({"op":"filter","value":input(field.path),"itemName":"measuredRow",
            "body":{"op":"compare","operator":if negate{"ne"}else{"eq"},"args":[row_value(&path),constant(value)]}})}
            else{input(field.path)};
        let expr=json!({"op":"map","value":collection,"itemName":"measuredRow","body":body});
        if !candidates.contains(&expr){candidates.push(expr);}
        if candidates.len()>=32{break;}
    }
    Ok(candidates)
}

// Discover typed variable-cardinality edge construction, including joins
// between different relation collections and self joins. Port identities
// and units constrain which comparisons are meaningful. Only fitting
// works choose the key pairing and generalized output construction.
// The candidate is an ordinary portable fold/filter/map composition;
// it executes on new native collections, not a stored list of edges.
fn joined_laws(out:&Field<'_>,ins:&[Field<'_>],samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<(Vec<Value>,usize,bool)>{
    if out.kind!="array"{return Ok((Vec::new(),0,false));}
    let mut terms=Vec::new();let mut attempted=0;
    for left in ins.iter().filter(|f|f.kind=="array"){
        for right in ins.iter().filter(|f|f.kind=="array"){
            for a in &left.row_ports{for b in &right.row_ports{
                budget.check()?;
                if !compatible_ports(a,b){continue;}
                if attempted>=MAX_JOIN_ATTEMPTS||terms.len()>=32{return Ok((terms,attempted,true));}
                attempted+=1;budget.branch()?;
                let mut aligned:Vec<AlignedRow<'_>>=Vec::new();let mut admissible=true;
                for sample in samples.iter().filter(|s|!s.selection){
                    let ls=typed(sample.input,left)?.as_array().ok_or("E_TYPE: left relation collection")?;
                    let rs=typed(sample.input,right)?.as_array().ok_or("E_TYPE: right relation collection")?;
                    let target=typed(sample.output,out)?.as_array().ok_or("E_TYPE: induced edge collection")?;
                    if ls.len()>256||rs.len()>256||target.len()>512||aligned.len()+target.len()>MAX_PAIRED_ROWS{admissible=false;break;}
                    budget.charge((ls.len()as u64).checked_mul(rs.len()as u64).and_then(|n|n.checked_add((ls.len()+rs.len())as u64+1)).ok_or("E_LIMIT: relation pairing work")?,0)?;
                    let right_keys=rs.iter().map(|row|port_value(row,b)).collect::<Result<Vec<_>>>()?;
                    let mut index=0;
                    'left_rows:for l in ls{
                        let key=port_value(l,a)?;
                        for (r,other) in rs.iter().zip(&right_keys){
                            if key!=*other{continue;}
                            let Some(y)=target.get(index)else{admissible=false;break 'left_rows;};
                            aligned.push((l,Some(r),y));index+=1;
                        }
                    }
                    if !admissible||index!=target.len(){admissible=false;break;}
                }
                if !admissible||aligned.is_empty(){continue;}
                let Some(body)=row_abstraction(&aligned,budget,0)?else{continue;};
                let filter=json!({"op":"filter","value":input(right.path),"itemName":"joinedRow",
                    "body":{"op":"compare","operator":"eq","args":[variable_path("measuredRow",a.path),variable_path("joinedRow",b.path)]}});
                let mapped=json!({"op":"map","value":filter,"itemName":"joinedRow","body":body});
                let term=json!({"op":"fold","value":input(left.path),"itemName":"measuredRow","accumulatorName":"joinedResult",
                    "initial":constant(json!([])),"body":{"op":"concat","args":[variable_path("joinedResult",""),mapped]}});
                if !terms.contains(&term){terms.push(term);}
            }}
        }
    }
    Ok((terms,attempted,false))
}

fn structural_law(out:&Field<'_>,ins:&[Field<'_>],samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<(Value,Value,bool)>{
    let target=samples.iter().map(|s|typed(s.output,out)).collect::<Result<Vec<_>>>()?;
    let first=*target.iter().zip(samples).find(|(_,s)|!s.selection).ok_or("E_EVIDENCE: fit partition")?.0;
    let variable=target.iter().zip(samples).any(|(v,s)|!s.selection&&*v!=first);
    let mut hypotheses=Vec::new();
    // Fit-only generation for every hypothesis, including simple projections
    // and constants. Selection can reject but never propose a new term.
    for field in ins.iter().filter(|f|same_type(f,out)){
        let mut valid=true;
        for (s,v) in samples.iter().zip(&target).filter(|(s,_)|!s.selection){
            budget.charge(1+value_bytes(v,budget.limits.memory_bytes,0)?.div_ceil(32),0)?;
            if typed(s.input,field)?!=*v{valid=false;break;}
        }
        if valid{hypotheses.push(input(field.path));}
    }
    if !variable{hypotheses.push(constant(first.clone()));}
    let mut join_attempted=0;let mut join_capped=false;
    if out.kind=="array"&&variable{
        for field in ins.iter().filter(|f|same_type(f,out)){
            for term in relational_laws(field,out,samples,budget)?{
                if !hypotheses.contains(&term)&&hypotheses.len()<128{hypotheses.push(term);}
            }
        }
        let(joined,attempted,capped)=joined_laws(out,ins,samples,budget)?;
        join_attempted=attempted;join_capped=capped;
        for term in joined{
            if !hypotheses.contains(&term)&&hypotheses.len()<160{hypotheses.push(term);}
        }
    }
    let mut candidates=Vec::new();let mut rejected=Vec::new();
    for expr in hypotheses{
        budget.branch()?;
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":expr});
        let mut counterexamples=Vec::new();
        let cap=budget.limits.memory_bytes/4;
        for (sample,expected) in samples.iter().zip(&target){
            let actual=budget.with_memory_cap(cap,|b|super::execute(&program,sample.input,b,&mut |_,_,_,_|Err("E_EFFECT: relational law cannot call a host".into())));
            match actual{
                Ok(v)if v==**expected=>{},
                Ok(_)=>counterexamples.push(json!({"observation":sample.id,"root":sample.root,"partition":if sample.selection{"selection"}else{"fit"},"reason":"nonmatching-output"})),
                Err(e)if e.to_string().starts_with("E_PATH")||e.to_string().starts_with("E_TYPE")=>counterexamples.push(json!({"observation":sample.id,"root":sample.root,"partition":if sample.selection{"selection"}else{"fit"},"reason":"unsupported-row-domain"})),
                Err(e)=>return Err(e)
            }
        }
        if counterexamples.is_empty(){candidates.push(expr);}
        else{rejected.push(json!({"body":expr,"counterexamples":counterexamples}));}
    }
    let best=candidates.first().ok_or("E_UNIDENTIFIED: no typed structural mapping explains every observed fragment")?.clone();
    Ok((best,json!({"path":out.path,"kind":"structural","alternatives":candidates,"rejected":rejected,
        "joinAttempts":join_attempted,"joinFrontierCapped":join_capped,"searchComplete":false,
        "uncertainty":if variable{"observationally-equivalent-structural-mappings"}else{"invariant-observed-fragment"}}),variable))
}
fn escape(key:&str)->String{key.replace('~',"~0").replace('/',"~1")}
fn assemble(value:&Value,path:&str,laws:&BTreeMap<String,Value>,used:&mut BTreeSet<String>,budget:&mut Budget<'_>,depth:u32)->Result<Value>{
    budget.charge(1,0)?;if depth>budget.limits.depth.min(48){return Err("E_LIMIT: induced structural depth".into());}
    if let Some(law)=laws.get(path){used.insert(path.into());return Ok(law.clone());}
    match value{
        Value::Object(o)=>{let mut fields=Map::new();for (k,v) in o{
            fields.insert(k.clone(),assemble(v,&format!("{path}/{}",escape(k)),laws,used,budget,depth+1)?);
        }Ok(json!({"op":"record","fields":fields}))},
        Value::Array(a)=>{let mut items=Vec::new();for(i,v)in a.iter().enumerate(){items.push(assemble(v,&format!("{path}/{i}"),laws,used,budget,depth+1)?);}
            Ok(json!({"op":"array","items":items}))},
        _=>Err("E_UNIDENTIFIED: output leaf has no measured semantic type or learned law".into()),
    }
}
fn shape_matches(a:&Value,b:&Value,path:&str,laws:&BTreeMap<String,Value>,budget:&mut Budget<'_>,depth:u32)->Result<bool>{
    budget.charge(1,0)?;if depth>budget.limits.depth.min(48){return Err("E_LIMIT: measured structural depth".into());}
    if laws.contains_key(path){return Ok(true);}
    match(a,b){
        (Value::Object(a),Value::Object(b)) if a.len()==b.len()=>{
            for(k,v)in a{if let Some(other)=b.get(k){if !shape_matches(v,other,&format!("{path}/{}",escape(k)),laws,budget,depth+1)?{return Ok(false);}}else{return Ok(false);}}
            Ok(true)
        },
        (Value::Array(a),Value::Array(b)) if a.len()==b.len()=>{
            for(i,(v,w))in a.iter().zip(b).enumerate(){if !shape_matches(v,w,&format!("{path}/{i}"),laws,budget,depth+1)?{return Ok(false);}}Ok(true)
        },_=>Ok(false)
    }
}

/// Actual source rows, already retrieved under the Creator's evidence grant.
/// Recompute signed record digests; a decoder cannot invent samples or relax
/// the exact operation contract, measured types, tolerances or split.
pub(super) fn induce(evidence:&Value,id:&str,derivative:&str,contract:&Value,budget:&mut Budget<'_>)->Result<Value>{
    if contract["effects"]!=json!([])||contract["owner_revision"]!="self"||contract["numeric_policy"]!="strict-reference-v1"{
        return Err("E_PERMISSION: mechanism induction requires a pure self-owned native contract".into());
    }
    let typed_contract:Contract=serde_json::from_value(contract.clone())?;
    let sources=evidence.as_array().filter(|s|s.len()<=MAX_SAMPLES).ok_or("E_LIMIT: induction evidence frontier")?;
    let mut samples=Vec::new();let mut declaration:Option<(&Value,&Value)>=None;
    let mut ids=BTreeSet::new();let mut inputs_seen=BTreeMap::new();let mut group_split=BTreeMap::new();let mut roots=BTreeSet::new();
    // Bound the simultaneously live source copies, expression beam, prediction
    // vectors and retained witnesses before allocating. The enclosing Machine
    // lends only its free shared memory; work and cancellation remain shared.
    let extent=value_bytes(evidence,budget.limits.memory_bytes,0)?;
    let ceiling=extent.checked_mul(8).and_then(|v|v.checked_add(32<<20)).ok_or("E_LIMIT: induction workspace")?;
    if ceiling>budget.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: bounded mechanism discovery workspace".into());}
    budget.charge(extent.div_ceil(8)+1,0)?;
    for source in sources{
        budget.check()?;
        let record=&source["native"];
        if source["epistemic"]!="retained-signed-native-source"{continue;}
        let Some(package)=record.pointer("/payload/mechanismEvidence")else{continue;};
        if package["mechanism"]!=id||package["derivative"]!=derivative{continue;}
        let root=operative::field(source,"root")?;
        if package["schema"]!="asterion.mechanism-observation/1"||&package["contract"]!=contract||
            operative::digest("native-creator-evidence-record",record)?!=root||
            source["rightsReceipt"].as_str().is_none_or(str::is_empty)||!roots.insert(root){
            return Err("E_EVIDENCE: exact pinned mechanism observation and contract required".into());
        }
        let scope=(&package["inputs"],&package["outputs"]);
        if declaration.is_some_and(|d|d!=scope){return Err("E_EVIDENCE: conflicting observed mechanism scopes".into());}
        declaration=Some(scope);
        let groups=source["groups"].as_array().filter(|g|!g.is_empty()).ok_or("E_EVIDENCE: independent source works")?;
        let rows=package["observations"].as_array().ok_or("E_EVIDENCE: actual mechanism observations")?;
        for row in rows{
            budget.branch()?;
            if samples.len()>=MAX_SAMPLES{return Err("E_RESOURCE_EXHAUSTED: mechanism observation count".into());}
            let selection=match operative::field(row,"partition")?{"fit"=>false,"selection"=>true,_=>return Err("E_EVIDENCE: mechanism partition".into())};
            let work=operative::field(row,"sourceWork")?;
            if !groups.iter().any(|g|g.as_str()==Some(work)){return Err("E_EVIDENCE: observation outside granted source work".into());}
            // Reject group leakage even where a source carries several aliases.
            for group in groups{
                let group=group.as_str().filter(|g|!g.is_empty()).ok_or("E_EVIDENCE: source work group")?;
                if group_split.insert(group,selection).is_some_and(|p|p!=selection){return Err("E_EVIDENCE: overlapping induction partitions".into());}
            }
            let name=operative::field(row,"id")?;
            if !ids.insert(name)||name.is_empty(){return Err("E_EVIDENCE: duplicate observation identity".into());}
            let input=row.get("input").filter(|v|v.is_object()).ok_or("E_TYPE: observed mechanism input")?;
            let output=row.get("output").filter(|v|v.is_object()).ok_or("E_TYPE: observed mechanism output")?;
            let key=operative::digest("mechanism-observed-input",input)?;
            if inputs_seen.insert(key,selection).is_some(){return Err("E_EVIDENCE: duplicated mechanism input is not independent evidence".into());}
            samples.push(Sample{input,output,selection,id:name,root});
        }
    }
    if samples.iter().filter(|s|!s.selection).count()<3||samples.iter().filter(|s|s.selection).count()<2||
        group_split.values().filter(|s|!**s).count()<2||group_split.values().filter(|s|**s).count()<2{
        return Err("E_EVIDENCE: insufficient distinct fitting and selection works".into());
    }
    let (input_fields,output_fields)=declaration.ok_or("E_EVIDENCE: no pinned mechanism measurements")?;
    let ins=fields(input_fields,false)?;let outs=fields(output_fields,true)?;
    // Every declared port is validated across the measured data, including
    // selection works. Validation does not choose fitted hypotheses.
    for sample in &samples{
        for (fields,record) in [(&ins,sample.input),(&outs,sample.output)]{
            for field in fields.iter().filter(|f|!f.row_ports.is_empty()){
                let rows=typed(record,field)?.as_array().ok_or("E_TYPE: typed relation collection")?;
                for row in rows{for port in &field.row_ports{budget.charge(1,0)?;port_value(row,port)?;}}
            }
        }
    }
    // Detect observational aliasing before fitting: identical measured input
    // fields but incompatible outcomes require an additional explanatory
    // variable rather than a fictitious deterministic mechanism.
    let mut projected=BTreeMap::new();
    for s in &samples{
        let x=ins.iter().map(|f|typed(s.input,f)).collect::<Result<Vec<_>>>()?;
        let key=operative::digest("mechanism-measured-features",&json!(x))?;
        if let Some(old)=projected.insert(key,s.output){
            for f in &outs{
                let a=typed(old,f)?;let b=typed(s.output,f)?;
                if if f.kind=="number"{(numeric(a)?-numeric(b)?).abs()>2.0*f.tolerance}else{a!=b}{
                    return Err("E_UNIDENTIFIED: measured input equivalence has conflicting outcomes; additional explanatory variables required".into());
                }
            }
        }
        budget.charge(ins.len()as u64+outs.len()as u64,0)?;
    }
    let expected_inputs=typed_contract.inputs.keys().collect::<BTreeSet<_>>();
    let expected_outputs=typed_contract.outputs.keys().collect::<BTreeSet<_>>();
    for s in &samples{
        budget.check()?;
        if s.input.as_object().unwrap().keys().collect::<BTreeSet<_>>()!=expected_inputs||s.output.as_object().unwrap().keys().collect::<BTreeSet<_>>()!=expected_outputs{
            return Err("E_EVIDENCE: measurement ports differ from operative contract".into());
        }
    }
    let mut laws=BTreeMap::new();let mut witnesses=Vec::new();let mut variable=false;
    for out in &outs{
        budget.check()?;
        let (body,witness,changes)=if out.kind=="number"{numeric_law(out,&ins,&samples,budget)?}else{structural_law(out,&ins,&samples,budget)?};
        variable|=changes;laws.insert(out.path.to_owned(),body);witnesses.push(witness);
    }
    if !variable{return Err("E_UNIDENTIFIED: observations contain no variable output response".into());}
    let first=samples.iter().find(|s|!s.selection).ok_or("E_EVIDENCE: fit partition")?.output;
    for s in &samples{if !shape_matches(first,s.output,"",&laws,budget,0)?{
        return Err("E_UNIDENTIFIED: changing output topology lacks an observed structural law".into());
    }}
    let mut used=BTreeSet::new();let body=assemble(first,"",&laws,&mut used,budget,0)?;
    if used.len()!=laws.len(){return Err("E_EVIDENCE: overlapping or unused measured output fields".into());}
    let mut result=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":body});
    // Execute the emitted ordinary AST itself on the original observations.
    // This is a construction-stage replay, not an independent acceptance.
    // No dynamic source program is evaluated: the AST above was constructed
    // entirely by this bounded compiler and has no external effects.
    let replay_limit=budget.limits.memory_bytes.checked_sub(ceiling).ok_or("E_RESOURCE_EXHAUSTED: induction replay workspace")?;
    let mut replays=Vec::new();
    for s in &samples{
        budget.check()?;
        contracts::require_all(&typed_contract.preconditions,s.input,budget)?;
        let evaluated=budget.with_memory_cap(replay_limit,|b|super::execute(&result,s.input,b,&mut |_,_,_,_|Err("E_EFFECT: induced program cannot call a host".into())))?;
        contracts::require_all(&typed_contract.postconditions,&evaluated,budget)?;
        if !shape_matches(s.output,&evaluated,"",&laws,budget,0)?{return Err("E_INTEGRITY: emitted mechanism changes measured output shape".into());}
        for f in &outs{
            let observed=typed(s.output,f)?;let predicted=typed(&evaluated,f)?;
            if if f.kind=="number"{(numeric(observed)?-numeric(predicted)?).abs()>f.tolerance}else{observed!=predicted}{
                return Err("E_INTEGRITY: emitted mechanism does not realize its measured hypothesis".into());
            }
        }
        replays.push(json!({"observation":s.id,"root":s.root,"partition":if s.selection{"selection"}else{"fit"},
            "actualOutputDigest":operative::digest("induced-mechanism-replay",&evaluated)?}));
    }
    // Probe one-feature substitutions from observed works. These are explicit
    // model counterfactuals, not observed physical outcomes. Contract-invalid
    // combinations are retained as unavailable, never as negative evidence.
    let anchor=samples.iter().find(|s|s.selection).ok_or("E_EVIDENCE: selection partition")?;
    let baseline=replays.iter().find(|row|row["observation"]==anchor.id&&row["root"]==anchor.root)
        .and_then(|row|row["actualOutputDigest"].as_str()).ok_or("E_INTEGRITY: missing actual counterfactual baseline replay")?;
    let mut interventions=Vec::new();
    for f in &ins{
        budget.branch()?;
        let original=typed(anchor.input,f)?;
        let mut donor=None;
        for sample in samples.iter().filter(|s|!s.selection){if typed(sample.input,f)?!=original{donor=Some(sample);break;}}
        let Some(donor)=donor else{interventions.push(json!({"inputPath":f.path,"state":"unvaried-observed-feature"}));continue;};
        let mut counterfactual=anchor.input.clone();
        *counterfactual.pointer_mut(f.path).ok_or("E_PATH: measured counterfactual feature")?=typed(donor.input,f)?.clone();
        let mut applicable=true;
        for p in &typed_contract.preconditions{if contracts::predicate(p,&counterfactual,budget)?!=Truth::True{applicable=false;break;}}
        if !applicable{interventions.push(json!({"inputPath":f.path,"state":"outside-proven-contract-domain","anchor":anchor.id,"donor":donor.id}));continue;}
        // Evaluate only declared pure, finite expressions. A missing-domain
        // numeric result is unresolved; resource, cancellation and other
        // infrastructure failures must still propagate.
        let outcome=budget.with_memory_cap(replay_limit,|b|super::execute(&result,&counterfactual,b,&mut |_,_,_,_|Err("E_EFFECT: induced program cannot call a host".into())));
        match outcome{
            Ok(value)=>{
                let mut valid=true;for p in &typed_contract.postconditions{if contracts::predicate(p,&value,budget)?!=Truth::True{valid=false;break;}}
                if valid{interventions.push(json!({"inputPath":f.path,"anchor":anchor.id,"donor":donor.id,"state":"predicted-not-observed",
                    "replacementDigest":operative::digest("mechanism-counterfactual-value",typed(donor.input,f)?)?,
                    "outputDigest":operative::digest("induced-mechanism-replay",&value)?,"baselineOutputDigest":baseline,"outputChanged":operative::digest("induced-mechanism-replay",&value)?!=baseline}));}
                else{interventions.push(json!({"inputPath":f.path,"state":"unresolved-output-constraint","anchor":anchor.id,"donor":donor.id}));}
            },
            Err(error)if error.to_string().starts_with("E_NUMERIC")||error.to_string().starts_with("E_RANGE")=>
                interventions.push(json!({"inputPath":f.path,"state":"unresolved-numeric-domain","anchor":anchor.id,"donor":donor.id})),
            Err(error)=>return Err(error),
        }
    }
    result["induction"]=json!({"schema":"asterion.induced-mechanism/1","mechanism":id,"derivative":derivative,
        "sourceRoots":roots,"sourceWorkPartitions":group_split,"measurements":witnesses,"constructionReplays":replays,
        "counterfactuals":interventions,"independentlyAccepted":false,"canonicalWrite":false,
        "unresolved":["causal identifiability","unobserved-domain extrapolation","independent operative review"]});
    value_bytes(&result,budget.limits.memory_bytes,0)?;Ok(result)
}

#[cfg(test)]
mod discovery_fixtures{
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn native_join_generalizes_to_unseen_graph_sizes_and_retains_ports()->Result<()>{
        let input_declaration=json!([
            {"path":"/nodes","kind":"array","semanticType":"nodes","unit":"1",
                "rowPorts":[{"path":"/id","kind":"string","semanticType":"node-reference","unit":"1"}]},
            {"path":"/edges","kind":"array","semanticType":"edges","unit":"1",
                "rowPorts":[{"path":"/from","kind":"string","semanticType":"node-reference","unit":"1"}]}
        ]);
        let output_declaration=json!([{"path":"/relations","kind":"array","semanticType":"labeled-edges","unit":"1"}]);
        let ins=fields(&input_declaration,false)?;let outs=fields(&output_declaration,true)?;
        let inputs=[
            json!({"nodes":[{"id":"a","label":"A"}],"edges":[{"from":"a","to":"b"}]}),
            json!({"nodes":[{"id":"c","label":"C"},{"id":"d","label":"D"}],"edges":[{"from":"d","to":"x"},{"from":"c","to":"y"}]}),
            json!({"nodes":[{"id":"e","label":"E"}],"edges":[{"from":"e","to":"r"},{"from":"e","to":"s"}]}),
            json!({"nodes":[{"id":"f","label":"F"},{"id":"g","label":"G"},{"id":"h","label":"H"}],
                "edges":[{"from":"f","to":"q"},{"from":"h","to":"m"},{"from":"f","to":"n"},{"from":"z","to":"k"}]})
        ];
        let outputs=[
            json!({"relations":[{"label":"A","destination":"b"}]}),
            json!({"relations":[{"label":"C","destination":"y"},{"label":"D","destination":"x"}]}),
            json!({"relations":[{"label":"E","destination":"r"},{"label":"E","destination":"s"}]}),
            json!({"relations":[{"label":"F","destination":"q"},{"label":"F","destination":"n"},{"label":"H","destination":"m"}]})
        ];
        let names=["fit-a","fit-b","fit-c","selection-a"];
        let samples=(0..4).map(|i|Sample{input:&inputs[i],output:&outputs[i],selection:i==3,id:names[i],root:names[i]}).collect::<Vec<_>>();
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(operative::Limits{work:50_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let (body,witness,variable)=structural_law(&outs[0],&ins,&samples,&mut budget)?;
        assert!(variable);assert!(witness["joinAttempts"].as_u64().unwrap_or(0)>0);
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":body});
        let actual=super::super::execute(&program,&inputs[3],&mut budget,&mut |_,_,_,_|Err("unexpected host call".into()))?;
        assert_eq!(actual,outputs[3]["relations"]);
        Ok(())
    }
}
