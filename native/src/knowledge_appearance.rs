//! Region correspondence for already enrolled Characters. A region is a
//! measured appearance component, never an inferred anatomical label.
use crate::{operative::Budget,visual_transfer::Rgb,Result};
use serde_json::{json,Value};
use std::collections::BTreeSet;

#[derive(Clone,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Region{
    color:Rgb,
    centroid:[f64;2],
    variance:[f64;2],
    area:f64,
    border:f64,
}
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Graph{regions:Vec<Region>,contacts:Vec<[usize;2]>}
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Appearance{kind:String,identity:String,graph:Graph,stable:Vec<bool>,spread:Vec<f64>}
fn dist(a:Rgb,b:Rgb)->f64{(0..3).map(|c|(a[c]-b[c]).powi(2)).sum::<f64>()}
fn closest(colors:&[Rgb],p:Rgb)->usize{
    (0..colors.len()).min_by(|&a,&b|dist(colors[a],p).total_cmp(&dist(colors[b],p))).unwrap_or_default()
}
fn graph(pixels:&[Rgb],w:usize,h:usize,b:&mut Budget<'_>)->Result<(Graph,Vec<usize>)>{
    if w<2||h<2||pixels.len()!=w*h{return Err("E_SHAPE: appearance grid".into())}
    let mut colors=vec![pixels[0]];
    let mut labels=vec![0;pixels.len()];
    for _ in 1..8{
        b.charge(pixels.len()as u64*260,0)?;
        let mut farthest=0.;let mut next=pixels[0];
        for &p in pixels{
            let d=dist(p,colors[closest(&colors,p)]);
            if d>farthest{farthest=d;next=p;}
        }
        if farthest<0.0025{break}
        colors.push(next);
    }
    for _ in 0..10{
        b.charge(pixels.len()as u64*320,0)?;
        let mut sums=vec![[0.;3];colors.len()];let mut counts=vec![0;colors.len()];
        let mut changed=false;
        for (i,&p) in pixels.iter().enumerate(){
            let j=closest(&colors,p);changed|=labels[i]!=j;labels[i]=j;
            for k in 0..3{sums[j][k]+=p[k];}counts[j]+=1;
        }
        for j in 0..colors.len(){if counts[j]>0{colors[j]=sums[j].map(|v|v/counts[j]as f64);}}
        if !changed{break}
    }
    let mut regions=colors.into_iter().map(|color|Region{color,centroid:[0.;2],variance:[0.;2],area:0.,border:0.}).collect::<Vec<_>>();
    let mut counts=[[0usize;8];8];
    for (i,&label) in labels.iter().enumerate(){
        let r=&mut regions[label];let(x,y)=(i%w,i/w);
        let point=[(x as f64+0.5)/w as f64,(y as f64+0.5)/h as f64];
        for k in 0..2{r.centroid[k]+=point[k];r.variance[k]+=point[k]*point[k];}
        r.area+=1.;
        if x==0||x+1==w||y==0||y+1==h{r.border+=1.;}
        for j in [if x>0{i-1}else{i},if y>0{i-w}else{i}]{
            let other=labels[j];if label!=other{counts[label.min(other)][label.max(other)]+=1;}
        }
    }
    let mut contacts=Vec::new();
    for (i,r) in regions.iter_mut().enumerate(){
        if r.area>0.{
            for k in 0..2{r.centroid[k]/=r.area;r.variance[k]=(r.variance[k]/r.area-r.centroid[k].powi(2)).max(0.);}
        }
        r.border/=(2*(w+h)-4)as f64;r.area/=pixels.len()as f64;
        for j in i+1..8{if counts[i][j]>=2{contacts.push([i,j]);}}
    }
    Ok((Graph{regions,contacts},labels))
}
// Minimum joint cost, with an explicit unmatched alternative for every
// canonical region. Exact subset DP is bounded by the eight-region domain.
fn align(a:&Graph,z:&Graph,b:&mut Budget<'_>)->Result<Vec<Option<usize>>>{
    b.charge(1_000_000,0)?;
    let size=1usize<<z.regions.len();
    let mut costs=vec![0.;size];let mut decisions=vec![vec![None;size];a.regions.len()];
    for (i,p) in a.regions.iter().enumerate().rev(){
        let mut next=vec![0.;size];
        for mask in 0..size{
            next[mask]=costs[mask]+0.18;
            for (j,q) in z.regions.iter().enumerate(){
                if mask&(1<<j)!=0||q.area==0.||p.area==0.{continue}
                let shape=(0..2).map(|k|(p.centroid[k]-q.centroid[k]).powi(2)+(p.variance[k]-q.variance[k]).abs()).sum::<f64>();
                let cost=costs[mask|(1<<j)]+dist(p.color,q.color)+0.25*shape+(p.area-q.area).powi(2);
                if cost<next[mask]{next[mask]=cost;decisions[i][mask]=Some(j);}
            }
        }
        costs=next;
    }
    let mut mask=0;let mut result=Vec::new();
    for choices in decisions{let j=choices[mask];if let Some(k)=j{mask|=1<<k;}result.push(j);}
    Ok(result)
}
pub(crate) fn construct(identity:&str,images:&[Vec<Rgb>],b:&mut Budget<'_>)->Result<(Value,Value)>{
    let (base,_)=graph(&images[0],32,32,b)?;
    let mut distances=vec![Vec::<f64>::new();base.regions.len()];
    let mut matched=Vec::new();
    for pixels in &images[1..]{
        let (g,_)=graph(pixels,32,32,b)?;
        let ids=align(&base,&g,b)?;
        for (i,item) in ids.iter().enumerate(){
            if let Some(j)=item{distances[i].push(libm::sqrt(dist(base.regions[i].color,g.regions[*j].color)));}
        }
        matched.push(ids);
    }
    let mut stable=Vec::new();let mut spread=Vec::new();
    for (i,d) in distances.iter_mut().enumerate(){
        d.sort_by(f64::total_cmp);
        let radius=d.get(d.len()/2).copied().unwrap_or(1.);
        let region=&base.regions[i];
        stable.push(d.len()>=2&&d.len()*2>images.len()-1&&region.area>0.004&&region.border<0.5&&radius<=0.2);
        spread.push(radius);
    }
    let supported=stable.iter().filter(|&&s|s).count();
    if supported<2{return Err("E_INCONCLUSIVE: fewer than two recurring non-background appearance regions".into())}
    let study=json!({"appearance":{"supported":supported,"regions":base.regions.len(),"contacts":base.contacts,
        "colorDistances":distances,"correspondence":matched,"unresolved":["anatomical labels","occluded surfaces","canonical variation"]},
        "independentQuality":"unevaluated"});
    Ok((serde_json::to_value(Appearance{kind:"CharacterRegions".into(),identity:identity.to_owned(),graph:base,stable,spread})?,study))
}
fn parse(row:&Value)->Result<Appearance>{
    let a:Appearance=serde_json::from_value(row["model"].clone())?;
    let n=a.graph.regions.len();
    if a.kind!="CharacterRegions"||!(2..=8).contains(&n)||a.identity.is_empty()||a.identity.len()>512||
        a.stable.len()!=n||a.spread.len()!=n||a.spread.iter().any(|s|!(0.0..=2.).contains(s))||
        a.graph.regions.iter().any(|r|r.color.iter().chain(&r.centroid).chain(&r.variance).chain([&r.area,&r.border]).any(|x|!(0.0..=1.0).contains(x)))||
        a.graph.contacts.len()>28||a.graph.contacts.iter().any(|&[i,j]|i>=j||j>=n){
        return Err("E_INTEGRITY: Character appearance graph".into())
    }
    Ok(a)
}
fn grid(t:&Value,b:&mut Budget<'_>)->Result<(Graph,Vec<usize>,usize)>{
    let shape=t["shape"].as_array().filter(|s|s.len()==4&&s[0]==1&&matches!(s[1].as_u64(),Some(3|4))).ok_or("E_TYPE: NCHW Character observation")?;
    let dim=|i:usize|shape[i].as_u64().filter(|x|(2..=65536).contains(x)).ok_or("E_SHAPE: Character image");
    let (w,h)=(dim(3)?as usize,dim(2)?as usize);
    let n=w.checked_mul(h).filter(|n|*n<=1<<22&&(*n as u64)*64+262144<=b.limits.memory_bytes).ok_or("E_LIMIT: appearance image")?;
    let v=t["values"].as_array().filter(|v|v.len()==n*shape[1].as_u64().unwrap_or(0)as usize).ok_or("E_SHAPE: image samples")?;
    let mut pixels=Vec::with_capacity(n);
    for i in 0..n{
        let mut p=[0.;3];
        for c in 0..3{p[c]=(v[c*n+i].as_f64().filter(|x|x.is_finite()).ok_or("E_TYPE: image sample")?.clamp(-1.,1.)+1.)*0.5;}
        pixels.push(p);
    }
    let (g,l)=graph(&pixels,w,h,b)?;Ok((g,l,n))
}
pub(crate) fn constrain(source:&Value,target:&mut Value,row:&Value,b:&mut Budget<'_>)->Result<()>{
    let a=parse(row)?;
    let strength=row["strength"].as_f64().filter(|s|(0.0..=1.0).contains(s)).ok_or("E_RANGE: appearance strength")?;
    let (g,labels,n)=grid(source,b)?;
    let matches=align(&a.graph,&g,b)?;
    let mut corrections=[[0.;3];8];
    let out=target["values"].as_array_mut().filter(|v|v.len()==n*3||v.len()==n*4).ok_or("E_SHAPE: appearance output")?;
    let mut counts=[0usize;8];
    for (i,&j) in labels.iter().enumerate(){
        if out.len()==4*n&&out[3*n+i].as_f64()==Some(-1.){continue}
        counts[j]+=1;
        for c in 0..3{corrections[j][c]+=out[c*n+i].as_f64().ok_or("E_TYPE: visual output")?;}
    }
    let mut active=[false;8];
    for (i,j) in matches.iter().enumerate(){
        if let Some(j)=*j{
            if !a.stable[i]||counts[j]==0{continue}
            active[j]=true;
            for c in 0..3{
                let target=2.*a.graph.regions[i].color[c]-1.;
                let shift=target-corrections[j][c]/counts[j]as f64;
                let tolerance=2.*a.spread[i];
                corrections[j][c]=strength*shift.signum()*(shift.abs()-tolerance).max(0.);
            }
        }
    }
    if !active.iter().any(|&x|x){return Err("E_INCONCLUSIVE: generated image has no compatible Character regions".into())}
    for (i,&j) in labels.iter().enumerate(){
        if !active[j]||(out.len()==4*n&&out[3*n+i].as_f64()==Some(-1.)){continue}
        for c in 0..3{out[c*n+i]=json!((out[c*n+i].as_f64().ok_or("E_TYPE: image")?+corrections[j][c]).clamp(-1.,1.));}
    }
    Ok(())
}
pub(crate) fn compare(t:&Value,roster:&Value,b:&mut Budget<'_>)->Result<Value>{
    if roster.is_null(){return Ok(Value::Null)}
    let rows=roster.as_array().filter(|r|r.len()<=12).ok_or("E_LIMIT: Character comparison roster")?;
    if rows.is_empty(){return Ok(Value::Null)}
    let (graph,_,_)=grid(t,b)?;
    let mut ids=BTreeSet::new();let mut comparisons=Vec::new();
    for row in rows{
        let a=parse(row)?;
        if !ids.insert(a.identity.clone()){return Err("E_CONFLICT: repeated Character identity".into())}
        let mapping=align(&a.graph,&graph,b)?;
        let mut retained=Vec::new();let mut missing=Vec::new();
        for (i,m) in mapping.iter().enumerate(){
            if !a.stable[i]{continue}
            if let Some(j)=*m{retained.push(json!({"region":i,"observed":j,
                "colorDistance":libm::sqrt(dist(a.graph.regions[i].color,graph.regions[j].color)),"observedSpread":a.spread[i]}));}
            else{missing.push(i);}
        }
        let mut conserved=0;let mut disrupted=0;
        for &[i,j] in &a.graph.contacts{
            if !a.stable[i]||!a.stable[j]{continue}
            if let (Some(u),Some(v))=(mapping[i],mapping[j]){
                if graph.contacts.contains(&[u.min(v),u.max(v)]){conserved+=1}else{disrupted+=1}
            }
        }
        comparisons.push(json!({"candidate":a.identity,"revision":row["revision"],"namespace":row["namespace"],
            "sha256":row["sha256"],"taxonomy":row["taxonomy"],"regions":retained,"missing":missing,
            "preservedContacts":conserved,"disruptedContacts":disrupted,"status":"uncalibrated","identity":null}));
    }
    Ok(json!({"comparisons":comparisons,"canonicalWrite":false,"requiresIndependentIdentification":true}))
}
