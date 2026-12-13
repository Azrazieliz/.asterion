//! Multiscale structure in the same coordinate system as visual.transfer.
//! Examples contribute independent statistics. No source pixels are sampled
//! during synthesis. A band is always measured against the unchanged input.
use crate::{operative::Budget,visual_transfer::Rgb,Result};
use serde_json::{json,Value};

const LEVELS:usize=3;
const BINS:usize=16;
const D:usize=7;
type Features=[f64;D];
type Matrix=[[f64;D];3];
#[derive(Clone,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Structure {
    role:String,
    // RMS detail conditioned on scale and spatial cell (theme), or on
    // illumination, orientation and polarity (style).
    energy:Vec<f64>,
    dispersion:Vec<f64>,
    support:Vec<usize>,
    regression:Matrix,
    mix:f64,
}
impl Structure{
    pub(crate) fn check(&self,role:&str)->Result<()>{
        if self.role!=role || !matches!(role,"K02"|"K03"|"K04") ||
            self.energy.len()!=LEVELS*BINS||self.dispersion.len()!=LEVELS*BINS||
            self.support.len()!=LEVELS*BINS||self.support.iter().any(|&v|v>16)||
            self.energy.iter().chain(&self.dispersion).any(|x|!(0.0..=1.0).contains(x))||
            !(0.0..=1.0).contains(&self.mix)||self.regression.iter().flatten().any(|v|!v.is_finite()||v.abs()>8.){
            return Err("E_TYPE: invalid multiscale visual mechanism".into())
        }
        Ok(())
    }
}
fn light(v:Rgb)->f64{v[0]*0.2126+v[1]*0.7152+v[2]*0.0722}
struct Local{bands:[Rgb;3],bins:[usize;3],cell:usize}
impl Local{
    fn features(&self)->Features{
        let [a,b,c]=self.bands.map(light);
        [a,b,c,a.abs(),b.abs(),c.abs(),a*b]
    }
    fn key(&self,role:&str,s:usize)->usize{s*BINS+if role=="K03"{self.cell}else{self.bins[s]}}
}
fn local(v:&[Rgb],w:usize,h:usize,i:usize)->Local{
    let (x,y)=(i%w,i/w);
    let at=|a:usize,d:usize|v[d.min(h-1)*w+a.min(w-1)];
    let mut previous=v[i];
    let mut bins=[0;LEVELS];
    let bands=std::array::from_fn(|s|{
        let r=((w.min(h)*(1usize<<(s*2))+32)/64).max(1);
        let (l,t)=(x.saturating_sub(r),y.saturating_sub(r));
        let p=[at(l,y),at(x+r,y),at(x,t),at(x,y+r),at(l,t),at(l,y+r),at(x+r,t),at(x+r,y+r)];
        let low:Rgb=std::array::from_fn(|c|(4.*v[i][c]+2.*p[..4].iter().map(|q|q[c]).sum::<f64>()+
            p[4..].iter().map(|q|q[c]).sum::<f64>())/16.);
        let band=std::array::from_fn(|c|previous[c]-low[c]);
        let dx=light(p[1])-light(p[0]);let dy=light(p[3])-light(p[2]);
        let dir=if dx.abs()>2.*dy.abs(){0}else if dy.abs()>2.*dx.abs(){1}else if dx*dy<0.{2}else{3};
        bins[s]=dir+4*usize::from(light(band)>0.)+8*usize::from(light(low)>=0.5);
        previous=low;band
    });
    Local{bands,bins,cell:(4*y/h)*4+4*x/w}
}
fn signature(v:&[Rgb],w:usize,h:usize,role:&str)->Vec<Option<f64>>{
    let mut sum=[0.;LEVELS*BINS];let mut count=[0usize;LEVELS*BINS];
    for i in 0..v.len(){
        let a=local(v,w,h,i);
        for s in 0..LEVELS{
            let j=a.key(role,s);
            count[j]+=1;sum[j]+=light(a.bands[s]).powi(2);
        }
    }
    (0..sum.len()).map(|i|(count[i]>=4).then(||(sum[i]/count[i] as f64).sqrt().min(1.))).collect()
}
fn median(v:&mut [f64])->f64{
    if v.is_empty(){return 0.}
    v.sort_by(f64::total_cmp);(v[v.len()/2]+v[(v.len()-1)/2])*0.5
}
fn adjust(m:&Structure,a:&Local,c:usize)->f64{
    m.regression[c].iter().zip(a.features()).map(|(x,y)|x*y).sum::<f64>().clamp(-0.5,0.5)*m.mix
}
pub(crate) fn paired(before:&[Vec<Rgb>],after:&[Vec<Rgb>],baseline:&[Vec<Rgb>],side:usize,
    b:&mut Budget<'_>)->Result<(Structure,Value)>{
    let last=before.len()-1;
    let mut normal=[[0.;D+3];D];
    for k in 0..last{
        b.charge((side*side*640)as u64,0)?;
        for (i,p) in after[k].iter().enumerate(){
            let f=local(&before[k],side,side,i).features();
            for r in 0..D{
                for j in 0..D{normal[r][j]+=f[r]*f[j]}
                for c in 0..3{normal[r][D+c]+=f[r]*(p[c]-baseline[k][i][c]);}
            }
        }
    }
    let unchanged:Rgb=std::array::from_fn(|c|before[last].iter().zip(&after[last])
        .map(|(x,y)|(x[c]-y[c]).abs()).sum::<f64>()/(side*side)as f64);
    let mut best=None;let mut alternatives=Vec::new();
    for penalty in [0.,0.00001,0.001,0.1]{
        let mut a=normal;
        let mut regression=[[0.;D];3];
        if penalty>0.{
            for i in 0..D{a[i][i]+=penalty*(side*side*last)as f64;}
            for i in 0..D{
                let d=a[i][i];
                if d<=0.{return Err("E_NUMERIC: singular detail fit".into())}
                for v in &mut a[i]{*v/=d}
                let pivot=a[i];
                for (j,row) in a.iter_mut().enumerate(){
                    if j!=i{let scale=row[i];for t in i..D+3{row[t]-=pivot[t]*scale;}}
                }
            }
            regression=std::array::from_fn(|c|std::array::from_fn(|r|a[r][D+c].clamp(-8.,8.)));
        }
        let m=Structure{role:"K02".into(),regression,energy:vec![0.;48],dispersion:vec![0.;48],support:vec![0;48],
            mix:if penalty==0.{0.}else{1.}};
        b.charge((side*side*600)as u64,0)?;
        let mut errors=[0.;3];
        for (i,p) in after[last].iter().enumerate(){
            let a=local(&before[last],side,side,i);
            for c in 0..3{
                let out=(baseline[last][i][c]+adjust(&m,&a,c)).clamp(0.,1.);
                errors[c]+=(p[c]-out).abs()/(side*side)as f64;
            }
        }
        let loss=errors.iter().copied().sum::<f64>();
        let safe=(0..3).all(|c|errors[c]<=unchanged[c]+1./255.)&&(0..3).any(|c|errors[c]+1./255. < unchanged[c]);
        alternatives.push(json!({"ridge":penalty,"channelMAE":errors,"preservesChannels":safe}));
        if !safe{continue}
        if best.as_ref().is_none_or(|(e,_,_) : &(f64,usize,Structure)|loss<*e){
            best=Some((loss,alternatives.len()-1,m))
        }
    }
    let (_,choice,model)=best.ok_or("E_INCONCLUSIVE: paired structural corrections did not improve the preserved channels")?;
    Ok((model,json!({"method":"aligned band residual regression","selected":choice,"alternatives":alternatives,
        "active":choice!=0,"independentQuality":"unevaluated"})))
}
pub(crate) fn observe(role:&str,images:&[Vec<Rgb>],side:usize,b:&mut Budget<'_>)->Result<(Structure,Value)>{
    let mut signatures=Vec::new();
    for image in images{
        b.charge((side*side*600) as u64,0)?;
        signatures.push(signature(image,side,side,role));
    }
    let check=signatures.pop().ok_or("E_INCOMPLETE: visual comparison")?;
    let mut m=Structure{role:role.to_owned(),energy:Vec::new(),dispersion:Vec::new(),support:Vec::new(),
        regression:[[0.;D];3],mix:1.};
    let mut unstable=Vec::new();let mut missing=Vec::new();
    for (i,observed) in check.iter().enumerate(){
        let mut v=signatures.iter().filter_map(|s|s[i]).collect::<Vec<_>>();
        let center=median(&mut v);
        for x in &mut v{*x=(*x-center).abs();}
        let spread=median(&mut v);
        m.energy.push(center);m.dispersion.push(spread);
        let mut count=v.len();
        if count<2||observed.is_none(){missing.push(i);count=0}
        else if (observed.unwrap_or_default()-center).abs()>3.*spread.max(1./255.)+center*0.5{
            unstable.push(i);count=0
        }
        m.support.push(count);
    }
    let active=m.support.iter().filter(|&&v|v>0).count();
    let report=json!({"method":if role=="K03"{"spatial hierarchy"}else{"oriented shading and edge grammar"},
        "supported":active,"unobserved":missing,"contradictions":unstable,"cellsPerScale":16,
        "detailRms":m.energy,"medianAbsoluteDeviation":m.dispersion,"independentQuality":"unevaluated"});
    Ok((m,report))
}

// Theme and Style constrain the same band simultaneously. Fit a shared
// log-gain by least squares, with a unit-gain prior. A flat region cannot
// acquire a fictitious edge. The paired procedure is a residual of this solve.
pub(crate) fn render(source:&[Rgb],target:&mut [Rgb],w:usize,h:usize,models:&[(Structure,f64)],
    b:&mut Budget<'_>)->Result<()>{
    if models.is_empty(){return Ok(())}
    let mut goals=Vec::new();
    for (m,gain) in models{
        b.charge(source.len() as u64*700,0)?;
        if m.role=="K02"{continue}
        let current=signature(source,w,h,&m.role);
        let mut weights=[(0.,0.);48];
        for (j,item) in current.iter().enumerate(){
            if let Some(actual)=item{
                if m.support[j]<2||*actual<1./255.{continue}
                let precision=m.energy[j]/(m.energy[j]+m.dispersion[j]+1./255.);
                let ratio=(m.energy[j]/actual).clamp(0.35,2.5);
                weights[j]=(precision*gain*libm::log(ratio),precision*gain);
            }
        }
        goals.push((&m.role,weights));
    }
    b.charge(source.len() as u64*960,0)?;
    for (i,out) in target.iter_mut().enumerate(){
        if i%1024==0{b.check()?}
        let a=local(source,w,h,i);
        for s in 0..LEVELS{
            let (mut sum,mut mass)=(0f64,1f64);
            for (role,weights) in &goals{let (v,p)=weights[a.key(role,s)];sum+=v;mass+=p;}
            let delta=libm::exp(sum/mass)-1.;
            for c in 0..3{out[c]+=delta*a.bands[s][c]}
        }
        for (m,g) in models{
            if m.role=="K02"{for c in 0..3{out[c]+=g*adjust(m,&a,c);}}
        }
        for v in out{*v=v.clamp(0.,1.);}
    }
    Ok(())
}

// A missing observation cannot disprove a formerly supported band.
// Explicitly contradicted bands remain inactive, including on revision.
pub(crate) fn reconcile(next:&mut Structure,prior:&Value,report:&mut Value)->Result<()>{
    if prior.is_null(){return Ok(())}
    let old:Structure=serde_json::from_value(prior.clone())?;
    old.check(&next.role)?;
    if next.role=="K02"{return Ok(())}
    let mut retained=Vec::new();let mut disabled=Vec::new();let mut added=Vec::new();
    for i in 0..48{
        if old.support[i]>=2&&next.support[i]==0{
            if report["unobserved"].as_array().is_some_and(|v|v.contains(&json!(i))){
                next.support[i]=old.support[i];next.energy[i]=old.energy[i];next.dispersion[i]=old.dispersion[i];
                retained.push(i);
            }else{disabled.push(i);}
        }else if old.support[i]==0&&next.support[i]>=2{added.push(i);}
    }
    report["detailRms"]=json!(next.energy);
    report["medianAbsoluteDeviation"]=json!(next.dispersion);
    report["carried"]=json!(retained);
    report["disabled"]=json!(disabled);
    report["added"]=json!(added);
}
