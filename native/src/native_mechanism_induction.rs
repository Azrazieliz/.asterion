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
const NONLINEAR_CANDIDATES:usize=768;
const BEAM:usize=12;
const DEPTH:usize=4;
const MAX_SWITCHES:usize=8;
const SWITCH_SEARCH:usize=96;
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
struct Field<'a>{path:&'a str,kind:&'a str,semantic:&'a str,unit:&'a Value,tolerance:f64,row_ports:Vec<RowPort<'a>>,temporal:Option<Temporal<'a>>}
#[derive(Clone)]
struct Temporal<'a>{initial:&'a str,schedule:&'a str,state:&'a str,time:Option<&'a str>,tolerance:f64}
fn temporal_scope<'a>(r:&'a Value,output:bool,kind:&str,ports:&[RowPort<'a>])->Result<Option<Temporal<'a>>>{
    let Some(v)=r.get("temporal")else{return Ok(None);};
    if !output||kind!="array"{return Err("E_TYPE: temporal law must declare an observed output trajectory".into());}
    let initial=operative::field(v,"initial")?;
    let schedule=operative::field(v,"schedule")?;
    let state=operative::field(v,"state")?;
    let time=v.get("scheduleTime").map(|v|v.as_str().ok_or("E_TYPE: temporal schedule time path")).transpose()?;
    let tolerance=numeric(&v["tolerance"])?;
    if !initial.starts_with('/')||!schedule.starts_with('/')||initial==schedule||
        (!state.is_empty()&&!state.starts_with('/'))||
        time.is_some_and(|p|!p.is_empty()&&!p.starts_with('/'))||
        tolerance<0.0||!ports.iter().any(|p|p.path==state&&p.kind=="number"){
        return Err("E_TYPE: exact measured temporal state and schedule binding".into());
    }
    Ok(Some(Temporal{initial,schedule,state,time,tolerance}))
}
#[derive(Clone,Copy)]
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
        let temporal=temporal_scope(r,output,kind,&row_ports)?;
        Ok(Field{path,kind,semantic,unit,tolerance,row_ports,temporal})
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
// The same fit-only expression search is reused for isolated observations
// and recurrent transition proposals. The caller must exercise a temporal
// proposal on complete free-running trajectories before it can survive.
fn numeric_frontier(target:&[f64],samples:&[Sample<'_>],base:&[(Value,Vec<f64>)],dimensionless:&[(Value,Vec<f64>)],attempt_limit:usize,budget:&mut Budget<'_>)->Result<(Vec<Candidate>,usize)>{
    let mut beam=Vec::new();let mut attempted=0usize;
    // The constant baseline competes with the discovered mechanisms. If the
    // fit observations do not vary, do not claim an identified variable law.
    let first=target.iter().zip(samples).find(|(_,s)|!s.selection).ok_or("E_EVIDENCE: numeric fitting partition")?.0;
    let first=*first;offer(&mut beam,constant(json!(first)),vec![first;samples.len()],1,target,samples);
    for (expr,values) in base{
        budget.charge(samples.len()as u64,0)?;
        offer(&mut beam,expr.clone(),values.clone(),1,target,samples);
    }
    for _ in 0..DEPTH{
        budget.check()?;let previous=beam.clone();let before=attempted;
        for c in &previous{
            if attempted>=attempt_limit{break;}
            attempted+=1;budget.branch()?;budget.charge(samples.len()as u64*4,0)?;
            if let Some((a,b))=regression(&c.values,target,samples){
                let expr=ar("add",vec![ar("mul",vec![constant(json!(a)),c.expr.clone()]),constant(json!(b))]);
                let values=c.values.iter().map(|x|a*x+b).collect();
                offer(&mut beam,expr,values,c.complexity+4,target,samples);
            }
            for (right,values) in base{
                for op in ["add","sub","min","max"]{
                    if attempted>=attempt_limit{break;}
                    attempted+=1;budget.branch()?;budget.charge(samples.len()as u64,0)?;
                    let predicted=c.values.iter().zip(values).map(|(a,b)|match op{"add"=>a+b,"sub"=>a-b,"min"=>a.min(*b),_=>a.max(*b)}).collect();
                    offer(&mut beam,ar(op,vec![c.expr.clone(),right.clone()]),predicted,c.complexity+2,target,samples);
                }
            }
            for (right,values) in dimensionless{
                for op in ["mul","div"]{
                    if attempted>=attempt_limit{break;}
                    attempted+=1;budget.branch()?;budget.charge(samples.len()as u64,0)?;
                    let predicted=c.values.iter().zip(values).map(|(a,b)|if op=="mul"{a*b}else{a/b}).collect();
                    offer(&mut beam,ar(op,vec![c.expr.clone(),right.clone()]),predicted,c.complexity+2,target,samples);
                }
            }
        }
        if before==attempted||attempted>=attempt_limit{break;}
    }
    Ok((beam,attempted))
}
// Dimensionless nonlinear factors are ordinary typed terms, not an
// external model. A factor with invalid fit-domain values is not admitted.
// Selection-domain failures stay in the prediction vector for falsification.
fn expand_dimensionless(base:&mut Vec<(Value,Vec<f64>)>,samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<()>{
    let original=base.len();
    // Bound the expression/measurement workspace independently of the size
    // of the provider's source collections.
    for index in 0..original.min(16){
        let (expr,values)=base[index].clone();
        for op in ["abs","sqrt","sin","cos","exp","log"]{
            budget.branch()?;budget.charge(samples.len()as u64*4,0)?;
            let predicted=values.iter().map(|x|match op{
                "abs"=>x.abs(),"sqrt"=>libm::sqrt(*x),"sin"=>libm::sin(*x),
                "cos"=>libm::cos(*x),"exp"=>libm::exp(*x),_=>libm::log(*x),
            }).collect::<Vec<_>>();
            if predicted.iter().zip(samples).all(|(v,s)|s.selection||v.is_finite()){
                base.push((ar(op,vec![expr.clone()]),predicted));
            }
        }
        let square=values.iter().map(|x|x*x).collect::<Vec<_>>();
        budget.charge(samples.len()as u64,0)?;
        if square.iter().zip(samples).all(|(v,s)|s.selection||v.is_finite()){
            base.push((ar("mul",vec![expr.clone(),expr]),square));
        }
    }
    Ok(())
}
fn references_variable(expr:&Value,name:&str)->bool{
    if expr["op"]=="const"{return false;}
    if expr["op"]=="var"&&expr["name"]==name{return true;}
    match expr{
        Value::Object(o)=>o.values().any(|v|references_variable(v,name)),
        Value::Array(a)=>a.iter().any(|v|references_variable(v,name)),_=>false,
    }
}
// Infer switches from measured, discrete control values. Both arms are
// fitted separately on fit works and tested on selection works in the
// ordinary numeric-law gate. No label from selection creates a condition.
fn switch_laws(ins:&[Field<'_>],samples:&[Sample<'_>],target:&[f64],base:&[(Value,Vec<f64>)],dimensionless:&[(Value,Vec<f64>)],budget:&mut Budget<'_>)->Result<(Vec<Candidate>,usize)>{
    let mut result=Vec::new();let mut tried=0usize;let mut searched=0usize;
    for field in ins.iter().filter(|f|matches!(f.kind,"boolean"|"integer"|"string")){
        let mut values=Vec::<Value>::new();
        for s in samples.iter().filter(|s|!s.selection){
            budget.charge(1,0)?;
            let v=typed(s.input,field)?;
            if !values.contains(v){values.push(v.clone());}
            if values.len()>MAX_SWITCHES{break;}
        }
        if values.len()<2||values.len()>MAX_SWITCHES{continue;}
        for value in values{
            if tried>=MAX_SWITCHES{return Ok((result,searched));}
            tried+=1;budget.branch()?;
            let membership=samples.iter().map(|s|Ok(typed(s.input,field)?==&value)).collect::<Result<Vec<bool>>>()?;
            let fit_counts=[false,true].map(|arm|samples.iter().zip(&membership).filter(|(s,m)|!s.selection&&**m==arm).count());
            let selection_counts=[false,true].map(|arm|samples.iter().zip(&membership).filter(|(s,m)|s.selection&&**m==arm).count());
            if fit_counts.iter().any(|n|*n<2)||selection_counts.contains(&0){continue;}
            let mut arms=Vec::new();
            for arm in [true,false]{
                let indices=membership.iter().enumerate().filter(|(_,m)|**m==arm).map(|(i,_)|i).collect::<Vec<_>>();
                let subset=indices.iter().map(|i|samples[*i]).collect::<Vec<_>>();
                let observed=indices.iter().map(|i|target[*i]).collect::<Vec<_>>();
                let project=|terms:&[(Value,Vec<f64>)]|terms.iter().map(|(expr,values)|(expr.clone(),indices.iter().map(|i|values[*i]).collect::<Vec<_>>())).collect::<Vec<_>>();
                let local_base=project(base);let local_factors=project(dimensionless);
                let (frontier,attempts)=numeric_frontier(&observed,&subset,&local_base,&local_factors,SWITCH_SEARCH,budget)?;
                searched+=attempts;
                // The first arm is chosen strictly by fit ranking; selection
                // values are predictions only and never select an arm.
                let Some(best)=frontier.into_iter().next()else{break;};
                arms.push((best,indices));
            }
            if arms.len()!=2{continue;}
            let mut predicted=vec![f64::NAN;samples.len()];
            for (candidate,indices) in &arms{for (i,v) in indices.iter().zip(&candidate.values){predicted[*i]=*v;}}
            let expr=json!({"op":"if","condition":{"op":"compare","operator":"eq","args":[input(field.path),constant(value)]},
                "then":arms[0].0.expr,"else":arms[1].0.expr});
            let fit=error(&predicted,target,samples,false);
            if fit.is_finite(){result.push(Candidate{expr,values:predicted,fit,complexity:arms[0].0.complexity+arms[1].0.complexity+4});}
        }
    }
    Ok((result,searched))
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
    // Preserve the established linear/compositional frontier before
    // introducing nonlinear bases. Expanded factors must not consume
    // every attempt of an older applicable native hypothesis.
    let (mut beam,attempted)=numeric_frontier(&target,samples,&base,&dimensionless,MAX_CANDIDATES,budget)?;
    expand_dimensionless(&mut dimensionless,samples,budget)?;
    if out.unit==&json!("1"){
        for (expr,values) in &dimensionless{if !base.iter().any(|(term,_)|term==expr){base.push((expr.clone(),values.clone()));}}
    }
    let (nonlinear,nonlinear_attempted)=numeric_frontier(&target,samples,&base,&dimensionless,NONLINEAR_CANDIDATES,budget)?;
    for c in nonlinear{if !beam.iter().any(|v|v.expr==c.expr){beam.push(c);}}
    let (switches,switch_attempted)=switch_laws(ins,samples,&target,&base,&dimensionless,budget)?;
    // The branch frontier is constructed using fit data only; preserve it
    // separately rather than letting an already-good scalar beam erase it.
    beam.extend(switches);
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
    Ok((best.expr.clone(),json!({"path":out.path,"kind":"continuous","attempted":attempted,"nonlinearSearchAttempts":nonlinear_attempted,"switchSearchAttempts":switch_attempted,"fitMaximumError":best.fit,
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

// Typed graph rewriting extends simple joins: remove or retain matched
// relations, replace affected neighborhoods while preserving unmatched
// rows, or append newly induced port-glued relations to the original graph.
// These ordinary collection terms are synthesized from fit observations;
// no selected sample or output graph is embedded as a rewrite table.
fn graph_rewrite_laws(out:&Field<'_>,ins:&[Field<'_>],samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<(Vec<Value>,usize,bool)>{
    if out.kind!="array"{return Ok((Vec::new(),0,false));}
    let mut terms=Vec::new();let mut attempted=0;
    for left in ins.iter().filter(|f|f.kind=="array"){
        for right in ins.iter().filter(|f|f.kind=="array"){
            for a in &left.row_ports{for b in &right.row_ports{
                if !compatible_ports(a,b){continue;}
                for mode in ["retain-matched","remove-matched","replace-matched","append-joined"]{
                    budget.check()?;
                    if matches!(mode,"replace-matched"|"append-joined")&&!same_type(left,out){continue;}
                    if attempted>=MAX_JOIN_ATTEMPTS||terms.len()>=32{return Ok((terms,attempted,true));}
                    attempted+=1;budget.branch()?;
                    let mut aligned:Vec<AlignedRow<'_>>=Vec::new();let mut admissible=true;
                    let mut untouched=0usize;let mut affected=0usize;
                    'fit:for sample in samples.iter().filter(|s|!s.selection){
                        let ls=typed(sample.input,left)?.as_array().ok_or("E_TYPE: rewrite left graph")?;
                        let rs=typed(sample.input,right)?.as_array().ok_or("E_TYPE: rewrite right graph")?;
                        let target=typed(sample.output,out)?.as_array().ok_or("E_TYPE: observed graph rewrite")?;
                        if ls.len()>256||rs.len()>256||target.len()>512||aligned.len()+target.len()>MAX_PAIRED_ROWS{admissible=false;break;}
                        budget.charge((ls.len()as u64).checked_mul(rs.len()as u64).and_then(|n|n.checked_add((ls.len()+rs.len())as u64+1)).ok_or("E_LIMIT: typed rewrite work")?,0)?;
                        let right_keys=rs.iter().map(|row|port_value(row,b)).collect::<Result<Vec<_>>>()?;
                        let mut index=0;
                        if mode=="append-joined"{
                            if target.len()<ls.len()||target[..ls.len()]!=ls[..]{admissible=false;break;}
                            index=ls.len();untouched+=ls.len();
                        }
                        for l in ls{
                            let key=port_value(l,a)?;
                            let matches=rs.iter().zip(&right_keys).filter(|(_,r)|key==**r).map(|(r,_)|r).collect::<Vec<_>>();
                            if matches!(mode,"retain-matched"|"remove-matched"){
                                let keep=if mode=="retain-matched"{!matches.is_empty()}else{matches.is_empty()};
                                if !keep{affected+=1;continue;}
                                let Some(y)=target.get(index)else{admissible=false;break 'fit;};
                                aligned.push((l,None,y));index+=1;untouched+=1;
                            }else if matches.is_empty(){
                                if mode=="replace-matched"{
                                    if target.get(index)!=Some(l){admissible=false;break 'fit;}
                                    index+=1;untouched+=1;
                                }
                            }else{
                                for r in matches{
                                    let Some(y)=target.get(index)else{admissible=false;break 'fit;};
                                    aligned.push((l,Some(r),y));index+=1;affected+=1;
                                }
                            }
                        }
                        if index!=target.len(){admissible=false;break;}
                    }
                    // Both a retained and affected neighborhood must have
                    // actual evidence before inferring this structural form.
                    if !admissible||aligned.is_empty()||untouched==0||affected==0{continue;}
                    let Some(body)=row_abstraction(&aligned,budget,0)?else{continue;};
                    let filter=json!({"op":"filter","value":input(right.path),"itemName":"joinedRow",
                        "body":{"op":"compare","operator":"eq","args":[variable_path("measuredRow",a.path),variable_path("joinedRow",b.path)]}});
                    let nonempty=json!({"op":"compare","operator":"gt","args":[{"op":"length","value":filter.clone()},constant(json!(0))]});
                    let term=if matches!(mode,"retain-matched"|"remove-matched"){
                        let condition=if mode=="retain-matched"{nonempty}else{json!({"op":"not","value":nonempty})};
                        let selected=json!({"op":"filter","value":input(left.path),"itemName":"measuredRow","body":condition});
                        json!({"op":"map","value":selected,"itemName":"measuredRow","body":body})
                    }else{
                        let mapped=json!({"op":"map","value":filter,"itemName":"joinedRow","body":body});
                        let inserted=if mode=="replace-matched"{
                            json!({"op":"if","condition":nonempty,"then":mapped,"else":{"op":"array","items":[variable_path("measuredRow","")]}})
                        }else{mapped};
                        let initial=if mode=="append-joined"{input(left.path)}else{constant(json!([]))};
                        json!({"op":"fold","value":input(left.path),"itemName":"measuredRow","accumulatorName":"rewriteResult",
                            "initial":initial,"body":{"op":"concat","args":[variable_path("rewriteResult",""),inserted]}})
                    };
                    if !terms.contains(&term){terms.push(term);}
                }
            }}
        }
    }
    Ok((terms,attempted,false))
}

// Compare the numeric state of a whole trajectory within the source's
// declared tolerance while requiring exact non-state content and shape.
fn exact_except(a:&Value,b:&Value,path:&str,hole:&str,budget:&mut Budget<'_>,depth:u32)->Result<bool>{
    budget.charge(1,0)?;
    if depth>budget.limits.depth.min(48){return Err("E_LIMIT: trajectory observation depth".into());}
    if path==hole{return Ok(true);}
    if !hole.strip_prefix(path).is_some_and(|p|p.starts_with('/')){return Ok(a==b);}
    match(a,b){
        (Value::Object(a),Value::Object(b))if a.len()==b.len()=>{
            for(k,v)in a{
                let Some(other)=b.get(k)else{return Ok(false);};
                if !exact_except(v,other,&format!("{path}/{}",escape(k)),hole,budget,depth+1)?{return Ok(false);}
            }Ok(true)
        },
        (Value::Array(a),Value::Array(b))if a.len()==b.len()=>{
            for(i,(v,w))in a.iter().zip(b).enumerate(){
                if !exact_except(v,w,&format!("{path}/{i}"),hole,budget,depth+1)?{return Ok(false);}
            }Ok(true)
        },_=>Ok(false)
    }
}
fn trajectory_residual(observed:&Value,predicted:&Value,t:&Temporal<'_>,budget:&mut Budget<'_>)->Result<Option<f64>>{
    let(Some(a),Some(b))=(observed.as_array(),predicted.as_array())else{return Ok(None);};
    if a.len()!=b.len(){return Ok(None);}
    let mut maximum=0.0f64;
    for (a,b) in a.iter().zip(b){
        budget.charge(1,0)?;
        let(Some(x),Some(y))=(a.pointer(t.state),b.pointer(t.state))else{return Ok(None);};
        let(Ok(x),Ok(y))=(numeric(x),numeric(y))else{return Ok(None);};
        let residual=(x-y).abs();
        if !residual.is_finite()||!exact_except(a,b,"",t.state,budget,0)?{return Ok(None);}
        maximum=maximum.max(residual);
    }
    Ok(Some(maximum))
}
fn measured_match(out:&Field<'_>,a:&Value,b:&Value,tolerance_scale:f64,budget:&mut Budget<'_>)->Result<bool>{
    if out.kind=="number"{return Ok((numeric(a)?-numeric(b)?).abs()<=tolerance_scale*out.tolerance);}
    if let Some(t)=&out.temporal{
        return Ok(trajectory_residual(a,b,t,budget)?.is_some_and(|error|error<=tolerance_scale*t.tolerance));
    }
    Ok(a==b)
}
// Construct the other native row roles from the observed schedule, and
// reserve the state port for the discovered recurrent operation.
fn temporal_row(pairs:&[AlignedRow<'_>],path:&str,hole:&str,budget:&mut Budget<'_>,depth:u32)->Result<Option<Value>>{
    if depth>budget.limits.depth.min(8)||pairs.is_empty(){return Ok(None);}
    budget.branch()?;
    if path==hole{return Ok(Some(variable_path("temporalNext","")));}
    if !hole.strip_prefix(path).is_some_and(|v|v.starts_with('/')){return row_abstraction(pairs,budget,depth);}
    let first=pairs[0].2;
    if let Some(fields)=first.as_object(){
        if pairs.iter().any(|(_,_,row)|row.as_object().is_none_or(|o|o.len()!=fields.len()||o.keys().ne(fields.keys()))){return Ok(None);}
        let mut result=Map::new();for key in fields.keys(){
            let children=pairs.iter().map(|(left,right,output)|(*left,*right,&output[key])).collect::<Vec<_>>();
            let Some(expr)=temporal_row(&children,&format!("{path}/{}",escape(key)),hole,budget,depth+1)?else{return Ok(None);};
            result.insert(key.clone(),expr);
        }return Ok(Some(json!({"op":"record","fields":result})));
    }
    if let Some(items)=first.as_array(){
        if pairs.iter().any(|(_,_,row)|row.as_array().is_none_or(|a|a.len()!=items.len())){return Ok(None);}
        let mut result=Vec::new();for index in 0..items.len(){
            let children=pairs.iter().map(|(left,right,output)|(*left,*right,&output[index])).collect::<Vec<_>>();
            let Some(expr)=temporal_row(&children,&format!("{path}/{index}"),hole,budget,depth+1)?else{return Ok(None);};result.push(expr);
        }return Ok(Some(json!({"op":"array","items":result})));
    }
    Ok(None)
}
fn temporal_laws(out:&Field<'_>,ins:&[Field<'_>],samples:&[Sample<'_>],budget:&mut Budget<'_>)->Result<(Vec<(Value,bool)>,usize)>{
    let Some(t)=&out.temporal else{return Ok((Vec::new(),0));};
    let initial=ins.iter().find(|f|f.path==t.initial&&f.kind=="number").ok_or("E_TYPE: temporal initial state input")?;
    let schedule=ins.iter().find(|f|f.path==t.schedule&&f.kind=="array").ok_or("E_TYPE: temporal schedule input")?;
    let state=out.row_ports.iter().find(|p|p.path==t.state&&p.kind=="number").ok_or("E_TYPE: temporal measured state port")?;
    if initial.semantic!=state.semantic||initial.unit!=state.unit{return Err("E_TYPE: temporal initial/output state semantics or units differ".into());}
    let time=t.time.map(|path|schedule.row_ports.iter().find(|p|p.path==path&&matches!(p.kind,"number"|"integer"))
        .ok_or("E_TYPE: declared numeric schedule time port")).transpose()?;
    let controls=schedule.row_ports.iter().filter(|p|p.kind=="number"&&((p.semantic==state.semantic&&p.unit==state.unit)||p.unit==&json!("1"))).collect::<Vec<_>>();
    let mut fitting=Vec::new();let mut previous=Vec::new();let mut target=Vec::new();
    let mut pairs=Vec::new();let mut features=vec![Vec::<f64>::new();controls.len()];
    let mut fit_trajectories=0usize;
    for sample in samples{
        let steps=typed(sample.input,schedule)?.as_array().ok_or("E_TYPE: ordered schedule")?;
        let observations=typed(sample.output,out)?.as_array().ok_or("E_TYPE: observed trajectory")?;
        if steps.len()!=observations.len(){return Err("E_EVIDENCE: actual schedule and trajectory must correspond one-to-one".into());}
        if steps.len()>MAX_PAIRED_ROWS{return Err("E_RESOURCE_EXHAUSTED: temporal observation steps".into());}
        // Time ordering is a declared input fact. It is not inferred from
        // similarity of output labels or a candidate-generated trajectory.
        if let Some(time)=time{
            let mut last=None;
            for step in steps{
                budget.charge(1,0)?;
                let current=numeric(port_value(step,time)?)?;
                if last.is_some_and(|v|current<=v){return Err("E_EVIDENCE: nonincreasing temporal schedule".into());}
                last=Some(current);
            }
        }
        if sample.selection||steps.is_empty(){continue;}
        fit_trajectories+=1;
        if fitting.len()+steps.len()>MAX_PAIRED_ROWS{return Err("E_RESOURCE_EXHAUSTED: temporal fitting frontier".into());}
        let mut prior=numeric(typed(sample.input,initial)?)?;
        for (step,observed) in steps.iter().zip(observations){
            budget.charge(controls.len()as u64+1,0)?;
            let next=numeric(port_value(observed,state)?)?;
            previous.push(prior);target.push(next);prior=next;
            for (p,values) in controls.iter().zip(&mut features){values.push(numeric(port_value(step,p)?)?);}
            pairs.push((step,None,observed));
            fitting.push(Sample{input:sample.input,output:sample.output,selection:false,id:sample.id,root:sample.root});
        }
    }
    if fit_trajectories<2||fitting.len()<3||!previous.iter().any(|x|*x!=previous[0]){return Ok((Vec::new(),0));}
    let Some(row)=temporal_row(&pairs,"",t.state,budget,0)?else{return Ok((Vec::new(),0));};
    let mut base=vec![(variable_path("temporalState","/previous"),previous.clone())];
    let mut dimensionless=Vec::new();
    if state.unit==&json!("1"){dimensionless.push((variable_path("temporalState","/previous"),previous));}
    for (control,values) in controls.iter().zip(features){
        let expression=variable_path("measuredRow",control.path);
        if control.semantic==state.semantic&&control.unit==state.unit{base.push((expression.clone(),values.clone()));}
        if control.unit==&json!("1"){dimensionless.push((expression,values));}
    }
    let(mut beam,attempted)=numeric_frontier(&target,&fitting,&base,&dimensionless,MAX_CANDIDATES,budget)?;
    expand_dimensionless(&mut dimensionless,&fitting,budget)?;
    if state.unit==&json!("1"){for (expr,values) in &dimensionless{if !base.iter().any(|(term,_)|term==expr){base.push((expr.clone(),values.clone()));}}}
    let(nonlinear,additional)=numeric_frontier(&target,&fitting,&base,&dimensionless,NONLINEAR_CANDIDATES,budget)?;
    for c in nonlinear{if !beam.iter().any(|v|v.expr==c.expr){beam.push(c);}}
    let attempted=attempted.checked_add(additional).ok_or("E_LIMIT: trajectory search attempts")?;
    // No teacher forcing after construction: each returned state is fed
    // into the next step. Selection never supplies an intermediate state.
    let mut result=Vec::new();
    for candidate in beam{
        if candidate.fit>t.tolerance{continue;}
        let rollout=json!({"op":"fold","value":input(schedule.path),"itemName":"measuredRow","accumulatorName":"temporalState",
            "initial":{"op":"record","fields":{"previous":input(initial.path),"rows":constant(json!([]))}},
            "body":{"op":"let","bindings":[{"name":"temporalNext","value":candidate.expr}],
                "body":{"op":"record","fields":{"previous":variable_path("temporalNext",""),
                    "rows":{"op":"concat","args":[variable_path("temporalState","/rows"),{"op":"array","items":[row.clone()]}]}}}}});
        let recurrence=references_variable(&candidate.expr,"temporalState");
        result.push((json!({"op":"get","value":rollout,"path":"/rows"}),recurrence));
    }
    Ok((result,attempted))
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
    let mut join_attempted=0;let mut join_capped=false;let mut rewrite_attempted=0;let mut rewrite_capped=false;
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
        let(rewrites,attempts,capped)=graph_rewrite_laws(out,ins,samples,budget)?;
        rewrite_attempted=attempts;rewrite_capped=capped;
        for term in rewrites{if !hypotheses.contains(&term)&&hypotheses.len()<192{hypotheses.push(term);}}
    }
    let(temporal,temporal_attempted)=temporal_laws(out,ins,samples,budget)?;
    // Keep stateless explanations as alternatives, but record separately
    // which hypotheses actually exercise a discovered transition.
    let temporal_terms=temporal.iter().filter(|(_,recurrent)|*recurrent).map(|(term,_)|term.clone()).collect::<Vec<_>>();
    for (term,_) in temporal{if !hypotheses.contains(&term){hypotheses.push(term);}}
    let mut candidates=Vec::new();let mut rejected=Vec::new();let mut trajectory_replays=Vec::new();let mut recurrent_survivors=Vec::new();
    let witness_cap=budget.limits.memory_bytes/4;let mut witness_extent=0u64;
    for expr in hypotheses{
        budget.branch()?;
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":expr});
        let recurrent=temporal_terms.contains(&expr);
        let mut counterexamples=Vec::new();let mut residuals=Vec::new();
        let cap=budget.limits.memory_bytes/4;
        for (sample,expected) in samples.iter().zip(&target){
            let actual=budget.with_memory_cap(cap,|b|super::execute(&program,sample.input,b,&mut |_,_,_,_|Err("E_EFFECT: relational law cannot call a host".into())));
            match actual{
                Ok(v)=>{
                    if let Some(t)=&out.temporal{
                        let residual=trajectory_residual(expected,&v,t,budget)?;
                        residuals.push(json!({"observation":sample.id,"root":sample.root,"partition":if sample.selection{"selection"}else{"fit"},"rolloutMaximumError":residual}));
                    }
                    if !measured_match(out,expected,&v,1.0,budget)?{counterexamples.push(json!({"observation":sample.id,"root":sample.root,"partition":if sample.selection{"selection"}else{"fit"},"reason":"nonmatching-output"}));}
                },
                Err(e)if ["E_PATH","E_TYPE","E_NUMERIC","E_RANGE"].iter().any(|prefix|e.to_string().starts_with(*prefix))=>counterexamples.push(json!({"observation":sample.id,"root":sample.root,"partition":if sample.selection{"selection"}else{"fit"},"reason":"unsupported-row-domain"})),
                Err(e)=>return Err(e)
            }
        }
        let accepted=counterexamples.is_empty();
        let witness=json!({"body":expr,"counterexamples":counterexamples,"trajectoryResiduals":residuals,"transitionHypothesis":recurrent});
        // Account the retained expression, diagnostic and duplicated
        // alternative/recurrent views before extending the frontier.
        let extent=value_bytes(&witness,witness_cap,0)?.checked_mul(3).ok_or("E_LIMIT: induction witness extent")?;
        witness_extent=witness_extent.checked_add(extent).filter(|n|*n<=witness_cap).ok_or("E_RESOURCE_EXHAUSTED: induction witness frontier")?;
        budget.charge(extent.div_ceil(32)+1,0)?;
        if accepted{
            if out.temporal.is_some(){trajectory_replays.push(witness);}
            if recurrent{recurrent_survivors.push(expr.clone());}
            candidates.push(expr);
        }else{rejected.push(witness);}
    }
    let best=if out.temporal.is_some(){recurrent_survivors.first().or_else(||candidates.first())}else{candidates.first()}
        .ok_or("E_UNIDENTIFIED: no typed structural mapping explains every observed fragment")?.clone();
    let transition_supported=!recurrent_survivors.is_empty();
    let stateless_alternative=candidates.iter().any(|term|!recurrent_survivors.contains(term));
    Ok((best,json!({"path":out.path,"kind":"structural","alternatives":candidates,"rejected":rejected,
        "joinAttempts":join_attempted,"joinFrontierCapped":join_capped,"graphRewriteAttempts":rewrite_attempted,"graphRewriteFrontierCapped":rewrite_capped,"temporalAttempts":temporal_attempted,
        "trajectoryReplays":trajectory_replays,"temporalScope":out.temporal.as_ref().map(|t|json!({"initial":t.initial,"schedule":t.schedule,"state":t.state,"scheduleTime":t.time,"tolerance":t.tolerance,"causalIdentification":false,
            "transitionSupported":transition_supported,"statelessAlternativeSurvives":stateless_alternative,"recurrenceIdentified":false})),
        "searchComplete":false,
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
// An observed controlled contrast is different from substituting a feature
// in the discovered model. Only exact source-declared pairs with measured
// outcomes and an unchanged remainder of the complete contract input enter
// this witness. It remains source-scoped, not proof of an unrestricted causal
// graph or an independent release evaluation.
fn controlled_input_paths(baseline:&Value,intervention:&Value,paths:&[Value],ins:&[Field<'_>],budget:&mut Budget<'_>)->Result<Vec<String>>{
    if paths.is_empty()||paths.len()>MAX_FIELDS{return Err("E_EVIDENCE: bounded controlled intervention paths".into());}
    let mut patched=baseline.clone();let mut changed=BTreeSet::<String>::new();
    for p in paths{
        budget.branch()?;
        let path=p.as_str().ok_or("E_EVIDENCE: controlled input path")?;
        let field=ins.iter().find(|f|f.path==path).ok_or("E_EVIDENCE: intervention outside measured input fields")?;
        if changed.iter().any(|old|old==path||path.starts_with(&format!("{old}/"))||old.starts_with(&format!("{path}/"))){
            return Err("E_EVIDENCE: overlapping controlled intervention paths".into());
        }
        let a=typed(baseline,field)?;let z=typed(intervention,field)?;
        if a==z{return Err("E_EVIDENCE: declared intervention did not change measured input".into());}
        *patched.pointer_mut(path).ok_or("E_PATH: controlled intervention binding")?=z.clone();
        changed.insert(path.into());
    }
    if &patched!=intervention{return Err("E_EVIDENCE: uncontrolled input difference outside declared intervention".into());}
    Ok(changed.into_iter().collect())
}
fn controlled_contrasts(declarations:&[(&str,&Value)],sample_works:&BTreeMap<&str,&str>,samples:&[Sample<'_>],
    ins:&[Field<'_>],outs:&[Field<'_>],program:&Value,replay_limit:u64,budget:&mut Budget<'_>)->Result<Vec<Value>>{
    let mut witnesses=Vec::new();let mut seen=BTreeSet::new();
    for (root,d) in declarations{
        budget.branch()?;
        let id=operative::field(d,"id")?;let baseline=operative::field(d,"baseline")?;let intervention=operative::field(d,"intervention")?;
        let work=operative::field(d,"sourceWork")?;let measurement_receipt=operative::field(d,"measurementReceipt")?;
        if id.is_empty()||work.is_empty()||measurement_receipt.is_empty()||baseline==intervention||!seen.insert((*root,id)){
            return Err("E_EVIDENCE: unique source-scoped measured intervention".into());
        }
        let a=samples.iter().find(|s|s.id==baseline&&s.root==*root).ok_or("E_EVIDENCE: exact intervention baseline observation")?;
        let z=samples.iter().find(|s|s.id==intervention&&s.root==*root).ok_or("E_EVIDENCE: exact intervention outcome observation")?;
        if a.selection!=z.selection||sample_works.get(a.id).copied()!=Some(work)||sample_works.get(z.id).copied()!=Some(work){
            return Err("E_EVIDENCE: controlled pair crosses a work or fit/selection partition".into());
        }
        let paths=d["changedInputs"].as_array().ok_or("E_EVIDENCE: measured controlled input roles")?;
        let changed=controlled_input_paths(a.input,z.input,paths,ins,budget)?;
        let replay=|sample:&Sample<'_>,budget:&mut Budget<'_>|budget.with_memory_cap(replay_limit,|b|
            super::execute(program,sample.input,b,&mut |_,_,_,_|Err("E_EFFECT: induced program cannot call a host".into())));
        let prediction_a=replay(a,budget)?;let prediction_z=replay(z,budget)?;
        let mut outcomes=Vec::new();let mut supports=true;
        for out in outs{
            budget.branch()?;
            let measured_a=typed(a.output,out)?;let measured_z=typed(z.output,out)?;
            let predicted_a=typed(&prediction_a,out)?;let predicted_z=typed(&prediction_z,out)?;
            let compatible=measured_match(out,measured_a,predicted_a,1.0,budget)?&&measured_match(out,measured_z,predicted_z,1.0,budget)?;
            supports&=compatible;
            if out.kind=="number"{
                let observed_delta=numeric(measured_z)?-numeric(measured_a)?;
                let predicted_delta=numeric(predicted_z)?-numeric(predicted_a)?;
                if !observed_delta.is_finite()||!predicted_delta.is_finite(){return Err("E_NUMERIC: non-finite observed controlled effect".into());}
                let delta_error=(observed_delta-predicted_delta).abs();
                let within=delta_error.is_finite()&&delta_error<=2.0*out.tolerance;
                supports&=within;
                outcomes.push(json!({"path":out.path,"unit":out.unit,"observedDelta":observed_delta,
                    "predictedDelta":predicted_delta,"maximumContrastError":2.0*out.tolerance,
                    "contrastError":delta_error,"supported":compatible&&within}));
            }else{
                let observed_changed=!measured_match(out,measured_a,measured_z,2.0,budget)?;
                let predicted_changed=!measured_match(out,predicted_a,predicted_z,2.0,budget)?;
                outcomes.push(json!({"path":out.path,"observedChangedBeyondTolerance":observed_changed,
                    "predictedChangedBeyondTolerance":predicted_changed,"supported":compatible,
                    "observedBaseline":operative::digest("mechanism-observed-contrast",measured_a)?,
                    "observedIntervention":operative::digest("mechanism-observed-contrast",measured_z)?,
                    "predictedBaseline":operative::digest("mechanism-predicted-contrast",predicted_a)?,
                    "predictedIntervention":operative::digest("mechanism-predicted-contrast",predicted_z)?}));
            }
        }
        witnesses.push(json!({"id":id,"root":root,"sourceWork":work,"measurementReceipt":measurement_receipt,
            "partition":if a.selection{"selection"}else{"fit"},"baseline":baseline,"intervention":intervention,
            "changedInputs":changed,"allOtherInputsExactlyMatched":true,"outcomes":outcomes,"supported":supports,
            "status":"source-attested-observed-controlled-contrast","causalIdentification":false,"independentReleaseVerification":false}));
    }
    Ok(witnesses)
}
pub(super) fn induce(evidence:&Value,id:&str,derivative:&str,contract:&Value,budget:&mut Budget<'_>)->Result<Value>{
    if contract["effects"]!=json!([])||contract["owner_revision"]!="self"||contract["numeric_policy"]!="strict-reference-v1"{
        return Err("E_PERMISSION: mechanism induction requires a pure self-owned native contract".into());
    }
    let typed_contract:Contract=serde_json::from_value(contract.clone())?;
    let sources=evidence.as_array().filter(|s|s.len()<=MAX_SAMPLES).ok_or("E_LIMIT: induction evidence frontier")?;
    let mut samples=Vec::new();let mut declaration:Option<(&Value,&Value)>=None;
    let mut sample_works=BTreeMap::new();let mut controlled_declarations=Vec::new();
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
            sample_works.insert(name,work);
            samples.push(Sample{input,output,selection,id:name,root});
        }
        if let Some(declared)=package.get("controlledInterventions"){
            let declarations=declared.as_array().ok_or("E_EVIDENCE: declared controlled measurements")?;
            if controlled_declarations.len().saturating_add(declarations.len())>MAX_SAMPLES{
                return Err("E_RESOURCE_EXHAUSTED: controlled intervention frontier".into());
            }
            controlled_declarations.extend(declarations.iter().map(|d|(root,d)));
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
                if !measured_match(f,a,b,2.0,budget)?{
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
            if !measured_match(f,observed,predicted,1.0,budget)?{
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
    let controlled=controlled_contrasts(&controlled_declarations,&sample_works,&samples,&ins,&outs,&result,replay_limit,budget)?;
    // A real source-attested contrast that refutes this hypothesis must
    // prevent admission, not be relegated to a descriptive warning.
    if controlled.iter().any(|w|w["supported"]!=true){return Err("E_FALSIFIED: measured controlled contrast refutes the induced mechanism".into());}
    result["induction"]=json!({"schema":"asterion.induced-mechanism/1","mechanism":id,"derivative":derivative,
        "sourceRoots":roots,"sourceWorkPartitions":group_split,"measurements":witnesses,"constructionReplays":replays,
        "counterfactuals":interventions,"observedControlledContrasts":controlled,"independentlyAccepted":false,"canonicalWrite":false,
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
    #[test]
    fn typed_rewrite_removes_only_relations_with_matched_port_on_new_graph()->Result<()>{
        let d=json!([
            {"path":"/edges","kind":"array","semanticType":"edges","unit":"1","rowPorts":[{"path":"/to","kind":"string","semanticType":"node-reference","unit":"1"}]},
            {"path":"/removed","kind":"array","semanticType":"deleted-nodes","unit":"1","rowPorts":[{"path":"/id","kind":"string","semanticType":"node-reference","unit":"1"}]}
        ]);
        let output=json!([{"path":"/remaining","kind":"array","semanticType":"edges","unit":"1"}]);
        let ins=fields(&d,false)?;let outs=fields(&output,true)?;
        let inputs=[
            json!({"edges":[{"from":"a","to":"b"},{"from":"a","to":"c"}],"removed":[{"id":"b"}]}),
            json!({"edges":[{"from":"d","to":"e"},{"from":"f","to":"g"},{"from":"e","to":"h"}],"removed":[{"id":"g"}]}),
            json!({"edges":[{"from":"i","to":"j"},{"from":"k","to":"l"},{"from":"m","to":"n"}],"removed":[{"id":"j"},{"id":"n"}]})
        ];
        let outputs=[
            json!({"remaining":[{"from":"a","to":"c"}]}),
            json!({"remaining":[{"from":"d","to":"e"},{"from":"e","to":"h"}]}),
            json!({"remaining":[{"from":"k","to":"l"}]})
        ];
        let names=["fit-a","fit-b","selection-a"];
        let samples=(0..3).map(|i|Sample{input:&inputs[i],output:&outputs[i],selection:i==2,id:names[i],root:names[i]}).collect::<Vec<_>>();
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(operative::Limits{work:100_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let (body,witness,variable)=structural_law(&outs[0],&ins,&samples,&mut budget)?;
        assert!(variable);assert!(witness["graphRewriteAttempts"].as_u64().unwrap_or(0)>0);
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":body});
        let actual=super::super::execute(&program,&inputs[2],&mut budget,&mut |_,_,_,_|Err("unexpected host call".into()))?;
        assert_eq!(actual,outputs[2]["remaining"]);Ok(())
    }
    #[test]
    fn controlled_pair_rejects_an_unmeasured_context_change()->Result<()>{
        let declaration=json!([{"path":"/force","kind":"number","semanticType":"force","unit":"N"}]);
        let ins=fields(&declaration,false)?;
        let a=json!({"force":1,"context":"same"});
        let b=json!({"force":2,"context":"same"});
        let confounded=json!({"force":2,"context":"different"});
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(operative::Limits{work:10_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let paths=vec![json!("/force")];
        assert_eq!(controlled_input_paths(&a,&b,&paths,&ins,&mut budget)?,vec!["/force".to_owned()]);
        assert!(controlled_input_paths(&a,&confounded,&paths,&ins,&mut budget).is_err());
        Ok(())
    }
    #[test]
    fn recurrent_transition_is_selected_by_free_rollout_not_teacher_forcing()->Result<()>{
        let input_declaration=json!([
            {"path":"/initial","kind":"number","semanticType":"position","unit":"m"},
            {"path":"/steps","kind":"array","semanticType":"controls","unit":"1",
                "rowPorts":[{"path":"/forceStep","kind":"number","semanticType":"position","unit":"m"},
                    {"path":"/time","kind":"number","semanticType":"time","unit":"s"}]}
        ]);
        let output_declaration=json!([{"path":"/trajectory","kind":"array","semanticType":"position-trajectory","unit":"1",
            "rowPorts":[{"path":"/position","kind":"number","semanticType":"position","unit":"m"}],
            "temporal":{"initial":"/initial","schedule":"/steps","state":"/position","scheduleTime":"/time","tolerance":1e-8}}]);
        let ins=fields(&input_declaration,false)?;let outs=fields(&output_declaration,true)?;
        let inputs=[
            json!({"initial":2,"steps":[{"forceStep":3,"time":1},{"forceStep":4,"time":2}]}),
            json!({"initial":-2,"steps":[{"forceStep":1,"time":1},{"forceStep":-3,"time":2},{"forceStep":2,"time":3}]}),
            json!({"initial":1,"steps":[{"forceStep":-1,"time":1},{"forceStep":1,"time":2},{"forceStep":3,"time":3},{"forceStep":-2,"time":4}]})
        ];
        let outputs=[
            json!({"trajectory":[{"position":5,"time":1},{"position":9,"time":2}]}),
            json!({"trajectory":[{"position":-1,"time":1},{"position":-4,"time":2},{"position":-2,"time":3}]}),
            json!({"trajectory":[{"position":0,"time":1},{"position":1,"time":2},{"position":4,"time":3},{"position":2,"time":4}]})
        ];
        let names=["fit-a","fit-b","selection-a"];
        let samples=(0..3).map(|i|Sample{input:&inputs[i],output:&outputs[i],selection:i==2,id:names[i],root:names[i]}).collect::<Vec<_>>();
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(operative::Limits{work:100_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let(body,witness,variable)=structural_law(&outs[0],&ins,&samples,&mut budget)?;
        assert!(variable);assert!(witness["temporalAttempts"].as_u64().unwrap_or(0)>0);
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":body});
        let actual=super::super::execute(&program,&inputs[2],&mut budget,&mut |_,_,_,_|Err("unexpected host call".into()))?;
        assert!(measured_match(&outs[0],&outputs[2]["trajectory"],&actual,1.0,&mut budget)?);
        Ok(())
    }

}
