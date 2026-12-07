//! Deterministic constrained decoding using an actual file-owned tensor model,
//! byte-complete tokenizer and native value grammar. No linguistic semantics,
//! domain response templates or learned weights reside in this generic kernel.
use crate::{owned_inference::{self,Budget,ParameterSource,Tensor},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
struct Cursor { atom:usize, offset:usize }
#[derive(Clone)]
enum Atom { Literal(Vec<u8>), Bytes(BTreeSet<u8>), Choice(Vec<Vec<Cursor>>), Repeat{value:Vec<Cursor>,minimum:usize,maximum:usize},
    Fields{values:Vec<Vec<Cursor>>,required:Vec<bool>,comma:Cursor} }
type State=Vec<Cursor>;
type States=BTreeSet<State>;
struct Grammar { atoms:Vec<Atom>,root:Vec<Cursor>,max_states:usize }
fn size(value:&Value,key:&str)->Result<usize>{Ok(usize::try_from(value[key].as_u64().ok_or_else(||format!("E_SCHEMA: {key}"))?)?)}
fn literal_bytes(value:&Value)->Result<Vec<u8>>{Ok(serde_json::to_vec(value)?)}
impl Grammar {
    fn new(schema:&Value,max_states:usize)->Result<Self>{let mut grammar=Self{atoms:Vec::new(),root:Vec::new(),max_states};grammar.root=grammar.schema(schema,32)?;Ok(grammar)}
    fn atom(&mut self,atom:Atom)->Cursor{let id=self.atoms.len();self.atoms.push(atom);Cursor{atom:id,offset:0}}
    fn literal(&mut self,bytes:&[u8])->Cursor{self.atom(Atom::Literal(bytes.to_vec()))}
    fn bytes(&mut self,bytes:&[u8])->Cursor{self.atom(Atom::Bytes(bytes.iter().copied().collect()))}
    fn schema(&mut self,s:&Value,depth:usize)->Result<Vec<Cursor>>{
        if depth==0{return Err("E_SCHEMA: grammar depth".into());}
        if let Some(value)=s.get("const"){return Ok(vec![self.atom(Atom::Literal(literal_bytes(value)?))]);}
        if let Some(values)=s["enum"].as_array(){if values.is_empty(){return Err("E_SCHEMA: empty value domain".into());}
            let mut alternatives=Vec::new();for value in values{alternatives.push(vec![self.atom(Atom::Literal(literal_bytes(value)?))]);}return Ok(vec![self.atom(Atom::Choice(alternatives))]);}
        if let Some(values)=s["oneOf"].as_array(){let mut alternatives=Vec::new();for value in values{alternatives.push(self.schema(value,depth-1)?);}return Ok(vec![self.atom(Atom::Choice(alternatives))]);}
        match s["type"].as_str().ok_or("E_SCHEMA: value type")?{
            "object"=>{
                let empty=serde_json::Map::new();let properties=match s.get("properties"){Some(value)=>value.as_object().ok_or("E_SCHEMA: fields")?,None=>&empty};
                let required=if let Some(source)=s.get("required"){source.as_array().ok_or("E_SCHEMA: required field list")?.iter()
                    .map(|value|value.as_str().ok_or("E_SCHEMA: required field name")).collect::<std::result::Result<BTreeSet<_>,_>>()?}
                    else{properties.keys().map(String::as_str).collect()};
                if required.iter().any(|key|!properties.contains_key(*key)){return Err("E_SCHEMA: required field is undeclared".into());}
                if let Some(additional)=s.get("additionalProperties").filter(|value|value.is_object()){
                    if !properties.is_empty()||!required.is_empty()||s["propertyNames"]["type"]!="string"{return Err("E_SCHEMA: exclusive bounded native map schema".into());}
                    let minimum=usize::try_from(s["minProperties"].as_u64().unwrap_or(0))?;let maximum=size(s,"maxProperties")?;
                    if minimum>maximum{return Err("E_SCHEMA: native map bounds".into());}if maximum==0{return Ok(vec![self.literal(b"{}")]);}
                    let mut element=self.schema(&s["propertyNames"],depth-1)?;element.push(self.literal(b":"));element.extend(self.schema(additional,depth-1)?);
                    let mut continuation=vec![self.literal(b",")];continuation.extend(element.clone());
                    let repeated=self.atom(Atom::Repeat{value:continuation,minimum:minimum.saturating_sub(1),maximum:maximum-1});let mut nonempty=element;nonempty.push(repeated);
                    let middle=if minimum==0{vec![self.atom(Atom::Choice(vec![Vec::new(),nonempty]))]}else{nonempty};
                    let mut sequence=vec![self.literal(b"{")];sequence.extend(middle);sequence.push(self.literal(b"}"));return Ok(sequence);
                }
                if s.get("additionalProperties").is_some_and(|value|value!=&Value::Bool(false)){return Err("E_SCHEMA: untyped additional fields".into());}
                let mut fields=Vec::new();let mut mandatory=Vec::new();let sorted:BTreeMap<_,_>=properties.iter().collect();
                for(key,value)in sorted{let mut encoded=serde_json::to_vec(key)?;encoded.push(b':');let mut field=vec![self.atom(Atom::Literal(encoded))];
                    field.extend(self.schema(value,depth-1)?);fields.push(field);mandatory.push(required.contains(key.as_str()));}
                let open=self.literal(b"{");let comma=self.literal(b",");let fields=self.atom(Atom::Fields{values:fields,required:mandatory,comma});let close=self.literal(b"}");Ok(vec![open,fields,close])
            },
            "array"=>{
                let minimum=s["minItems"].as_u64().unwrap_or(0)as usize;let maximum=size(s,"maxItems")?;
                if minimum>maximum{return Err("E_SCHEMA: array bounds".into());}if maximum==0{return Ok(vec![self.literal(b"[]")]);}
                let element=self.schema(&s["items"],depth-1)?;let mut continuation=vec![self.literal(b",")];continuation.extend(element.clone());
                let repeated=self.atom(Atom::Repeat{value:continuation,minimum:minimum.saturating_sub(1),maximum:maximum-1});let mut nonempty=element;nonempty.push(repeated);
                let middle=if minimum==0{vec![self.atom(Atom::Choice(vec![Vec::new(),nonempty]))]}else{nonempty};
                let mut sequence=vec![self.literal(b"[")];sequence.extend(middle);sequence.push(self.literal(b"]"));Ok(sequence)
            },
            "string"=>{
                let minimum=s["minLength"].as_u64().unwrap_or(0)as usize;let maximum=size(s,"maxLength")?;if minimum>maximum{return Err("E_SCHEMA: string bounds".into());}
                if s["format"]=="canonical-uint64"{
                    if maximum==0{return Err("E_SCHEMA: canonical integer text extent".into());}let digit=self.bytes(b"0123456789");let nonzero=self.bytes(b"123456789");
                    let rest=self.atom(Atom::Repeat{value:vec![digit],minimum:0,maximum:maximum.min(20)-1});let zero=self.literal(b"0");
                    let integer=self.atom(Atom::Choice(vec![vec![zero],vec![nonzero,rest]]));let open=self.literal(b"\"");let close=self.literal(b"\"");return Ok(vec![open,integer,close]);
                }
                if s.get("format").is_some(){return Err("E_SCHEMA: unknown native string format".into());}
                let plain=self.atom(Atom::Bytes((32..=255).filter(|x|*x!=b'"'&&*x!=b'\\').collect()));
                let escape=vec![self.literal(b"\\"),self.bytes(b"\"\\/bfnrt")];let mut unicode=vec![self.literal(b"\\u")];for _ in 0..4{unicode.push(self.bytes(b"0123456789abcdefABCDEF"));}
                let character=self.atom(Atom::Choice(vec![vec![plain],escape,unicode]));let repeat=self.atom(Atom::Repeat{value:vec![character],minimum,maximum});
                Ok(vec![self.literal(b"\""),repeat,self.literal(b"\"")])
            },
            "integer"|"number"=>{
                let digits=s["maxDigits"].as_u64().unwrap_or(20)as usize;if digits==0||digits>128{return Err("E_SCHEMA: numeric digit bounds".into());}
                let digit=self.bytes(b"0123456789");let nonzero=self.bytes(b"123456789");let rest=self.atom(Atom::Repeat{value:vec![digit],minimum:0,maximum:digits-1});let zero=self.literal(b"0");
                let integer=self.atom(Atom::Choice(vec![vec![zero],vec![nonzero,rest]]));let minus=self.literal(b"-");let sign=self.atom(Atom::Choice(vec![Vec::new(),vec![minus]]));let mut sequence=vec![sign,integer];
                if s["type"]=="number"{
                    let point=self.literal(b".");let fraction=self.atom(Atom::Repeat{value:vec![digit],minimum:1,maximum:digits});sequence.push(self.atom(Atom::Choice(vec![Vec::new(),vec![point,fraction]])));
                    let marker=self.bytes(b"eE");let plus=self.literal(b"+");let minus=self.literal(b"-");let sign=self.atom(Atom::Choice(vec![Vec::new(),vec![plus],vec![minus]]));
                    let exponent=self.atom(Atom::Repeat{value:vec![digit],minimum:1,maximum:digits});sequence.push(self.atom(Atom::Choice(vec![Vec::new(),vec![marker,sign,exponent]])));
                }Ok(sequence)
            },
            "boolean"=>{let yes=self.literal(b"true");let no=self.literal(b"false");Ok(vec![self.atom(Atom::Choice(vec![vec![yes],vec![no]]))])},
            "null"=>Ok(vec![self.literal(b"null")]),
            _=>Err("E_SCHEMA: unsupported/unbounded native value".into()),
        }
    }
    fn closure(&self,states:States,budget:&mut Budget,c:&AtomicBool)->Result<States>{
        let mut queue:Vec<_>=states.into_iter().collect();let(mut seen,mut result)=(BTreeSet::new(),BTreeSet::new());
        while let Some(state)=queue.pop(){if !seen.insert(state.clone()){continue;}budget.charge(1,c)?;
            if seen.len()>self.max_states{return Err("E_BUDGET: grammar states".into());}
            let Some(first)=state.first()else{result.insert(state);continue;};let rest=&state[1..];
            match &self.atoms[first.atom]{
                Atom::Choice(choices)=>for choice in choices{let mut next=choice.clone();next.extend_from_slice(rest);queue.push(next);},
                Atom::Repeat{value,minimum,maximum}=>{
                    if first.offset>=*minimum{queue.push(rest.to_vec());}
                    if first.offset<*maximum{let mut next=value.clone();next.push(Cursor{atom:first.atom,offset:first.offset+1});next.extend_from_slice(rest);queue.push(next);}
                },
                Atom::Fields{values,required,comma}=>{
                    let index=first.offset/2;let nonempty=first.offset%2!=0;
                    if index==values.len(){queue.push(rest.to_vec());}
                    else{
                        let offset=index.checked_add(1).and_then(|index|index.checked_mul(2)).ok_or("E_LIMIT: native field cursor")?;
                        if !required[index]{let mut next=vec![Cursor{atom:first.atom,offset:offset+usize::from(nonempty)}];next.extend_from_slice(rest);queue.push(next);}
                        let mut next=Vec::new();if nonempty{next.push(*comma);}next.extend_from_slice(&values[index]);
                        next.push(Cursor{atom:first.atom,offset:offset+1});next.extend_from_slice(rest);queue.push(next);
                    }
                },
                Atom::Literal(bytes)if first.offset==bytes.len()=>queue.push(rest.to_vec()),
                _=>{result.insert(state);},
            }
        }Ok(result)
    }
    fn step(&self,states:&States,byte:u8,budget:&mut Budget,c:&AtomicBool)->Result<States>{
        let mut next=BTreeSet::new();for state in states{let Some(first)=state.first()else{continue;};
            match &self.atoms[first.atom]{
                Atom::Literal(bytes)if bytes.get(first.offset)==Some(&byte)=>{let mut value=state.clone();value[0].offset+=1;next.insert(value);},
                Atom::Bytes(allowed)if allowed.contains(&byte)=>{next.insert(state[1..].to_vec());},
                _=>{},
            }
        }self.closure(next,budget,c)
    }
    fn consume(&self,states:&States,bytes:&[u8],budget:&mut Budget,c:&AtomicBool)->Result<States>{
        let mut state=states.clone();for &byte in bytes{state=self.step(&state,byte,budget,c)?;if state.is_empty(){break;}}Ok(state)
    }
}

pub(crate) fn valid(value:&Value,s:&Value)->bool{
    if let Some(constant)=s.get("const"){return value==constant;}
    if let Some(values)=s["enum"].as_array(){return values.contains(value);}
    if let Some(values)=s["oneOf"].as_array(){return values.iter().filter(|s|valid(value,s)).count()==1;}
    match s["type"].as_str(){
        Some("object")=>value.as_object().is_some_and(|v|{
            let empty=serde_json::Map::new();let p=match s.get("properties"){Some(value)=>match value.as_object(){Some(value)=>value,None=>return false},None=>&empty};
            let required=if let Some(source)=s.get("required"){let Some(source)=source.as_array()else{return false;};let mut required=BTreeSet::new();
                for key in source{let Some(key)=key.as_str()else{return false;};required.insert(key);}required}else{p.keys().map(String::as_str).collect()};
            if let Some(additional)=s.get("additionalProperties").filter(|value|value.is_object()){
                return p.is_empty()&&required.is_empty()&&(v.len()as u64)>=s["minProperties"].as_u64().unwrap_or(0)
                    &&s["maxProperties"].as_u64().is_some_and(|maximum|(v.len()as u64)<=maximum)
                    &&v.iter().all(|(key,value)|valid(&json!(key),&s["propertyNames"])&&valid(value,additional));
            }
            !s.get("additionalProperties").is_some_and(|value|value!=&Value::Bool(false))&&required.iter().all(|key|v.contains_key(*key))
                &&v.iter().all(|(key,value)|p.get(key).is_some_and(|schema|valid(value,schema)))
        }),
        Some("array")=>value.as_array().is_some_and(|v|v.len()>=s["minItems"].as_u64().unwrap_or(0)as usize&&v.len()<=s["maxItems"].as_u64().unwrap_or(0)as usize&&v.iter().all(|v|valid(v,&s["items"]))),
        Some("string")=>value.as_str().is_some_and(|v|v.len()>=s["minLength"].as_u64().unwrap_or(0)as usize&&v.len()<=s["maxLength"].as_u64().unwrap_or(0)as usize
            &&if s["format"]=="canonical-uint64"{v.parse::<u64>().is_ok_and(|number|number.to_string()==v)}else{s.get("format").is_none()}),
        Some("integer")|Some("number")=>{
            if s["type"]=="integer"&&value.as_i64().is_none()&&value.as_u64().is_none(){return false;}
            if !value.is_number()||value.as_f64().is_none_or(|value|!value.is_finite()){return false;}
            for(key,lower,exclusive)in[("minimum",true,false),("maximum",false,false),("exclusiveMinimum",true,true),("exclusiveMaximum",false,true)]{
                if let Some(bound)=s.get(key){let Ok(Some(order))=crate::operative::contracts::exact_real_compare(value,bound)else{return false;};
                    if order==std::cmp::Ordering::Equal&&exclusive||order==if lower{std::cmp::Ordering::Less}else{std::cmp::Ordering::Greater}{return false;}}
            }true
        },Some("boolean")=>value.is_boolean(),Some("null")=>value.is_null(),_=>false,
    }
}

#[derive(Clone)]
struct Beam{score:f64,tokens:Vec<usize>,states:States,raw:Vec<u8>}
struct Finished{score:f64,value:Value,tokens:Vec<usize>}
fn tensor(value:&Value)->Result<Tensor>{
    let shape=value["shape"].as_array().ok_or("E_TYPE: native context shape")?.iter().map(|n|Ok(usize::try_from(n.as_u64().ok_or("E_TYPE: native dimension")?)?)).collect::<Result<_>>()?;
    let values=value["values"].as_array().ok_or("E_TYPE: native context values")?.iter().map(|n|n.as_f64().filter(|v|v.is_finite()).map(|v|v as f32).ok_or_else(||"E_TYPE: native numeric context".into())).collect::<Result<_>>()?;
    Tensor::new(shape,values)
}

fn encode_bytes(raw:&[u8],tokenizer:&Value,pieces:&BTreeMap<usize,Vec<u8>>,budget:&mut Budget,c:&AtomicBool)->Result<Vec<usize>>{
    let offset=tokenizer["byte_offset"].as_u64().unwrap_or(8)as usize;
    let mut tokens=raw.iter().map(|b|offset+*b as usize).collect::<Vec<_>>();
    for byte in 0..=255u8{if pieces.get(&(offset+byte as usize))!=Some(&vec![byte]){return Err("E_MODEL: tokenizer is not byte complete".into());}}
    let mut ranks=BTreeMap::new();
    if let Some(merges)=tokenizer["merges"].as_array(){for(rank,pair)in merges.iter().enumerate(){
        let pair=pair.as_array().filter(|x|x.len()==2).ok_or("E_MODEL: BPE merge")?;
        let a=usize::try_from(pair[0].as_u64().ok_or("E_MODEL: BPE token")?)?;let b=usize::try_from(pair[1].as_u64().ok_or("E_MODEL: BPE token")?)?;
        let token=offset+256+rank;let mut expected=pieces.get(&a).ok_or("E_MODEL: BPE source")?.clone();expected.extend_from_slice(pieces.get(&b).ok_or("E_MODEL: BPE source")?);
        if pieces.get(&token)!=Some(&expected)||ranks.insert((a,b),(rank,token)).is_some(){return Err("E_MODEL: BPE merge closure".into());}
    }}
    loop{
        budget.charge(u64::try_from(tokens.len())?,c)?;let mut selected=None;
        for i in 0..tokens.len().saturating_sub(1){if let Some(&(rank,token))=ranks.get(&(tokens[i],tokens[i+1])){
            let candidate=(rank,i,token);if selected.is_none_or(|old|candidate<old){selected=Some(candidate);}
        }}
        let Some((_,index,token))=selected else{break;};tokens[index]=token;tokens.remove(index+1);
    }
    let mut result=vec![size(tokenizer,"bos")?];result.extend(tokens);result.push(size(tokenizer,"eos")?);Ok(result)
}

fn token_pieces(tokenizer:&Value)->Result<BTreeMap<usize,Vec<u8>>>{
    let bos=size(tokenizer,"bos")?;let eos=size(tokenizer,"eos")?;let pad=size(tokenizer,"pad")?;
    if bos==eos||bos==pad||eos==pad{return Err("E_MODEL: distinct tokenizer role identities".into());}
    tokenizer["pieces"].as_object().ok_or("E_MODEL: owned tokenizer pieces")?.iter().map(|(key,value)|{
        let key=key.parse::<usize>()?;let raw=value.as_array().ok_or("E_MODEL: token bytes")?.iter().map(|x|Ok(u8::try_from(x.as_u64().ok_or("E_MODEL: token byte")?)?)).collect::<Result<Vec<_>>>()?;
        if raw.is_empty()||key==eos||key==bos||key==pad||key>16_777_216{return Err("E_MODEL: token table roles/precision".into());}Ok((key,raw))
    }).collect()
}

/// Encode actual user text/captured input with the owning file's acquired
/// tokenizer and intent network. Native knowledge must enter separate typed
/// numeric/callable ports; this function is not inter-model prompt exchange.
pub fn encode(program:&Value,inputs:&Value,source:&dyn ParameterSource,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    if program["version"]!=1||program["origin"]!="asterion-developed"{return Err("E_MODEL: owned context program".into());}
    let tokenizer=&program["tokenizer"];let pieces=token_pieces(tokenizer)?;let encoder=&program["encoder"];
    let binding=&program["context_encode"];let context_name=binding["input"].as_str().ok_or("E_MODEL: captured context input")?;
    let context=inputs.get(context_name).ok_or("E_CONTEXT: actual user input missing")?;
    let bytes=if binding["textOnly"]==true{context.as_str().ok_or("E_TYPE: actual user text")?.as_bytes().to_vec()}else{serde_json::to_vec(context)?};
    let tokens=encode_bytes(&bytes,tokenizer,&pieces,budget,cancel)?;
    if program["encode_only"]==true{
        let capacity=size(program,"token_capacity")?;if tokens.len()>capacity{return Err("E_BUDGET: actual native token sequence exceeds its admitted capacity".into());}
        let pad=size(tokenizer,"pad")?;let mut values=vec![pad;capacity];
        for(index,&token)in tokens.iter().enumerate(){if token>16_777_216{return Err("E_MODEL: exact native token identity".into());}values[index]=token;}
        budget.charge(u64::try_from(capacity)?,cancel)?;
        return Ok(json!({"tokens":{"shape":[1,capacity],"values":values},"mask":{"shape":[1,1,1,capacity],"values":(0..capacity).map(|i|if i<tokens.len(){1}else{0}).collect::<Vec<_>>()},"tokenCount":tokens.len()}));
    }
    let encoder_input=binding["token_input"].as_str().ok_or("E_MODEL: context token binding")?;
    let encoder_shape=encoder["inputs"][encoder_input]["shape"].as_array().filter(|s|s.len()==2&&s[0]==1).ok_or("E_MODEL: context encoder shape")?;
    let capacity=usize::try_from(encoder_shape[1].as_u64().ok_or("E_MODEL: context capacity")?)?;
    if tokens.len()>capacity{return Err("E_BUDGET: complete context exceeds owned admitted capacity".into());}
    let pad=size(tokenizer,"pad")?;let mut values=vec![pad as f32;capacity];for(index,&token)in tokens.iter().enumerate(){if token>16_777_216{return Err("E_MODEL: token index precision".into());}values[index]=token as f32;}
    let arguments=BTreeMap::from([(encoder_input.into(),Tensor::new(vec![1,capacity],values)?)]);
    let encoded=owned_inference::execute(encoder,&arguments,source,budget,cancel)?;
    let output_name=binding["output"].as_str().ok_or("E_MODEL: context output port")?;let output=encoded.get(output_name).ok_or("E_MODEL: actual encoded context missing")?;
    Ok(json!({"context":{"shape":output.shape,"values":output.values},"mask":{"shape":[1,1,1,capacity],"values":(0..capacity).map(|i|if i<tokens.len(){1}else{0}).collect::<Vec<_>>()},"tokenCount":tokens.len()}))
}

/// A forward program may use a fixed admitted token capacity. Causal attention
/// makes the logits at the actual final prefix token independent of later PAD
/// positions. Exhausting capacity yields incomplete, never implicit truncation.
pub fn decode(program:&Value,inputs:&Value,source:&dyn ParameterSource,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    if program["version"]!=1||program["origin"]!="asterion-developed"{return Err("E_MODEL: owned decode program".into());}
    let policy=&program["policy"];let beam_width=size(policy,"beam_width")?;let max_tokens=size(policy,"max_tokens")?;let max_states=size(policy,"max_grammar_states")?;let maximum_results=size(policy,"max_interpretations")?;
    let margin=policy["plausibility_log_margin"].as_f64().filter(|x|x.is_finite()&&*x>=0.0).ok_or("E_POLICY: plausibility margin")?;
    if beam_width==0||max_tokens==0||max_states==0||maximum_results==0{return Err("E_POLICY: decode limits".into());}
    let tokenizer=&program["tokenizer"];let bos=size(tokenizer,"bos")?;let eos=size(tokenizer,"eos")?;let pad=size(tokenizer,"pad")?;
    let pieces=token_pieces(tokenizer)?;
    // The calling owned program may derive a value grammar from a pinned native
    // catalog. This affects admissible structure, never linguistic logits or
    // authority: the caller's owned compiler still grounds every decoded value.
    let schema=if let Some(port)=program["schema_input"].as_str(){inputs.get(port).ok_or("E_CONTEXT: owned native value schema missing")?}else{&program["schema"]};
    let grammar=Grammar::new(schema,max_states)?;
    let forward=&program["forward"];let token_input=program["token_input"].as_str().ok_or("E_MODEL: decoder token input")?;let logits_output=program["logits_output"].as_str().ok_or("E_MODEL: decoder logits output")?;
    let shape=forward["inputs"][token_input]["shape"].as_array().ok_or("E_MODEL: token input shape")?;
    if shape.len()!=2||shape[0]!=1{return Err("E_MODEL: deterministic decode token shape".into());}let capacity=usize::try_from(shape[1].as_u64().ok_or("E_MODEL: token capacity")?)?;
    let mut prepared=inputs.clone();
    if let Some(encoder)=program.get("encoder"){
        let binding=&program["context_encode"];
        let context_name=binding["input"].as_str().ok_or("E_MODEL: captured context input")?;
        let encoded_input=inputs.get(context_name).ok_or("E_CONTEXT: captured complete context missing")?;
        let bytes=serde_json::to_vec(encoded_input)?;
        let encoded=encode_bytes(&bytes,tokenizer,&pieces,budget,cancel)?;
        let encoder_input=binding["token_input"].as_str().ok_or("E_MODEL: context token binding")?;
        let encoder_shape=encoder["inputs"][encoder_input]["shape"].as_array().filter(|s|s.len()==2&&s[0]==1).ok_or("E_MODEL: context encoder shape")?;
        let admitted=usize::try_from(encoder_shape[1].as_u64().ok_or("E_MODEL: context capacity")?)?;
        if encoded.len()>admitted{return Err("E_BUDGET: complete captured context exceeds admitted capacity; no truncation".into());}
        let mut token_values=vec![pad as f32;admitted];for(i,token)in encoded.iter().enumerate(){token_values[i]=*token as f32;}
        let encoder_arguments=BTreeMap::from([(encoder_input.into(),Tensor::new(vec![1,admitted],token_values)?)]);
        let encoded_output=owned_inference::execute(encoder,&encoder_arguments,source,budget,cancel)?;
        let output_name=binding["output"].as_str().ok_or("E_MODEL: encoded context output")?;
        let value=encoded_output.get(output_name).ok_or("E_MODEL: context encoder returned no native value")?;
        let port=binding["native_port"].as_str().ok_or("E_MODEL: native context destination")?;
        prepared[port]=json!({"shape":value.shape,"values":value.values});
        let mask_port=binding["mask_port"].as_str().ok_or("E_MODEL: context mask port")?;
        prepared[mask_port]=json!({"shape":[1,1,1,admitted],"values":(0..admitted).map(|i|if i<encoded.len(){1}else{0}).collect::<Vec<_>>()});
    }
    let mut fixed=BTreeMap::new();for (forward_name,input_name)in program["context_inputs"].as_object().ok_or("E_MODEL: native context binding")?{
        let name=input_name.as_str().ok_or("E_MODEL: context port")?;fixed.insert(forward_name.clone(),tensor(&prepared[name])?);
    }
    let prefix=inputs.get("prefix_tokens").map(|v|v.as_array().ok_or("E_TYPE: prefix tokens")?.iter().map(|n|Ok(usize::try_from(n.as_u64().ok_or("E_TYPE: prefix token")?)?)).collect::<Result<Vec<_>>>()).transpose()?.unwrap_or_else(||vec![bos]);
    if prefix.is_empty()||prefix.len()>capacity{return Err("E_BUDGET: initial token capacity".into());}
    let initial=grammar.closure(BTreeSet::from([grammar.root.clone()]),budget,cancel)?;
    let mut beams=vec![Beam{score:0.0,tokens:prefix,states:initial,raw:Vec::new()}];let mut finished=Vec::<Finished>::new();let mut discarded=f64::NEG_INFINITY;let mut incomplete=false;
    for _ in 0..max_tokens{
        let mut expanded=Vec::new();
        for beam in beams.drain(..){
            budget.charge(1,cancel)?;if beam.tokens.len()>capacity{incomplete=true;continue;}
            let mut arguments=fixed.clone();let mut tokens=vec![pad as f32;capacity];
            for(index,&token)in beam.tokens.iter().enumerate(){if token>16_777_216{return Err("E_MODEL: f32 token index precision".into());}tokens[index]=token as f32;}
            arguments.insert(token_input.into(),Tensor::new(vec![1,capacity],tokens)?);
            let output=owned_inference::execute(forward,&arguments,source,budget,cancel)?;let logits=output.get(logits_output).ok_or("E_MODEL: decoder logits missing")?;
            if logits.shape.len()!=3||logits.shape[0]!=1||logits.shape[1]!=capacity{return Err("E_MODEL: decoder logits dimensions".into());}
            let vocabulary=logits.shape[2];if eos>=vocabulary{return Err("E_MODEL: stop token outside vocabulary".into());}
            let start=(beam.tokens.len()-1)*vocabulary;let row=&logits.values[start..start+vocabulary];let max=row.iter().copied().fold(f32::NEG_INFINITY,f32::max)as f64;
            let normalizer=libm::log(row.iter().map(|x|libm::exp(*x as f64-max)).sum::<f64>())+max;
            if beam.states.contains(&Vec::new()){
                if let Ok(crate::owned_json::StrictValue(value))=serde_json::from_slice(&beam.raw){if valid(&value,schema){let mut tokens=beam.tokens.clone();tokens.push(eos);finished.push(Finished{score:beam.score+row[eos]as f64-normalizer,value,tokens});}}
            }
            for (&token,piece)in &pieces{
                if token>=vocabulary{return Err("E_MODEL: owned tokenizer exceeds output vocabulary".into());}
                let states=grammar.consume(&beam.states,piece,budget,cancel)?;if states.is_empty(){continue;}
                let mut tokens=beam.tokens.clone();tokens.push(token);let mut raw=beam.raw.clone();raw.extend_from_slice(piece);
                budget.charge(u64::try_from(raw.len()+tokens.len())?,cancel)?;
                expanded.push(Beam{score:beam.score+row[token]as f64-normalizer,tokens,states,raw});
            }
        }
        if expanded.is_empty(){break;}
        expanded.sort_by(|a,b|b.score.total_cmp(&a.score).then_with(||a.tokens.cmp(&b.tokens)));
        if let Some(best)=finished.iter().map(|f|f.score).max_by(f64::total_cmp){expanded.retain(|b|b.score>=best-margin);}
        if expanded.len()>beam_width{discarded=discarded.max(expanded[beam_width].score);expanded.truncate(beam_width);}
        beams=expanded;if beams.is_empty(){break;}
    }
    if !beams.is_empty(){incomplete=true;}
    let best=finished.iter().map(|f|f.score).max_by(f64::total_cmp).unwrap_or(f64::NEG_INFINITY);
    incomplete|=discarded.is_finite()&&discarded>=best-margin;
    finished.sort_by(|a,b|b.score.total_cmp(&a.score).then_with(||a.tokens.cmp(&b.tokens)));
    let mut unique=BTreeMap::new();for result in finished{if result.score>=best-margin{let key=serde_json::to_vec(&result.value)?;unique.entry(key).or_insert(json!({"value":result.value,"log_probability":result.score,"tokens":result.tokens}));}}
    if unique.len()>maximum_results{incomplete=true;}
    Ok(json!({"complete":!incomplete,"values":unique.into_values().take(maximum_results).collect::<Vec<_>>(),
        "decode_policy":policy["revision"],"bounded_search":{"beam":beam_width,"tokens":max_tokens,"truncated":incomplete}}))
}
