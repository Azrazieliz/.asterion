//! Sustained friction at a material point moving over an original fixed-normal
//! support triangle. The changing barycentric coordinates locate contact;
//! they are held fixed when taking material velocity and virtual work.
use super::{bytes,expression,interval::{self,Range,State},real,size,Budget,Result,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};
const SCHEMA:&str="asterion.native-moving-cartesian-face-material-coulomb/1";
const OBLIQUE_SCHEMA:&str="asterion.native-moving-fixed-normal-face-material-coulomb/1";
const TRANSPORT:&str="reopen-actual-support-material-point";
#[derive(Clone,Copy,Debug)]
pub(super) struct Chart{pub axis:usize,pub sign:f64,pub direction:Option<[f64;3]>,reference_axis:Option<usize>}
impl Chart{
    fn tangent(self)->[usize;2]{[(self.axis+1)%3,(self.axis+2)%3]}
    fn scale(self,row:usize)->f64{if row==0{1.}else{self.sign}}
}
pub(super) fn chart(source:&Value)->Result<Option<Chart>>{
    let frame=&source["frame"];
    if !uses(source){return Ok(None);}
    if frame["transport"]!=TRANSPORT||
        frame["id"].as_str().is_none_or(str::is_empty)||frame["parameterEvidence"].as_array().is_none_or(|v|v.is_empty()||
            v.iter().any(|item|item.as_str().is_none_or(str::is_empty))){
        return Err("E_BINDING: identified fixed-normal support transport and measured material friction".into());
    }
    if frame["schema"]==OBLIQUE_SCHEMA{
        let direction=components(&frame["worldNormalDirection"])?;
        let direction=[real(&direction[0])?,real(&direction[1])?,real(&direction[2])?];
        let mut axis=0;
        for i in 1..3{if direction[i].abs()>direction[axis].abs(){axis=i;}}
        if direction[axis]==0.{return Err("E_BINDING: nonzero signed world face normal direction".into());}
        let reference_axis=super::optional(frame,"worldTangentReferenceAxis").map(size).transpose()?;
        if reference_axis.is_some_and(|i|i>=3||(direction[(i+1)%3]==0.&&direction[(i+2)%3]==0.)){
            return Err("E_BINDING: world axis used for a signed tangent chart cannot be parallel to its normal".into());
        }
        return Ok(Some(Chart{axis,sign:direction[axis].signum(),direction:Some(direction),reference_axis}));
    }
    let axis=size(&frame["worldNormalAxis"])?;let sign=real(&frame["worldNormalSign"])?;
    if axis>2||!matches!(sign,1.|-1.){
        return Err("E_BINDING: signed Cartesian world face normal".into());
    }
    Ok(Some(Chart{axis,sign,direction:None,reference_axis:None}))
}
pub(super) fn uses(source:&Value)->bool{
    matches!(source["frame"]["schema"].as_str(),Some(SCHEMA|OBLIQUE_SCHEMA))
}
fn components(value:&Value)->Result<&[Value]>{
    Ok(value.as_array().filter(|v|v.len()==3).ok_or("E_SHAPE: actual moving-face source expression")?)
}
fn args<'a>(value:&'a Value,op:&str,n:usize)->Result<&'a [Value]>{
    if value["op"]!=op{return Err("E_BINDING: exact original authored point and triangle position expressions".into());}
    Ok(value["args"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: exact original moving-face expression shape")?)
}
/// Read T/|T| as represented in the actual signed equations, not rounded
/// sample tangents. This preserves exact orthogonality even when the unit
/// tangent itself cannot be represented as a binary float.
fn normalized_raw(row:&[Value])->Result<[&Value;3]>{
    let norm=&args(&row[0],"div",2)?[1];
    let squares=args(&args(norm,"sqrt",1)?[0],"add",3)?;
    let mut result=[&Value::Null;3];
    for i in 0..3{
        let item=args(&row[i],"div",2)?;
        if &item[1]!=norm{return Err("E_BINDING: all fixed tangent components must share their own exact norm".into());}
        let factors=args(&squares[i],"mul",2)?;
        if factors[0]!=item[0]||factors[1]!=item[0]{
            return Err("E_BINDING: fixed tangent norm must use the actual signed direction".into());
        }
        result[i]=&item[0];
    }
    Ok(result)
}
fn literal(v:&Value)->Result<f64>{
    if v["op"]!="constant"{return Err("E_BINDING: signed fixed chart direction coefficients must be literal".into());}
    real(&v["value"])
}

fn bind_cross(vector:[&Value;3],first:impl Fn(&Value,usize)->Result<bool>,second:impl Fn(&Value,usize)->Result<bool>)
    ->Result<()>{
    for (k,v) in vector.into_iter().enumerate(){
        let root=args(v,"sub",2)?;
        let one=args(&root[0],"mul",2)?;let two=args(&root[1],"mul",2)?;
        let i=(k+1)%3;let j=(k+2)%3;
        if !first(&one[0],i)?||!second(&one[1],j)?||!first(&two[0],j)?||!second(&two[1],i)?{
            return Err("E_BINDING: actual tangent does not use the signed right-handed world chart construction".into());
        }
    }
    Ok(())
}

pub(super) struct FixedNormalGap<'a>{
    pub base:f64,pub norm:f64,pub terms:Vec<(&'a Value,f64)>,
}
impl FixedNormalGap<'_>{
    pub fn held(&self)->Result<u64>{bytes(self.terms.capacity(),std::mem::size_of::<(&Value,f64)>())}
    pub fn evaluate(&self,state:expression::State<'_>,rate_scale:f64,with_gradient:bool,
        program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(f64,Vec<(usize,f64)>)>{
        let result=b.with_live_scope(|b|{
            let mut sum=self.base;let mut gradient=BTreeMap::<usize,f64>::new();
            for &(term,coefficient) in &self.terms{
                b.charge(16,c)?;
                let value=if with_gradient{
                    let (value,part)=expression::position_gradient(term,state,rate_scale,program,b,c)?;
                    for (index,v) in part{
                        b.charge(8,c)?;
                        if !gradient.contains_key(&index){b.reserve(128)?;}
                        *gradient.entry(index).or_default()+=coefficient*v;
                    }
                    value
                }else{expression::scalar(term,state,program,b,c)?};
                sum+=coefficient*value;
            }
            b.reserve(bytes(gradient.len(),std::mem::size_of::<(usize,f64)>())?)?;
            let gradient=gradient.into_iter().filter(|(_,x)|*x!=0.).map(|(i,x)|(i,x/self.norm)).collect::<Vec<_>>();
            let value=sum/self.norm;
            if !value.is_finite()||gradient.iter().any(|(_,v)|!v.is_finite()){
                return Err("E_NUMERIC: actual source-reduced fixed-normal contact equation".into());
            }
            Ok((value,gradient))
        })?;
        b.reserve(bytes(result.1.capacity(),std::mem::size_of::<(usize,f64)>())?)?;
        Ok(result)
    }
}

#[derive(Clone,Copy)]
pub(super) struct Feature<'a>{
    chart:Chart,
    p:[&'a Value;3],
    body:[[&'a Value;3];3],
    basis:[&'a [Value];2],
}
impl<'a> Feature<'a>{
    pub fn read(source:&'a Value)->Result<Option<Self>>{
        let Some(chart)=chart(source)?else{return Ok(None);};
        let binding=&source["geometryBinding"];
        let values=components(&binding["anchors"]["first"]["barycentric"])?;
        let mut first=[0.;3];for (v,s) in first.iter_mut().zip(values){*v=real(s)?;}
        let Some(corner)=first.iter().position(|v|*v==1.)else{return Err("E_SCOPE: exact original focal vertex required for moving fixed-normal face".into());};
        if first.iter().enumerate().any(|(i,&w)|i!=corner&&w!=0.)||
            binding["normal"]!="oriented-second-face"||
            source["normalOffset"]["op"]!="constant"||real(&source["normalOffset"]["value"])?!=0.||
            real(&source["coefficient"])?<=0.||real(&source["compliance"])?!=0.{
            return Err("E_SCOPE: original rigid zero-sheet Coulomb vertex and moving finite opposing face required".into());
        }
        let basis=source["basisVectors"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: actual declared face friction chart")?;
        let basis=[components(&basis[0])?,components(&basis[1])?];
        if chart.direction.is_none(){
            for (i,direction) in basis.iter().enumerate(){
                for (j,component) in direction.iter().enumerate(){
                    let measure=if component["op"]=="constant"{real(&component["value"])?}else{real(component)?};
                    if measure!=if j==chart.tangent()[i]{chart.scale(i)}else{0.}{
                        return Err("E_BINDING: actual signed orthonormal Cartesian tangents must match their native chart".into());
                    }
                }
            }
        }
        // Exact source geometry independently validates this original bound
        // anchor AST before this extraction is consumed by any solver.
        let mut p=[&Value::Null;3];let mut body=[[&Value::Null;3];3];
        for (axis,d) in components(&source["relativeDisplacement"])?.iter().enumerate(){
            let delta=args(d,"sub",2)?;
            p[axis]=&args(&args(&delta[0],"add",3)?[corner],"mul",2)?[1];
            for (i,row) in body.iter_mut().enumerate(){
                row[axis]=&args(&args(&delta[1],"add",3)?[i],"mul",2)?[1];
            }
        }
        Ok(Some(Self{chart,p,body,basis}))
    }
    pub fn admit_fixed_tangents(self,source:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
        use crate::native_geometry::exact_affine_enclosure;
        let anchor=components(&source["geometryBinding"]["anchors"]["second"]["barycentric"])?;
        let weights=[real(&anchor[0])?,real(&anchor[1])?,real(&anchor[2])?];
        if weights.iter().any(|v|*v<0.||*v>1.)||exact_affine_enclosure(&[1.;3],&weights,-1.,b,c)?!=[0.,0.]{
            return Err("E_BINDING: original fixed-normal face anchor must preserve exact affine translation".into());
        }
        let Some(normal)=self.chart.direction else{return Ok(());};
        for row in self.basis{
            for expression in row{let extent=super::held(expression,b,c)?;b.charge(extent,c)?;}
        }
        let a=normalized_raw(self.basis[0])?;
        let z=normalized_raw(self.basis[1])?;
        if let Some(reference)=self.chart.reference_axis{
            // e_ref × n and n × (e_ref × n) are analytically orthogonal
            // and positively oriented for every nonparallel signed axis.
            // The source really computes those expressions, including
            // separate exact Euclidean norms, rather than supplying rounded
            // approximate tangent components.
            bind_cross(a,|term,i|Ok(literal(term)?==if i==reference{1.}else{0.}),
                |term,i|Ok(literal(term)?==normal[i]))?;
            bind_cross(z,|term,i|Ok(literal(term)?==normal[i]),|term,i|Ok(term==a[i]))?;
            return Ok(());
        }
        let a=[literal(a[0])?,literal(a[1])?,literal(a[2])?];
        let z=[literal(z[0])?,literal(z[1])?,literal(z[2])?];
        if a==[0.;3]||z==[0.;3]{return Err("E_BINDING: nonzero fixed tangent directions".into());}
        for (first,second) in [(a,normal),(z,normal),(a,z)]{
            if exact_affine_enclosure(&first,&second,0.,b,c)?!=[0.,0.]{
                return Err("E_BINDING: exact world tangent basis must be orthogonal to its actual fixed-normal family".into());
            }
        }
        let [i,j]=self.chart.tangent();
        let p=exact_affine_enclosure(&[a[i],-a[j]],&[z[j],z[i]],0.,b,c)?;
        if !(if self.chart.sign>0.{p[0]>0.}else{p[1]<0.}){
            return Err("E_BINDING: actual fixed material tangent frame must be positively oriented".into());
        }
        Ok(())
    }
    pub fn prepare_normal_gap(self,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<FixedNormalGap<'a>>>{
        let Some(direction)=self.chart.direction else{return Ok(None);};
        super::collision::prepare_fixed_normal_gap(self.p,self.body,direction,program,b,c)
    }
    pub fn fixed_normal_direction(self)->Option<[f64;3]>{self.chart.direction}
    fn numerical_weights(self,state:expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<[f64;3]>{
        let [i,j]=self.chart.tangent();
        let delta=|terms:[&Value;3],b:&mut Budget|->Result<[f64;3]>{
            let mut out=[0.;3];
            for k in 0..3{
                if self.chart.direction.is_some()||k!=self.chart.axis{
                    out[k]=expression::scalar(terms[k],state,program,b,c)?;
                }
            }
            Ok(out)
        };
        let p=delta(self.p,b)?;let a=delta(self.body[0],b)?;let z=delta(self.body[1],b)?;let w=delta(self.body[2],b)?;
        let sub=|a:[f64;3],z:[f64;3]|-> [f64;3]{std::array::from_fn(|k|a[k]-z[k])};
        let det=|a:[f64;3],z:[f64;3]|a[i]*z[j]-a[j]*z[i];
        let (u,v,mut p)=(sub(z,a),sub(w,a),sub(p,a));
        // The Newton/XPBD trial can open the hard gap. Follow the
        // *orthogonal* material projection so that a trial normal
        // correction cannot invent in-plane contact motion. The independent
        // retained-clock geometry permits use of the same chart only after
        // strict, exact focal reprojection to the actual finite sheet.
        if let Some(direction)=self.chart.direction{
            let scale=direction[self.chart.axis].abs();
            let n=direction.map(|x|x/scale);
            let factor=super::dot(&n,&p)?/super::dot(&n,&n)?;
            for k in 0..3{p[k]-=factor*n[k];}
        }
        let area=det(u,v);
        if !area.is_finite()||area*self.chart.sign<=0.{return Err("E_UNIDENTIFIED: actual fixed-normal support face orientation or metric lost".into());}
        let x=det(p,v)/area;let y=det(u,p)/area;
        let row=[1.-x-y,x,y];
        if row.iter().any(|&v|!(0.<v&&v<1.)){
            return Err("E_UNIDENTIFIED: active friction vertex does not reopen strictly on its actual finite body face".into());
        }
        Ok(row)
    }
    fn oblique_incremental(self,row:usize,weights:[f64;3],state:expression::State<'_>,start:expression::State<'_>,
        with_gradient:bool,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(f64,Vec<(usize,f64)>)>{
        use crate::native_geometry::exact_affine_enclosure;
        let components=normalized_raw(self.basis[row])?;
        let mut raw=[0.;3];
        for (out,term) in raw.iter_mut().zip(components){*out=expression::scalar(term,state,program,b,c)?;}
        let norm=libm::hypot(libm::hypot(raw[0],raw[1]),raw[2]);
        if !norm.is_finite()||norm<=0.{return Err("E_NUMERIC: actual fixed tangent norm".into());}
        let project=|value:[f64;3],b:&mut Budget|->Result<f64>{
            let [low,high]=exact_affine_enclosure(&raw,&value,0.,b,c)?;
            Ok((low+(high-low)*0.5)/norm)
        };
        let mut value=0.;let mut gradient=BTreeMap::<usize,f64>::new();
        for (terms,weight) in [self.p,self.body[0],self.body[1],self.body[2]].into_iter()
            .zip([1.,-weights[0],-weights[1],-weights[2]]){
            let (increment,part)=b.with_live_scope(|b|{
                let mut movement=[0.;3];let mut partials=BTreeMap::<usize,[f64;3]>::new();
                for (axis,term) in terms.into_iter().enumerate(){
                    b.charge(16,c)?;
                    if raw[axis]==0.{continue;}
                    let origin=expression::scalar(term,start,program,b,c)?;
                    if with_gradient{
                        let (position,partial)=expression::position_gradient(term,state,0.,program,b,c)?;
                        movement[axis]=position-origin;
                        for (i,entry) in partial{
                            b.charge(12,c)?;
                            if !partials.contains_key(&i){b.reserve(128)?;}
                            partials.entry(i).or_insert([0.;3])[axis]=entry;
                        }
                    }else{movement[axis]=expression::scalar(term,state,program,b,c)?-origin;}
                }
                b.reserve(bytes(partials.len(),std::mem::size_of::<(usize,f64)>())?)?;
                let mut result=Vec::new();result.try_reserve_exact(partials.len())?;
                for (i,entry) in partials{
                    let projected=project(entry,b)?;
                    if projected!=0.{result.push((i,projected));}
                }
                Ok((project(movement,b)?,result))
            })?;
            let retained=bytes(part.capacity(),std::mem::size_of::<(usize,f64)>())?;
            b.reserve(retained)?;
            value+=weight*increment;
            for (index,v) in part{
                b.charge(8,c)?;
                if !gradient.contains_key(&index){b.reserve(128)?;}
                *gradient.entry(index).or_default()+=weight*v;
            }
            b.release(retained);
        }
        b.reserve(bytes(gradient.len(),std::mem::size_of::<(usize,f64)>())?)?;
        let result=gradient.into_iter().filter(|(_,v)|*v!=0.).collect::<Vec<_>>();
        if !value.is_finite()||result.iter().any(|(_,v)|!v.is_finite()){
            return Err("E_NUMERIC: actual oblique material increment or virtual work".into());
        }
        Ok((value,result))
    }
    pub fn incremental(self,row:usize,state:expression::State<'_>,start:expression::State<'_>,with_gradient:bool,
        program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(f64,Vec<(usize,f64)>)>{
        let result=b.with_live_scope(|b|{
            let weights=self.numerical_weights(state,program,b,c)?;
            if self.chart.direction.is_some(){return self.oblique_incremental(row,weights,state,start,with_gradient,program,b,c);}
            let mut value=0.;let mut covector=BTreeMap::<usize,f64>::new();
            for axis in 0..3{
                let tangent=if self.chart.tangent()[row]==axis{self.chart.scale(row)}else{0.};
                if tangent==0.{continue;}
                let terms=[self.p[axis],self.body[0][axis],self.body[1][axis],self.body[2][axis]];
                for (term,w) in terms.into_iter().zip([1.,-weights[0],-weights[1],-weights[2]]){
                    b.charge(32,c)?;
                    let direction=w*tangent;
                    let origin=expression::scalar(term,start,program,b,c)?;
                    if with_gradient{
                        let (v,g)=expression::position_gradient(term,state,0.,program,b,c)?;
                        value+=direction*(v-origin);
                        for (index,x) in g{
                            b.charge(16,c)?;if !covector.contains_key(&index){b.reserve(128)?;}
                            *covector.entry(index).or_default()+=direction*x;
                        }
                    }else{value+=direction*(expression::scalar(term,state,program,b,c)?-origin);}
                }
            }
            let result=covector.into_iter().filter(|(_,v)|*v!=0.).collect::<Vec<_>>();
            if !value.is_finite()||result.iter().any(|(_,v)|!v.is_finite()){
                return Err("E_NUMERIC: actual weighted face material increment or virtual work".into());
            }
            Ok((value,result))
        })?;
        b.reserve(bytes(result.1.capacity(),std::mem::size_of::<(usize,f64)>())?)?;
        Ok(result)
    }

    fn narrowed_weights(self,guard:[Range;3],state:&State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)
        ->Result<Option<[Range;3]>>{
        let [i,j]=self.chart.tangent();
        let plane=|terms:[&Value;3],b:&mut Budget|->Result<[Range;2]>{
            Ok([interval::evaluate(terms[i],state,program,b,c)?,interval::evaluate(terms[j],state,program,b,c)?])
        };
        let p=plane(self.p,b)?;let a=plane(self.body[0],b)?;let z=plane(self.body[1],b)?;let w=plane(self.body[2],b)?;
        let sub=|a:[Range;2],z:[Range;2]|[a[0].sub(z[0]),a[1].sub(z[1])];
        let det=|a:[Range;2],z:[Range;2]|a[0].mul(z[1]).sub(a[1].mul(z[0]));
        let (u,v,p)=(sub(z,a),sub(w,a),sub(p,a));
        let area=det(u,v);let orientation=area.mul(Range::exact(self.chart.sign));
        // A wide local independent enclosure need not disprove the more
        // correlated whole collision cell. Use the borrowed proof in that
        // case; never narrow with an undefined or backwards observation.
        if orientation.defined&&orientation.high<=0.{return Ok(None);}
        if !orientation.defined||orientation.low<=0.{return Ok(Some(guard));}
        let x=det(p,v).div(area);let y=det(u,p).div(area);
        let row=[Range::exact(1.).sub(x).sub(y),x,y];
        let covered=std::array::from_fn(|i|if row[i].defined{
            Range::interval(guard[i].low.max(row[i].low),guard[i].high.min(row[i].high))
        }else{guard[i]});
        Ok(covered.iter().all(|v|v.defined).then_some(covered))
    }

    pub fn continuous(self,weights:[Range;3],state:&State<'_>,n:usize,program:&Value,b:&mut Budget,c:&AtomicBool)
        ->Result<Option<([Range;2],[Vec<Range>;2])>>{
        let zero=Range::exact(0.);
        if weights.iter().any(|x|!x.defined||x.low<=0.||x.high>=1.){return Ok(None);}
        let Some(weights)=self.narrowed_weights(weights,state,program,b,c)?else{return Ok(None);};
        let mut slip=[zero;2];
        b.reserve(bytes(n,2*std::mem::size_of::<Range>())?)?;
        let mut columns=[vec![zero;n],vec![zero;n]];
        for row in 0..2{
            for axis in 0..3{
                let tangent=if self.chart.direction.is_some(){interval::evaluate(&self.basis[row][axis],state,program,b,c)?}
                    else if self.chart.tangent()[row]==axis{Range::exact(self.chart.scale(row))}else{zero};
                if !tangent.defined{return Ok(None);}
                if tangent.low==0.&&tangent.high==0.{continue;}
                let delta=[self.p[axis],self.body[0][axis],self.body[1][axis],self.body[2][axis]];
                // Differentiate the fixed-current-weight material point,
                // not the contact chart trajectory. A common translation
                // cancels before multiplying by widened barycentrics.
                let relative=|[p,a,z,w]:[Range;4]|p.sub(a)
                    .sub(weights[1].mul(z.sub(a))).sub(weights[2].mul(w.sub(a))).mul(tangent);
                let mut rates=[zero;4];
                for (term,v) in delta.into_iter().zip(&mut rates){
                    b.charge(24,c)?;
                    *v=interval::evaluate_with_rate(term,state,&|_|Ok(zero),program,b,c)?.1;
                }
                slip[row]=slip[row].add(relative(rates));
                for (j,out) in columns[row].iter_mut().enumerate(){
                    let mut partials=[zero;4];
                    for (term,v) in delta.into_iter().zip(&mut partials){
                        b.charge(12,c)?;
                        *v=interval::evaluate_with_coordinate_partial(term,state,j,program,b,c)?.1;
                    }
                    *out=out.add(relative(partials));
                    if !out.defined{return Ok(None);}
                }
            }
            if !slip[row].defined{return Ok(None);}
        }
        Ok(Some((slip,columns)))
    }
}

#[cfg(test)]
mod future_sustained_friction{
    use super::*;
    use serde_json::json;
    fn scene(tilted:bool,oblique:bool)->(Value,Value){
        let e=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let c=|value:f64|json!({"op":"constant","value":value});
        let q=|i:usize|json!({"op":"coordinate","index":i});
        let normalized=|raw:[Value;3]|{
            let length=e("sqrt",vec![e("add",raw.iter().map(|v|e("mul",vec![v.clone(),v.clone()])).collect())]);
            raw.map(|v|e("div",vec![v,length.clone()]))
        };
        let cross=|a:&[Value;3],z:&[Value;3]|std::array::from_fn(|k|{
            let i=(k+1)%3;let j=(k+2)%3;
            e("sub",vec![e("mul",vec![a[i].clone(),z[j].clone()]),e("mul",vec![a[j].clone(),z[i].clone()])])
        });
        let axis=if oblique{
            let normal=[c(4.),c(0.),c(3.)];let x=cross(&[c(0.),c(1.),c(0.)],&normal);let y=cross(&normal,&x);
            [normalized(x),normalized(y)]
        }else{[[c(1.),c(0.),c(0.)],[c(0.),c(1.),c(0.)]]};
        fn scale(source:&Value,value:f64)->Value{
            let literal=|x:f64|json!({"op":"constant","value":x});
            match source["op"].as_str(){
                Some("constant")=>literal(value*source["value"].as_f64().unwrap()),
                Some("add")=>json!({"op":"add","args":source["args"].as_array().unwrap().iter().map(|v|scale(v,value)).collect::<Vec<_>>()}),
                Some("mul") if source["args"][0]["op"]=="constant"=>
                    scale(&source["args"][1],value*source["args"][0]["value"].as_f64().unwrap()),
                _=>json!({"op":"mul","args":[literal(value),source]})
            }
        }
        let world=|local:[Value;3]| if oblique{
            // Integer raw chart avoids rounding geometry to a merely near
            // plane. Its physical material metric is five metres per chart unit.
            let first=e("add",vec![scale(&local[0],3.),scale(&local[2],4.)]);
            let third=e("add",vec![scale(&local[0],-4.),scale(&local[2],3.)]);
            [first,local[1].clone(),third]
        }else{local};
        let mut vertices=Vec::new();let mut triangles=Vec::new();let mut constraints=Vec::new();let mut windows=Vec::new();
        let mut physics=serde_json::Map::new();
        let start=json!({"numerator":0,"denominator":1});let end=json!({"numerator":1,"denominator":4});
        for (slot,(origin,body,ground,rate)) in [(0.,"left","surface-A",0.125),(4.,"right","surface-B",0.0625)].into_iter().enumerate(){
            let qx=2*slot;let qz=qx+1;
            let point=[[q(qx),c(0.5),q(qz)],
                [e("add",vec![q(qx),c(0.25)]),c(0.5),e("add",vec![q(qz),c(0.25)])],
                [q(qx),c(0.75),e("add",vec![q(qz),c(0.25)])]].map(world);
            let translation=e("mul",vec![c(rate),json!({"op":"time"})]);
            let shear=e("mul",vec![c(0.125),json!({"op":"time"})]);
            let out=if tilted&&slot==1{e("mul",vec![c(0.125),json!({"op":"time"})])}else{c(0.)};
            let support=[[e("add",vec![c(origin),translation.clone()]),c(0.),c(0.)],
                [e("add",vec![c(origin+2.),translation.clone(),shear]),c(0.),c(0.)],
                [e("add",vec![c(origin),translation.clone()]),c(2.),out]].map(world);
            for (name,shape) in [(body,&point),(ground,&support)]{
                let offset=vertices.len();
                physics.insert(name.into(),json!({"domain":"surface","thickness":0.}));
                for (i,position) in shape.iter().enumerate(){
                    vertices.push(json!({"id":offset+i,"source":{"component":name,"vertex":i},"position":position}));
                }
                triangles.push(json!({"id":name,"source":{"component":name,"triangle":0},"vertices":[offset,offset+1,offset+2],"thickness":0.}));
            }
            let weights=[[1.,0.,0.],[0.5,0.25,0.25]];
            let bary=|face:&[[Value;3];3],w:[f64;3],i:usize|
                e("add",(0..3).map(|k|e("mul",vec![c(w[k]),face[k][i].clone()])).collect());
            let delta=(0..3).map(|i|
                e("sub",vec![bary(&point,weights[0],i),bary(&support,weights[1],i)])).collect::<Vec<_>>();
            let edge=|i:usize,k:usize|e("sub",vec![support[i][k].clone(),support[0][k].clone()]);
            let raw=(0..3).map(|k|{let i=(k+1)%3;let j=(k+2)%3;
                e("sub",vec![e("mul",vec![edge(1,i),edge(2,j)]),e("mul",vec![edge(1,j),edge(2,i)])])
            }).collect::<Vec<_>>();
            let length=e("sqrt",vec![e("add",raw.iter().map(|v|e("mul",vec![v.clone(),v.clone()])).collect())]);
            let normal=raw.into_iter().map(|v|e("div",vec![v,length.clone()])).collect::<Vec<_>>();
            let project=|basis:&[Value]|e("add",(0..3).map(|k|e("mul",vec![basis[k].clone(),delta[k].clone()])).collect());
            let frame=if oblique{json!({"schema":OBLIQUE_SCHEMA,"transport":TRANSPORT,"id":ground,
                "worldNormalDirection":[4.,0.,3.],"worldTangentReferenceAxis":1,"parameterEvidence":["actual original oblique moving calibration"]})}
            else{json!({"schema":SCHEMA,"transport":TRANSPORT,"id":ground,"worldNormalAxis":2,"worldNormalSign":1,
                "parameterEvidence":["actual original moving material fixture calibration"]})};
            constraints.push(json!({"id":body,"kind":"nonnegative","unit":"m","compliance":0.,"residualScale":1.,"continuousTolerance":1e-8,
                "expression":e("add",vec![project(&normal),c(0.)]),
                "friction":{"coefficient":0.5,"basis":"orthonormal-material-displacement","unit":"m","compliance":0.,"residualScale":1.,"multiplierScale":1.,
                    "frame":frame,
                    "geometryBinding":{"frame":"world","units":"m","normal":"oriented-second-face",
                        "first":{"component":body,"triangle":0},"second":{"component":ground,"triangle":0},
                        "anchors":{"first":{"component":body,"triangle":0,"barycentric":weights[0]},
                            "second":{"component":ground,"triangle":0,"barycentric":weights[1]}}},
                    "normalOffset":c(0.),"normalVector":normal,"relativeDisplacement":delta,"basisVectors":axis,
                    "expressions":[project(&axis[0]),project(&axis[1])]}}));
            windows.push(json!({"constraint":body,"startClock":start,"endClock":end}));
        }
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
            "maximumExpressionNodes":8192,"maximumExpressionDepth":40,"maximumIterations":32,"residualTolerance":1e-8,"warmStart":false,
            "frictionSolve":{"allowMovingCartesianFaceTransport":true,"allowMovingFixedNormalFaceTransport":true,
                "basisTolerance":0.08,"pivotTolerance":1e-9,
                "maximumIterations":32,"multiplierTolerance":1e-9},"forceSolve":{"maximumForceIterationsPerStage":1},
            "continuous":{"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":1e-6,"scaledTolerance":1e-8,
                "forceBalance":{"schema":"asterion.native-affine-manifold-force-balance-policy/1","maximumCoordinates":4,"maximumConstraints":2,
                    "absoluteToleranceNewtons":1e-5,"requireFiniteLoadSupportWindows":true}},
            "collision":{"maximumVertices":12,"maximumTriangles":4,"maximumPairs":6,"maximumCoverageCells":16,
                "leafTriangles":2,"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":1e-6,
                "allowBoundSurfaceContact":true,"contactLawWindows":windows}});
        let inputs=json!({"dt":0.25,"time":0.,"damping":0.,"clock":{"start":start,"end":end,"units":"s"},
            "trajectory":{"interpolation":"linear"},"inverseMass":{"diagonal":[1.,1.,1.,1.]},"coordinateUnits":vec!["m";4],
            "forceUnits":vec!["N";4],"forces":if oblique{[5.,-10.,-7.5,-15.]}else{[1.,-2.,-1.5,-3.]},
            "state":{"coordinates":[0.5,0.,4.75,0.],"velocity":[0.25,0.,-0.125,0.]},
            "collisionGeometry":{"schema":"asterion.mechanical-collision-geometry/1","positionUnit":"m","frame":"world",
                "vertices":vertices,"triangles":triangles,"surfacePhysics":physics},"constraints":constraints});
        (program,inputs)
    }
    #[test]
    fn simultaneous_slip_reopens_two_actual_moving_face_points_and_independently_observes_opposed_tractions()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<31);
        let (mut program,inputs)=scene(false,false);
        let direct=super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(direct["converged"],true);
        assert_eq!(direct["state"]["coordinates"],json!([0.5625,0.,4.71875,0.]));
        let proof=&direct["continuousVerification"]["continuousManifoldForceBalance"];
        assert_eq!(proof["solverMultipliersUsed"],false);
        assert_eq!(proof["loadedFiniteCoulombProved"],true);
        let covers=|v:&Value,target:f64|v[0].as_f64().zip(v[1].as_f64()).is_some_and(|(l,h)|l<=target&&target<=h);
        for interval in proof["intervals"].as_array().unwrap(){
            let support=interval["actualFiniteLoadSupport"].as_array().unwrap();
            assert_eq!(support.len(),2);
            for (row,(normal,friction)) in support.iter().zip([(2.,-1.),(3.,1.5)]){
                assert_eq!(row["kind"],super::super::collision::FINITE_CARTESIAN_FACE_SLIDE_KIND);
                assert!(covers(&row["normalLoadNewtons"],normal)&&covers(&row["tangentLoadNewtons"][0],friction));
                assert!(row["actualReopenedFaceMaterialWeights"].as_array().is_some_and(|row|row.len()==3));
                assert_eq!(row["frictionRegime"],"slide-on-current-original-finite-body-material-point");
            }
        }
        program["operation"]=json!("constrained-step-stage");
        let staged=super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(staged["state"],"completed");
        assert_eq!(staged["solution"]["continuousVerification"],direct["continuousVerification"]);
        let (bad_program,bad_inputs)=scene(true,false);
        let bad=super::super::continuous::verify(&bad_program,&bad_inputs,&[0.5,0.,4.75,0.],&[0.25,0.,-0.125,0.],
            &[0.5625,0.,4.71875,0.],&[0.25,0.,-0.125,0.],&mut b,&cancel)?;
        assert_ne!(bad["state"],"proved");
        Ok(())
    }
    #[test]
    fn actual_oblique_direct_and_staged_steps_use_the_same_bound_world_friction()->Result<()>{
        let cancel=AtomicBool::new(false);let mut budget=Budget::new(1<<28,1<<31);
        let (mut program,inputs)=scene(false,true);
        let direct=super::super::execute(&program,&inputs,&mut budget,&cancel)?;
        assert_eq!(direct["converged"],true);
        assert_eq!(direct["state"]["coordinates"],json!([0.5625,0.,4.71875,0.]));
        assert_eq!(direct["continuousVerification"]["continuousManifoldForceBalance"]["loadedFiniteCoulombProved"],true);
        program["operation"]=json!("constrained-step-stage");
        let staged=super::super::execute(&program,&inputs,&mut budget,&cancel)?;
        assert_eq!(staged["state"],"completed");
        assert_eq!(staged["solution"]["state"],direct["state"]);
        assert_eq!(staged["solution"]["continuousVerification"],direct["continuousVerification"]);
        Ok(())
    }

    #[test]
    fn continuous_force_reopens_signed_oblique_moving_material_in_world_metres()->Result<()>{
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<31);
        let (program,inputs)=scene(false,true);
        let certify=|inputs:&Value,b:&mut Budget|super::super::continuous::verify(&program,inputs,
            &[0.5,0.,4.75,0.],&[0.25,0.,-0.125,0.],&[0.5625,0.,4.71875,0.],&[0.25,0.,-0.125,0.],b,&c);
        let observed=certify(&inputs,&mut b)?;
        assert_eq!(observed["state"],"proved");
        let proof=&observed["continuousManifoldForceBalance"];
        assert_eq!(proof["solverMultipliersUsed"],false);
        assert_eq!(proof["loadedFiniteCoulombProved"],true);
        let contains=|v:&Value,target:f64|v[0].as_f64().zip(v[1].as_f64()).is_some_and(|(l,h)|l<=target&&target<=h);
        for interval in proof["intervals"].as_array().unwrap(){
            for (row,(normal,friction)) in interval["actualFiniteLoadSupport"].as_array().unwrap().iter().zip([(2.,-1.),(3.,1.5)]){
                assert_eq!(row["kind"],super::super::collision::FINITE_OBLIQUE_FACE_SLIDE_KIND);
                assert_eq!(row["actualFixedWorldNormalDirection"],json!([4.,0.,3.]));
                assert!(contains(&row["normalLoadNewtons"],normal)&&contains(&row["tangentLoadNewtons"][0],friction));
            }
        }
        let (_,tilted)=scene(true,true);
        assert_ne!(certify(&tilted,&mut b)?["state"],"proved");
        let mut wrong=inputs;
        wrong["constraints"][0]["friction"]["frame"]["worldNormalDirection"]=json!([4.,0.,3.125]);
        assert!(!matches!(certify(&wrong,&mut b),Ok(v) if v["state"]=="proved"));
        Ok(())
    }

}
