//! Independent continuous reactions for actual affine contact
//! manifolds and constant coupled kinetic metrics. No solver multiplier
//! is used, and this result cannot authorize a geometric contact pair.
use super::{bounds,residual,Status};
use super::super::{bytes,continuous::{bernstein_cell,Path},interval::{evaluate,Range,State},optional,real,size,Budget,Result,Value};
use crate::native_geometry::exact_affine_enclosure;
use serde_json::json;
use std::{collections::BTreeSet,sync::atomic::AtomicBool};

fn exact(v:f64)->Range{Range::exact(v)}
fn zero(x:Range)->bool{x.defined&&x.low==0.&&x.high==0.}
fn unresolved(reason:&str,b:&mut Budget)->Result<Option<Value>>{
    b.reserve(1024)?;
    Ok(Some(json!({"state":"unresolved","reason":reason,
         "scope":"fixed-gradient affine contact manifold, including prescribed plane motion, and constant finite Cartesian metric only"})))
}
fn literal(v:&Value)->Result<Option<f64>>{
    if v["op"]=="constant"{Ok(Some(real(&v["value"])?))}else{Ok(None)}
}
struct Affine{coefficients:Vec<f64>,offset:f64,time_rate:f64}
impl Affine{
    fn read(value:&Value,n:usize,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let limits=[size(&program["maximumExpressionNodes"])?,size(&program["maximumExpressionDepth"])?];
        b.reserve(bytes(n,9)?)?;
        let mut coefficients=vec![0.;n];let mut used=vec![false;n];let mut offset=None;let mut time_rate=None;
        struct Parse<'a>{limits:[usize;2],visited:usize,coefficients:&'a mut[f64],used:&'a mut[bool],
            offset:&'a mut Option<f64>,time_rate:&'a mut Option<f64>}
        impl Parse<'_>{
            fn coordinate(&mut self,v:&Value,k:f64)->Result<bool>{
                if v["op"]=="time"{
                    if self.time_rate.is_some(){return Ok(false);}
                    *self.time_rate=Some(k);return Ok(true);
                }
                if v["op"]!="coordinate"{return Ok(false);}
                let index=size(&v["index"])?;
                let used=self.used.get_mut(index).ok_or("E_BINDING: affine manifold coordinate outside actual state")?;
                if *used{return Ok(false);}
                *used=true;self.coefficients[index]=k;Ok(true)
            }
            fn walk(&mut self,v:&Value,sign:f64,depth:usize,b:&mut Budget,c:&AtomicBool)->Result<bool>{
                b.charge(4,c)?;self.visited=self.visited.checked_add(1).ok_or("E_LIMIT: affine source node count")?;
                if self.visited>self.limits[0]||depth>self.limits[1]{return Err("E_BUDGET: admitted affine manifold source expression".into());}
                if let Some(constant)=literal(v)?{
                    if self.offset.is_some(){return Ok(false);}
                    *self.offset=Some(sign*constant);return Ok(true);
                }
                if v["op"]=="coordinate"||v["op"]=="time"{return self.coordinate(v,sign);}
                let Some(args)=v["args"].as_array()else{return Ok(false);};
                match v["op"].as_str(){
                    Some("add") if !args.is_empty()=>{
                        for arg in args{if !self.walk(arg,sign,depth+1,b,c)?{return Ok(false);}}
                        Ok(true)
                    }
                    Some("sub") if args.len()==2=>Ok(self.walk(&args[0],sign,depth+1,b,c)?&&self.walk(&args[1],-sign,depth+1,b,c)?),
                    Some("neg") if args.len()==1=>self.walk(&args[0],-sign,depth+1,b,c),
                    Some("mul") if args.len()==2=>{
                        self.visited=self.visited.checked_add(2).ok_or("E_LIMIT: affine source product nodes")?;
                        if self.visited>self.limits[0]||depth+1>self.limits[1]{return Err("E_BUDGET: admitted affine product coordinates".into());}
                        b.charge(4,c)?;
                        if let Some(k)=literal(&args[0])?{self.coordinate(&args[1],sign*k)}
                        else if let Some(k)=literal(&args[1])?{self.coordinate(&args[0],sign*k)}else{Ok(false)}
                    }
                    _=>Ok(false),
                }
            }
        }
        let mut parse=Parse{limits,visited:0,coefficients:&mut coefficients,used:&mut used,offset:&mut offset,time_rate:&mut time_rate};
        if !parse.walk(value,1.,0,b,c)?||coefficients.iter().all(|v|*v==0.){return Ok(None);}
        // Each coordinate and offset occurred only once. There is no
        // rounded coefficient aggregation masquerading as exact semantics.
        Ok(Some(Self{coefficients,offset:offset.unwrap_or(0.),time_rate:time_rate.unwrap_or(0.)}))
    }
    fn path(&self,path:&Path<'_>,start:f64,b:&mut Budget,c:&AtomicBool)->Result<AffinePath>{
        let baseline=b.live_bytes;
        let result=(||->Result<_>{
            let length=self.coefficients.len().checked_add(2).ok_or("E_LIMIT: actual time-affine endpoint domain")?;
            b.reserve(bytes(length,24)?)?;
            let mut augmented=Vec::new();augmented.try_reserve_exact(length)?;
            augmented.extend_from_slice(&self.coefficients);augmented.extend_from_slice(&[self.time_rate;2]);
            let mut state=Vec::new();state.try_reserve_exact(length)?;
            let mut at=|values:&[f64],t0:f64,t1:f64,offset:f64,b:&mut Budget|->Result<Range>{
                b.charge(u64::try_from(values.len())?,c)?;
                state.clear();state.extend_from_slice(values);state.extend_from_slice(&[t0,t1]);
                let [lo,hi]=exact_affine_enclosure(&augmented,&state,offset,b,c)?;
                Ok(Range::interval(lo,hi))
            };
            // Evaluate s + dt as separate exact binary64 atoms. A rounded
            // end timestamp could incorrectly turn a real gap into zero.
            let a=at(path.previous,start,0.,self.offset,b)?;
            let z=at(path.current,start,path.dt,self.offset,b)?;
            if !path.cubic{return Ok(AffinePath::Linear([a,z]));}
            let u=at(path.previous_velocity,1.,0.,0.,b)?;let v=at(path.current_velocity,1.,0.,0.,b)?;
            let scale=exact(path.dt).div(exact(3.));
            Ok(AffinePath::Cubic([a,a.add(u.mul(scale)),z.sub(v.mul(scale)),z]))
        })();
        b.live_bytes=baseline;result
    }
}
enum AffinePath{Linear([Range;2]),Cubic([Range;4])}
impl AffinePath{
    fn range(&self,u:Range)->Range{match self{Self::Linear(c)=>bernstein_cell(*c,u),Self::Cubic(c)=>bernstein_cell(*c,u)}}
    fn always_zero(&self)->bool{match self{Self::Linear(c)=>c.iter().copied().all(zero),Self::Cubic(c)=>c.iter().copied().all(zero)}}
}
/// Same geometric-time equation as the nominal native solve, but rounded
/// after evaluating each affine endpoint. This removes spurious violations
/// caused by separately boxing two coordinates on one exact moving plane.
pub(in crate::owned_mechanics) fn predicate(value:&Value,path:&Path<'_>,start:f64,program:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<impl Fn(Range)->Range>>{
    let Some(affine)=Affine::read(value,path.previous.len(),program,b,c)?else{return Ok(None);};
    let form=affine.path(path,start,b,c)?;
    Ok(Some(move|u|form.range(u)))
}
struct ForceLaw<'a>{id:&'a str,affine:Affine,path:AffinePath,unilateral:bool}
struct Factor{n:usize,lower:Vec<Range>,diagonal:Vec<Range>}
impl Factor{
    fn read(matrix:&[Range],n:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let extent=n.checked_mul(n).ok_or("E_LIMIT: actual manifold factor size")?;
        if extent!=matrix.len(){return Err("E_TYPE: actual square manifold proof matrix".into());}
        b.reserve(bytes(extent.checked_add(n).ok_or("E_LIMIT: manifold factor workspace")?,std::mem::size_of::<Range>())?)?;
        let mut lower=vec![exact(0.);extent];let mut diagonal=vec![exact(0.);n];
        for i in 0..n{
            lower[i*n+i]=exact(1.);
            for j in 0..i{
                let mut value=matrix[i*n+j];
                for k in 0..j{b.charge(6,c)?;value=value.sub(lower[i*n+k].mul(lower[j*n+k]).mul(diagonal[k]));}
                lower[i*n+j]=value.div(diagonal[j]);
                if !lower[i*n+j].defined{return Ok(None);}
            }
            let mut value=matrix[i*n+i];
            for j in 0..i{b.charge(6,c)?;value=value.sub(lower[i*n+j].square().mul(diagonal[j]));}
            if !value.defined||value.low<=0.{return Ok(None);}
            diagonal[i]=value;
        }
        Ok(Some(Self{n,lower,diagonal}))
    }
    fn solve(&self,right:&[Range],b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<Range>>>{
        if right.len()!=self.n{return Err("E_TYPE: actual dual load extent".into());}
        b.reserve(bytes(self.n,std::mem::size_of::<Range>())?)?;
        let mut x=right.to_vec();
        let n=self.n;
        for i in 0..n{for j in 0..i{b.charge(4,c)?;x[i]=x[i].sub(self.lower[i*n+j].mul(x[j]));}}
        for (i,d) in self.diagonal.iter().copied().enumerate(){b.charge(4,c)?;x[i]=x[i].div(d);}
        for i in (0..n).rev(){for j in i+1..n{b.charge(4,c)?;x[i]=x[i].sub(self.lower[j*n+i].mul(x[j]));}}
        if x.iter().any(|v|!v.defined){Ok(None)}else{Ok(Some(x))}
    }
}
enum Inverse{Diagonal(Vec<f64>),Dense(Factor)}
impl Inverse{
    fn mathematical_mass(&self,acceleration:&[Range],b:&mut Budget,c:&AtomicBool)->Result<Option<Vec<Range>>>{
        match self{
            Self::Dense(metric)=>metric.solve(acceleration,b,c),
            Self::Diagonal(inverse)=>{
                b.reserve(bytes(inverse.len(),std::mem::size_of::<Range>())?)?;
                let mut force=Vec::new();force.try_reserve_exact(inverse.len())?;
                for (&inverse,&a) in inverse.iter().zip(acceleration){b.charge(4,c)?;force.push(a.div(exact(inverse)));}
                Ok(Some(force))
            }
        }
    }
    fn read(inputs:&Value,n:usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        if optional(inputs,"massMatrix").is_some(){return Ok(None);}
        let inverse=&inputs["inverseMass"];
        if let Some(diagonal)=inverse["diagonal"].as_array().filter(|v|v.len()==n){
            if optional(inverse,"matrix").is_some(){return Err("E_TYPE: unique fixed kinetic metric".into());}
            b.reserve(bytes(n,8)?)?;let mut values=Vec::new();values.try_reserve_exact(n)?;
            for v in diagonal{b.charge(2,c)?;let v=real(v)?;if v<=0.{return Ok(None);}values.push(v);}
            return Ok(Some(Self::Diagonal(values)));
        }
        let Some(matrix)=inverse["matrix"].as_array().filter(|v|v.len()==n)else{return Ok(None);};
        let extent=n.checked_mul(n).ok_or("E_LIMIT: fixed full inverse mass extent")?;
        b.reserve(bytes(extent,std::mem::size_of::<Range>())?)?;let mut stored=Vec::new();stored.try_reserve_exact(extent)?;
        for row in matrix{
            let cells=row.as_array().filter(|v|v.len()==n).ok_or("E_TYPE: actual square fixed inverse mass")?;
            for v in cells{b.charge(3,c)?;stored.push(exact(real(v)?));}
        }
        for i in 0..n{for j in 0..i{b.charge(2,c)?;if stored[i*n+j].low!=stored[j*n+i].low{return Ok(None);}}}
        let factor=Factor::read(&stored,n,b,c)?;
        let workspace=bytes(stored.capacity(),std::mem::size_of::<Range>())?;
        drop(stored);b.release(workspace);
        Ok(factor.map(Self::Dense))
    }
}
fn oriented_dot(coefficients:&[f64],values:&[Range],b:&mut Budget,c:&AtomicBool)->Result<Range>{
    let mut result=exact(0.);
    for (&g,&r) in coefficients.iter().zip(values){
        b.charge(4,c)?;if g!=0.{result=result.add(exact(g).mul(r));}
    }
    Ok(result)
}
fn gram(laws:&[ForceLaw<'_>],active:&[usize],b:&mut Budget,c:&AtomicBool)->Result<Option<Factor>>{
    let n=active.len();let extent=n.checked_mul(n).ok_or("E_LIMIT: actual contact Gram extent")?;
    b.reserve(bytes(extent,std::mem::size_of::<Range>())?)?;
    let mut matrix=vec![exact(0.);extent];
    for (i,&first) in active.iter().enumerate(){
        for (j,&last) in active[..=i].iter().enumerate(){
            let mut value=exact(0.);
            let a=&laws[first].affine.coefficients;let z=&laws[last].affine.coefficients;
            for (&a,&z) in a.iter().zip(z){b.charge(4,c)?;if a!=0.&&z!=0.{value=value.add(exact(a).mul(exact(z)));}}
            matrix[i*n+j]=value;matrix[j*n+i]=value;
        }
    }
    Factor::read(&matrix,n,b,c)
}
struct Local{state:Status,gaps:Vec<Range>,loads:Option<Vec<Range>>,residuals:Option<Vec<Range>>}
impl Local{
    fn early(state:Status,gaps:Vec<Range>)->Self{Self{state,gaps,loads:None,residuals:None}}
}
struct Problem<'a,'p>{
    path:&'a Path<'p>,time:f64,metric:Inverse,laws:Vec<ForceLaw<'a>>,active:Vec<usize>,dual:Option<Factor>,
    damping:f64,external:Option<&'a[Value]>,laws_external:Option<&'a[Value]>,tolerance:f64,
}
impl Problem<'_,'_>{
    fn evaluate(&self,u:Range,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Local>{
        let n=self.path.previous.len();
        b.reserve(bytes(n.checked_add(self.laws.len()).ok_or("E_LIMIT: local force vectors")?,192)?)?;
        let mut gaps=Vec::new();gaps.try_reserve_exact(self.laws.len())?;
        let mut possible=true;
        for law in &self.laws{
            b.charge(8,c)?;
            let range=law.path.range(u);gaps.push(range);
            if range.defined&&(range.high<0.||!law.unilateral&&range.low>0.){
                return Ok(Local::early(Status::Violating,gaps));
            }
            if !range.defined||range.low<0.||!law.unilateral&&!zero(range){possible=false;}
        }
        if !possible{return Ok(Local::early(Status::Unknown,gaps));}
        let mut acceleration=Vec::new();acceleration.try_reserve_exact(n)?;
        for i in 0..n{
            b.charge(12,c)?;
            acceleration.push(self.path.acceleration(i,u)?.add(exact(self.damping).mul(self.path.value(i,u,true)?)));
        }
        let Some(mut remaining)=self.metric.mathematical_mass(&acceleration,b,c)?else{return Ok(Local::early(Status::Unknown,gaps));};
        let coordinate=|i|self.path.value(i,u,false);let velocity=|i|self.path.value(i,u,true);
        let state=State{coordinate:&coordinate,velocity:&velocity,time:Some(exact(self.time).add(u.mul(exact(self.path.dt))))};
        for (i,r) in remaining.iter_mut().enumerate(){
            b.charge(6,c)?;
            let ext=exact(self.external.map(|rows|real(&rows[i])).transpose()?.unwrap_or(0.));
            let ext=if let Some(source)=self.laws_external{ext.add(evaluate(&source[i],&state,program,b,c)?)}else{ext};
            *r=r.sub(ext);
        }
        let mut loads=vec![exact(0.);self.laws.len()];
        if remaining.iter().all(|&v|residual(v,self.tolerance)==Status::Bound){
            return Ok(Local{state:Status::Bound,gaps,loads:Some(loads),residuals:Some(remaining)});
        }
        if !self.active.is_empty(){
            let Some(dual)=&self.dual else{return Ok(Local::early(Status::Unknown,gaps));};
            let mut rhs=Vec::new();rhs.try_reserve_exact(self.active.len())?;
            for &i in &self.active{rhs.push(oriented_dot(&self.laws[i].affine.coefficients,&remaining,b,c)?);}
            let Some(coefficients)=dual.solve(&rhs,b,c)?else{return Ok(Local::early(Status::Unknown,gaps));};
            // Enclosures for the independently recovered minimum-residual
            // dual fit. A negative load cannot be converted into supported
            // contact; a cross-zero interval cannot authorize a reaction.
            let mut nonnegative=Status::Bound;
            for (&i,coefficient) in self.active.iter().zip(coefficients){
                if self.laws[i].unilateral&&coefficient.low<0.{
                    // The force tolerance can admit nearly equivalent
                    // neighboring coefficients. An unconstrained negative
                    // least-squares coefficient alone is not a proof of
                    // impossibility within that tolerance.
                    nonnegative=Status::Unknown;
                }
                loads[i]=coefficient;
            }
            for (row,r) in remaining.iter_mut().enumerate(){
                let mut reaction=exact(0.);
                for &i in &self.active{
                    b.charge(4,c)?;
                    reaction=reaction.add(exact(self.laws[i].affine.coefficients[row]).mul(loads[i]));
                }
                *r=r.sub(reaction);
            }
            let mut balance=Status::Bound;
            for &r in &remaining{
                // Least-squares projection minimizes L2, not componentwise
                // max residual. Do not diagnose impossible contact on a
                // single failed component of a nonunique tolerance region.
                if residual(r,self.tolerance)!=Status::Bound{balance=Status::Unknown;}
            }
            return Ok(Local{state:balance.merge(nonnegative),gaps,loads:Some(loads),residuals:Some(remaining)});
        }
        let balance=remaining.iter().fold(Status::Bound,|old,&r|old.merge(residual(r,self.tolerance)));
        Ok(Local{state:balance,gaps,loads:Some(loads),residuals:Some(remaining)})
    }
}
pub(super) fn observe(program:&Value,inputs:&Value,path:&Path<'_>,time:f64,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let tolerance=real(&policy["absoluteToleranceNewtons"])?;
    if tolerance<0.{return Err("E_TYPE: nonnegative manifold force balance tolerance".into());}
    let partition=&program["continuous"];
    let maximum=size(&partition["maximumIntervals"])?;let depth=size(&partition["maximumDepth"])?;let width=real(&partition["minimumParameterWidth"])?;
    let maximum_coordinates=size(&policy["maximumCoordinates"])?;let maximum_contacts=size(&policy["maximumConstraints"])?;
    if maximum==0||depth==0||depth>53||width<=0.||width>1.||maximum_coordinates==0||maximum_contacts==0{
        return Err("E_TYPE: file-owned positive affine manifold and proof interval bounds".into());
    }
    let n=path.previous.len();
    let constraints=inputs["constraints"].as_array().ok_or("E_TYPE: actual native manifold constraints")?;
    if n==0||n>maximum_coordinates||constraints.len()>maximum_contacts{
        return unresolved("actual-manifold-exceeds-its-signed-coordinate-or-constraint-grant",b);
    }
    for (field,unit) in [("coordinateUnits","m"),("forceUnits","N")]{
        if inputs[field].as_array().is_none_or(|v|v.len()!=n||v.iter().any(|x|x!=unit)){
            return unresolved("metric-Cartesian-coordinate-and-force-units-required",b);
        }
    }
    if optional(inputs,"potentialExpression").is_some(){return unresolved("state-dependent-potential-needs-independent-gradient-observation",b);}
    let damping=real(&inputs["damping"])?;
    if damping<0.{return Err("E_TYPE: nonnegative actual mechanical damping rate".into());}
    let force_rows=|key:&str|->Result<Option<&[Value]>>{
        optional(inputs,key).map(|v|v.as_array().filter(|r|r.len()==n).map(Vec::as_slice)
            .ok_or_else(||"E_TYPE: complete actual manifold force input extent".into())).transpose()
    };
    let external=force_rows("forces")?;let laws_external=force_rows("forceExpressions")?;
    if external.is_none()&&laws_external.is_none(){return unresolved("missing-actual-force-authority",b);}
    let baseline=b.live_bytes;
    let result=(||->Result<Option<Value>>{
        let Some(metric)=Inverse::read(inputs,n,b,c)?else{return unresolved("actual-constant-kinetic-metric-not-independently-positive-definite",b);};
        b.reserve(bytes(constraints.len(),1024)?.checked_add(bytes(depth+2,64)?).ok_or("E_LIMIT: actual manifold proof storage")?)?;
        let mut laws=Vec::new();let mut active=Vec::new();let mut ids=BTreeSet::new();
        laws.try_reserve_exact(constraints.len())?;active.try_reserve_exact(constraints.len())?;
        for source in constraints{
            let unilateral=match source["kind"].as_str(){Some("nonnegative")=>true,Some("equal")=>false,
                _=>return Err("E_TYPE: actual unilateral or bilateral manifold relation".into())};
            if source["unit"]!="m"||real(&source["compliance"])?!=0.||optional(source,"friction").is_some(){
                return unresolved("compliant-tangent-nonmetric-or-moving-frame-load-needs-its-own-proof",b);
            }
            let id=source["id"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual manifold relation identity")?;
            if !ids.insert(id){return Err("E_SCOPE: distinct load-bearing constraint identities".into());}
            let Some(affine)=Affine::read(&source["expression"],n,program,b,c)?else{
                return unresolved("actual-constrained-coordinate-law-not-proved-affine",b);
            };
            let gap=affine.path(path,time,b,c)?;
            if gap.always_zero(){active.push(laws.len());}
            laws.push(ForceLaw{id,affine,path:gap,unilateral});
        }
        let dual=if active.is_empty(){None}else{gram(&laws,&active,b,c)?};
        let problem=Problem{path,time,metric,laws,active,dual,damping,external,laws_external,tolerance};
        let mut queue=Vec::new();queue.try_reserve_exact(depth+2)?;queue.push((0.,1.,0usize));
        let mut rows=Vec::new();let mut visited=0usize;let mut edge=0.;
        let mut overall=Status::Bound;
        let identifiers=problem.laws.iter().map(|r|r.id).collect::<Vec<_>>();
        let translating_planes=problem.laws.iter().filter(|v|v.affine.time_rate!=0.).map(|r|r.id).collect::<Vec<_>>();
        while let Some((left,right,level))=queue.pop(){
            b.charge(12,c)?;
            let live=b.live_bytes;
            let evidence=if visited<maximum{
                visited+=1;problem.evaluate(Range::interval(left,right),program,b,c)?
            }else{Local::early(Status::Unknown,Vec::new())};
            if evidence.state==Status::Unknown&&visited<maximum&&level<depth&&right-left>width{
                let mid=left+(right-left)*0.5;
                if mid>left&&mid<right{
                    drop(evidence);b.live_bytes=live;
                    queue.push((mid,right,level+1));queue.push((left,mid,level+1));continue;
                }
            }
            if edge!=left||left>=right{return Err("E_INVARIANT: actual manifold interval partition coverage".into());}
            edge=right;overall=overall.merge(evidence.state);
            b.reserve(bytes(n.checked_add(problem.laws.len()).ok_or("E_LIMIT: actual dual observation extent")?,512)?
                .checked_add(4096).ok_or("E_LIMIT: actual manifold interval observation")?)?;
            let row=json!({"parameter":[left,right],"state":evidence.state.text(),"gapMetres":evidence.gaps.iter().copied().map(bounds).collect::<Vec<_>>(),
                "dualCoefficientsNewtons":if evidence.state==Status::Bound{evidence.loads.as_ref().map(|r|r.iter().copied().map(bounds).collect::<Vec<_>>())}else{None},
                "forceResidualNewtons":evidence.residuals.as_ref().map(|r|r.iter().copied().map(bounds).collect::<Vec<_>>())});
            drop(evidence);b.live_bytes=live;
            let amount=super::super::held(&row,b,c)?;b.reserve(amount.checked_add(128).ok_or("E_LIMIT: retained manifold cells")?)?;
            rows.push(row);
        }
        if edge!=1.{return Err("E_INVARIANT: actual full manifold clock partition".into());}
        Ok(Some(json!({"state":overall.text(),"coverageComplete":true,"constraintIds":identifiers,"certifiedExactActiveRows":problem.active,
             "intervals":rows,"prescribedTranslatingPlaneRows":translating_planes,
            "method":"directed constant metric and time-affine gap complementarity with independently recovered coupled dual force",
            "absoluteToleranceNewtons":tolerance,"solverMultipliersUsed":false,"geometryAuthority":false,"frictionOrCompliantLoadProved":false})))
    })();
    b.live_bytes=baseline;
    if let Ok(Some(value))=&result{let amount=super::super::held(value,b,c)?;b.reserve(amount)?;}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    fn data()->(Value,Value){
        let coord=|i|json!({"op":"coordinate","index":i});
        let gap=|a,z|json!({"op":"add","args":[coord(a),coord(z)]});
        (json!({"maximumExpressionNodes":128,"maximumExpressionDepth":32,"continuous":{"maximumIntervals":8,
            "maximumDepth":3,"minimumParameterWidth":0.001,"scaledTolerance":0.,
            "forceBalance":{"schema":"asterion.native-affine-manifold-force-balance-policy/1","maximumCoordinates":3,
                "maximumConstraints":2,"absoluteToleranceNewtons":1e-8}}}),
         json!({"dt":1.,"time":0.,"damping":0.,"coordinateUnits":["m","m","m"],"forceUnits":["N","N","N"],
            "inverseMass":{"matrix":[[2.,1.,0.],[1.,2.,0.],[0.,0.,0.5]]},"trajectory":{"interpolation":"linear"},
            "constraints":[{"id":"oblique-a","kind":"nonnegative","unit":"m","compliance":0.,"residualScale":1.,"expression":gap(0,1)},
                {"id":"oblique-b","kind":"nonnegative","unit":"m","compliance":0.,"residualScale":1.,"expression":gap(1,2)}],
            "forces":[-2.,-5.,-3.]}))
    }
    #[test]
    fn exact_moving_oblique_manifold_solves_coupled_native_reactions_without_multipliers(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);let (program,inputs)=data();
        let initial=[0.,0.,0.];let final_=[1.,-1.,1.];let v=[1.,-1.,1.];
        let certificate=super::super::super::continuous::verify(&program,&inputs,&initial,&v,&final_,&v,&mut b,&c).unwrap();
        assert_eq!(certificate["state"],"proved");
        let witnessed=&certificate["continuousManifoldForceBalance"];
        assert_eq!(witnessed["certifiedExactActiveRows"],json!([0,1]));
        assert_eq!(witnessed["intervals"][0]["gapMetres"],json!([[0.,0.],[0.,0.]]));
        assert_eq!(witnessed["geometryAuthority"],false);
        for (i,wanted) in [2.,3.].into_iter().enumerate(){
            let bounds=witnessed["intervals"][0]["dualCoefficientsNewtons"][i].as_array().unwrap();
            let [lo,hi]=[bounds[0].as_f64().unwrap(),bounds[1].as_f64().unwrap()];
            assert!(lo<=wanted&&hi>=wanted&&hi-lo<1e-8);
        }
    }
    #[test]
    fn actual_translating_oblique_support_uses_the_retained_clock_not_a_static_gap(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);let (program,mut inputs)=data();
        let static_gap=inputs["constraints"][0]["expression"].clone();
        inputs["constraints"][0]["expression"]=json!({"op":"sub","args":[static_gap,{"op":"time"}]});
        let initial=[0.,0.,0.];let final_=[2.,-1.,1.];let v=[2.,-1.,1.];
        let certificate=super::super::super::continuous::verify(&program,&inputs,&initial,&v,&final_,&v,&mut b,&c).unwrap();
        assert_eq!(certificate["state"],"proved");
        let witnessed=&certificate["continuousManifoldForceBalance"];
        assert_eq!(witnessed["prescribedTranslatingPlaneRows"],json!(["oblique-a"]));
        assert_eq!(witnessed["intervals"][0]["gapMetres"],json!([[0.,0.],[0.,0.]]));
        inputs["time"]=json!(1.);
        let shifted=super::super::super::continuous::verify(&program,&inputs,&initial,&v,&final_,&v,&mut b,&c).unwrap();
        assert_eq!(shifted["state"],"violating");
    }

    #[test]
    fn outward_force_or_an_actual_geometric_gap_does_not_inherit_active_support(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);let (program,mut inputs)=data();
        let initial=[0.,0.,0.];let final_=[1.,-1.,1.];let v=[1.,-1.,1.];
        inputs["forces"]=json!([2.,-1.,-3.]);
        let proof=super::super::super::continuous::verify(&program,&inputs,&initial,&v,&final_,&v,&mut b,&c).unwrap();
        assert_ne!(proof["continuousManifoldForceBalance"]["state"],"proved");
        inputs["forces"]=json!([-2.,-5.,-3.]);
        let proof=super::super::super::continuous::verify(&program,&inputs,&[1.,0.,1.],&v,&[2.,-1.,2.],&v,&mut b,&c).unwrap();
        assert_eq!(proof["continuousManifoldForceBalance"]["state"],"violating");
    }
}
