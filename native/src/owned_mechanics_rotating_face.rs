//! Moving finite support in the *actual shared proper reference* of both
//! original operands. No numerical inverse of a sampled pose is used.
use super::{Budget,Result,Value,interval::{self,Range,State},cartesian_face_slide::Chart};
use std::sync::atomic::AtomicBool;
#[derive(Clone,Copy)]
pub(super) struct Carrier<'a>{
    pub locals:[[&'a Value;3];6],
    pub matrix:[[&'a Value;3];3],
    pub angle:&'a Value,
    body:Option<IndependentBody<'a>>,
}
#[derive(Clone,Copy)]
struct IndependentBody<'a>{angle:&'a Value,matrix:[[&'a Value;3];3],offsets:[[&'a Value;3];3],focal:usize,anchor:[f64;3]}
type MotionBounds=([Range;3],Range,Option<([Range;2],Range,[f64;3])>);
type Parts<'a>=([[&'a Value;3];3],[&'a Value;3],[&'a Value;3]);

fn parts<'a>(point:[&'a Value;3],b:&mut Budget,c:&AtomicBool)->Result<Parts<'a>>{
    let same=|a:&Value,z:&Value,b:&mut Budget|->Result<bool>{
        let work=super::held(a,b,c)?.checked_add(super::held(z,b,c)?).ok_or("E_LIMIT: original rotating source comparison")?;
        b.charge(work,c)?;Ok(a==z)
    };
    let mut matrix=[[&Value::Null;3];3];let mut translation=[&Value::Null;3];let mut local=[&Value::Null;3];
    for i in 0..3{
        let sum=super::collision::transform_args(point[i],"add",4).ok_or("E_BINDING: actual rotating face vertices must share an original proper world pose")?;
        translation[i]=&sum[3];
        for j in 0..3{
            let term=super::collision::transform_args(&sum[j],"mul",2).ok_or("E_BINDING: original carrier matrix times actual local coordinate")?;
            matrix[i][j]=&term[0];
            if i==0{local[j]=&term[1];}
            else if !same(local[j],&term[1],b)?{
                return Err("E_BINDING: original carrier multiplies a different local vertex in different rows".into());
            }
        }
    }
    Ok((matrix,translation,local))
}
fn prescribed(e:&Value,depth:usize,limits:[usize;2],count:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    b.charge(8,c)?;
    *count=count.checked_add(1).ok_or("E_LIMIT: rotating carrier angle source extent")?;
    if *count>limits[1]||depth>limits[0]{return Err("E_LIMIT: bounded authored rotating angle".into());}
    if matches!(e["op"].as_str(),Some("coordinate"|"velocity")){return Ok(false);}
    for arg in e["args"].as_array().into_iter().flatten(){
        if !prescribed(arg,depth+1,limits,count,b,c)?{return Ok(false);}
    }
    Ok(true)
}
fn equal_frame(matrix:[[&Value;3];3],shift:[&Value;3],other:[[&Value;3];3],delta:[&Value;3],
    b:&mut Budget,c:&AtomicBool)->Result<bool>{
    for (a,z) in matrix.iter().flatten().chain(shift.iter()).zip(other.iter().flatten().chain(delta.iter())){
        let work=super::held(a,b,c)?.checked_add(super::held(z,b,c)?).ok_or("E_LIMIT: actual rotating pose binding")?;
        b.charge(work,c)?;
        if a!=z{return Ok(false);}
    }
    Ok(true)
}
fn valid_angle(angle:&Value,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let mut count=0;
    if !prescribed(angle,0,[super::size(&program["maximumExpressionDepth"])?,super::size(&program["maximumExpressionNodes"])?],&mut count,b,c)?{
        return Err("E_SCOPE: independently prescribed source rotation, not a fictitious configuration-dependent gauge".into());
    }
    Ok(())
}
fn literal_zero(term:&Value)->bool{
    if term["op"]=="constant"{term["value"].as_f64()==Some(0.)}else{term.as_f64()==Some(0.)}
}
pub(super) fn focal_world_target<'a>(shift:[&'a Value;3],anchor:[&Value;3])->Result<[&'a Value;3]>{
    if anchor.into_iter().all(literal_zero){return Ok(shift);}
    let mut target=[&Value::Null;3];
    for (i,value) in shift.into_iter().enumerate(){
        let args=super::collision::transform_args(value,"sub",2).ok_or("E_BINDING: nonzero signed material contact point needs actual body origin minus its rotated offset")?;
        target[i]=&args[0];
    }
    Ok(target)
}
fn verify_anchor_recenter(body:[[&Value;3];3],shift:[&Value;3],anchor:[&Value;3],b:&mut Budget,c:&AtomicBool)->Result<[f64;3]>{
    let mut original=[0.;3];
    for (i,value) in anchor.into_iter().enumerate(){
        original[i]=if value["op"]=="constant"{super::real(&value["value"])?}else{super::real(value)?};
    }
    if original==[0.;3]{return Ok(original);}
    for i in 0..3{
        let parent=super::collision::transform_args(shift[i],"sub",2).ok_or("E_BINDING: actual body-origin recenter equation")?;
        let terms=super::collision::transform_args(&parent[1],"add",3).ok_or("E_BINDING: actual rotated material anchor sum")?;
        for k in 0..3{
            let pair=super::collision::transform_args(&terms[k],"mul",2).ok_or("E_BINDING: actual rotated material anchor factor")?;
            let extent=super::held(&terms[k],b,c)?.checked_add(super::held(body[i][k],b,c)?)
                .and_then(|v|v.checked_add(32)).ok_or("E_LIMIT: actual original material anchor binding")?;
            b.charge(extent,c)?;
            if &pair[0]!=body[i][k]||&pair[1]!=anchor[k]{
                return Err("E_BINDING: actual body compensation must apply the same rotation to exactly its original signed contact vertex".into());
            }
        }
    }
    Ok(original)
}
impl<'a> Carrier<'a>{
    pub fn read(points:[[&'a Value;3];6],chart:Chart,point_side:usize,focal:usize,program:&Value,
        b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let rotation=chart.rotation_axis.ok_or("E_BINDING: actual rotating support chart axis")?;
        let face=3*(1-point_side);
        let (matrix,shift,first)=parts(points[face],b,c)?;
        let angle=super::collision::exact_contact_rotation_angle(matrix,rotation,b,c)?
            .ok_or("E_BINDING: actual original support needs its proper source rotation")?;
        valid_angle(angle,program,b,c)?;
        let mut locals=[first;6];
        for k in 1..3{
            let (other,delta,local)=parts(points[face+k],b,c)?;
            if !equal_frame(matrix,shift,other,delta,b,c)?{
                return Err("E_BINDING: all actual support vertices must share the verified proper rotating pose".into());
            }
            locals[face+k]=local;
        }
        let point=3*point_side;
        let body=if let Some(body_axis)=chart.body_rotation_axis{
            // T_body is the actual moving focal point P expressed in the
            // actual support pose. Its original transform is not inferred
            // from a sampled point, and its actual material coordinate is
            // free to move over the whole original support triangle.
            let (body_matrix,body_shift,offset)=parts(points[point+focal],b,c)?;
            let anchor=verify_anchor_recenter(body_matrix,body_shift,offset,b,c)?;
            let target=focal_world_target(body_shift,offset)?;
            let (pivot_matrix,pivot_shift,local_pivot)=parts(target,b,c)?;
            if !equal_frame(matrix,shift,pivot_matrix,pivot_shift,b,c)?{
                return Err("E_BINDING: actual body pivot must be bound to the support's original proper coordinate transform".into());
            }
            let body_angle=super::collision::exact_contact_rotation_angle(body_matrix,body_axis,b,c)?
                .ok_or("E_BINDING: actual body needs its own proper world rotation")?;
            valid_angle(body_angle,program,b,c)?;
            let mut offsets=[offset;3];
            for k in 0..3{
                let (other,delta,actual)=parts(points[point+k],b,c)?;
                if !equal_frame(body_matrix,body_shift,other,delta,b,c)?{
                    return Err("E_BINDING: all actual body corners must share its own proper pose about the same moving pivot".into());
                }
                offsets[k]=actual;
                // Only the focal row is consumed as local geometry in
                // contact. Non-focal opening bounds come from the real
                // independently rotating original world offsets below.
                locals[point+k]=local_pivot;
            }
            Some(IndependentBody{angle:body_angle,matrix:body_matrix,offsets,focal,anchor})
        }else{
            for k in 0..3{
                let (other,delta,local)=parts(points[point+k],b,c)?;
                if !equal_frame(matrix,shift,other,delta,b,c)?{
                    return Err("E_BINDING: all actual co-rotating body vertices must share the support's signed proper carrier".into());
                }
                locals[point+k]=local;
            }
            None
        };
        Ok(Self{locals,matrix,angle,body})
    }
    pub fn tangent_binding(&self,basis:[&[Value];2],chart:Chart,b:&mut Budget,c:&AtomicBool)->Result<()>{
        for r in 0..2{
            let axis=(chart.axis+1+r)%3;
            for k in 0..3{
                let supplied=&basis[r][k];
                let expected=self.matrix[k][axis];
                let work=super::held(supplied,b,c)?.checked_add(super::held(expected,b,c)?).ok_or("E_LIMIT: rotating face tangent binding")?;
                b.charge(work,c)?;
                let actual=if r==1&&chart.sign<0.{
                    super::collision::transform_args(supplied,"neg",1).map(|row|&row[0])
                }else{Some(supplied)};
                if actual!=Some(expected){return Err("E_BINDING: signed tangent must rotate with the actual original material face".into());}
            }
        }
        Ok(())
    }
    pub fn observe(&self,chart:Chart,state:&State<'_>,b:&mut Budget,c:&AtomicBool,program:&Value)->Result<Option<MotionBounds>>{
        let changes=|rate:Range|rate.defined&&(rate.low>0.||rate.high<0.);
        let (_,rate)=interval::evaluate_with_rate(self.angle,state,&|_|Ok(Range::exact(0.)),program,b,c)?;
        if !changes(rate){return Ok(None);}
        let mut normal=[Range::exact(0.);3];
        for (i,row) in self.matrix.iter().enumerate(){
            normal[i]=interval::evaluate(row[chart.axis],state,program,b,c)?.mul(Range::exact(chart.sign));
            if !normal[i].defined{return Ok(None);}
        }
        let independent=if let Some(body)=self.body{
            let (_,body_rate)=interval::evaluate_with_rate(body.angle,state,&|_|Ok(Range::exact(0.)),program,b,c)?;
            if !changes(body_rate)||chart.body_rotation_axis==chart.rotation_axis&&!changes(body_rate.sub(rate)){
                return Ok(None);
            }
            let mut angles=[[Range::exact(0.);3];3];
            for (i,row) in body.matrix.iter().enumerate(){for (j,term) in row.iter().enumerate(){
                angles[i][j]=interval::evaluate(term,state,program,b,c)?;
            }}
            // n_support_world · R_body_world · (original_corner − pivot).
            // This is a true separating half-space test for the complete
            // independent body triangle. Shared support-frame arithmetic
            // must not supply these two non-focal margins.
            let direction=std::array::from_fn::<_,3,_>(|j|(0..3).fold(Range::exact(0.),|sum,i|sum.add(normal[i].mul(angles[i][j]))));
            let mut margins=[Range::exact(0.);2];
            for k in 0..2{
                let offset=body.offsets[(body.focal+1+k)%3];
                for (i,term) in offset.into_iter().enumerate(){
                    b.charge(8,c)?;
                    let x=interval::evaluate(term,state,program,b,c)?;
                    let anchor=Range::exact(body.anchor[i]);
                    let relative=if x.defined&&x.low==anchor.low&&x.high==anchor.high{Range::exact(0.)}
                        else{x.sub(anchor)};
                    margins[k]=margins[k].add(direction[i].mul(relative));
                }
                if !margins[k].defined||margins[k].low<=0.{return Ok(None);}
            }
            Some((margins,body_rate,body.anchor))
        }else{None};
        Ok(Some((normal,rate,independent)))
    }
}
