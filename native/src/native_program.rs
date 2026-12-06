//! Bounded reference interpreter for a file-owned typed term program.
//! This is generic computation: all domain productions, predicates, graph
//! rules, constraints and semantic mappings are immutable file content. The
//! interpreter cannot open a path, acquire data, publish, or fit a receiver.
use crate::{operative::{self,Budget,contracts::{self,Truth}},Result};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use unicode_normalization::UnicodeNormalization;
use sha2::{Digest,Sha256};
type Scope=BTreeMap<String,Value>;
pub type NativeCall<'a>=dyn FnMut(u32,&Value,u64)->Result<(Value,u64)>+'a;

fn name<'a>(v:&'a Value,k:&str)->Result<&'a str>{operative::field(v,k)}
fn list(v:&Value)->Result<&Vec<Value>>{v.as_array().ok_or_else(||"E_TYPE: program list".into())}
fn boolean(v:&Value)->Result<bool>{v.as_bool().ok_or_else(||"E_TYPE: explicit program boolean".into())}
fn numeric(v:&Value)->Result<f64>{
    if v.as_i64().is_some_and(|n|n.unsigned_abs()>9_007_199_254_740_992)||v.as_u64().is_some_and(|n|n>9_007_199_254_740_992){
        return Err("E_NUMERIC: integer cannot enter binary64 arithmetic without a typed conversion".into());
    }
    v.as_f64().filter(|x|x.is_finite()).ok_or_else(||"E_TYPE: finite program number".into())
}
fn finite(x:f64)->Result<Value>{if !x.is_finite(){return Err("E_NUMERIC: nonfinite program result".into());}Ok(json!(if x==0.0{0.0}else{x}))}
fn rational(value:&Value)->Result<contracts::Rational>{
    if value.is_object(){let r:contracts::Rational=serde_json::from_value(value.clone())?;r.validate()?;return Ok(r);}
    let text=match value{Value::String(s)=>s.clone(),Value::Number(n)=>n.to_string(),_=>return Err("E_TYPE: rational input".into())};
    if text.len()>128{return Err("E_LIMIT: rational spelling".into());}
    let(effective,exponent)=if let Some(at)=text.find(['e','E']){(&text[..at],text[at+1..].parse::<i32>()?)}else{(text.as_str(),0)};
    let negative=effective.starts_with('-');let effective=effective.strip_prefix('-').or_else(||effective.strip_prefix('+')).unwrap_or(effective);
    let(whole,fraction)=effective.split_once('.').unwrap_or((effective,""));
    if whole.is_empty()||!whole.bytes().chain(fraction.bytes()).all(|b|b.is_ascii_digit()){return Err("E_TYPE: rational decimal".into());}
    let mut numerator=format!("{whole}{fraction}").parse::<i128>()?;if negative{numerator=-numerator;}
    let power=exponent.checked_sub(i32::try_from(fraction.len())?).ok_or("E_LIMIT: rational exponent")?;
    let mut denominator=1u128;
    if power>=0{numerator=numerator.checked_mul(10i128.checked_pow(power as u32).ok_or("E_NUMERIC: rational exponent")?).ok_or("E_NUMERIC: rational magnitude")?;}
    else{denominator=10u128.checked_pow(power.unsigned_abs()).ok_or("E_NUMERIC: rational denominator")?;}
    reduce_rational(numerator,denominator)
}
fn reduce_rational(numerator:i128,denominator:u128)->Result<contracts::Rational>{
    if denominator==0{return Err("E_NUMERIC: zero rational denominator".into());}
    let(mut a,mut b)=(numerator.unsigned_abs(),denominator);while b!=0{let r=a%b;a=b;b=r;}
    let g=a.max(1);let n=numerator.checked_div(i128::try_from(g)?).ok_or("E_NUMERIC: rational reduction")?;
    contracts::Rational::new(i64::try_from(n)?,u64::try_from(denominator/g)?)
}
fn check_type(value:&Value,kind:&str)->bool{match kind{
    "any"=>true,"number"=>value.is_number(),"integer"=>value.is_i64()||value.is_u64(),"string"=>value.is_string(),
    "boolean"=>value.is_boolean(),"array"=>value.is_array(),"object"=>value.is_object(),"null"=>value.is_null(),
    _=>value["type"]==kind||value["nativeType"]==kind,
}}
fn pattern(pattern:&Value,value:&Value,bindings:&mut Scope,b:&mut Budget<'_>,depth:u32)->Result<bool>{
    b.charge(1,0)?;if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: pattern depth".into());}
    if let Some(variable)=pattern["$var"].as_str(){
        if variable.is_empty(){return Err("E_TYPE: empty pattern variable".into());}
        if pattern["$type"].as_str().is_some_and(|kind|!check_type(value,kind)){return Ok(false);}
        if let Some(previous)=bindings.get(variable){return Ok(previous==value);}
        bindings.insert(variable.into(),value.clone());return Ok(true);
    }
    match (pattern,value){
        (Value::Array(a),Value::Array(v))=>{
            if a.len()!=v.len(){return Ok(false);}
            for(p,v)in a.iter().zip(v){if !pattern_match(p,v,bindings,b,depth+1)?{return Ok(false);}}Ok(true)
        }
        (Value::Object(a),Value::Object(v))=>{
            let subset=a.get("$subset")==Some(&Value::Bool(true));
            if !subset&&a.keys().filter(|k|k.as_str()!="$subset").count()!=v.len(){return Ok(false);}
            for(k,p)in a{if k=="$subset"{continue;}let Some(value)=v.get(k)else{return Ok(false);};
                if !pattern_match(p,value,bindings,b,depth+1)?{return Ok(false);}}
            Ok(true)
        }
        _=>Ok(pattern==value),
    }
}
fn pattern_match(p:&Value,v:&Value,s:&mut Scope,b:&mut Budget<'_>,depth:u32)->Result<bool>{pattern(p,v,s,b,depth)}
fn replace_pointer(target:&mut Value,pointer:&str,replacement:Value)->Result<()> {
    if pointer.is_empty(){*target=replacement;return Ok(());}
    let at=target.pointer_mut(pointer).ok_or("E_PATH: program patch target absent")?;*at=replacement;Ok(())
}
struct Machine<'a,'b,'c>{program:&'a Value,input:&'a Value,budget:&'b mut Budget<'c>,native:&'b mut NativeCall<'a>,trace:Vec<Value>}
impl Machine<'_,'_,'_>{
    fn result(&mut self,v:Value)->Result<Value>{
        let bytes=operative::canonical(&v)?.len() as u64;
        if bytes>self.budget.limits.memory_bytes{return Err("E_RESOURCE_EXHAUSTED: symbolic value memory".into());}Ok(v)
    }
    fn arguments(&mut self,e:&Value,scope:&Scope,depth:u32)->Result<Vec<Value>>{
        list(&e["args"])?.iter().map(|x|self.eval(x,scope,depth+1)).collect()
    }
    fn eval(&mut self,e:&Value,scope:&Scope,depth:u32)->Result<Value>{
        self.budget.charge(1,0)?;
        if depth>self.budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: native program depth".into());}
        let value=match name(e,"op")?{
            "input"=>self.input.pointer(e["path"].as_str().unwrap_or("")).ok_or("E_PATH: native input selection")?.clone(),
            "const"=>e.get("value").ok_or("E_TYPE: constant body")?.clone(),
            "var"=>scope.get(name(e,"name")?).ok_or("E_TYPE: unbound native variable")?.clone(),
            "let"=>{
                let mut local=scope.clone();for binding in list(&e["bindings"])?{
                    let value=self.eval(&binding["value"],&local,depth+1)?;
                    local.insert(name(binding,"name")?.into(),value);
                }self.eval(&e["body"],&local,depth+1)?
            }
            "if"=>{
                let condition=self.eval(&e["condition"],scope,depth+1)?;
                self.eval(if boolean(&condition)?{&e["then"]}else{&e["else"]},scope,depth+1)?
            }
            "array"=>Value::Array(list(&e["items"])?.iter().map(|x|self.eval(x,scope,depth+1)).collect::<Result<_>>()?),
            "record"=>Value::Object(e["fields"].as_object().ok_or("E_TYPE: record fields")?.iter()
                .map(|(k,x)|Ok((k.clone(),self.eval(x,scope,depth+1)?))).collect::<Result<_>>()?),
            "entries"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;
                Value::Array(value.as_object().ok_or("E_TYPE: object entries")?.iter().map(|(k,v)|json!([k,v])).collect())
            }
            "object"=>{
                let entries=self.eval(&e["entries"],scope,depth+1)?;let mut result=serde_json::Map::new();
                for entry in list(&entries)?{
                    let pair=list(entry)?;if pair.len()!=2{return Err("E_TYPE: object entry arity".into());}
                    let key=pair[0].as_str().ok_or("E_TYPE: object computed key")?;
                    if result.insert(key.into(),pair[1].clone()).is_some(){return Err("E_CONFLICT: duplicate computed object key".into());}
                }Value::Object(result)
            }
            "get"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;
                match value.pointer(name(e,"path")?){Some(v)=>v.clone(),None=>{
                    if let Some(default)=e.get("default"){self.eval(default,scope,depth+1)?}else{return Err("E_PATH: missing owned program value".into());}
                }}
            }
            "at"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;let key=self.eval(&e["key"],scope,depth+1)?;
                match (&value,&key){
                    (Value::Object(o),Value::String(k))=>o.get(k),
                    (Value::Array(a),Value::Number(n))=>n.as_u64().and_then(|n|usize::try_from(n).ok()).and_then(|n|a.get(n)),_=>None,
                }.ok_or("E_PATH: program index")?.clone()
            }
            "length"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;
                json!(match value{Value::Array(a)=>a.len(),Value::Object(o)=>o.len(),Value::String(s)=>s.chars().count(),_=>return Err("E_TYPE: length operand".into())})
            }
            "keys"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;
                Value::Array(value.as_object().ok_or("E_TYPE: keys operand")?.keys().map(|k|json!(k)).collect())
            }
            "normalize"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;let text=value.as_str().ok_or("E_TYPE: normalized text")?;
                let text:String=text.nfc().collect();
                let text=if e["lowercase"]==true{text.to_lowercase()}else{text};
                Value::String(if e["trim"]==true{text.trim().to_owned()}else{text})
            }
            "digest"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;
                let digest=operative::digest(e["domain"].as_str().unwrap_or("owned-program"),&value)?;
                if e["bytes"]==true{Value::Array((0..32).map(|i|u8::from_str_radix(&digest[i*2..i*2+2],16).map(|n|json!(n))).collect::<std::result::Result<_,_>>()?)}else{json!(digest)}
            }
            "identity"=>{
                let namespace=self.eval(&e["namespace"],scope,depth+1)?;
                let namespace=namespace.as_str().ok_or("E_TYPE: semantic namespace")?.parse::<crate::neutral::identity::NamespaceId>()?;
                let seed=self.eval(&e["seed"],scope,depth+1)?;
                let mut hash=Sha256::new();hash.update(b"ASTERION/owned-identity/1\0");hash.update(operative::canonical(&seed)?);
                hash.update(name(e,"stream")?.as_bytes());let bytes=hash.finalize();let mut local:[u8;16]=bytes[..16].try_into()?;
                local[6]=(local[6]&15)|0x40;local[8]=(local[8]&63)|0x80;
                json!(crate::neutral::identity::SemanticId{namespace,local}.to_string())
            }
            "random"=>{
                let seed=self.eval(&e["seed"],scope,depth+1)?;let seed=operative::canonical(&seed)?;
                let shape=self.eval(&e["shape"],scope,depth+1)?;
                let shape=list(&shape)?.iter().map(|n|n.as_u64().ok_or("E_TYPE: random tensor axis")).collect::<std::result::Result<Vec<_>,_>>()?;
                if shape.len()>16||shape.contains(&0){return Err("E_TYPE: random tensor shape".into());}
                let extent=shape.iter().try_fold(1u64,|a,n|a.checked_mul(*n).ok_or("E_LIMIT: random extent"))?;
                if extent.checked_mul(16).is_none_or(|n|n>self.budget.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: random tensor memory".into());}
                self.budget.charge(extent.checked_mul(16).ok_or("E_LIMIT: random work")?,0)?;
                let stream=name(e,"stream")?;let distribution=name(e,"distribution")?;
                if !matches!(distribution,"normal"|"uniform"){return Err("E_TYPE: random distribution".into());}
                let mut values=Vec::with_capacity(usize::try_from(extent)?);let mut counter=0u64;
                while values.len()<extent as usize{
                    self.budget.check()?;
                    let mut hash=Sha256::new();hash.update(b"ASTERION/owned-random/1\0");hash.update(&seed);hash.update(stream.as_bytes());hash.update(counter.to_le_bytes());
                    counter=counter.checked_add(1).ok_or("E_LIMIT: random counter")?;
                    let raw=hash.finalize();let a=u64::from_le_bytes(raw[..8].try_into()?)>>11;let b=u64::from_le_bytes(raw[8..16].try_into()?)>>11;
                    let u=(a as f64+0.5)/9_007_199_254_740_992.;let v=(b as f64+0.5)/9_007_199_254_740_992.;
                    if distribution=="uniform"{values.push(json!(u as f32));}
                    else{
                        let radius=libm::sqrt(-2.*libm::log(u));let angle=std::f64::consts::TAU*v;
                        values.push(json!((radius*libm::cos(angle))as f32));
                        if values.len()<extent as usize{values.push(json!((radius*libm::sin(angle))as f32));}
                    }
                }json!({"shape":shape,"values":values})
            }
            "integer"=>{
                let values=self.arguments(e,scope,depth)?;
                let args=values.iter().map(|v|v.as_i64().map(i128::from).or_else(||v.as_u64().map(i128::from)).ok_or("E_TYPE: exact integer")).collect::<std::result::Result<Vec<_>,_>>()?;
                let (a,b)=if args.len()==2{(args[0],args[1])}else{return Err("E_TYPE: exact integer arity".into());};
                let result=match name(e,"operator")?{
                    "add"=>a.checked_add(b),"sub"=>a.checked_sub(b),"mul"=>a.checked_mul(b),
                    "div"=>a.checked_div(b),"rem"=>a.checked_rem_euclid(b),
                    "and"=>Some(a&b),"or"=>Some(a|b),"xor"=>Some(a^b),
                    "shl"=>u32::try_from(b).ok().filter(|n|*n<64).and_then(|n|a.checked_shl(n)),
                    "shr"=>u32::try_from(b).ok().filter(|n|*n<64).and_then(|n|a.checked_shr(n)),
                    _=>return Err("E_UNSUPPORTED: exact integer operator".into()),
                }.ok_or("E_NUMERIC: exact integer overflow/domain")?;
                if let Ok(value)=i64::try_from(result){json!(value)}else{json!(u64::try_from(result).map_err(|_|"E_NUMERIC: integer result extent")?)}
            }
            "rational"=>{
                let value=rational(&self.eval(&e["value"],scope,depth+1)?)?;
                let scale=if let Some(scale)=e.get("scale"){rational(&self.eval(scale,scope,depth+1)?)?}else{contracts::Rational::new(1,1)?};
                let offset=if let Some(offset)=e.get("offset"){rational(&self.eval(offset,scope,depth+1)?)?}else{contracts::Rational::new(0,1)?};
                let product=reduce_rational(i128::from(value.numerator)*i128::from(scale.numerator),u128::from(value.denominator)*u128::from(scale.denominator))?;
                let numerator=(i128::from(product.numerator)*i128::from(offset.denominator)).checked_add(i128::from(offset.numerator)*i128::from(product.denominator)).ok_or("E_NUMERIC: rational addition")?;
                let result=reduce_rational(numerator,u128::from(product.denominator)*u128::from(offset.denominator))?;
                if e["float"]==true{finite(result.numerator as f64/result.denominator as f64)?}else{serde_json::to_value(result)?}
            }
            "range"=>{
                let start=self.eval(&e["start"],scope,depth+1)?.as_i64().ok_or("E_TYPE: range start")?;
                let end=self.eval(&e["end"],scope,depth+1)?.as_i64().ok_or("E_TYPE: range end")?;
                let n=end.checked_sub(start).filter(|n|*n>=0).ok_or("E_RANGE: native range")? as u64;
                self.budget.charge(n,0)?;
                if n.checked_mul(16).is_none_or(|bytes|bytes>self.budget.limits.memory_bytes){return Err("E_RESOURCE_EXHAUSTED: range memory".into());}
                Value::Array((start..end).map(|n|json!(n)).collect())
            }
            "map"|"filter"|"fold"=>{
                let items=self.eval(&e["value"],scope,depth+1)?;let mut output=Vec::new();
                let mut accumulator=if e["op"]=="fold"{self.eval(&e["initial"],scope,depth+1)?}else{Value::Null};
                for(i,item)in list(&items)?.iter().enumerate(){
                    self.budget.charge(1,0)?;let mut local=scope.clone();
                    local.insert(e["itemName"].as_str().unwrap_or("item").into(),item.clone());
                    local.insert(e["indexName"].as_str().unwrap_or("index").into(),json!(i));
                    local.insert(e["accumulatorName"].as_str().unwrap_or("acc").into(),accumulator.clone());
                    let result=self.eval(&e["body"],&local,depth+1)?;
                    if e["op"]=="fold"{accumulator=result;}else if e["op"]=="filter"{if boolean(&result)?{output.push(item.clone());}}else{output.push(result);}
                }
                if e["op"]=="fold"{accumulator}else{Value::Array(output)}
            }
            "concat"=>{
                let args=self.arguments(e,scope,depth)?;
                if args.iter().all(Value::is_string){Value::String(args.iter().map(|v|v.as_str().unwrap_or("")).collect::<Vec<_>>().join(""))}
                else{let mut items=Vec::new();for arg in args{items.extend(list(&arg)?.iter().cloned());}Value::Array(items)}
            }
            "merge"=>{
                let mut merged=serde_json::Map::new();for arg in self.arguments(e,scope,depth)?{
                    for(k,v)in arg.as_object().ok_or("E_TYPE: merge operand")?{
                        if merged.get(k).is_some_and(|old|old!=v)&&e["replace"]!=true{return Err("E_CONFLICT: explicit field merge required".into());}
                        merged.insert(k.clone(),v.clone());
                    }
                }Value::Object(merged)
            }
            "sort"|"unique"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;let mut indexed=Vec::new();
                for(i,value)in list(&value)?.iter().enumerate(){
                    let key=if let Some(key)=e.get("key"){
                        let mut local=scope.clone();local.insert("item".into(),value.clone());self.eval(key,&local,depth+1)?
                    }else{value.clone()};indexed.push((operative::canonical(&key)?,i,value.clone()));
                }
                indexed.sort_by(|a,b|(&a.0,a.1).cmp(&(&b.0,b.1)));
                if e["op"]=="unique"{indexed.dedup_by(|a,b|a.0==b.0);}
                Value::Array(indexed.into_iter().map(|(_,_,value)|value).collect())
            }
            "arithmetic"=>{
                let args=self.arguments(e,scope,depth)?.iter().map(numeric).collect::<Result<Vec<_>>>()?;
                let unary=||args.first().copied().ok_or("E_TYPE: arithmetic operand");
                let binary=||if args.len()==2{Ok((args[0],args[1]))}else{Err("E_TYPE: binary arithmetic arity")};
                let answer=match name(e,"operator")?{
                    "add"=>args.iter().sum(),"mul"=>args.iter().product(),
                    "sub"=>{let(a,b)=binary()?;a-b},"div"=>{let(a,b)=binary()?;a/b},
                    "pow"=>{let(a,b)=binary()?;libm::pow(a,b)},"min"=>args.iter().copied().reduce(f64::min).ok_or("E_TYPE: empty minimum")?,
                    "max"=>args.iter().copied().reduce(f64::max).ok_or("E_TYPE: empty maximum")?,
                    "neg"=>-unary()?,"abs"=>unary()?.abs(),"sqrt"=>libm::sqrt(unary()?),
                    "sin"=>libm::sin(unary()?),"cos"=>libm::cos(unary()?),"exp"=>libm::exp(unary()?),"log"=>libm::log(unary()?),
                    "floor"=>libm::floor(unary()?),"ceil"=>libm::ceil(unary()?),
                    _=>return Err("E_UNSUPPORTED: arithmetic operator".into()),
                };finite(answer)?
            }
            "compare"=>{
                let args=self.arguments(e,scope,depth)?;
                if args.len()!=2{return Err("E_TYPE: comparison arity".into());}
                if matches!(name(e,"operator")?,"eq"|"ne"|"in"){
                    let same=if e["operator"]=="in"{list(&args[1])?.contains(&args[0])}
                        else{operative::canonical(&args[0])?==operative::canonical(&args[1])?};
                    return self.result(json!(if e["operator"]=="ne"{!same}else{same}));
                }
                let p=json!({"op":name(e,"operator")?,"left":{"literal":args[0]},"right":{"literal":args[1]}});
                let truth=contracts::predicate(&p,&Value::Null,self.budget)?;
                if truth==Truth::Unknown{return Err("E_UNKNOWN: exact comparison lacks applicable operands".into());}json!(truth==Truth::True)
            }
            "and"|"or"=>{
                let conjunction=e["op"]=="and";let mut answer=conjunction;
                for term in list(&e["items"])?{let x=boolean(&self.eval(term,scope,depth+1)?)?;answer=x;if x!=conjunction{break;}}
                json!(answer)
            }
            "not"=>json!(!boolean(&self.eval(&e["value"],scope,depth+1)?)?),
            "assert"=>{
                if !boolean(&self.eval(&e["condition"],scope,depth+1)?)?{return Err(format!("E_PREDICATE: {}",e["code"].as_str().unwrap_or("required owned constraint")).into());}
                self.eval(&e["value"],scope,depth+1)?
            }
            "call"=>{
                let function=self.program["functions"].get(name(e,"name")?).ok_or("E_TYPE: owned function unavailable")?.clone();
                let parameters=list(&function["parameters"])?;let args=self.arguments(e,scope,depth)?;
                if parameters.len()!=args.len(){return Err("E_TYPE: owned function arity".into());}
                let mut local=Scope::new();for(parameter,value)in parameters.iter().zip(args){local.insert(parameter.as_str().ok_or("E_TYPE: parameter name")?.into(),value);}
                self.eval(&function["body"],&local,depth+1)?
            }
            "match"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;let mut bindings=Scope::new();
                let matched=pattern(&e["pattern"],&value,&mut bindings,self.budget,depth+1)?;
                json!({"matched":matched,"bindings":if matched{bindings}else{Scope::new()}})
            }
            "rewrite"=>{
                let value=self.eval(&e["value"],scope,depth+1)?;let rules=self.eval(&e["rules"],scope,depth+1)?;
                let maximum=e["maxPasses"].as_u64().ok_or("E_TYPE: rewrite pass grant")?;
                if maximum==0||maximum>self.budget.limits.branches{return Err("E_RESOURCE_EXHAUSTED: rewrite passes".into());}
                let mut current=value;let mut hashes=BTreeSet::new();let mut complete=false;
                for _ in 0..maximum{
                    if !hashes.insert(operative::digest("rewrite-state",&current)?){return Err("E_CYCLE: native rewrite cycle".into());}
                    let(next,changed)=self.rewrite_node(&current,list(&rules)?,scope,depth+1)?;current=next;
                    if !changed{complete=true;break;}
                }
                if !complete{return Err("E_RESOURCE_EXHAUSTED: rewrite has not reached a normal form".into());}current
            }
            "patch"=>{
                let mut candidate=self.eval(&e["value"],scope,depth+1)?;
                for change in list(&e["changes"])?{
                    let pointer=name(change,"path")?;
                    let expected=self.eval(&change["expected"],scope,depth+1)?;
                    if candidate.pointer(pointer)!=Some(&expected){return Err("E_CONFLICT: owned patch comparison".into());}
                    let replacement=self.eval(&change["replacement"],scope,depth+1)?;
                    replace_pointer(&mut candidate,pointer,replacement)?;
                }candidate
            }
            "native.query"|"native.invoke"=>{
                let request=self.eval(&e["request"],scope,depth+1)?;let maximum=self.budget.limits.work.saturating_sub(self.budget.work);
                if maximum==0{return Err("E_RESOURCE_EXHAUSTED: native nested call".into());}
                let kind=if e["op"]=="native.query"{0}else{1};let(value,work)=(self.native)(kind,&request,maximum)?;
                self.budget.charge(work,0)?;value
            }
            _=>return Err("E_UNSUPPORTED: file-owned native program instruction".into()),
        };self.result(value)
    }
    fn rewrite_node(&mut self,value:&Value,rules:&Vec<Value>,scope:&Scope,depth:u32)->Result<(Value,bool)>{
        if depth>self.budget.limits.depth{return Err("E_RESOURCE_EXHAUSTED: rewrite tree depth".into());}
        self.budget.branch()?;let mut changed=false;
        let mut candidate=match value{
            Value::Array(a)=>Value::Array(a.iter().map(|v|{let(v,c)=self.rewrite_node(v,rules,scope,depth+1)?;changed|=c;Ok(v)}).collect::<Result<_>>()?),
            Value::Object(o)=>Value::Object(o.iter().map(|(k,v)|{let(v,c)=self.rewrite_node(v,rules,scope,depth+1)?;changed|=c;Ok((k.clone(),v))}).collect::<Result<_>>()?),
            _=>value.clone(),
        };
        for rule in rules{
            self.budget.branch()?;let mut bindings=Scope::new();
            if !pattern(&rule["pattern"],&candidate,&mut bindings,self.budget,depth+1)?{continue;}
            let mut local=scope.clone();local.extend(bindings);local.insert("matched".into(),candidate.clone());
            if let Some(guard)=rule.get("guard"){
                if !boolean(&self.eval(guard,&local,depth+1)?)?{continue;}
            }
            let result=self.eval(&rule["replacement"],&local,depth+1)?;
            if result!=candidate{
                self.trace.push(json!({"rule":name(rule,"id")?,"before":operative::digest("rewrite-value",&candidate)?,"after":operative::digest("rewrite-value",&result)?}));
                candidate=result;changed=true;break;
            }
        }Ok((candidate,changed))
    }
}
pub fn execute<'a>(program:&'a Value,input:&'a Value,budget:&mut Budget<'_>,native:&mut NativeCall<'a>)->Result<Value>{
    if program["schema"]!="asterion.program/1"||program["numericPolicy"]!="strict-reference-v1"{return Err("E_UNSUPPORTED: native program/numeric policy".into());}
    let mut machine=Machine{program,input,budget,native,trace:Vec::new()};
    let result=machine.eval(&program["body"],&Scope::new(),0)?;
    machine.budget.output(&result)?;
    // Trace is returned only when requested by the owning program contract;
    // deterministic nested operation receipts remain in the Wasm host receipt.
    if program["returnTrace"]==true{Ok(json!({"result":result,"rewrites":machine.trace}))}else{Ok(result)}
}
