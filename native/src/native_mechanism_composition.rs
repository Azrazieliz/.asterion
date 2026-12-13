//! Dimensionally typed higher-order search over actual measurement ports.
//! This is an extension of E09's ordinary native term discovery, not a
//! domain-specific prediction model. The same collection reductions work
//! over measured visual regions, mesh/rig data, audio event observations,
//! linguistic records and motion traces when their declared ports apply.
//! No target label, source filename or row-index identity enters the basis.
use super::*;

const MAX_AGGREGATES:usize=160;
const MAX_HIGHER_TERMS:usize=128;
const MAX_FACTORS:usize=32;
const MAX_HIGHER_ATTEMPTS:usize=6144;
const MAX_ORDER:usize=4;
const MAX_INTERMEDIATE:usize=384;

fn variable(name:&str)->Value{json!({"op":"var","name":name})}
fn get(value:Value,path:&str)->Value{if path.is_empty(){value}else{json!({"op":"get","value":value,"path":path})}}
fn size(value:Value)->Value{json!({"op":"length","value":value})}
fn fold(collection:Value,initial:Value,body:Value)->Value{
    json!({"op":"fold","value":collection,"initial":initial,"itemName":"measuredAggregateRow","accumulatorName":"measuredAggregateAcc","body":body})
}
fn dimensionless()->Value{json!("1")}
fn unit_value(dimensions:BTreeMap<String,i16>)->Result<Value>{
    Ok(serde_json::to_value(contracts::Unit{dimensions,scale:contracts::Rational::new(1,1)?,offset:contracts::Rational::new(0,1)?})?)
}
fn squared_unit(unit:&Value)->Result<Option<(Value,f64)>>{
    let Some(unit)=linear_unit(unit)?else{return Ok(None);};
    let mut dimensions=BTreeMap::new();
    for(axis,power)in unit.dimensions{dimensions.insert(axis,power.checked_mul(2).ok_or("E_LIMIT: second moment dimension")?);}
    let scale=scale_value(&unit.scale);let factor=scale*scale;
    Ok((factor.is_finite()&&factor>0.0).then(||unit_value(dimensions).map(|v|(v,factor))).transpose()?)
}
fn actual_values(field:&Field<'_>,port:&RowPort<'_>,samples:&[Sample<'_>],b:&mut Budget<'_>)->Result<Vec<Vec<f64>>>{
    let mut out=Vec::new();let mut count=0u64;
    for sample in samples{
        b.branch()?;
        let rows=typed(sample.input,field)?.as_array().ok_or("E_TYPE: measured collection")?;
        if rows.len()>MAX_PAIRED_ROWS{return Err("E_RESOURCE_EXHAUSTED: aggregate original row extent".into());}
        count=count.checked_add(rows.len()as u64).ok_or("E_LIMIT: aggregate observation extent")?;
        if count.checked_mul(8).is_none_or(|n|n>b.limits.memory_bytes/16){return Err("E_RESOURCE_EXHAUSTED: aggregate measurement workspace".into());}
        b.charge(rows.len()as u64*4+1,0)?;
        let mut values=Vec::with_capacity(rows.len());
        for row in rows{
            let value=port_value(row,port)?;
            values.push(numeric(value).unwrap_or(f64::NAN));
        }
        out.push(values);
    }
    Ok(out)
}
fn push(terms:&mut Vec<MeasuredNumeric>,term:MeasuredNumeric,samples:&[Sample<'_>],extent:&mut u64,b:&mut Budget<'_>)->Result<()>{
    if terms.len()>=MAX_AGGREGATES||terms.iter().any(|old|old.expr==term.expr)||
        term.values.iter().zip(samples).any(|(x,s)|!s.selection&&!x.is_finite()){return Ok(());}
    let cost=value_bytes(&term.expr,b.limits.memory_bytes,0)?.checked_add(value_bytes(&term.unit,b.limits.memory_bytes,0)?)
        .and_then(|n|n.checked_add(term.values.len()as u64*8+128)).ok_or("E_LIMIT: typed aggregate basis")?;
    *extent=extent.checked_add(cost).filter(|n|*n<=b.limits.memory_bytes/12).ok_or("E_RESOURCE_EXHAUSTED: typed aggregate basis")?;
    b.charge(cost.div_ceil(16)+1,0)?;terms.push(term);Ok(())
}
/// Derive measured collection reductions from declared semantic ports only.
/// Ordered samples are never turned into positional identity correspondences.
/// Counts remain meaningful on empty collections; extrema/mean are partial
/// laws and are not proposed if a fitting observation is empty.
pub(super) fn aggregates(fields:&[Field<'_>],samples:&[Sample<'_>],b:&mut Budget<'_>)->Result<(Vec<MeasuredNumeric>,Value)>{
    let mut terms=Vec::new();let mut extent=0u64;let mut ports=0usize;let mut arrays=0usize;
    for field in fields.iter().filter(|f|f.kind=="array"){
        b.check()?;if terms.len()>=MAX_AGGREGATES{break;}
        arrays+=1;
        let collection=input(field.path);
        let counts=samples.iter().map(|s|Ok(typed(s.input,field)?.as_array().ok_or("E_TYPE: measured collection")?.len()as f64)).collect::<Result<Vec<_>>>()?;
        push(&mut terms,MeasuredNumeric{expr:size(collection.clone()),values:counts,unit:dimensionless()},samples,&mut extent,b)?;
        for port in &field.row_ports{
            if terms.len()>=MAX_AGGREGATES{break;}
            b.branch()?;ports+=1;
            let row=get(variable("measuredAggregateRow"),port.path);
            if port.kind=="boolean"{
                let counts=samples.iter().map(|s|{
                    let rows=typed(s.input,field)?.as_array().ok_or("E_TYPE: measured collection")?;
                    b.charge(rows.len()as u64+1,0)?;
                    let mut n=0u64;for value in rows{if port_value(value,port)?==&Value::Bool(true){n+=1;}}
                    Ok(n as f64)
                }).collect::<Result<Vec<_>>>()?;
                let expression=fold(collection.clone(),constant(json!(0.0)),ar("add",vec![variable("measuredAggregateAcc"),
                    json!({"op":"if","condition":row,"then":constant(json!(1.0)),"else":constant(json!(0.0))})]));
                push(&mut terms,MeasuredNumeric{expr:expression,values:counts,unit:dimensionless()},samples,&mut extent,b)?;
                continue;
            }
            if !matches!(port.kind,"number"|"integer"){continue;}
            let values=actual_values(field,port,samples,b)?;
            let sum=fold(collection.clone(),constant(json!(0.0)),ar("add",vec![variable("measuredAggregateAcc"),row.clone()]));
            let sums=values.iter().map(|v|v.iter().copied().sum::<f64>()).collect::<Vec<_>>();
            // Summing absolute affine coordinates (e.g. Celsius) is not
            // physically invariant under a change of origin. Mean and
            // extrema are still meaningful in their declared coordinate.
            if linear_unit(port.unit)?.is_some()||!port.unit.is_object(){
                push(&mut terms,MeasuredNumeric{expr:sum.clone(),values:sums.clone(),unit:port.unit.clone()},samples,&mut extent,b)?;
            }
            let mean=ar("div",vec![sum,size(collection.clone())]);
            let means=sums.iter().zip(&values).map(|(s,v)|s/v.len()as f64).collect::<Vec<_>>();
            push(&mut terms,MeasuredNumeric{expr:mean.clone(),values:means.clone(),unit:port.unit.clone()},samples,&mut extent,b)?;
            let first=get(json!({"op":"at","value":collection.clone(),"key":constant(json!(0))}),port.path);
            for operator in ["min","max"]{
                let expression=fold(collection.clone(),first.clone(),ar(operator,vec![variable("measuredAggregateAcc"),row.clone()]));
                let prediction=values.iter().map(|v|{
                    if v.iter().any(|x|!x.is_finite()){return f64::NAN;}
                    v.iter().copied().reduce(if operator=="min"{f64::min}else{f64::max}).unwrap_or(f64::NAN)
                }).collect();
                push(&mut terms,MeasuredNumeric{expr:expression,values:prediction,unit:port.unit.clone()},samples,&mut extent,b)?;
            }
            if let Some((unit,scale))=squared_unit(port.unit)?{
                // Central second moment: bind the actual mean once. All
                // values are from the same declared numeric role.
                let centered=ar("sub",vec![row.clone(),variable("measuredAggregateMean")]);
                let square=ar("mul",vec![centered.clone(),centered]);
                let expression=json!({"op":"let","bindings":[{"name":"measuredAggregateMean","value":mean}],
                    "body":scaled_expression(ar("div",vec![fold(collection.clone(),constant(json!(0.0)),
                        ar("add",vec![variable("measuredAggregateAcc"),square])),size(collection.clone())]),scale)});
                let variances=values.iter().zip(&means).map(|(v,m)|scale*(v.iter().map(|x|(x-m)*(x-m)).sum::<f64>()/v.len()as f64)).collect();
                push(&mut terms,MeasuredNumeric{expr:expression,values:variances,unit},samples,&mut extent,b)?;
            }
        }
    }
    // Port pairs refer to the SAME measured row. Do not zip unrelated
    // collections by ordinal. A joint signal can exist even when the two
    // marginal distributions are indistinguishable across all examples.
    let original_count=terms.len();
    let mut remaining=b.limits.work.saturating_sub(b.work)/32;
    'relations:for field in fields.iter().filter(|f|f.kind=="array"){
        let collection=input(field.path);
        let mut count=0u64;
        for sample in samples{
            count+=typed(sample.input,field)?.as_array().ok_or("E_TYPE: row relationship")?.len()as u64;
        }
        let cost=count*96+samples.len()as u64*256+8192;
        for (i,left) in field.row_ports.iter().enumerate().filter(|(_,r)|matches!(r.kind,"number"|"integer")){
            for right in field.row_ports.iter().skip(i+1).filter(|r|matches!(r.kind,"number"|"integer")){
                if terms.len()>=MAX_AGGREGATES||cost>remaining||b.limits.branches.saturating_sub(b.branches)<samples.len()as u64*4+32||
                    extent+65536>=b.limits.memory_bytes/12{break 'relations}
                remaining-=cost;b.charge(cost/2,0)?;
                let (Some(a),Some(z))=(linear_unit(left.unit)?,linear_unit(right.unit)?)else{continue};
                let scale=scale_value(&a.scale)*scale_value(&z.scale);
                if !scale.is_finite()||scale<=0.0{continue}
                let unit=unit_value(dimensions(&a.dimensions,&z.dimensions,false)?)?;
                let x=actual_values(field,left,samples,b)?;let y=actual_values(field,right,samples,b)?;
                let u=get(variable("measuredAggregateRow"),left.path);
                let v=get(variable("measuredAggregateRow"),right.path);
                let average=|term:Value|ar("div",vec![fold(collection.clone(),constant(json!(0.0)),
                    ar("add",vec![variable("measuredAggregateAcc"),term])),size(collection.clone())]);
                let cross=ar("mul",vec![ar("sub",vec![u.clone(),variable("measuredMeanX")]),
                    ar("sub",vec![v.clone(),variable("measuredMeanY")])]);
                let covariance=json!({"op":"let","bindings":[{"name":"measuredMeanX","value":average(u.clone())},
                    {"name":"measuredMeanY","value":average(v.clone())}],"body":scaled_expression(average(cross),scale)});
                let observed=x.iter().zip(&y).map(|(x,y)|{
                    let n=x.len()as f64;let mx=x.iter().sum::<f64>()/n;let my=y.iter().sum::<f64>()/n;
                    scale*(x.iter().zip(y).map(|(p,q)|(p-mx)*(q-my)).sum::<f64>()/n)
                }).collect();
                push(&mut terms,MeasuredNumeric{expr:covariance,values:observed,unit},samples,&mut extent,b)?;
                if left.semantic==right.semantic&&left.unit==right.unit{
                    let separation=average(ar("abs",vec![ar("sub",vec![u,v])]));
                    let observed=x.iter().zip(&y).map(|(x,y)|x.iter().zip(y).map(|(p,q)|(p-q).abs()).sum::<f64>()/x.len()as f64).collect();
                    push(&mut terms,MeasuredNumeric{expr:separation,values:observed,unit:left.unit.clone()},samples,&mut extent,b)?;
                }
            }
        }
    }
    let report=json!({"sameRowRelationships":terms.len()-original_count,"schema":"asterion.native-measured-aggregate-basis/1","collections":arrays,"typedPorts":ports,
        "terms":terms.len(),"retainedBytes":extent,"boundedFrontier":terms.len()>=MAX_AGGREGATES,
        "orderedIdentityAssumed":false,"independentAcceptance":false});
    Ok((terms,report))
}

#[derive(Clone)]
struct Factor{expr:Value,values:Vec<f64>,dimensions:BTreeMap<String,i16>,powers:Vec<i8>}
fn dimensions(a:&BTreeMap<String,i16>,z:&BTreeMap<String,i16>,divide:bool)->Result<BTreeMap<String,i16>>{
    let mut output=a.clone();
    for(axis,power)in z{
        let old=output.get(axis).copied().unwrap_or(0);
        let next=if divide{old.checked_sub(*power)}else{old.checked_add(*power)}.ok_or("E_LIMIT: compositional unit exponent")?;
        if next==0{output.remove(axis);}else{output.insert(axis.clone(),next);}
    }
    Ok(output)
}
fn is_variable(values:&[f64],samples:&[Sample<'_>])->bool{
    let mut fit=values.iter().zip(samples).filter(|(_,s)|!s.selection).map(|(x,_)|*x);
    let Some(first)=fit.next()else{return false;};
    first.is_finite()&&fit.any(|x|x!=first)
}
fn factor_size(f:&Factor,b:&Budget<'_>)->Result<u64>{
    value_bytes(&f.expr,b.limits.memory_bytes,0)?.checked_add(f.values.len()as u64*8)
        .and_then(|n|n.checked_add(f.powers.len()as u64+128)).ok_or_else(||"E_LIMIT: compositional term extent".into())
}
/// Search a bounded, typed product/quotient lattice to fourth order.
/// Unlike a pair-only search, intermediate dimensions need not equal the
/// target. No dimensional coefficient is fitted from selection evidence.
/// Intermediate exact dimension signatures remain diverse; emitted terms
/// are ordinary arithmetic ASTs that participate in the existing fit beam.
pub(super) fn higher(features:&[MeasuredNumeric],unit:&Value,samples:&[Sample<'_>],b:&mut Budget<'_>)->Result<(Vec<(Value,Vec<f64>)>,Vec<(Value,Vec<f64>)>,Value)>{
    let Some(target)=linear_unit(unit)?else{return Ok((Vec::new(),Vec::new(),json!({"state":"opaque-or-affine-target-unit","attempts":0})));};
    let mut leaves=Vec::new();
    for f in features{
        b.branch()?;
        if leaves.len()>=MAX_FACTORS{break;}
        if !is_variable(&f.values,samples)||f.values.iter().zip(samples).any(|(x,s)|!s.selection&&!x.is_finite()){continue;}
        let Some(unit)=linear_unit(&f.unit)?else{continue;};
        let scale=scale_value(&unit.scale);
        let values=f.values.iter().map(|x|x*scale).collect::<Vec<_>>();
        if values.iter().zip(samples).any(|(x,s)|!s.selection&&!x.is_finite()){continue;}
        leaves.push(Factor{expr:scaled_expression(f.expr.clone(),scale),values,dimensions:unit.dimensions,powers:vec![]});
    }
    let count=leaves.len();
    let mut storage=0u64;
    for (i,f) in leaves.iter_mut().enumerate(){f.powers=vec![0;count];f.powers[i]=1;storage=storage.checked_add(factor_size(f,b)?).ok_or("E_LIMIT: composition leaves")?;}
    let cap=b.limits.memory_bytes/12;
    if storage>cap{return Err("E_RESOURCE_EXHAUSTED: typed higher-order basis leaves".into());}
    let mut frontier=leaves.clone();let mut seen=BTreeSet::<Vec<i8>>::new();
    for f in &leaves{seen.insert(f.powers.clone());}
    let mut terms=Vec::new();let mut factors=Vec::new();let mut attempted=0usize;let mut reached=1usize;
    let mut retained=0u64;let mut capped=false;
    for order in 2..=MAX_ORDER{
        let mut next=Vec::<Factor>::new();let mut by_signature=BTreeMap::<BTreeMap<String,i16>,usize>::new();let mut next_bytes=0u64;
        let order_end=attempted.saturating_add(MAX_HIGHER_ATTEMPTS/(MAX_ORDER-1)).min(MAX_HIGHER_ATTEMPTS);
        'frontier:for f in &frontier{
            for (index,leaf) in leaves.iter().enumerate(){
                for divide in [false,true]{
                    if attempted>=order_end{capped=true;break 'frontier;}
                    attempted+=1;b.branch()?;
                    let mut powers=f.powers.clone();
                    let previous=powers[index];
                    if (divide&&previous>0)||(!divide&&previous<0){continue;}
                    powers[index]+=if divide{-1}else{1};
                    if !seen.insert(powers.clone()){continue;}
                    let dims=dimensions(&f.dimensions,&leaf.dimensions,divide)?;
                    // Keep products and quotients as actual source terms;
                    // a failed fit-domain division cannot become a law.
                    b.charge(samples.len()as u64*2+1,0)?;
                    let values=f.values.iter().zip(&leaf.values).map(|(x,y)|if divide{x/y}else{x*y}).collect::<Vec<_>>();
                    if values.iter().zip(samples).any(|(x,s)|!s.selection&&!x.is_finite()){continue;}
                    let candidate=Factor{expr:ar(if divide{"div"}else{"mul"},vec![f.expr.clone(),leaf.expr.clone()]),
                        values,dimensions:dims.clone(),powers};
                    if order>=3{
                        for (dimension,scale,dest) in [(&target.dimensions,1.0/scale_value(&target.scale),&mut terms),(&BTreeMap::new(),1.0,&mut factors)]{
                            if &dims!=dimension||dest.len()>=MAX_HIGHER_TERMS||!scale.is_finite(){continue;}
                            let term=scaled_expression(candidate.expr.clone(),scale);
                            let values=candidate.values.iter().map(|v|v*scale).collect::<Vec<_>>();
                            let bytes=value_bytes(&term,cap,0)?.checked_add(values.len()as u64*8+128).ok_or("E_LIMIT: higher-order output basis")?;
                            if retained.checked_add(bytes).is_none_or(|n|n>cap){capped=true;continue;}
                            if values.iter().zip(samples).any(|(x,s)|!s.selection&&!x.is_finite()){continue;}
                            retained+=bytes;dest.push((term,values));
                        }
                    }
                    // Bound breadth and preserve alternatives in each unit
                    // signature. A dimensionally unrelated early term cannot
                    // consume the entire intermediate frontier.
                    if order<MAX_ORDER&&next.len()<MAX_INTERMEDIATE&&by_signature.get(&dims).copied().unwrap_or(0)<24{
                        let bytes=factor_size(&candidate,b)?;
                        if storage.checked_add(next_bytes).and_then(|n|n.checked_add(bytes)).is_some_and(|n|n<=cap){
                            next_bytes+=bytes;*by_signature.entry(dims).or_default()+=1;next.push(candidate);
                        }else{capped=true;}
                    }else if order<MAX_ORDER{capped=true;}
                }
            }
        }
        reached=order;
        if next.is_empty()||attempted>=MAX_HIGHER_ATTEMPTS{break;}
        frontier=next;storage=next_bytes;for f in &leaves{storage=storage.checked_add(factor_size(f,b)?).ok_or("E_LIMIT: retained higher-order basis")?;}
    }
    let report=json!({"schema":"asterion.native-higher-order-basis/1","attempts":attempted,"sourceFactors":count,
        "maximumOrder":MAX_ORDER,"reachedOrder":reached,"targetTerms":terms.len(),"dimensionlessTerms":factors.len(),
        "boundedFrontier":capped,"fitLabelsUsed":false,"selectionLabelsUsed":false,"independentAcceptance":false});
    Ok((terms,factors,report))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn collection_mean_generalizes_across_unseen_cardinalities()->Result<()>{
        let declaration=json!([{"path":"/regions","kind":"array","semanticType":"observed-regions","unit":"1",
            "rowPorts":[{"path":"/mass","kind":"number","semanticType":"mass","unit":"kg"}]}]);
        let fields=fields(&declaration,false)?;
        let records=[json!({"regions":[{"mass":1.0},{"mass":3.0}]}),json!({"regions":[{"mass":2.0}]}),
            json!({"regions":[{"mass":2.0},{"mass":4.0},{"mass":6.0}]})];
        let samples=records.iter().enumerate().map(|(i,r)|Sample{input:r,output:r,selection:i==2,id:"observation",root:"work"}).collect::<Vec<_>>();
        let cancel=std::sync::atomic::AtomicBool::new(false);
        let mut b=Budget::new(operative::Limits{work:10_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let (terms,_)=aggregates(&fields,&samples,&mut b)?;
        let mean=terms.iter().find(|f|f.expr["operator"]=="div"&&f.unit=="kg").ok_or("missing actual mean law")?;
        assert_eq!(mean.values,vec![2.0,2.0,4.0]);
        let program=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":mean.expr});
        assert_eq!(super::super::super::execute(&program,&records[2],&mut b,&mut |_,_,_,_|Err("unexpected host call".into()))?,json!(4.0));
        Ok(())
    }
    #[test]fn dimensional_three_factor_law_requires_intermediate_non_target_units()->Result<()>{
        let unit=|d:Value|json!({"dimensions":d,"scale":{"numerator":1,"denominator":1},"offset":{"numerator":0,"denominator":1}});
        let time=unit(json!({"time":1}));let acceleration=unit(json!({"length":1,"time":-2}));let distance=unit(json!({"length":1}));
        let empty=json!({});let samples=(0..5).map(|i|Sample{input:&empty,output:&empty,selection:i>=3,id:"observation",root:"work"}).collect::<Vec<_>>();
        let features=[MeasuredNumeric{expr:input("/acceleration"),values:vec![1.,2.,3.,5.,8.],unit:acceleration},
            MeasuredNumeric{expr:input("/time"),values:vec![2.,3.,4.,5.,6.],unit:time}];
        let cancel=std::sync::atomic::AtomicBool::new(false);
        let mut b=Budget::new(operative::Limits{work:10_000_000,memory_bytes:64<<20,..Default::default()},&cancel);
        let (terms,_,_)=higher(&features,&distance,&samples,&mut b)?;
        assert!(terms.iter().any(|(_,v)|v==&vec![4.,18.,48.,125.,288.]));Ok(())
    }
}
