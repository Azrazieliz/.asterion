//! Acquired, compact pose-dependent cap deformation. Drivers are signed
//! local joint translation and positive scale coordinates. Signed linear,
//! quadratic and cubic monomials multiply learned bind-space displacement fields
//! before skinning. Absent term declarations retain independent squares.
//! Fit captures own the coefficient solve, never the held-out pose bank.
use crate::{native_geometry::exact_affine_enclosure,owned_inference::Budget,
    owned_mechanics::interval::{positive_definite_enclosure,Range,sqrt_range},Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};
type Point=[f64;3];
type Matrix=[[f64;4];4];
const ZERO:Range=Range{low:0.,high:0.,defined:true};
pub(crate) const FIT_SCHEMA:&str="asterion.native-trim-cap-pose-corrective-fit/1";
const FIELD_SCHEMA:&str="asterion.native-quadratic-cap-corrective/1";
const MAX_DRIVERS:usize=8;
/// All nonconstant monomials representable exactly by a cubic Hermite channel.
const fn monomials(n:usize)->usize{n+n*(n+1)/2+n*(n+1)*(n+2)/6}
pub(crate) const MAX_BASIS_TERMS:usize=monomials(MAX_DRIVERS);
fn arr(v:&Value)->Result<&Vec<Value>>{v.as_array().ok_or_else(||"E_TYPE: actual cap corrective array".into())}
fn number(v:&Value)->Result<f64>{v.as_f64().filter(|x|x.is_finite()).ok_or_else(||"E_TYPE: finite cap corrective scalar".into())}
fn count(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: cap corrective ordinal")?)?)}
fn vec3(v:&Value)->Result<Point>{let a=arr(v)?;if a.len()!=3{return Err("E_TYPE: metric cap corrective point".into());}Ok([number(&a[0])?,number(&a[1])?,number(&a[2])?])}
fn exact32(v:f64)->Result<f64>{
    if !v.is_finite()||f64::from(v as f32)!=v{return Err("E_UNIDENTIFIED: corrective control has no exact binary32 conventional representation".into());}Ok(v)
}
fn centre(v:Range)->f64{v.low*0.5+v.high*0.5}
fn same(a:&[f64],z:&[f64],b:&mut Budget,c:&AtomicBool)->Result<bool>{Ok(exact_affine_enclosure(a,z,0.,b,c)?==[0.,0.])}
fn sum<const N:usize>(a:[Range;N],z:[Range;N])->Range{a.into_iter().zip(z).fold(ZERO,|s,(a,z)|s.add(a.mul(z)))}

#[derive(Clone,Copy)]
pub(crate) struct Driver{pub joint:usize,pub axis:usize,scaling:bool,rest:f64,scale:f64,limit:f64}
#[derive(Clone,Copy)]
pub(crate) struct Term{factors:[Option<Driver>;3]}
pub(crate) fn drivers(config:&Value,joints:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Vec<Term>>{
    let rows=arr(&config["quadraticDrivers"])?;
    if !(1..=MAX_DRIVERS).contains(&rows.len()){return Err("E_LIMIT: admitted cap corrective driver extent".into());}
    b.reserve(u64::try_from(rows.len())?*128)?;
    let mut out=Vec::new();let mut used=BTreeSet::new();
    for row in rows{
        b.charge(96,c)?;
        let joint=count(&row["jointIndex"])?;let axis=count(&row["axis"])?;
        let source=joints.get(joint).ok_or("E_SCOPE: cap corrective driver joint")?;
        let (scaling,field,units,fields)=match row.get("property"){
            None=>(false,"translation","scaleMetres",5),
            Some(v) if v=="translation"=>(false,"translation","scaleMetres",6),
            Some(v) if v=="scale"=>(true,"scale","scaleRatio",6),
            _=>return Err("E_SCOPE: signed corrective driver property".into()),
        };
        let scale=number(&row[units])?;let limit=number(&row["maximumAbsoluteNormalizedDisplacement"])?;
        if row.as_object().is_none_or(|v|v.len()!=fields)||source["id"]!=row["joint"]||axis>=3||scale<=0.||!(0. ..=16.).contains(&limit)||limit==0.||!used.insert((joint,axis,scaling)){
            return Err("E_SCOPE: distinct signed local metric or dimensionless cap corrective drivers".into());
        }
        let rest=exact32(vec3(&source[field])?[axis])?;
        if scaling&&rest<=0.{return Err("E_SCOPE: positive corrective bind scale".into());}
        out.push(Driver{joint,axis,scaling,rest,scale,limit});
    }
    let mut terms=Vec::new();
    if let Some(declared)=config.get("basisTerms"){
        let declared=arr(declared)?;
        if declared.is_empty()||declared.len()>monomials(out.len()){return Err("E_SCOPE: nonempty distinct signed corrective monomials".into());}
        b.reserve(u64::try_from(declared.len())?*320)?;
        terms.try_reserve_exact(declared.len())?;
        let mut used=BTreeSet::new();
        for row in declared{
            b.charge(128,c)?;
            let indices=arr(row)?;
            if !(1..=3).contains(&indices.len()){return Err("E_SCOPE: corrective monomial exceeds cubic Hermite degree".into());}
            let mut key=[usize::MAX;3];
            for (i,v) in indices.iter().enumerate(){key[i]=count(v)?;if key[i]>=out.len(){return Err("E_SCOPE: signed corrective term driver".into());}}
            key.sort_unstable();
            if !used.insert(key){return Err("E_SCOPE: duplicate corrective monomial".into());}
            let factors=key.map(|i|out.get(i).copied());
            terms.push(Term{factors});
        }
    }else{
        b.reserve(u64::try_from(out.len())?*320)?;
        terms.try_reserve_exact(out.len())?;
        for first in out{terms.push(Term{factors:[Some(first),Some(first),None]});}
    }
    Ok(terms)
}
impl Driver{
    fn normalized(&self,value:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
        let v=(value-self.rest)/self.scale;
        if self.scaling&&value<=0.||!v.is_finite()||v.abs()>self.limit||!same(&[1.,-1.,-self.scale],&[value,self.rest,v],b,c)?{
            return Err("E_UNIDENTIFIED: exact signed local corrective driver outside its representable admitted domain".into());
        }
        Ok(v)
    }
    fn signal(&self,local:&[Value],b:&mut Budget,c:&AtomicBool)->Result<f64>{
        let field=if self.scaling{"scale"}else{"translation"};
        self.normalized(vec3(&local.get(self.joint).ok_or("E_BINDING: actual corrective pose joint")?[field])?[self.axis],b,c)
    }
    fn range(&self,a:Point,z:Point,u:Range,b:&mut Budget,c:&AtomicBool)->Result<Range>{
        let a=self.normalized(a[self.axis],b,c)?;let z=self.normalized(z[self.axis],b,c)?;
        Ok(if a==z{Range::exact(a)}else{Range::exact(a).add(Range::exact(z).sub(Range::exact(a)).mul(u))})
    }
    fn same_driver(&self,other:&Self)->bool{self.joint==other.joint&&self.axis==other.axis&&self.scaling==other.scaling}
}
impl Term{
    fn signal(&self,local:&[Value],b:&mut Budget,c:&AtomicBool)->Result<[f64;3]>{
        let mut x=[1.;3];
        for (i,d) in self.factors.iter().enumerate(){if let Some(d)=d{x[i]=d.signal(local,b,c)?;}}
        Ok(x)
    }
    fn weight(&self,local:&[Value],b:&mut Budget,c:&AtomicBool)->Result<f64>{
        product(self.signal(local,b,c)?,b,c)
    }
    pub(crate) fn range(&self,mut endpoints:impl FnMut(usize,bool)->Result<(Point,Point)>,u:Range,b:&mut Budget,c:&AtomicBool)->Result<Range>{
        let mut factors=self.factors.iter().flatten().peekable();
        let mut result=Range::exact(1.);
        while let Some(d)=factors.next(){
            let (a,z)=endpoints(d.joint,d.scaling)?;
            let x=d.range(a,z,u,b,c)?;
            let mut repeats=1;
            while factors.peek().is_some_and(|next|d.same_driver(next)){factors.next();repeats+=1;}
            let term=match repeats{1=>x,2=>x.square(),3=>x.square().mul(x),_=>return Err("E_SCOPE: corrective degree".into())};
            result=result.mul(term);
        }
        Ok(result)
    }
    fn degree(&self)->usize{self.factors.iter().flatten().count()}
    // Preserve the original coefficient L1 grant and bound the realized
    // displacement throughout the entire signed driver domain.
    fn displacement_factor(&self)->Range{
        let p=self.factors.iter().flatten().fold(Range::exact(1.),|p,d|p.mul(Range::exact(d.limit)));
        Range::interval(p.low.max(1.),p.high.max(1.))
    }
}
fn multiply(x:f64,y:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let w=x*y;
    if !w.is_finite()||!same(&[x,-1.],&[y,w],b,c)?{return Err("E_UNIDENTIFIED: exact cap corrective monomial coefficient".into());}
    Ok(w)
}
fn product(x:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let p=multiply(x[0],x[1],b,c)?;
    multiply(p,x[2],b,c)
}
fn displacement_bound(basis:&[Term],coefficients:impl Iterator<Item=Point>)->Range{
    basis.iter().zip(coefficients).fold(ZERO,|sum,(term,p)|{
        let norm=p.into_iter().fold(ZERO,|a,v|a.add(Range::exact(v.abs())));
        sum.add(norm.mul(term.displacement_factor()))
    })
}

struct Sample{base:[Range;3],columns:Vec<[Range;3]>,target:Point,radius:f64,limit:f64}
fn verify(samples:&[Sample],x:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<f64>>{
    let mut worst=0f64;
    for s in samples{
        b.charge(u64::try_from(x.len())?*192+64,c)?;
        let residual:[Range;3]=std::array::from_fn(|k|s.columns.iter().zip(x).fold(s.base[k].sub(Range::exact(s.target[k])),
            |a,(col,w)|a.add(col[k].mul(Range::exact(*w)))));
        let squared=residual.into_iter().fold(ZERO,|a,v|a.add(v.square()));
        if !squared.defined{return Ok(None);}
        let total=sqrt_range(Range::interval(squared.low.max(0.),squared.high),b,c)?.add(Range::exact(s.radius));
        if !total.defined||total.high>s.limit{return Ok(None);}worst=worst.max(total.high);
    }
    Ok(Some(worst))
}
fn solve(samples:&[Sample],basis:&[Term],maximum:f64,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Point>,f64)>{
    let n=basis.len()*3;
    if n==0||basis.len()>MAX_BASIS_TERMS||samples.len().checked_mul(3).is_none_or(|v|v<n){return Err("E_UNIDENTIFIED: actual corrective capture excitation".into());}
    let cells=n*n;b.reserve(u64::try_from(cells)?*96+u64::try_from(n)?*512)?;
    let mut gram=vec![ZERO;cells];let mut rhs=vec![0.;n];
    for s in samples{for k in 0..3{
        b.charge(u64::try_from(cells)?*64,c)?;
        let residual=s.target[k]-centre(s.base[k]);
        for i in 0..n{rhs[i]+=centre(s.columns[i][k])*residual;for j in 0..=i{
            let d=if i==j{s.columns[i][k].square()}else{s.columns[i][k].mul(s.columns[j][k])};
            let v=gram[i*n+j].add(d);gram[i*n+j]=v;gram[j*n+i]=v;
        }}
    }}
    let mut nominal=gram.iter().copied().map(centre).collect::<Vec<_>>();
    if !positive_definite_enclosure(&mut gram,n,b,c)?{return Err("E_UNIDENTIFIED: measured corrective basis is not independently full rank".into());}
    for i in 0..n{
        b.charge(u64::try_from(cells)?*64,c)?;
        let pivot=(i..n).max_by(|a,z|nominal[*a*n+i].abs().total_cmp(&nominal[*z*n+i].abs())).unwrap_or(i);
        for k in 0..n{nominal.swap(i*n+k,pivot*n+k);}rhs.swap(i,pivot);
        let d=nominal[i*n+i];if !d.is_finite()||d==0.{return Err("E_NUMERIC: corrective fit pivot".into());}
        for k in i..n{nominal[i*n+k]/=d;}rhs[i]/=d;
        for j in 0..n{if j!=i{
            let w=nominal[j*n+i];for k in i..n{let term=nominal[i*n+k];nominal[j*n+k]-=w*term;}
            let target=rhs[i];rhs[j]-=w*target;
        }}
    }
    // Fit the field that will actually be stored, not a higher-precision
    // candidate followed by an unchecked portable cast.
    for x in &mut rhs{*x=f64::from(*x as f32);}
    let extent=displacement_bound(basis,rhs.chunks_exact(3).map(|p|[p[0],p[1],p[2]]));
    if !extent.defined||extent.high>maximum{return Err("E_EVIDENCE: corrective displacement exceeds its signed bind-space L1 domain bound".into());}
    let error=verify(samples,&rhs,b,c)?.ok_or("E_UNIDENTIFIED: actual portable corrective field misses a registered fit original")?;
    Ok((rhs.chunks_exact(3).map(|p|[p[0],p[1],p[2]]).collect(),error))
}
/// The baseline skin law is independently supplied in the signed request,
/// never inferred from held-out targets. Learn only new interior residuals.
pub(crate) fn fit(spec:&Value,basis:&[Term],indices:&[usize],point:Point,poses:&[Value],bank:&[Vec<Matrix>],
    observations:&[&Value],b:&mut Budget,c:&AtomicBool)->Result<(Vec<f64>,Vec<Point>,f64)>{
    let baseline=arr(&spec["baselineWeights"])?;
    if baseline.len()!=indices.len()||indices.is_empty(){return Err("E_SCOPE: signed corrective baseline influence extent".into());}
    b.reserve(u64::try_from(indices.len())?.checked_mul(32).ok_or("E_LIMIT: corrective baseline workspace")?)?;
    let weights=baseline.iter().map(number).collect::<Result<Vec<_>>>()?;
    let limit=number(&spec["maximumTotalFitErrorMeters"])?;let maximum=number(&spec["maximumBindCorrectionMeters"])?;
    if weights.len()!=indices.len()||weights.iter().any(|w|!(0. ..=1.).contains(w)||f64::from(*w as f32)!=*w)||
        exact_affine_enclosure(&vec![1.;weights.len()],&weights,-1.,b,c)?!=[0.,0.]||
        limit<=0.||maximum<=0.||poses.len()!=bank.len()||poses.len()!=observations.len(){
        return Err("E_SCOPE: signed normalized portable baseline and complete fit-original corrective domain".into());
    }
    let n=basis.len()*3;
    b.reserve(u64::try_from(poses.len())?.checked_mul(u64::try_from(n)?*128+512).ok_or("E_LIMIT: measured corrective fit workspace")?)?;
    let mut samples=Vec::new();samples.try_reserve_exact(poses.len())?;
    for ((pose,matrices),row) in poses.iter().zip(bank).zip(observations){
        b.charge(u64::try_from(indices.len())?*256+128,c)?;
        let target=vec3(&row["measuredPointMeters"])?;let radius=number(&row["registrationRadiusMeters"])?;
        if radius<0.||radius>=limit||vec3(&row["bindPointMeters"])?!=point{return Err("E_EVIDENCE: original corrective point registration".into());}
        let mut blend=[[ZERO;4];3];
        for (&j,&w) in indices.iter().zip(&weights){
            let m=matrices.get(j).ok_or("E_BINDING: actual baseline joint transform")?;
            for k in 0..3{for l in 0..4{blend[k][l]=blend[k][l].add(Range::exact(m[k][l]).mul(Range::exact(w)));}}
        }
        let p=[point[0],point[1],point[2],1.].map(Range::exact);
        let base=blend.map(|r|sum(r,p));
        let local=arr(&pose["joints"])?;
        let mut columns=Vec::new();columns.try_reserve_exact(n)?;
        for driver in basis{
            let value=Range::exact(driver.weight(local,b,c)?);
            for k in 0..3{columns.push(std::array::from_fn(|i|blend[i][k].mul(value)));}
        }
        samples.push(Sample{base,columns,target,radius,limit});
    }
    let (correction,error)=solve(&samples,basis,maximum,b,c)?;
    Ok((weights,correction,error))
}

pub(crate) fn envelope(config:&Value,role:&Value)->Value{
    let mut field=json!({"schema":FIELD_SCHEMA,"role":role,"quadraticDrivers":config["quadraticDrivers"],
        "anchors":config["anchors"],"playbackTimes":config["playbackTimes"]});
    if let Some(terms)=config.get("basisTerms"){field["basisTerms"]=terms.clone();}
    field
}
/// Only actual measured new interior vertices may have nonzero deltas.
/// In particular the entire cap seam and every surviving side vertex are
/// fixed under every corrective coefficient, not merely at rest.
pub(crate) struct Field{pub drivers:Vec<Term>,deltas:Vec<Vec<Point>>}
impl Field{
    pub(crate) fn degree(&self)->usize{self.drivers.iter().map(Term::degree).max().unwrap_or(0)}
    pub(crate) fn read(component:&Value,joints:&[Value],labels:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let config=&component["capCorrective"];
        if config.is_null(){return Ok(None);}
        if config["schema"]!=FIELD_SCHEMA||config["role"].as_str().is_none_or(str::is_empty){return Err("E_BINDING: native acquired corrective field schema".into());}
        let drivers=drivers(config,joints,b,c)?;let vertices=arr(&component["vertices"])?;let faces=arr(&component["triangles"])?;
        if labels.len()!=faces.len(){return Err("E_BINDING: actual cap corrective face role extent".into());}
        let targets=arr(&component["morphTargets"])?;let defaults=arr(&component["morphWeights"])?;
        if targets.len()!=drivers.len()||defaults.len()!=drivers.len()||defaults.iter().any(|w|w.as_f64()!=Some(0.)){
            return Err("E_BINDING: cap corrective morph basis and zero bind coefficients".into());
        }
        b.reserve(u64::try_from(vertices.len())?.checked_mul(u64::try_from(targets.len())?*32+128).ok_or("E_LIMIT: actual cap corrective fields")?)?;
        let mut points=BTreeMap::<[u64;3],(usize,usize)>::new();
        let bits=|p:Point|p.map(|x|if x==0.{0}else{x.to_bits()});
        for (i,p) in vertices.iter().enumerate(){b.charge(32,c)?;let p=bits(vec3(p)?);points.entry(p).and_modify(|v|v.1+=1).or_insert((i,1));}
        let mut selected=BTreeSet::new();
        let anchors=arr(&config["anchors"])?;
        if anchors.is_empty()||anchors.len()>vertices.len(){return Err("E_BINDING: measured corrective anchors".into());}
        for anchor in anchors{
            b.charge(64,c)?;
            let &(i,multiplicity)=points.get(&bits(vec3(&anchor["bindPointMeters"])?)).ok_or("E_BINDING: measured corrective material vertex absent")?;
            if multiplicity!=1||!selected.insert(i){return Err("E_BINDING: ambiguous corrective anchor support".into());}
        }
        let mut incidence=BTreeMap::<usize,usize>::new();
        for (f,row) in faces.iter().enumerate(){b.charge(48,c)?;let row=arr(row)?;if row.len()!=3{return Err("E_TOPOLOGY: actual corrective face".into());}
            for id in row{let id=count(id)?;if id>=vertices.len(){return Err("E_TOPOLOGY: actual corrective vertex index".into());}
                if selected.contains(&id){if labels[f]!=config["role"]{return Err("E_SCOPE: corrective field crosses the original cap seam".into());}*incidence.entry(id).or_default()+=1;}
            }
        }
        if selected.iter().any(|i|incidence.get(i).copied().unwrap_or(0)<3){return Err("E_TOPOLOGY: corrective anchor is not an actual interior cap fan".into());}
        let mut deltas=Vec::new();
        for target in targets{
            if target.as_object().is_none_or(|v|v.len()!=1){return Err("E_SCOPE: cap corrective basis is a signed position-only field".into());}
            let rows=arr(&target["positions"])?;
            if rows.len()!=vertices.len(){return Err("E_BINDING: actual cap corrective target extent".into());}
            let mut field=Vec::new();field.try_reserve_exact(rows.len())?;
            for (i,row) in rows.iter().enumerate(){b.charge(24,c)?;let d=vec3(row)?;
                if d.iter().any(|x|f64::from(*x as f32)!=*x)||!selected.contains(&i)&&d!=[0.;3]{
                    return Err("E_SCOPE: nonportable corrective coefficient or unaffected source vertex changed".into());
                }
                field.push(d);
            }
            deltas.push(field);
        }
        // Recheck the per-material-point displacement grant after reopening,
        // not only the solver's nominal vector before storage.
        for anchor in anchors{
            let i=points[&bits(vec3(&anchor["bindPointMeters"])? )].0;
            b.charge(u64::try_from(drivers.len())?*64,c)?;
            let total=displacement_bound(&drivers,deltas.iter().map(|d|d[i]));
            if !total.defined||total.high>number(&anchor["maximumBindCorrectionMeters"])?{
                return Err("E_EVIDENCE: actual corrective field exceeds original signed anchor displacement".into());
            }
        }
        Ok(Some(Self{drivers,deltas}))
    }
    pub(crate) fn weights(&self,local:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        self.drivers.iter().map(|driver|driver.weight(local,b,c)).collect()
    }
    pub(crate) fn corrected(&self,rest:&[Point],local:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Vec<Point>>{
        let coefficients=self.weights(local,b,c)?;b.reserve(u64::try_from(rest.len())?*32)?;
        let mut result=Vec::new();result.try_reserve_exact(rest.len())?;
        for (i,p) in rest.iter().enumerate(){b.charge(u64::try_from(coefficients.len())?*24+16,c)?;
            let mut q=*p;
            for (field,&w) in self.deltas.iter().zip(&coefficients){let d=field.get(i).ok_or("E_BINDING: actual corrective vertex")?;for k in 0..3{q[k]+=d[k]*w;}}
            if q.iter().any(|x|!x.is_finite()){return Err("E_NUMERIC: posed corrective vertex".into());}result.push(q);
        }Ok(result)
    }
    pub(crate) fn point(&self,i:usize,p:Point,weights:&[Range],b:&mut Budget,c:&AtomicBool)->Result<[Range;3]>{
        if weights.len()!=self.deltas.len(){return Err("E_BINDING: actual corrective interval basis".into());}
        let mut q=p.map(Range::exact);
        for (field,&w) in self.deltas.iter().zip(weights){
            b.charge(48,c)?;
            let d=field.get(i).ok_or("E_BINDING: actual corrective interval vertex")?;
            for k in 0..3{q[k]=q[k].add(Range::exact(d[k]).mul(w));}
        }Ok(q)
    }
}

fn clock(config:&Value,extent:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
    let rows=arr(&config["playbackTimes"])?;
    if rows.len()!=extent||extent<2{return Err("E_CLOCK: signed corrective demonstration pose clock".into());}
    b.reserve(u64::try_from(extent)?*32)?;
    let mut times=Vec::new();
    for row in rows{b.charge(32,c)?;
        let n=row["numerator"].as_u64().filter(|v|*v<=1<<53).ok_or("E_CLOCK: exact nonnegative corrective key numerator")?;
        let d=row["denominator"].as_u64().filter(|v|v.is_power_of_two()&&*v<=1<<53).ok_or("E_CLOCK: exact dyadic corrective key denominator")?;
        let t=exact32(n as f64/d as f64)?;
        if times.last().is_some_and(|p|*p>=t)||times.is_empty()&&t!=0.{return Err("E_CLOCK: exact ascending corrective keys from zero".into());}
        times.push(t);
    }Ok(times)
}
fn duration(a:f64,z:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let dt=z-a;
    if dt<=0.||!same(&[1.,-1.,-1.],&[z,a,dt],b,c)?{return Err("E_CLOCK: exact corrective segment duration".into());}Ok(dt)
}
fn partial_products(x:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<[f64;3]>{
    Ok([multiply(x[1],x[2],b,c)?,multiply(x[0],x[2],b,c)?,multiply(x[0],x[1],b,c)?])
}
fn derivative_matches(d:f64,x:[f64;3],a:[f64;3],z:[f64;3],dt:f64,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    // Exact product rule applied to the three original affine channels.
    // The pair products themselves are independently checked for exactness.
    let [p,q,r]=partial_products(x,b,c)?;
    same(&[dt,-p,p,-q,q,-r,r],&[d,z[0],a[0],z[1],a[1],z[2],a[2]],b,c)
}
fn derivative(x:[f64;3],a:[f64;3],z:[f64;3],dt:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let [p,q,r]=partial_products(x,b,c)?;
    let d=exact32((p*(z[0]-a[0])+q*(z[1]-a[1])+r*(z[2]-a[2]))/dt)?;
    if !derivative_matches(d,x,a,z,dt,b,c)?{return Err("E_UNIDENTIFIED: exact portable polynomial corrective tangent".into());}
    Ok(d)
}
pub(crate) fn timeline(config:&Value,component:&Value,joints:&[Value],poses:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let basis=drivers(config,joints,b,c)?;let times=clock(config,poses.len(),b,c)?;
    let width=joints.len().checked_mul(3).and_then(|v|v.checked_add(1)).ok_or("E_LIMIT: corrective joint channels")?;
    b.reserve(u64::try_from(width)?.checked_mul(u64::try_from(poses.len())?*512+1024).ok_or("E_LIMIT: retained corrective timeline")?)?;
    let mut channels=Vec::new();
    for (i,joint) in joints.iter().enumerate(){for field in ["translation","rotation","scale"]{
        let mut samples=Vec::new();
        for pose in poses{b.charge(64,c)?;let row=arr(&pose["joints"])?.get(i).ok_or("E_BINDING: corrective playback pose")?;
            let n=if field=="rotation"{4}else{3};
            if row["id"]!=joint["id"]||arr(&row[field])?.len()!=n{return Err("E_BINDING: complete signed corrective playback joint state".into());}
            for v in arr(&row[field])?{exact32(number(v)?)?;}
            samples.push(row[field].clone());
        }
        channels.push(json!({"target":{"kind":"joint","id":joint["id"]},"path":field,"interpolation":"LINEAR","samples":samples}));
    }}
    b.reserve(u64::try_from(poses.len())?.checked_mul(u64::try_from(basis.len())?*256+64)
        .ok_or("E_LIMIT: retained corrective term signals and weights")?)?;
    let mut signals=Vec::new();
    for pose in poses{let local=arr(&pose["joints"])?;signals.push(basis.iter().map(|d|d.signal(local,b,c)).collect::<Result<Vec<_>>>()?);}
    let mut keys=Vec::new();
    for i in 0..times.len(){
        let mut slots=[Vec::new(),Vec::new(),Vec::new()];
        for k in 0..basis.len(){b.charge(64,c)?;let x=signals[i][k];let w=exact32(product(x,b,c)?)?;
            let incoming=if i==0{0.}else{derivative(x,signals[i-1][k],x,duration(times[i-1],times[i],b,c)?,b,c)?};
            let outgoing=if i+1==times.len(){0.}else{derivative(x,x,signals[i+1][k],duration(times[i],times[i+1],b,c)?,b,c)?};
            slots[0].push(incoming);slots[1].push(w);slots[2].push(outgoing);
        }keys.push(slots);
    }
    channels.push(json!({"target":{"kind":"component","id":component},"path":"weights","interpolation":"CUBICSPLINE","samples":keys}));
    Ok(json!({"schema":"asterion.native-cap-corrective-playback/1","units":{"position":"m","time":"s","rotation":"unit-quaternion-xyzw"},
        "times":config["playbackTimes"],"duration":arr(&config["playbackTimes"])?.last().ok_or("E_CLOCK: actual corrective duration")?,
        "channels":channels,"sourcePins":poses.iter().map(|p|&p["id"]).collect::<Vec<_>>() }))
}

/// Bind actual reopened animation accessors directly to the original pose
/// controls and the exact polynomial. No encoder-side pass flag is used.
pub(crate) fn observe_timeline(config:&Value,decoded:&Value,component:usize,joints:&[Value],poses:&[Value],b:&mut Budget,c:&AtomicBool)->Result<()>{
    let times=clock(config,poses.len(),b,c)?;let basis=drivers(config,joints,b,c)?;
    let animations=arr(&decoded["animations"])?;
    if animations.len()!=1{return Err("E_EXPORT: exactly one actual acquired corrective playback".into());}
    let channels=arr(&animations[0]["channels"])?;let skin=arr(&decoded["skins"])?;
    if skin.len()!=1{return Err("E_EXPORT: actual corrective playback skin".into());}
    let ids=arr(&skin[0]["joints"])?;if ids.len()!=joints.len(){return Err("E_EXPORT: exact corrective playback joint extent".into());}
    let nodes=arr(&decoded["nodes"])?;
    let mut mesh_node=None;
    for node in nodes{b.charge(12,c)?;if node["mesh"].as_u64()==Some(component as u64){
        if mesh_node.replace(count(&node["index"])?).is_some(){return Err("E_EXPORT: ambiguous corrective playback mesh node".into());}
    }}
    let mesh_node=mesh_node.ok_or("E_EXPORT: actual corrective playback mesh node")?;
    if !decoded["document"]["nodes"][mesh_node]["weights"].is_null(){return Err("E_EXPORT: unexpected node-level corrective weights override".into());}
    let expected_channels=joints.len().checked_mul(3).and_then(|v|v.checked_add(1)).ok_or("E_LIMIT: actual corrective channel count")?;
    if channels.len()!=expected_channels{return Err("E_EXPORT: actual corrective channel count".into());}
    b.reserve(u64::try_from(expected_channels)?.checked_mul(128).and_then(|v|v.checked_add(u64::try_from(times.len()).ok()?.checked_mul(32)?)).ok_or("E_LIMIT: actual playback readback workspace")?)?;
    let mut seen=BTreeSet::new();let mut morph=None;
    for channel in channels{
        b.charge(128,c)?;
        let target=count(&channel["target"]["node"])?;let path=channel["target"]["path"].as_str().ok_or("E_EXPORT: actual corrective playback path")?;
        let actual_times=arr(&channel["times"])?;
        if actual_times.len()!=times.len()||!seen.insert((target,path)){
            return Err("E_EXPORT: corrective playback clock extent or duplicate channel".into());
        }
        let mut clock_matches=true;
        for (a,z) in actual_times.iter().zip(&times){b.charge(8,c)?;clock_matches &= number(a)?==*z;}
        if !clock_matches{
            return Err("E_EXPORT: corrective playback clock or unique channel ownership changed".into());
        }
        if target==mesh_node&&path=="weights"{morph=Some(channel);continue;}
        b.charge(u64::try_from(ids.len())?,c)?;
        let j=ids.iter().position(|v|v.as_u64()==Some(target as u64)).ok_or("E_EXPORT: foreign corrective playback target")?;
        let width=match path{"translation"|"scale"=>3,"rotation"=>4,_=>return Err("E_EXPORT: foreign corrective joint property".into())};
        if channel["interpolation"]!="LINEAR"||count(&channel["sampleWidth"])?!=width||arr(&channel["samples"])?.len()!=poses.len(){return Err("E_EXPORT: corrective joint playback interpolation or extent".into());}
        for (i,row) in arr(&channel["samples"])?.iter().enumerate(){
            let original=&poses[i]["joints"][j][path];
            if arr(row)?.len()!=width||arr(original)?.len()!=width{return Err("E_EXPORT: actual corrective pose vector".into());}
            for (a,z) in arr(row)?.iter().zip(arr(original)?){b.charge(16,c)?;if number(a)?!=exact32(number(z)?)?{return Err("E_EXPORT: actual corrective pose control changed".into());}}
        }
    }
    if seen.len()!=expected_channels{return Err("E_EXPORT: incomplete actual corrective playback channel set".into());}
    let morph=morph.ok_or("E_EXPORT: actual corrective morph playback missing")?;
    let samples=arr(&morph["samples"])?;
    if morph["interpolation"]!="CUBICSPLINE"||count(&morph["sampleWidth"])?!=basis.len()||samples.len()!=poses.len()*3{
        return Err("E_EXPORT: actual cubic corrective weight accessor extent".into());
    }
    // The independently compared joint controls have exactly the original
    // binary32 values. For each segment, compare the actual cubic's two
    // endpoint values and one-sided derivatives to the degree-at-most-three polynomial
    // defined by those controls; these four equations fix its entire law.
    b.reserve(u64::try_from(poses.len())?*32)?;
    for (k,d) in basis.iter().enumerate(){
        let mut x=Vec::new();
        for p in poses{x.push(d.signal(arr(&p["joints"])?,b,c)?);}
        for i in 0..x.len(){
            let value=|slot:usize|->Result<f64>{let row=arr(&samples[i*3+slot])?;if row.len()!=basis.len(){return Err("E_EXPORT: corrective weight sample width".into());}number(&row[k])};
            let v=value(1)?;
            if product(x[i],b,c)?!=v{return Err("E_EXPORT: actual corrective weight value changed".into());}
            if i>0{
                let dt=duration(times[i-1],times[i],b,c)?;let d=value(0)?;
                if !derivative_matches(d,x[i],x[i-1],x[i],dt,b,c)?{return Err("E_EXPORT: actual incoming corrective derivative changed".into());}
            }else if value(0)?!=0.{return Err("E_EXPORT: introduced first incoming corrective rate".into());}
            if i+1<x.len(){
                let dt=duration(times[i],times[i+1],b,c)?;let d=value(2)?;
                if !derivative_matches(d,x[i],x[i],x[i+1],dt,b,c)?{return Err("E_EXPORT: actual outgoing corrective derivative changed".into());}
            }else if value(2)?!=0.{return Err("E_EXPORT: introduced last outgoing corrective rate".into());}
        }
    }
    Ok(())
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn actual_nonlinear_capture_fit_has_independent_rank_and_rejects_flat_driver(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<27);
        let joints=json!([{"id":"root","translation":[0.,0.,0.]}]);
        let config=json!({"quadraticDrivers":[{"joint":"root","jointIndex":0,"axis":0,"scaleMetres":1.,"maximumAbsoluteNormalizedDisplacement":1.}]});
        let basis=drivers(&config,arr(&joints).unwrap(),&mut b,&c).unwrap();
        let spec=json!({"baselineWeights":[1.],"maximumTotalFitErrorMeters":0.001,"maximumBindCorrectionMeters":0.25});
        let point=[0.25,0.25,0.];let mut poses=Vec::new();let mut bank=Vec::new();let mut originals=Vec::new();
        for x in [0.25,0.5,-0.5]{
            poses.push(json!({"joints":[{"id":"root","translation":[x,0.,0.]}]}));
            bank.push(vec![[[1.,0.,0.,x],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]]);
            originals.push(json!({"bindPointMeters":point,"measuredPointMeters":[point[0]+x,point[1],x*x*0.125],"registrationRadiusMeters":0.00001}));
        }
        let refs=originals.iter().collect::<Vec<_>>();
        let (_,deltas,_)=fit(&spec,&basis,&[0],point,&poses,&bank,&refs,&mut b,&c).unwrap();
        assert!((deltas[0][2]-0.125).abs()<1e-6);
        for pose in &mut poses{pose["joints"][0]["translation"]=json!([0.,0.,0.]);}
        assert!(fit(&spec,&basis,&[0],point,&poses,&bank,&refs,&mut b,&c).is_err());
    }
    #[test]
    fn coupled_pose_terms_fit_signed_fields_and_reject_duplicate_and_unbounded_basis(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<28);
        let joints=json!([{"id":"root","translation":[0.,0.,0.]}]);
        let driver=|axis|json!({"joint":"root","jointIndex":0,"axis":axis,"scaleMetres":1.,"maximumAbsoluteNormalizedDisplacement":1.});
        let mut config=json!({"quadraticDrivers":[driver(0),driver(1)],"basisTerms":[[0],[0,0],[0,1],[1,1]]});
        let basis=drivers(&config,arr(&joints).unwrap(),&mut b,&c).unwrap();
        let spec=json!({"baselineWeights":[1.],"maximumTotalFitErrorMeters":0.001,"maximumBindCorrectionMeters":0.5});
        let point=[0.25,0.25,0.];let mut poses=Vec::new();let mut bank=Vec::new();let mut originals=Vec::new();
        for (x,y) in [(0.5,0.),(-0.5,0.),(0.,0.5),(0.5,0.5),(0.5,-0.5)]{
            poses.push(json!({"joints":[{"id":"root","translation":[x,y,0.]}]}));
            bank.push(vec![[[1.,0.,0.,x],[0.,1.,0.,y],[0.,0.,1.,0.],[0.,0.,0.,1.]]]);
            originals.push(json!({"bindPointMeters":point,"measuredPointMeters":[point[0]+x,point[1]+y,x/32.+x*x/16.-x*y/8.+y*y/16.],"registrationRadiusMeters":0.00001}));
        }
        let refs=originals.iter().collect::<Vec<_>>();
        let (_,deltas,_)=fit(&spec,&basis,&[0],point,&poses,&bank,&refs,&mut b,&c).unwrap();
        for (p,w) in deltas.iter().zip([1./32.,1./16.,-1./8.,1./16.]){assert!((p[2]-w).abs()<1e-6);}
        let range=basis[2].range(|_,_|Ok(([0.25,-0.5,0.],[0.5,0.25,0.])),Range::interval(0.,1.),&mut b,&c).unwrap();
        assert!(range.defined&&range.low<=-0.125&&range.high>=0.125);
        let a=[0.25,-0.5,1.];let z=[0.5,0.25,1.];
        assert_eq!(product(a,&mut b,&c).unwrap(),-0.125);
        assert_eq!(derivative(a,a,z,1.,&mut b,&c).unwrap(),0.0625);
        assert_eq!(derivative(z,a,z,1.,&mut b,&c).unwrap(),0.4375);
        assert!(!derivative_matches(0.,a,a,z,1.,&mut b,&c).unwrap());
        config["basisTerms"]=json!([[0,1],[1,0]]);
        assert!(drivers(&config,arr(&joints).unwrap(),&mut b,&c).is_err());
        config["basisTerms"]=json!([[0],[0,0],[0,1],[1,1]]);
        config["quadraticDrivers"][0]["maximumAbsoluteNormalizedDisplacement"]=json!(4.);
        let wider=drivers(&config,arr(&joints).unwrap(),&mut b,&c).unwrap();
        assert!(fit(&spec,&wider,&[0],point,&poses,&bank,&refs,&mut b,&c).is_err());
    }
    #[test]
    fn acquired_cubic_translation_scale_field_reaches_actual_playback_and_independent_accessors(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<28);
        let joint=|x,s|json!({"id":"root","translation":[x,0.,0.],"rotation":[0.,0.,0.,1.],"scale":[1.+s,1.,1.]});
        let joints=vec![joint(0.,0.)];
        let mut config=json!({"quadraticDrivers":[
            {"joint":"root","jointIndex":0,"axis":0,"scaleMetres":1.,"maximumAbsoluteNormalizedDisplacement":1.},
            {"joint":"root","jointIndex":0,"axis":0,"property":"scale","scaleRatio":1.,"maximumAbsoluteNormalizedDisplacement":1.}],
            "basisTerms":[[0,0,1]],"playbackTimes":[{"numerator":0,"denominator":1},{"numerator":1,"denominator":1}]});
        let basis=drivers(&config,&joints,&mut b,&c).unwrap();
        assert_eq!(basis[0].degree(),3);
        let point=[0.25,0.25,0.];let mut poses=Vec::new();let mut bank=Vec::new();let mut originals=Vec::new();
        for (i,(x,s)) in [(0.25,-0.25),(0.5,0.25)].into_iter().enumerate(){
            poses.push(json!({"id":i,"joints":[joint(x,s)]}));
            bank.push(vec![[[1.+s,0.,0.,x],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]]);
            originals.push(json!({"bindPointMeters":point,"measuredPointMeters":[point[0]*(1.+s)+x,point[1],x*x*s*0.125],"registrationRadiusMeters":0.00001}));
        }
        let refs=originals.iter().collect::<Vec<_>>();
        let spec=json!({"baselineWeights":[1.],"maximumTotalFitErrorMeters":0.001,"maximumBindCorrectionMeters":0.25});
        let (_,deltas,_)=fit(&spec,&basis,&[0],point,&poses,&bank,&refs,&mut b,&c).unwrap();
        assert!((deltas[0][2]-0.125).abs()<1e-6);
        let range=basis[0].range(|_,scaling|Ok(if scaling{([0.75,1.,1.],[1.25,1.,1.])}else{([0.25,0.,0.],[0.5,0.,0.])}),Range::interval(0.,1.),&mut b,&c).unwrap();
        assert!(range.defined&&range.low<=-0.015625&&range.high>=0.0625);
        let native=timeline(&config,&json!("part"),&joints,&poses,&mut b,&c).unwrap();
        let w=&native["channels"][3]["samples"];
        assert_eq!(w[0][1][0],json!(-0.015625));
        assert_eq!(w[0][2][0],json!(0.0));
        assert_eq!(w[1][0][0],json!(0.1875));
        assert_eq!(w[1][1][0],json!(0.0625));
        let channels=arr(&native["channels"]).unwrap().iter().map(|row|{
            let morph=row["path"]=="weights";
            let samples=if morph{json!(arr(&row["samples"]).unwrap().iter().flat_map(|v|v.as_array().unwrap().iter()).collect::<Vec<_>>())}else{row["samples"].clone()};
            json!({"target":{"node":if morph{0}else{1},"path":row["path"]},"times":[0.,1.],
                "interpolation":row["interpolation"],"sampleWidth":if morph{1}else if row["path"]=="rotation"{4}else{3},"samples":samples})
        }).collect::<Vec<_>>();
        let mut decoded=json!({"animations":[{"channels":channels}],"skins":[{"joints":[1]}],
            "nodes":[{"index":0,"mesh":0},{"index":1}],"document":{"nodes":[{},{}]}});
        observe_timeline(&config,&decoded,0,&joints,&poses,&mut b,&c).unwrap();
        decoded["animations"][0]["channels"][3]["samples"][3][0]=json!(0.125);
        assert!(observe_timeline(&config,&decoded,0,&joints,&poses,&mut b,&c).is_err());
        config["basisTerms"]=json!([[0,0,1],[1,0,0]]);
        assert!(drivers(&config,&joints,&mut b,&c).is_err());
        config["basisTerms"]=json!([[0,0,1]]);
        let mut invalid=poses.clone();invalid[0]["joints"][0]["scale"][0]=json!(0.);
        assert!(timeline(&config,&json!("part"),&joints,&invalid,&mut b,&c).is_err());
    }
    #[test]
    fn actual_playback_observer_rejects_modified_cubic_and_morph_override(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<27);
        let joint=|x|json!({"id":"root","translation":[x,0.,0.],"rotation":[0.,0.,0.,1.],"scale":[1.,1.,1.]});
        let joints=vec![joint(0.)];
        let poses=vec![json!({"id":"a","joints":[joint(0.25)]}),json!({"id":"z","joints":[joint(0.5)]})];
        let config=json!({"quadraticDrivers":[{"joint":"root","jointIndex":0,"axis":0,"scaleMetres":1.,"maximumAbsoluteNormalizedDisplacement":1.}],
            "playbackTimes":[{"numerator":0,"denominator":1},{"numerator":1,"denominator":1}]});
        let native=timeline(&config,&json!("part"),&joints,&poses,&mut b,&c).unwrap();
        let mut channels=Vec::new();
        for row in arr(&native["channels"]).unwrap(){
            let morph=row["path"]=="weights";
            let samples=if morph{json!(arr(&row["samples"]).unwrap().iter().flat_map(|v|v.as_array().unwrap().iter()).collect::<Vec<_>>())}else{row["samples"].clone()};
            channels.push(json!({"target":{"node":if morph{0}else{1},"path":row["path"]},"times":[0.,1.],
                "interpolation":row["interpolation"],"sampleWidth":if morph{1}else if row["path"]=="rotation"{4}else{3},"samples":samples}));
        }
        let mut decoded=json!({"animations":[{"channels":channels}],"skins":[{"joints":[1]}],
            "nodes":[{"index":0,"mesh":0},{"index":1}],"document":{"nodes":[{},{}]}});
        observe_timeline(&config,&decoded,0,&joints,&poses,&mut b,&c).unwrap();
        decoded["animations"][0]["channels"][3]["samples"][2][0]=json!(0.0);
        assert!(observe_timeline(&config,&decoded,0,&joints,&poses,&mut b,&c).is_err());
        decoded["animations"][0]["channels"][3]["samples"][2][0]=json!(0.125);
        decoded["document"]["nodes"][0]["weights"]=json!([1.0]);
        assert!(observe_timeline(&config,&decoded,0,&joints,&poses,&mut b,&c).is_err());
    }

}
