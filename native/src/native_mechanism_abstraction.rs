//! Typed least-general-generalization of actual discovered numerical terms.
//! This operates on the emitted native AST, never on a description of a
//! mechanism. It retains arithmetic heads and operand order, abstracts
//! compatible measured leaves only, and proves exact expansion before any
//! portable function is installed. No independent quality claim is made.
use super::*;

const PREFIX:&str="induction.abstraction.";
const MAX_HOLES:usize=32;
const MAX_ATTEMPTS:usize=1024;
#[derive(Clone)]
struct Hole{left:Value,right:Value,kind:Value}
#[derive(Clone)]
struct Proposal{body:Value,holes:Vec<Hole>,members:Vec<(String,Value)>,saving:usize}
fn leaf_type(term:&Value,inputs:&[Field<'_>])->Option<Value>{
    match term["op"].as_str()?{
        "input" if term.as_object()?.len()==2=>{
            let path=term["path"].as_str()?;
            let field=inputs.iter().find(|f|f.path==path&&f.kind=="number")?;
            Some(json!({"kind":"measured-numeric-port","semanticType":field.semantic,"unit":field.unit}))
        },
        "const" if term.as_object()?.len()==2=>{
            let value=&term["value"];numeric(value).ok()?;
            Some(json!({"kind":"numeric-literal","representation":if value.is_f64(){"real"}else if value.is_i64(){"signed"}else{"unsigned"}}))
        },
        _=>None,
    }
}
fn arithmetic(term:&Value)->Option<(&str,&Vec<Value>)>{
    if term["op"]!="arithmetic"||term.as_object()?.len()!=3{return None;}
    let operator=term["operator"].as_str()?;
    // Only strictly evaluated numerical operations; no scopes, lazy
    // branches, host calls or potentially observable effects.
    if !matches!(operator,"add"|"sub"|"mul"|"div"|"min"|"max"|"pow"|"abs"|"sqrt"|"sin"|"cos"|"exp"|"log"){return None;}
    let args=term["args"].as_array()?;
    (!args.is_empty()&&args.len()<=16).then_some((operator,args))
}
fn generalize(left:&Value,right:&Value,inputs:&[Field<'_>],holes:&mut Vec<Hole>,b:&mut Budget<'_>,depth:u32)->Result<Option<Value>>{
    b.branch()?;
    if depth>b.limits.depth.min(32){return Ok(None);}
    if let (Some(a),Some(z))=(leaf_type(left,inputs),leaf_type(right,inputs)){
        if a!=z{return Ok(None);}
        if left==right{return Ok(Some(left.clone()));}
        let index=if let Some(index)=holes.iter().position(|h|h.left==*left&&h.right==*right&&h.kind==a){index}else{
            if holes.len()>=MAX_HOLES{return Ok(None);}
            holes.push(Hole{left:left.clone(),right:right.clone(),kind:a});holes.len()-1
        };
        return Ok(Some(json!({"op":"var","name":format!("measured{index}")})));
    }
    let (Some((a,aa)),Some((z,za)))=(arithmetic(left),arithmetic(right))else{return Ok(None);};
    if a!=z||aa.len()!=za.len(){return Ok(None);}
    let mut args=Vec::new();
    for (x,y) in aa.iter().zip(za){
        let Some(term)=generalize(x,y,inputs,holes,b,depth+1)?else{return Ok(None);};args.push(term);
    }
    Ok(Some(ar(a,args)))
}
fn match_term(pattern:&Value,term:&Value,inputs:&[Field<'_>],holes:&[Hole],args:&mut [Option<Value>],b:&mut Budget<'_>,depth:u32)->Result<bool>{
    b.branch()?;
    if depth>b.limits.depth.min(32){return Ok(false);}
    if pattern["op"]=="var"{
        let index=pattern["name"].as_str().and_then(|s|s.strip_prefix("measured")).and_then(|s|s.parse::<usize>().ok())
            .filter(|i|*i<holes.len()).ok_or("E_INTEGRITY: inferred abstraction parameter")?;
        if leaf_type(term,inputs).as_ref()!=Some(&holes[index].kind){return Ok(false);}
        if let Some(old)=&args[index]{return Ok(old==term);}
        args[index]=Some(term.clone());return Ok(true);
    }
    if let Some((operator,children))=arithmetic(pattern){
        let Some((actual,values))=arithmetic(term)else{return Ok(false);};
        if operator!=actual||children.len()!=values.len(){return Ok(false);}
        for (x,y) in children.iter().zip(values){
            if !match_term(x,y,inputs,holes,args,b,depth+1)?{return Ok(false);}
        }
        Ok(true)
    }else{Ok(pattern==term)}
}
fn weight(v:&Value,b:&mut Budget<'_>)->Result<usize>{
    let bytes=value_bytes(v,b.limits.memory_bytes,0)?;
    if bytes>b.limits.memory_bytes/8{return Err("E_RESOURCE_EXHAUSTED: abstraction term extent".into());}
    b.charge(bytes.div_ceil(8)+1,0)?;
    Ok(serde_json::to_vec(v)?.len())
}
fn function_body(body:&Value,holes:usize)->Value{
    json!({"parameters":(0..holes).map(|i|format!("measured{i}")).collect::<Vec<_>>(),"body":body})
}
fn call(name:&str,args:Vec<Value>)->Value{json!({"op":"call","name":name,"args":args})}

pub(super) fn mine(laws:&BTreeMap<String,Value>,outputs:&[Field<'_>],inputs:&[Field<'_>],b:&mut Budget<'_>)->Result<(BTreeMap<String,Value>,Value,Value)>{
    let mut factored=laws.clone();let mut functions=Map::new();let mut witnesses=Vec::new();
    let numeric=outputs.iter().filter(|f|f.kind=="number"&&laws.get(f.path).is_some_and(|v|arithmetic(v).is_some())).collect::<Vec<_>>();
    let mut covered=BTreeSet::<String>::new();let mut attempts=0usize;
    loop{
        let mut best:Option<Proposal>=None;
        let name=format!("{PREFIX}{}",functions.len());
        for (i,left) in numeric.iter().enumerate(){
            if covered.contains(left.path){continue;}
            for right in &numeric[i+1..]{
                if covered.contains(right.path)||!same_type(left,right){continue;}
                if attempts>=MAX_ATTEMPTS{break;}
                attempts+=1;b.branch()?;
                let mut holes=Vec::new();
                let Some(body)=generalize(&laws[left.path],&laws[right.path],inputs,&mut holes,b,0)?else{continue;};
                // Exact repeated terms may have no varying leaves; they
                // still benefit from a nullary owned abstraction.
                let function=function_body(&body,holes.len());
                let mut before=0usize;let mut after=weight(&json!({(name.clone()):function}),b)?;
                let mut members=Vec::new();
                for candidate in &numeric{
                    if covered.contains(candidate.path)||!same_type(left,candidate){continue;}
                    let mut args=vec![None;holes.len()];
                    if !match_term(&body,&laws[candidate.path],inputs,&holes,&mut args,b,0)?{continue;}
                    let Some(args)=args.into_iter().collect::<Option<Vec<_>>>()else{continue;};
                    let invocation=call(&name,args);
                    before=before.checked_add(weight(&laws[candidate.path],b)?).ok_or("E_LIMIT: actual abstraction size")?;
                    after=after.checked_add(weight(&invocation,b)?).ok_or("E_LIMIT: actual abstraction size")?;
                    members.push((candidate.path.to_owned(),invocation));
                }
                if members.len()<2||before<=after{continue;}
                let saving=before-after;
                if best.as_ref().is_none_or(|old|saving>old.saving){
                    best=Some(Proposal{body,holes,members,saving});
                }
            }
        }
        let Some(best)=best else{break;};
        let function=function_body(&best.body,best.holes.len());
        let mut rows=Vec::new();
        for (path,invocation) in best.members{
            covered.insert(path.clone());
            rows.push(json!({"output":path,"expandedDigest":operative::digest("induced-abstraction-expanded-term",&laws[&path])?,
                "callDigest":operative::digest("induced-abstraction-call",&invocation)?}));
            factored.insert(path,invocation);
        }
        witnesses.push(json!({"function":name,"bodyDigest":operative::digest("induced-abstraction-function",&function)?,
            "typedParameters":best.holes.iter().map(|h|&h.kind).collect::<Vec<_>>(),
            "callSites":rows,"serializedBytesSaved":best.saving,"exactExpansion":true,"independentAcceptance":false}));
        functions.insert(name,function);
        if attempts>=MAX_ATTEMPTS||functions.len()>=24{break;}
    }
    Ok((factored,Value::Object(functions),json!({"schema":"asterion.native-induced-abstractions/1","attempts":attempts,
        "boundedFrontier":attempts>=MAX_ATTEMPTS,"functions":witnesses,"independentAcceptance":false})))
}
fn expand_function(value:&Value,arguments:&BTreeMap<String,&Value>,b:&mut Budget<'_>,depth:u32)->Result<Value>{
    b.charge(1,0)?;
    if depth>b.limits.depth.min(64){return Err("E_RESOURCE_EXHAUSTED: abstraction expansion depth".into());}
    match value["op"].as_str(){
        Some("var") if value.as_object().is_some_and(|m|m.len()==2)=>{
            let name=operative::field(value,"name")?;
            let argument=arguments.get(name).ok_or("E_INTEGRITY: unbound typed abstraction parameter")?;
            if !matches!(argument["op"].as_str(),Some("const"|"input"))||argument.as_object().is_none_or(|m|m.len()!=2){
                return Err("E_INTEGRITY: abstraction argument is not an exact measured leaf".into());
            }
            Ok((**argument).clone())
        },
        Some("const"|"input") if value.as_object().is_some_and(|m|m.len()==2)=>Ok(value.clone()),
        _=>{
            let (operator,children)=arithmetic(value).ok_or("E_INTEGRITY: abstraction contains an unapproved operation or lexical scope")?;
            let mut args=Vec::new();for child in children{args.push(expand_function(child,arguments,b,depth+1)?);}
            Ok(ar(operator,args))
        }
    }
}
fn expand_tree(value:&Value,functions:&Value,used:&mut BTreeSet<String>,b:&mut Budget<'_>,depth:u32,remaining:&mut u64)->Result<Value>{
    b.charge(1,0)?;
    if depth>b.limits.depth.min(96){return Err("E_RESOURCE_EXHAUSTED: expanded native term depth".into());}
    *remaining=remaining.checked_sub(1).ok_or("E_RESOURCE_EXHAUSTED: expanded abstraction node frontier")?;
    if value["op"]=="const"{return Ok(value.clone());}
    if value["op"]=="call"{
        let name=operative::field(value,"name")?;
        if !name.starts_with(PREFIX){return Err("E_INTEGRITY: unknown function in induced law".into());}
        let function=functions.get(name).ok_or("E_INTEGRITY: induced abstraction closure missing")?;
        let params=function["parameters"].as_array().filter(|v|v.len()<=MAX_HOLES).ok_or("E_INTEGRITY: abstraction arity")?;
        let args=value["args"].as_array().filter(|v|v.len()==params.len()).ok_or("E_INTEGRITY: exact abstraction invocation arity")?;
        let mut arguments=BTreeMap::new();
        for (param,arg) in params.iter().zip(args){
            if arguments.insert(param.as_str().ok_or("E_INTEGRITY: abstraction parameter name")?.to_owned(),arg).is_some(){
                return Err("E_INTEGRITY: duplicate abstraction parameter".into());
            }
        }
        let expanded=expand_function(&function["body"],&arguments,b,depth+1)?;
        let bytes=value_bytes(&expanded,b.limits.memory_bytes,0)?;
        *remaining=remaining.checked_sub(bytes.div_ceil(32)).ok_or("E_RESOURCE_EXHAUSTED: expanded abstraction extent")?;
        used.insert(name.to_owned());return Ok(expanded);
    }
    match value{
        Value::Object(map)=>{
            let mut out=Map::new();
            for (key,child) in map{out.insert(key.clone(),expand_tree(child,functions,used,b,depth+1,remaining)?);}
            Ok(Value::Object(out))
        },
        Value::Array(rows)=>Ok(Value::Array(rows.iter().map(|row|expand_tree(row,functions,used,b,depth+1,remaining)).collect::<Result<Vec<_>>>()?)),
        _=>Ok(value.clone())
    }
}
pub(super) fn expand(program:&Value,b:&mut Budget<'_>)->Result<Value>{
    let functions=program["functions"].as_object().filter(|m|m.len()<=24).ok_or("E_INTEGRITY: bounded owned abstraction catalog")?;
    if functions.is_empty(){return Ok(program["body"].clone());}
    let mut used=BTreeSet::new();let mut remaining=(b.limits.memory_bytes/128).min(1_000_000);
    let result=expand_tree(&program["body"],&program["functions"],&mut used,b,0,&mut remaining)?;
    if used.len()!=functions.len(){return Err("E_INTEGRITY: unused abstraction masquerades as operative competence".into());}
    value_bytes(&result,b.limits.memory_bytes/4,0)?;Ok(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn repeated_typed_terms_emit_actual_reusable_calls_and_expand_exactly()->Result<()>{
        let declaration=json!([{"path":"/x","kind":"number","semanticType":"length","unit":"1"},
            {"path":"/y","kind":"number","semanticType":"length","unit":"1"}]);
        let output=json!([{"path":"/a","kind":"number","semanticType":"length","unit":"1","tolerance":0.0},
            {"path":"/b","kind":"number","semanticType":"length","unit":"1","tolerance":0.0}]);
        let ins=fields(&declaration,false)?;let outs=fields(&output,true)?;
        let expression=|path:&str|{let mut term=input(path);for i in 0..12{term=ar("add",vec![ar("mul",vec![term,constant(json!(2.0))]),constant(json!(i as f64))]);}term};
        let laws=BTreeMap::from([("/a".to_owned(),expression("/x")),("/b".to_owned(),expression("/y"))]);
        let cancel=std::sync::atomic::AtomicBool::new(false);
        let mut b=Budget::new(operative::Limits{work:10_000_000,depth:128,memory_bytes:64<<20,..Default::default()},&cancel);
        let (terms,functions,witness)=mine(&laws,&outs,&ins,&mut b)?;
        assert_eq!(functions.as_object().unwrap().len(),1);assert!(!witness["functions"].as_array().unwrap().is_empty());
        let program=json!({"body":{"op":"record","fields":{"a":terms["/a"],"b":terms["/b"]}},"functions":functions});
        assert_eq!(expand(&program,&mut b)?,json!({"op":"record","fields":{"a":laws["/a"],"b":laws["/b"]}}));
        Ok(())
    }
}
