//! Cumulative reuse of previously emitted native mechanisms as measured
//! search primitives. Reuse grants no acceptance: the new law still traverses
//! the existing fit, selection, controlled-contrast and independent gates.
use super::*;

pub(super) fn lineage(source:&Value,b:&mut Budget<'_>)->Result<(BTreeSet<String>,BTreeSet<String>)>{
    let program=&source["native"]["payload"];let prior=&program["induction"];
    let mut groups=prior["sourceWorkPartitions"].as_object().ok_or("E_EVIDENCE: reusable mechanism retained acquisition lineage")?
        .keys().cloned().collect::<BTreeSet<_>>();
    let mut originals=BTreeSet::new();
    for key in ["sourceRoots","measurementSourceRoots"]{
        for root in prior[key].as_array().into_iter().flatten(){originals.insert(root.as_str().ok_or("E_EVIDENCE: retained mechanism original digest")?.to_owned());}
    }
    if let Some(rows)=source["groups"].as_array(){for group in rows{groups.insert(group.as_str().ok_or("E_EVIDENCE: reused source work group")?.to_owned());}}
    if let Some(ancestors)=prior["cumulativeBasis"]["sources"].as_array(){for ancestor in ancestors{
        for(group,key)in [(false,"originalSourceClosure"),(true,"sourceGroupClosure")]{
            for value in ancestor[key].as_array().ok_or("E_EVIDENCE: transitive cumulative source closure")?{
                b.charge(1,0)?;let value=value.as_str().filter(|s|!s.is_empty()).ok_or("E_EVIDENCE: cumulative original lineage")?;
                if group{groups.insert(value.to_owned());}else{originals.insert(value.to_owned());}
            }
        }
    }}
    originals.insert(operative::field(source,"root")?.to_owned());
    value_bytes(&json!({"groups":groups,"originals":originals}),b.limits.memory_bytes/32,0)?;
    Ok((originals,groups))
}

fn remap(value:&Value,bindings:&BTreeMap<&str,&str>,b:&mut Budget<'_>,depth:u32)->Result<Value>{
    b.charge(1,0)?;
    if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: cumulative mechanism expansion depth".into());}
    if value["op"]=="const"{return Ok(value.clone());}
    if value["op"]=="input"{
        let path=operative::field(value,"path")?;
        let path=bindings.get(path).ok_or("E_SCOPE: reusable term reads an unbound measured input")?;
        return Ok(input(path));
    }
    match value{
        Value::Array(rows)=>Ok(Value::Array(rows.iter().map(|row|remap(row,bindings,b,depth+1)).collect::<Result<Vec<_>>>()?)),
        Value::Object(rows)=>{
            let mut out=Map::new();
            for(key,row)in rows{out.insert(key.clone(),remap(row,bindings,b,depth+1)?);}
            Ok(Value::Object(out))
        },
        _=>Ok(value.clone()),
    }
}

pub(super) fn acquire(evidence:&[Value],ins:&[Field<'_>],samples:&[Sample<'_>],
    partitions:&BTreeMap<&str,bool>,b:&mut Budget<'_>)->Result<(Vec<MeasuredNumeric>,Value)>{
    let mut features=Vec::new();let mut receipts=Vec::new();let mut rejected=Vec::new();
    let mut seen=BTreeSet::new();let mut extent=0u64;let cap=b.limits.memory_bytes/12;
    for source in evidence{
        b.branch()?;
        let program=&source["native"]["payload"];
        if source["epistemic"]!="retained-signed-native-source"||program["schema"]!="asterion.program/1"||
            program["induction"]["schema"]!="asterion.induced-mechanism/1"{continue;}
        let root=operative::field(source,"root")?;
        if source["rightsReceipt"].as_str().is_none_or(str::is_empty)||
            operative::digest("native-creator-evidence-record",&source["native"])?!=root{
            return Err("E_EVIDENCE: cumulative mechanism needs its actual authenticated source record and grant".into());
        }
        let prior=&program["induction"];
        let(originals,groups)=lineage(source,b)?;
        let overlap=groups.iter().any(|key|partitions.get(key.as_str()).copied()==Some(true))||
            originals.iter().any(|key|samples.iter().any(|s|s.selection&&key==s.root)||
                partitions.get(format!("native-measurement-root:{key}").as_str()).copied()==Some(true));
        if overlap{rejected.push(json!({"root":root,"reason":"prior-discovery-exposed-current-selection-lineage"}));continue;}
        // The entire retained program is checked and expanded. An alleged
        // body or provenance field supplied independently is insufficient.
        let body=expanded_induced_body(program,b)?;
        let prior_inputs=fields(&prior["measurementScope"]["inputs"],false)?;
        let prior_outputs=fields(&prior["measurementScope"]["outputs"],true)?;
        let mut bindings=BTreeMap::new();let mut ambiguous=false;
        for field in &prior_inputs{
            let matching=ins.iter().filter(|other|same_type(field,other)&&field.row_ports.len()==other.row_ports.len()&&
                field.row_ports.iter().zip(&other.row_ports).all(|(a,z)|a.path==z.path&&compatible_ports(a,z))).collect::<Vec<_>>();
            let exact=matching.iter().copied().find(|other|other.path==field.path);
            let selected=exact.or_else(||(matching.len()==1).then(||matching[0]));
            if let Some(selected)=selected{bindings.insert(field.path,selected.path);}else{ambiguous=true;break;}
        }
        if ambiguous{rejected.push(json!({"root":root,"reason":"unbound-or-ambiguous-typed-input-correspondence"}));continue;}
        let mapped=remap(&body,&bindings,b,0)?;
        check_discovered_term(&mapped,b,0)?;
        let candidate=json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":{},"body":mapped});
        let candidate_bytes=value_bytes(&candidate,cap,0)?;
        let vectors=(samples.len()as u64).checked_mul(prior_outputs.len()as u64).and_then(|n|n.checked_mul(8))
            .ok_or("E_LIMIT: cumulative observation matrix")?;
        if extent.checked_add(candidate_bytes).and_then(|n|n.checked_add(vectors)).is_none_or(|n|n>cap){
            return Err("E_RESOURCE_EXHAUSTED: cumulative mechanism search basis; resume with a smaller granted source page".into());
        }
        let mut columns=vec![Vec::<f64>::new();prior_outputs.len()];let mut applicable=true;
        for sample in samples{
            b.check()?;
            let outcome=b.with_memory_cap(cap,|b|super::super::execute(&candidate,sample.input,b,
                &mut |_,_,_,_|Err("E_EFFECT: reused discovered primitives cannot invoke host operations".into())));
            let value=match outcome{
                Ok(value)=>value,
                Err(error)if error.to_string().starts_with("E_NUMERIC")||error.to_string().starts_with("E_RANGE")=>{
                    // Out-of-domain behavior is not fabricated as a zero.
                    applicable=false;break;
                },
                Err(error)=>return Err(error),
            };
            for(field,column)in prior_outputs.iter().zip(&mut columns){
                if field.kind=="number"{column.push(numeric(typed(&value,field)?)?);}
            }
        }
        if !applicable{rejected.push(json!({"root":root,"reason":"reusable-law-outside-current-observed-domain"}));continue;}
        let mut used=Vec::new();
        for(field,values)in prior_outputs.iter().zip(columns){
            if field.kind!="number"{continue;}
            let expr=json!({"op":"get","value":candidate["body"],"path":field.path});
            let digest=operative::digest("native-reused-mechanism-term/1",&expr)?;
            if !seen.insert(digest.clone()){continue;}
            let size=value_bytes(&expr,cap,0)?.checked_add((values.len()as u64)*8+256).ok_or("E_LIMIT: retained cumulative basis")?;
            extent=extent.checked_add(size).filter(|n|*n<=cap).ok_or("E_RESOURCE_EXHAUSTED: cumulative mechanism feature residency")?;
            used.push(json!({"output":field.path,"semanticType":field.semantic,"unit":field.unit,"termDigest":digest}));
            features.push(MeasuredNumeric{expr,values,unit:field.unit.clone()});
        }
        if !used.is_empty(){receipts.push(json!({"root":root,"priorSearchScope":prior["searchScope"],
            "expandedBodyDigest":prior["expandedBodyDigest"],"inputCorrespondence":bindings,"features":used,
            "originalSourceClosure":originals,"sourceGroupClosure":groups,
            "authority":"search-primitive-only","newIndependentAcceptanceRequired":true}));}
    }
    Ok((features,json!({"schema":"asterion.cumulative-mechanism-basis/1","sources":receipts,
        "unavailable":rejected,"selectionTargetsUsed":false,"independentlyAccepted":false})))
}

// Find actual distinctions that could explain aliased fit observations.
// The result identifies measurements to acquire; it cannot assign a new
// semantic meaning or establish causality from numeric coincidence.
pub(super) fn deficiency(ins:&[Field<'_>],outs:&[Field<'_>],samples:&[Sample<'_>],b:&mut Budget<'_>)->Result<Value>{
    fn leaves(value:&Value,path:&str,declared:&[Field<'_>],out:&mut BTreeSet<String>,held:&mut u64,b:&mut Budget<'_>,depth:u32)->Result<()>{
        b.charge(1,0)?;
        if depth>b.limits.depth{return Err("E_RESOURCE_EXHAUSTED: missing-variable measurement depth".into());}
        if declared.iter().any(|field|path==field.path||path.strip_prefix(field.path).is_some_and(|tail|tail.starts_with('/'))){return Ok(());}
        if let Some(fields)=value.as_object(){
            for(key,child)in fields{leaves(child,&format!("{}/{}",path,key.replace('~',"~0").replace('/',"~1")),declared,out,held,b,depth+1)?;}
        }else if !value.is_array()&&!out.contains(path){
            *held=held.checked_add(path.len()as u64+128).filter(|n|*n<=b.limits.memory_bytes/32)
                .ok_or("E_RESOURCE_EXHAUSTED: missing-variable measurement catalog")?;
            out.insert(path.to_owned());
        }
        Ok(())
    }
    let mut equivalences=BTreeMap::<String,Vec<usize>>::new();let mut candidates=BTreeSet::new();let mut path_bytes=0;
    for(index,sample)in samples.iter().enumerate().filter(|(_,s)|!s.selection){
        let features=ins.iter().map(|field|typed(sample.input,field)).collect::<Result<Vec<_>>>()?;
        equivalences.entry(operative::digest("mechanism-measured-features",&json!(features))?).or_default().push(index);
        leaves(sample.input,"",ins,&mut candidates,&mut path_bytes,b,0)?;
    }
    let mut conflicts=Vec::new();let cap=b.limits.memory_bytes/16;let mut held=0u64;
    for members in equivalences.values(){
        for(i,&left)in members.iter().enumerate(){for &right in &members[i+1..]{
            b.branch()?;let a=&samples[left];let z=&samples[right];let mut different=Vec::new();
            for output in outs{if !measured_match(output,typed(a.output,output)?,typed(z.output,output)?,2.0,b)?{different.push(output.path);}}
            if different.is_empty(){continue;}
            let mut distinguishes=Vec::new();
            for path in &candidates{
                b.charge(1,0)?;
                if let(Some(x),Some(y))=(a.input.pointer(path),z.input.pointer(path)){
                    if x!=y{distinguishes.push(json!({"path":path,"leftDigest":operative::digest("missing-variable-value",x)?,
                        "rightDigest":operative::digest("missing-variable-value",y)?}));}
                }
            }
            let row=json!({"left":{"root":a.root,"id":a.id},"right":{"root":z.root,"id":z.id},
                "unexplainedOutputs":different,"discriminatingObservedVariables":distinguishes});
            held=held.checked_add(value_bytes(&row,cap,0)?).filter(|n|*n<=cap).ok_or("E_RESOURCE_EXHAUSTED: missing-variable witnesses")?;
            conflicts.push(row);
        }}
    }
    Ok(json!({"schema":"asterion.representation-deficiency/1","conflicts":conflicts,
        "diagnosis":if conflicts.is_empty(){"not-demonstrated"}else{"declared-inputs-do-not-identify-measured-output"},
        "nextEvidence":"independently measured typed distinctions and controlled alternatives",
        "selectionLabelsUsed":false,"causalConclusion":false,"canonicalWrite":false}))
}
