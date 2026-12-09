//! Moving finite support in the *actual shared proper reference* of both
//! original operands. No numerical inverse of a sampled pose is used.
use super::{Budget,Result,Value,interval::{self,Range,State},cartesian_face_slide::Chart};
use std::sync::atomic::AtomicBool;
#[derive(Clone,Copy)]
pub(super) struct Carrier<'a>{
    pub locals:[[&'a Value;3];6],
    pub matrix:[[&'a Value;3];3],
    pub angle:&'a Value,
}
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
impl<'a> Carrier<'a>{
    pub fn read(points:[[&'a Value;3];6],chart:Chart,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let rotation=chart.rotation_axis.ok_or("E_BINDING: actual co-rotating chart axis")?;
        let (matrix,shift,first)=parts(points[0],b,c)?;
        let angle=super::collision::exact_contact_rotation_angle(matrix,rotation,b,c)?
            .ok_or("E_BINDING: one original proper co-rotation must drive the complete finite source pair")?;
        let mut count=0;
        if !prescribed(angle,0,[super::size(&program["maximumExpressionDepth"])?,super::size(&program["maximumExpressionNodes"])?],&mut count,b,c)?{
            return Err("E_SCOPE: independently prescribed carrier rotation, not a fictitious configuration-dependent gauge".into());
        }
        let mut locals=[first;6];
        for (i,point) in points.into_iter().enumerate().skip(1){
            let (other,delta,local)=parts(point,b,c)?;
            for (a,z) in matrix.iter().flatten().chain(shift.iter()).zip(other.iter().flatten().chain(delta.iter())){
                let work=super::held(a,b,c)?.checked_add(super::held(z,b,c)?).ok_or("E_LIMIT: actual shared carrier binding")?;
                b.charge(work,c)?;
                if a!=z{return Err("E_BINDING: all six original world vertices must share the same signed proper carrier".into());}
            }
            locals[i]=local;
        }
        Ok(Self{locals,matrix,angle})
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
    pub fn observe(&self,chart:Chart,state:&State<'_>,b:&mut Budget,c:&AtomicBool,program:&Value)->Result<Option<([Range;3],Range)>>{
        let (_,rate)=interval::evaluate_with_rate(self.angle,state,&|_|Ok(Range::exact(0.)),program,b,c)?;
        if !rate.defined||rate.low<=0.&&rate.high>=0.{return Ok(None);}
        let mut normal=[Range::exact(0.);3];
        for (i,row) in self.matrix.iter().enumerate(){
            normal[i]=interval::evaluate(row[chart.axis],state,program,b,c)?.mul(Range::exact(chart.sign));
            if !normal[i].defined{return Ok(None);}
        }
        Ok(Some((normal,rate)))
    }
}
