//! Fit full-resolution detail, conditional on support at a coarser scale.
//! The coefficient is estimated once per work, so neither the number of
//! tiles nor the number of pixels gives a single original extra votes.
use crate::{operative::Budget,visual_transfer::Rgb,Result};
use serde_json::{json,Value};
use std::collections::BTreeSet;
#[path="visual_induction.rs"] mod induction;

#[derive(Clone,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Field{
    // Spatial cells for Theme, orientation for Style, paired gain
    // for Methodology. None means insufficient or conflicting evidence.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub(crate) lift:Option<crate::visual_lift::Predictor>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    program:Option<induction::Program>,
    estimates:Vec<Option<[f64;3]>>,
}
impl Field{
    pub(crate) fn check(&self,role:&str)->bool{
        self.program.as_ref().is_none_or(|p|p.check(role))&&self.lift.as_ref().is_none_or(|m|role=="K04"&&m.check())&&self.estimates.len()==(if role=="K04"{4}else{16})&&self.estimates.iter().flatten().all(|v|
            v.iter().all(|x|x.is_finite()&&x.abs()<=16.)&&v[1]>=0.&&v[2]>=0.)
    }
}
fn median(v:&mut [f64])->f64{
    v.sort_by(f64::total_cmp);
    (v[v.len()/2]+v[(v.len()-1)/2])*0.5
}
fn dimension(row:&Value,name:&str)->Result<u64>{
    row[name].as_u64().filter(|n|(1..=1048576).contains(n)).ok_or_else(||"E_SHAPE: source dimension".into())
}
pub(crate) fn fit(bank:&Value,role:&str,prior:&Value,b:&mut Budget<'_>)->Result<(Option<Field>,Value)>{
    let rows=bank.as_array().filter(|r|!r.is_empty()&&r.len()<=512).ok_or("E_LIMIT: invalid raster collection")?;
    let paired=role=="K02";let style=role=="K04";let bins=if style{4}else{16};
    let mut ids=BTreeSet::new();let mut clusters=Vec::<Vec<f64>>::new();
    let mut accepted=Vec::new();let mut duplicates=Vec::new();let mut pixels=0u64;let mut pending=None;
    let mut focus=Vec::new();
    for (index,row) in rows.iter().enumerate(){
        b.charge(16384+clusters.len() as u64*256,0)?;
        let w=dimension(row,"width")?;let h=dimension(row,"height")?;
        let root=row["sha256"].as_str().ok_or("E_TYPE: original digest")?;
        let _:crate::neutral::identity::Digest=root.parse()?;
        let _:crate::neutral::identity::Digest=crate::operative::field(row,"coverageDigest")?.parse()?;
        if row["schema"]!="asterion.raster-survey/1"||row["covered"]!=w*h||!ids.insert(root){
            return Err("E_EVIDENCE: duplicate or incomplete original".into())
        }
        pixels+=w*h;
        let cells:Vec<[f64;14]>=serde_json::from_value(row["cells"].clone())?;
        if cells.len()!=16||cells.iter().flatten().any(|x|!x.is_finite()||x.abs()>4.){
            return Err("E_INTEGRITY: raster summary".into())
        }
        let mut signature=Vec::new();let mut sample=vec![None;bins];
        let mut angular=[0.;4];let mut edge=0.;
        for (i,c) in cells.iter().enumerate(){
            if c[4]<0.||c[5]<0.||c[7]<0.||c[10..].iter().any(|x|*x<0.){return Err("E_RANGE: raster energy".into())}
            signature.extend_from_slice(&c[1..4]);signature.push(libm::sqrt(c[4]));
            for k in 0..4{angular[k]+=c[10+k];edge+=c[10+k];}
            if !style&&c[5]>1e-7{
                let ratio=libm::sqrt(c[4]/c[5]).clamp(0.01,4.);
                let coherence=(c[6]/libm::sqrt((c[4]*c[5]).max(1e-16))).clamp(-1.,1.);
                let material=libm::sqrt(c[7]/(c[5]+1e-6)).min(4.);
                sample[i]=Some([libm::log(ratio),coherence,material]);
            }
        }
        if style&&edge>1e-6{
            for k in 0..4{
                // Weight each cell by its gradient contribution in this
                // direction, instead of learning the subject's silhouette.
                let mut m=[0.;3];let mut mass=0.;
                for c in &cells{
                    if c[5]<1e-7{continue}
                    let weight=c[10+k];
                    m[0]+=weight*libm::log(libm::sqrt(c[4]/c[5]).clamp(0.01,4.));
                    m[1]+=weight*(c[6]/libm::sqrt((c[4]*c[5]).max(1e-16))).clamp(-1.,1.);
                    m[2]+=weight*libm::sqrt(c[7]/(c[5]+1e-6)).min(4.);
                    mass+=weight;
                }
                if mass>1e-7&&angular[k]>edge*0.001{sample[k]=Some(m.map(|v|v/mass));}
            }
        }
        if paired&&index%2==0{pending=Some((w,h,sample,signature));continue}
        if let Some((a,z,input,before))=pending.take(){
            if (w,h)!=(a,z){return Err("E_FRAME: aligned pair extents differ".into())}
            signature.extend(before);
            for (p,q) in sample.iter_mut().zip(input){
                *p=match (*p,q){(Some(y),Some(x))=>Some([y[0]-x[0],y[1],y[2]]),_=>None};
            }
        }
        if clusters.iter().any(|v|v.iter().zip(&signature).all(|(a,z)|(a-z).abs()<1./255.)){
            duplicates.push(index);continue
        }
        clusters.push(signature);accepted.push((index,sample));
        if focus.len()<8{focus.push(json!({"source":root,"point":row["focus"],"size":[w,h]}));}
    }
    if pending.is_some(){return Err("E_INCOMPLETE: missing paired source".into())}
    let mut report=json!({"originals":rows.len(),"pixels":pixels,"independentGroups":accepted.len(),
        "nearDuplicates":duplicates,"focus":focus,"supported":0,"conflicts":[]});
    if accepted.len()<3||!matches!(role,"K02"|"K03"|"K04"){return Ok((None,report))}
    let (check,train)=accepted.split_last().ok_or("E_INCOMPLETE: regional comparison")?;
    report["selectionIndex"]=json!(check.0);
    let mut estimates=vec![None;bins];let mut conflicts=Vec::new();
    for j in 0..bins{
        let mut v=train.iter().filter_map(|r|r.1[j]).collect::<Vec<_>>();
        let Some(reference)=check.1[j]else{continue};
        if v.len()<2{continue}
        let mut estimate=[0.;3];
        for i in 0..3{estimate[i]=median(&mut v.iter().map(|x|x[i]).collect::<Vec<_>>());}
        for item in &mut v{item[0]=(item[0]-estimate[0]).abs();}
        let mad=median(&mut v.iter().map(|x|x[0]).collect::<Vec<_>>());
        if (reference[0]-estimate[0]).abs()>3.*mad.max(0.05)||mad>0.5||
            (paired&&(reference[0]-estimate[0]).abs()>=reference[0].abs()){
            conflicts.push(j);continue
        }
        estimates[j]=Some([estimate[0],(1.+estimate[1]).clamp(0.,2.)/(2.+mad),estimate[2]]);
    }
    report["supported"]=json!(estimates.iter().flatten().count());report["conflicts"]=json!(conflicts);
    let lift=if style{
        let old=prior.pointer("/structure/field/lift").map(|v|serde_json::from_value::<crate::visual_lift::Predictor>(v.clone())).transpose()?;
        if old.as_ref().is_some_and(|p|!p.check()){return Err("E_INTEGRITY: previous reconstruction filter".into())}
        let (predictor,selection)=crate::visual_lift::fit(rows,accepted.iter().map(|r|r.0),old.as_ref(),b)?;
        report["lift"]=selection;predictor
    }else{None};
    let (program,selection)=induction::discover(rows,accepted.iter().map(|r|r.0).collect(),role,prior,b)?;
    report["induction"]=selection;
    Ok((Some(Field{estimates,lift,program}),report))
}

fn measure(v:&[Rgb],i:usize,w:usize,h:usize)->(Rgb,f64,usize){
    let (x,y)=(i%w,i/w);
    let light=|p:Rgb|p[0]*0.2126+p[1]*0.7152+p[2]*0.0722;
    let around=|r:usize|[v[y*w+x.saturating_sub(r)],v[y*w+(x+r).min(w-1)],v[y.saturating_sub(r)*w+x],v[(y+r).min(h-1)*w+x]];
    let a=around(1);let wide=around(4);
    let dx=light(a[1])-light(a[0]);let dy=light(a[3])-light(a[2]);
    let dir=if dx.abs()>2.*dy.abs(){0}else if dy.abs()>2.*dx.abs(){1}else if dx*dy<0.{2}else{3};
    let fine=std::array::from_fn(|c|v[i][c]-0.25*a.iter().map(|p|p[c]).sum::<f64>());
    (fine,light(v[i])-wide.map(light).iter().sum::<f64>()*0.25,dir)
}
pub(crate) fn render(source:&[Rgb],target:&mut [Rgb],w:usize,h:usize,fields:&[(&str,&Field,f64)],b:&mut Budget<'_>)->Result<()>{
    if fields.is_empty()||w.min(h)<9{return Ok(())}
    b.charge(source.len()as u64*1200,0)?;
    let control=induction::control(source,w,h,fields,b)?;
    let mut energies=[[0f64;2];20];
    for i in 0..source.len(){
        if i%2048==0{b.check()?}
        let (p,broad,dir)=measure(source,i,w,h);
        let fine=p[0]*0.2126+p[1]*0.7152+p[2]*0.0722;
        for j in [4*(4*(i/w)/h)+4*(i%w)/w,16+dir]{energies[j][0]+=fine*fine;energies[j][1]+=broad*broad;}
    }
    for (i,p) in target.iter_mut().enumerate(){
        if i%2048==0{b.check()?}
        let (fine,_,dir)=measure(source,i,w,h);
        let cell=4*(4*(i/w)/h)+4*(i%w)/w;
        let mut sum=0.;let mut mass=1.;let mut chroma=0.;
        for &(role,field,g) in fields{
            let j=if role=="K04"{dir}else{cell};
            let Some([aim,confidence,material])=field.estimates[j]else{continue};
            let [a,z]=energies[if role=="K04"{16+j}else{j}];
            if a<1e-8||z<1e-8{continue}
            let residual=if role=="K02"{aim}else{aim-0.5*libm::log(a/z)};
            sum+=confidence*g*residual.clamp(-0.7,0.7);mass+=confidence*g;
            chroma+=confidence*g*material/(1.+material);
        }
        let gain=libm::exp(sum/mass+control[cell])-1.;
        let y=0.2126*fine[0]+0.7152*fine[1]+0.0722*fine[2];
        for c in 0..3{p[c]=(p[c]+gain*(y+(fine[c]-y)*chroma/mass)).clamp(0.,1.);}
    }
    Ok(())
}
