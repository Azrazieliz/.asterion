// Evidence is the decoded raster, never the requested layout. A named part
// is grounded by a user swatch and a contiguous support, not its spelling.
use super::{Budget,Result,Value,json};
use std::collections::{BTreeMap,BTreeSet};
type Rgb=[f64;3];
fn distance(a:Rgb,z:Rgb)->f64{
    libm::sqrt((0..3).map(|k|(a[k]-z[k]).powi(2)).sum())
}
fn neighbours(i:usize,w:usize,h:usize)->[usize;4]{
    [if i%w>0{i-1}else{i},if i%w+1<w{i+1}else{i},
     if i>=w{i-w}else{i},if i+w<h*w{i+w}else{i}]
}
fn component(start:usize,seen:&mut [bool],w:usize,h:usize,allow:impl Fn(usize)->bool)->Vec<usize>{
    let mut q=vec![start];seen[start]=true;
    let mut at=0;
    while at<q.len(){
        for j in neighbours(q[at],w,h){
            if !seen[j]&&allow(j){seen[j]=true;q.push(j);}
        }
        at+=1;
    }
    q
}
pub(super) fn inspect(q:&Value,b:&mut Budget<'_>)->Result<Value>{
    let (w,h)=(super::axis(&q["width"],256)?,super::axis(&q["height"],256)?);
    let n=w*h;
    let bytes=super::bytes(q["rgba"].as_str().ok_or("E_TYPE: scene pixels")?,4*n)?;
    let nodes=q["scene"]["parts"].as_array().filter(|v|v.len()<=12).ok_or("E_LIMIT: scene parts")?;
    let links=q["scene"]["links"].as_array().filter(|v|v.len()<=32).ok_or("E_LIMIT: scene links")?;
    let mut colors=Vec::<Rgb>::new();
    for node in nodes{
        let rgb=super::bytes(node["rgb"].as_str().ok_or("E_TYPE: scene swatch")?,3)?;
        let c=std::array::from_fn(|k|rgb[k]as f64/255.);
        if colors.iter().any(|&a|distance(a,c)<0.12){return Err("E_AMBIGUOUS: close scene swatches".into())}
        colors.push(c);
    }
    b.charge(n as u64*(512+nodes.len()as u64*256+links.len()as u64*32),0)?;
    let pixels=bytes.chunks_exact(4).map(|p|{
        let a=p[3]as f64/255.;
        std::array::from_fn(|k|a*p[k]as f64/255.+(1.-a)*0.5)
    }).collect::<Vec<Rgb>>();
    let none=nodes.len();
    let mut labels=vec![none;n];let mut edge=vec![0.;n];
    let mut energy=[0.;3];let mut mirror=0.;let mut clipping=0;
    let mut cells=[[0.;3];16];
    for (i,&p) in pixels.iter().enumerate(){
        if i%1024==0{b.check()?}
        let (x,y)=(i%w,i/w);
        if bytes[4*i+3]<128{continue}
        let mut best=0.28;
        for (k,&c) in colors.iter().enumerate(){
            let d=distance(p,c);
            if d<best{labels[i]=k;best=d;}
        }
        if p.iter().any(|&x|x==0.||x==1.){clipping+=1;}
        mirror+=distance(p,pixels[y*w+w-1-x]);
        for (k,r) in [1,(w.min(h)/12).max(2),(w.min(h)/4).max(3)].into_iter().enumerate(){
            let d=(distance(p,pixels[y*w+(x+r).min(w-1)])+distance(p,pixels[(y+r).min(h-1)*w+x]))*0.5;
            if k==0{edge[i]=d;}
            energy[k]+=d;
            cells[4*(y*4/h)+x*4/w][k]+=d;
        }
    }
    let mut seen=vec![false;n];let mut mass=vec![0usize;none];
    let mut main=vec![Vec::<usize>::new();none];let mut second=vec![0usize;none];
    for i in 0..n{
        let k=labels[i];if k==none||seen[i]{continue}
        let mut part=component(i,&mut seen,w,h,|j|labels[j]==k);
        mass[k]+=part.len();
        if part.len()>main[k].len(){std::mem::swap(&mut main[k],&mut part);}
        second[k]=second[k].max(part.len());
    }
    let mut owner=vec![none;n];
    for (k,v) in main.iter().enumerate(){for &i in v{owner[i]=k;}}
    let mut centers=vec![[0.;2];none];let mut contacts=BTreeSet::new();
    let mut apertures=BTreeSet::new();let mut focal=vec![0.;none];
    let mut observed=Vec::new();let mut errors=BTreeMap::new();
    let mut uncertain=Vec::new();
    for (k,part) in main.iter().enumerate(){
        b.check()?;
        let m=part.len()as f64;
        let present=part.len()>=(n/500).max(3);
        errors.insert(format!("absent/{k}"),if present{0.}else{1.});
        if !present{observed.push(Value::Null);continue}
        if second[k]*2>=part.len(){uncertain.push(k);}
        let mut lo=[w,h];let mut hi=[0usize;2];let mut chroma=0.;
        for &i in part{
            let xy=[i%w,i/w];
            for t in 0..2{
                centers[k][t]+=(xy[t]as f64+0.5)/m/[w,h][t]as f64;
                lo[t]=lo[t].min(xy[t]);hi[t]=hi[t].max(xy[t]);
            }
            chroma+=distance(pixels[i],colors[k])/m;
            focal[k]+=edge[i]/libm::sqrt(m);
            for j in neighbours(i,w,h){
                if owner[j]!=none&&owner[j]!=k{contacts.insert((k,owner[j]));}
            }
        }
        let mut holes=0;
        seen.fill(false);
        for i in 0..n{
            if seen[i]||owner[i]==k{continue}
            let region=component(i,&mut seen,w,h,|j|owner[j]!=k);
            if region.len()>=2&&region.iter().all(|&j|j%w>0&&j%w+1<w&&j>=w&&j+w<n){
                holes+=1;
                for j in region{if owner[j]!=none{apertures.insert((owner[j],k));}}
            }
        }
        let ratio=(hi[0]-lo[0]+1)as f64/(hi[1]-lo[1]+1)as f64;
        let shape=match nodes[k]["shape"].as_str(){
            Some("tall")=>(ratio-0.8).max(0.),Some("wide")=>(1.25-ratio).max(0.),
            Some("ring")=>if holes>0{0.}else{1.},
            Some("solid")=>holes as f64,Some("any")=>0.,_=>return Err("E_TYPE: scene morphology".into())
        };
        errors.insert(format!("shape/{k}"),shape);
        errors.insert(format!("swatch/{k}"),chroma);
        errors.insert(format!("fragmentation/{k}"),1.-m/mass[k]as f64);
        observed.push(json!({"center":centers[k],"box":[lo,hi],"area":m/n as f64,"holes":holes,"focus":focal[k]}));
    }
    let mut means=vec![[0f64;3];none];
    for (k,part) in main.iter().enumerate(){
        for &i in part{for c in 0..3{means[k][c]+=pixels[i][c]/part.len()as f64;}}
    }
    // Compare opposing chromatic directions after separating achromatic
    // energy. A neutral patch cannot satisfy a complementary palette.
    let opponent=|k:usize|{
        let [r,g,b]=means[k];
        [r-g,(r+g-2.*b)/libm::sqrt(3.)]
    };
    let mut chains=0;
    for (k,link) in links.iter().enumerate(){
        let index=|t:usize|link[t].as_u64().filter(|i|*i<none as u64).map(|v|v as usize).ok_or("E_RANGE: scene endpoint");
        let (a,z)=(index(0)?,index(2)?);
        if a==z{return Err("E_CONFLICT: self relation".into())}
        let binary=|ok:bool|if ok{0.}else{1.};
        let loss=if observed[a].is_null()||observed[z].is_null(){1.}else{match link[1].as_str(){
            Some("left")=>(centers[a][0]+0.08-centers[z][0]).max(0.),
            Some("above")=>(centers[a][1]+0.08-centers[z][1]).max(0.),
            Some("touch")=>binary(contacts.contains(&(a,z))),
            Some("inside")=>binary(apertures.contains(&(a,z))),
            Some("focus")=>(1.2*focal[z]+0.01-focal[a]).max(0.),
            Some("larger")=>(1.1-main[a].len()as f64/main[z].len()as f64).max(0.),
            Some("complement")=>{
                let [r,s]=opponent(a);let [u,v]=opponent(z);
                let aa=r*r+s*s;let zz=u*u+v*v;
                if aa.min(zz)<0.012{1.}else{(0.75+(r*u+s*v)/libm::sqrt(aa*zz)).max(0.)}
            },
            Some("path")=>{
                let t=index(3)?;
                if a==t||z==t||observed[t].is_null(){1.}else{
                    // A distinct intermediate fixation must project inside
                    // the route, with an ordered fall in local edge energy.
                    let dx=centers[t][0]-centers[a][0];let dy=centers[t][1]-centers[a][1];
                    let ux=centers[z][0]-centers[a][0];let uy=centers[z][1]-centers[a][1];
                    let len=dx*dx+dy*dy;
                    if len<0.0225{1.}else{
                        let p=(ux*dx+uy*dy)/len;
                        let side=(ux*dy-uy*dx).abs()/len;
                        let fall=|x:usize,y:usize|(1.1*focal[y]+0.01-focal[x]).max(0.)/(0.1+focal[y]);
                        (0.25-p).max(0.).max((p-0.75).max(0.)).max((side-0.28).max(0.))
                            .max(fall(a,z)).max(fall(z,t))
                    }
                }
            },
            Some("hinge")=>{
                let t=index(3)?;
                if a==t||z==t||observed[t].is_null()||!contacts.contains(&(a,z))||!contacts.contains(&(z,t)){1.}else{
                    let limb=|i:usize|[centers[i][0]-centers[z][0],centers[i][1]-centers[z][1]];
                    let [x,y]=limb(a);let [u,v]=limb(t);
                    let d=x*x+y*y;let e=u*u+v*v;
                    if d.min(e)<0.0016{1.}else{
                        // Connected arms, broadly comparable lengths and
                        // separated directions. No anatomical inference.
                        ((x*u+y*v)/libm::sqrt(d*e)-0.65).max(0.).max((0.16-d.min(e)/d.max(e)).max(0.))
                    }
                }
            },
            Some("bridge")=>{
                let t=index(3)?;
                if a==t||z==t||observed[t].is_null(){1.}else{
                    let ok=contacts.contains(&(a,z))&&contacts.contains(&(z,t))&&!contacts.contains(&(a,t));
                    if ok{chains+=1;}binary(ok)
                }
            },
            _=>return Err("E_TYPE: unsupported relationship".into())
        }};
        errors.insert(format!("relation/{k}"),loss);
    }
    let mut differentiation=Vec::new();
    if let Some(parent)=q.get("compare"){
        let parts=parent["parts"].as_array().filter(|v|v.len()==none).ok_or("E_SHAPE: alternative layout")?;
        for (k,item) in parts.iter().enumerate(){
            if item.is_null()||observed[k].is_null(){continue}
            let dx=centers[k][0]-super::sample(&item["center"][0])?;
            let dy=centers[k][1]-super::sample(&item["center"][1])?;
            let change=(main[k].len()as f64/n as f64-super::sample(&item["area"])?).abs();
            let topology=item["holes"]!=observed[k]["holes"];
            if dx*dx+dy*dy>0.0064||change>0.04||topology{
                differentiation.push(json!({"part":k,"travel":libm::sqrt(dx*dx+dy*dy),"areaChange":change,"apertureChange":topology}));
            }
        }
    }
    let mut identity=Value::Null;
    if let Some(row)=q["knowledge"].as_array().and_then(|a|a.iter().find(|r|r["profile"]=="K01")){
        identity=crate::knowledge_appearance::audit(&pixels,w,h,row,b)?;
        for (k,v) in identity.as_object().ok_or("E_TYPE: identity")?{
            errors.insert(format!("identity/{k}"),super::sample(v)?);
        }
    }
    let hierarchy=cells.iter().map(|v|(v[0]/energy[0].max(1e-8)-v[2]/energy[2].max(1e-8)).abs()).sum::<f64>()*0.5;
    Ok(json!({"layoutDifferences":differentiation,"errors":errors,"parts":observed,"ambiguous":uncertain,"identity":identity,
        "bridges":chains,"contacts":contacts,"scales":energy.map(|v|v/n as f64),
        "detailRedistribution":hierarchy,"mirrorDifference":mirror/n as f64,
        "saturationBoundary":clipping as f64/n as f64,"qualityAccepted":false}))
}
