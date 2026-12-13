//! Prospective comparison on a self-contained signed edition. The target
//! never enters the producer. No file write, identity decision or authority
//! to promote an edition is available here.
use super::*;

fn number(v:&Value)->Result<f64>{
    v.as_f64().filter(|x|x.is_finite()&&x.abs()<1e12).ok_or_else(||"E_NUMERIC: observation".into())
}
fn array(v:&Value,max:usize)->Result<&[Value]>{
    v.as_array().filter(|a|!a.is_empty()&&a.len()<=max).map(Vec::as_slice).ok_or_else(||"E_SHAPE: observation".into())
}
fn tensor(v:&Value,rank:usize,max:usize)->Result<(Vec<usize>,Vec<f64>)>{
    let shape=array(&v["shape"],rank)?.iter().map(|x|x.as_u64().filter(|n|*n>0&&*n<=max as u64)
        .map(|n|n as usize).ok_or("E_SHAPE: dimension")).collect::<std::result::Result<Vec<_>,_>>()?;
    let a=array(&v["values"],max)?;
    if shape.len()!=rank||shape[0]!=1||shape.iter().try_fold(1usize,|x,&y|x.checked_mul(y))!=Some(a.len()){
        return Err("E_SHAPE: observation tensor".into())
    }
    Ok((shape,a.iter().map(number).collect::<Result<Vec<_>>>()?))
}
fn geometry(p:&Value,target:&Value,b:&mut Budget<'_>)->Result<Value>{
    let mesh=&p["asset"];
    let rows=array(&mesh["vertices"],65536)?;
    let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
    let mut vertices=Vec::new();
    for row in rows{
        b.charge(96,0)?;
        let point=[number(&row[0])?,number(&row[1])?,number(&row[2])?];
        for i in 0..3{lo[i]=lo[i].min(point[i]);hi[i]=hi[i].max(point[i]);}
        vertices.push(point);
    }
    let scale=(0..3).map(|k|hi[k]-lo[k]).fold(0.,f64::max);
    if scale<=1e-12{return Err("E_GEOMETRY: collapsed surface".into())}
    let mut incidence=std::collections::BTreeMap::<(usize,usize),(usize,i32)>::new();
    let mut used=BTreeSet::new();let mut collapsed=0;let mut worst=0f64;
    for face in array(&mesh["faces"],131072)?{
        b.charge(1024,0)?;
        let mut ids=[0;3];
        for i in 0..3{
            ids[i]=face[i].as_u64().filter(|x|*x<rows.len()as u64).ok_or("E_TOPOLOGY: face index")? as usize;
            used.insert(ids[i]);
        }
        let edge=|i:usize,j:usize|std::array::from_fn::<f64,3,_>(|k|(vertices[ids[i]][k]-vertices[ids[j]][k])/scale);
        let x=edge(1,0);let y=edge(2,0);
        let area=libm::sqrt((0..3).map(|k|(x[k]*y[(k+1)%3]-x[(k+1)%3]*y[k]).powi(2)).sum::<f64>());
        if area<=1e-10{collapsed+=1;}
        let mut sum=0.;
        for k in 0..3{
            let (a,z)=(ids[k],ids[(k+1)%3]);
            let entry=incidence.entry((a.min(z),a.max(z))).or_default();
            entry.0+=1;entry.1+=if a<z{1}else{-1};
            sum+=edge(k,(k+1)%3).iter().map(|v|v*v).sum::<f64>();
        }
        worst=worst.max(1.-2.*libm::sqrt(3.)*area/sum.max(1e-14));
    }
    let weights=array(&mesh["weights"],rows.len())?;
    if weights.len()!=rows.len(){return Err("E_SHAPE: vertex influence rows".into())}
    let mut unbound=0;let mut defect=0f64;
    for row in weights{
        let mut sum=0.;
        for w in array(row,256)?{b.charge(8,0)?;let w=number(w)?;sum+=w;defect=defect.max(-w);}
        if sum<=0.{unbound+=1}
        defect=defect.max((sum-1.).abs());
    }
    let dimensions=[number(&target[0])?,number(&target[1])?,number(&target[2])?];
    let longest=dimensions.iter().copied().fold(0.,f64::max);
    if longest<=0.||dimensions.iter().any(|d|*d<0.){return Err("E_SHAPE: expected proportions".into())}
    let errors=std::array::from_fn::<_,3,_>(|i|((hi[i]-lo[i])/scale-dimensions[i]/longest).abs());
    Ok(json!({"width":errors[0],"height":errors[1],"depth":errors[2],"degenerateFaces":collapsed,
        "unusedVertices":rows.len()-used.len(),"worstTriangleDistortion":worst,"unboundVertices":unbound,"weightDefect":defect,
        "nonManifoldEdges":incidence.values().filter(|v|v.0>2).count(),"windingConflicts":incidence.values().filter(|v|v.0==2&&v.1!=0).count()}))
}

fn motion(p:&Value,target:&Value,b:&mut Budget<'_>)->Result<Value>{
    let (s,v)=tensor(&p["rawFrames"],5,1<<21)?;
    let (frames,h,w)=(s[2],s[3],s[4]);
    if s[1]<3||frames<3||h<8||w<8{return Err("E_SHAPE: need adjacent RGB frames".into())}
    let n=h*w;
    let gray=|t:usize,x:usize,y:usize|{
        let i=t*n+y*w+x;
        0.2126*v[i]+0.7152*v[i+frames*n]+0.0722*v[i+2*frames*n]
    };
    let mut track=Vec::<[f64;2]>::new();let mut residual=0.;
    let mut ambiguous=0;let mut total=0;
    for t in 1..frames{
        let mut shifts=[Vec::new(),Vec::new()];
        for y in (3..h-3).step_by(3){for x in (3..w-3).step_by(3){
            b.charge(16384,0)?;
            let mut first=f64::INFINITY;let mut second=first;let mut best=[0.;2];
            for dy in -2isize..=2{for dx in -2isize..=2{
                let mut err=0.;
                for j in y-1..=y+1{for i in x-1..=x+1{
                    err+=(gray(t-1,i,j)-gray(t,(i as isize+dx)as usize,(j as isize+dy)as usize)).abs();
                }}
                if err<first{second=first;first=err;best=[dx as f64,dy as f64];}else{second=second.min(err)}
            }}
            total+=1;residual+=first/9.;
            if second-first<1e-6{ambiguous+=1;continue}
            for k in 0..2{shifts[k].push(best[k]);}
        }}
        if shifts[0].is_empty(){return Err("E_AMBIGUOUS: unresolved frame displacement".into())}
        track.push(shifts.map(|mut a|{a.sort_by(f64::total_cmp);(a[a.len()/2]+a[(a.len()-1)/2])*0.5}));
    }
    let delta=|k:usize|track.iter().map(|p|p[k]).sum::<f64>();
    let jitter=track.windows(2).map(|v|(v[0][0]-v[1][0]).abs()+(v[0][1]-v[1][1]).abs()).sum::<f64>()/(frames-2)as f64;
    Ok(json!({"horizontalTravel":(delta(0)/w as f64-number(&target[0])?).abs(),
        "verticalTravel":(delta(1)/h as f64-number(&target[1])?).abs(),
        "velocityVariation":jitter,"motionResidual":residual/total as f64,"ambiguousBlocks":ambiguous}))
}

// Compare energy envelopes, lag structure and band redistribution separately.
// Reference samples are planar PCM normalized by the host. Channels stay
// independent, including phase opposition which a mono mix would erase.
fn acoustic(p:&Value,target:&Value,voice:bool,b:&mut Budget<'_>)->Result<Value>{
    let (s,out)=tensor(&p["audio"],3,1<<19)?;
    let (r,truth)=tensor(target,3,1<<19)?;
    let n=if voice{p["timeline"]["end"].as_u64().ok_or("E_SHAPE: vocal crop")? as usize}else{s[2]};
    if n<128||n>s[2]||r[2]<128||s[1]!=r[1]{return Err("E_SHAPE: audio duration or channel layout".into())}
    let features=|x:&[f64],b:&mut Budget<'_>|->Result<(Vec<f64>,Vec<f64>,Vec<f64>,f64)>{
        let mut envelope=Vec::new();let mut bands=Vec::new();let mut lag=Vec::new();
        let dc=x.iter().sum::<f64>()/x.len()as f64;
        let energy=x.iter().map(|v|(v-dc).powi(2)).sum::<f64>();
        if energy<=1e-12{return Err("E_INCOMPLETE: no acoustic variation".into())}
        for i in 0..16{
            let part=&x[i*x.len()/16..(i+1)*x.len()/16];
            envelope.push(libm::sqrt(part.iter().map(|v|(v-dc).powi(2)).sum::<f64>()/energy));
        }
        // Orthogonal pair differences at successively halved rates.
        let mut data=x.iter().map(|v|v-dc).collect::<Vec<_>>();
        for _ in 0..7{
            b.charge(data.len()as u64*24,0)?;
            bands.push(data.chunks_exact(2).map(|a|(a[0]-a[1]).powi(2)*0.5).sum::<f64>()/energy);
            data=data.chunks_exact(2).map(|a|(a[0]+a[1])*std::f64::consts::FRAC_1_SQRT_2).collect();
        }
        for d in 1..=96{
            b.charge(x.len()as u64*8,0)?;
            lag.push(x[d..].iter().zip(x).map(|(l,r)|(l-dc)*(r-dc)).sum::<f64>()/energy);
        }
        Ok((envelope,bands,lag,dc))
    };
    let mut errors=[0f64;4];
    for c in 0..s[1]{
        let a=features(&out[c*s[2]..c*s[2]+n],b)?;
        let z=features(&truth[c*r[2]..(c+1)*r[2]],b)?;
        let distance=|x:&[f64],y:&[f64]|x.iter().zip(y).map(|(u,v)|(u-v).abs()).sum::<f64>()/x.len()as f64;
        errors[0]+=distance(&a.0,&z.0);errors[1]+=distance(&a.1,&z.1);
        errors[2]+=distance(&a.2,&z.2);errors[3]+=(a.3-z.3).abs();
    }
    Ok(json!({"durationSamples":n.abs_diff(r[2]),"energyContour":errors[0],"scaleBands":errors[1],
        "periodicity":errors[2],"dcOffset":errors[3]}))
}

fn tree_errors(tree:&Value,target:&Value,b:&mut Budget<'_>)->Result<Value>{
    let nodes=array(&tree["nodes"],1024)?;
    let mut ids=std::collections::BTreeMap::new();
    for node in nodes{
        let id=node["id"].as_u64().ok_or("E_TREE: node address")?;
        if ids.insert(id,node).is_some(){return Err("E_TREE: repeated address".into())}
    }
    let root=tree["root"].as_u64().ok_or("E_TREE: root")?;
    let mut stack=vec![root];let mut visited=BTreeSet::new();
    let mut duplicates=0;
    while let Some(id)=stack.pop(){
        b.branch()?;
        if !visited.insert(id){return Err("E_TREE: reused or cyclic child".into())}
        let row=ids.get(&id).ok_or("E_TREE: missing child")?;
        let mut keys=BTreeSet::new();
        if let Some(entries)=row["entries"].as_array(){
            for e in entries{
                b.branch()?;
                if !keys.insert(operative::field(e,"key")?){duplicates+=1;}
                stack.push(e["value"].as_u64().ok_or("E_TREE: entry address")?);
            }
        }
        if let Some(items)=row["items"].as_array(){for e in items{
            b.branch()?;stack.push(e.as_u64().ok_or("E_TREE: item address")?);
        }}
    }
    let mut missing=0;let mut wrong=0;
    for assertion in array(target,32)?{
        let mut at=Some(root);
        for key in array(&assertion["path"],32)?{
            let Some(node)=at.and_then(|id|ids.get(&id))else{break};
            at=if let Some(entries)=node["entries"].as_array(){
                b.charge(entries.len()as u64*256,0)?;
                entries.iter().find(|e|&e["key"]==key).and_then(|e|e["value"].as_u64())
            }else{
                key.as_str().and_then(|s|s.parse::<usize>().ok()).and_then(|i|node["items"][i].as_u64())
            };
        }
        if let Some(row)=at.and_then(|id|ids.get(&id)){
            let actual=match row["value"].as_str(){Some(s)=>s.to_owned(),None=>row["value"].to_string()};
            if row.get("value").is_none()||assertion["literal"]!=actual{wrong+=1;}
        }else{missing+=1}
    }
    Ok(json!({"unreachableNodes":nodes.len()-visited.len(),"duplicateKeys":duplicates,
        "missingPaths":missing,"contradictedValues":wrong}))
}
fn text_input(text:&str,n:usize,markers:bool)->Result<Value>{
    let mut v=Vec::new();
    if markers{v.push(1u32)}
    v.extend(text.bytes().map(|x|x as u32+8));
    if markers{v.push(2)}
    if v.len()>n||text.trim().is_empty(){return Err("E_SHAPE: complete evidence must fit the acquired lexical window".into())}
    v.resize(n,0);
    Ok(json!({"shape":[1,n],"dtype":"int32","values":v}))
}
fn entailment(v:&Value,target:&Value)->Result<Value>{
    let (_,scores)=tensor(v,2,3)?;
    let label=target.as_u64().filter(|v|*v<3).ok_or("E_TYPE: expected relation")? as usize;
    if scores.len()!=3{return Err("E_SHAPE: entailment logits".into())}
    let largest=scores.iter().copied().fold(f64::NEG_INFINITY,f64::max);
    let sum=scores.iter().map(|x|libm::exp(x-largest)).sum::<f64>();
    let mut error=0.;let mut stronger=0;
    for (i,s) in scores.iter().enumerate(){
        if i!=label&&*s>=scores[label]{stronger+=1}
        error+=(libm::exp(s-largest)/sum-if i==label{1.}else{0.}).powi(2);
    }
    Ok(json!({"competingLabelsAtOrAboveTruth":stronger,"squaredProbabilityError":error,
        "negativeLogLikelihood":largest-scores[label]+libm::log(sum)}))
}
fn localization(v:&Value,target:&Value)->Result<Value>{
    let (s,masks)=tensor(v,4,65536)?;
    let a=[number(&target[0])?,number(&target[1])?,number(&target[2])?,number(&target[3])?];
    if !(0.<=a[0]&&a[0]<a[2]&&a[2]<=1.&&0.<=a[1]&&a[1]<a[3]&&a[3]<=1.){
        return Err("E_FRAME: normalized foreground rectangle".into())
    }
    let mut best=None;
    for mask in masks.chunks_exact(s[2]*s[3]){
        let mut inside=0.;let mut outside=0.;let mut count=0usize;
        for (i,z) in mask.iter().enumerate(){
            let x=((i%s[3])as f64+0.5)/s[3]as f64;let y=((i/s[3])as f64+0.5)/s[2]as f64;
            let p=1./(1.+libm::exp(-z.clamp(-60.,60.)));
            if x>=a[0]&&y>=a[1]&&x<a[2]&&y<a[3]{inside+=1.-p;count+=1}else{outside+=p}
        }
        if count==0||count==mask.len(){return Err("E_AMBIGUOUS: rectangle needs interior and exterior mask support".into())}
        let miss=inside/count as f64;let leak=outside/(mask.len()-count)as f64;
        if best.is_none_or(|(m,l):(f64,f64)|miss+leak<m+l){best=Some((miss,leak))}
    }
    let (miss,leak)=best.ok_or("E_INCOMPLETE: no region queries")?;
    Ok(json!({"interiorMiss":miss,"exteriorLeakage":leak}))
}
impl NativeSession{
    pub(super) fn production_probe(&self,q:&Value,b:&mut Budget<'_>,cancel:Arc<AtomicBool>)->Result<Value>{
        let m=&self.source.reader.manifest().manifest;
        if !self.compute||self.output_only||self.source.reader.authority()!=AuthorityState::Authorized||
            q["expected"]!=self.source.revision()||!m.dependencies.is_empty(){
            return Err("E_PERMISSION: current signed self-contained trial required".into())
        }
        let profile=match m.profile{Some(Profile::Executable(n @ 3..=9))=>n,_=>return Err("E_TYPE: probe profile".into())};
        let _held=self.reserve_external(16<<20)?;
        let case=&q["case"];let target=&q["target"];
        let brief=operative::field(case,"brief")?;
        let seed=array(&q["seed"],32)?;
        if seed.len()!=32||seed.iter().any(|v|v.as_u64().is_none_or(|n|n>255)){return Err("E_TYPE: paired seed".into())}
        let call=|op:&str,input:Value,b:&mut Budget<'_>|->Result<Value>{
            let mut r=self.invoke_metered(&json!({"operation":op,"inputs":input,"seed":seed}),b,cancel.clone())?;
            if r["namespace"]!=self.source.namespace()||r["revision"]!=self.source.revision(){
                return Err("E_STALE: comparison head changed".into())
            }
            self.check_output_retention(&r["dependencies"],"local",&cancel)?;
            Ok(r["result"].take())
        };
        let (output,errors,scope)=if profile==7{
            let r=call("writing/semantic-entailment",json!({"brief_tokens":text_input(brief,256,true)?,
                "plan_tokens":text_input(operative::field(case,"argument")?,256,true)?,
                "statement_tokens":text_input(operative::field(case,"statement")?,256,true)?}),b)?;
            let errors=entailment(&r["outputs"]["logits"],target)?;
            (r,errors,"three-way semantic consistency only")
        }else if profile==8{
            let mut labels=m.exports.keys().filter_map(|s|s.strip_prefix("owned/")?.strip_suffix("/perception"));
            let label=labels.next().ok_or("E_INCOMPLETE: perception")?;
            if labels.next().is_some(){return Err("E_AMBIGUOUS: perception".into())}
            let ctx=call(&format!("owned/{label}/context"),json!({"tokens":text_input(brief,32,false)?}),b)?;
            let r=call(&format!("owned/{label}/perception"),json!({"image":q["image"],"native":ctx["outputs"]["context"]}),b)?;
            let errors=localization(&r["outputs"]["mask_logits"],target)?;
            (r,errors,"mask support for an annotated rectangle, no identity decision")
        }else{
            let mut input=json!({"instruction":brief,"revision":self.source.revision(),"seed":seed});
            let op=match profile{
                3=>{input["construction"]=case["argument"].clone();"geometry"},
                4=>{input["frameRate"]=case["argument"].clone();"animation"},
                5=>{input["score"]=case["argument"].clone();"sound"},
                6=>{input["phones"]=case["argument"].clone();input["notes"]=case["notes"].clone();"voice"},
                9=>{input["derivative"]=case["argument"].clone();"knowledge-proposal"},
                _=>return Err("E_TYPE: unsupported profile".into())
            };
            let r=call(&format!("produce/{op}"),input,b)?;
            let p=&r["objects"][1]["payload"];
            if !p.is_object(){return Err("E_INCOMPLETE: missing operational observation".into())}
            let (errors,scope)=match profile{
                3=>(geometry(p,target,b)?,"mesh incidence, proportions and skin binding"),
                4=>(motion(p,target,b)?,"short-range screen motion, excludes articulated contacts"),
                5|6=>(acoustic(p,target,profile==6,b)?,"acoustic reference only, excludes musical intent, language and speaker identity"),
                _=>(tree_errors(&p["typedTree"],target,b)?,"proposal tree and expected facts only, downstream operation untested")
            };
            (r,errors,scope)
        };
        let digest=operative::digest_metered("production-probe", &output,&mut |n|b.charge(n,0))?;
        let r=json!({"revision":self.source.revision(),"outputDigest":digest,"errors":errors,"scope":scope,
            "qualityAccepted":false,"canonicalWrite":false});
        b.output(&r)?;Ok(r)
    }
}
