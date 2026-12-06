//! Maximum-dissipation disk projection in an actual declared tangent basis.
//! The file supplies both tangent equations, the coefficient, compliance and
//! units/scales; this kernel owns no contact point, normal or material law.
use super::{bytes,expression,metric,real,size,Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

pub(super) struct Update{pub gradients:[Vec<(usize,f64)>;2],pub directions:[Vec<(usize,f64)>;2],pub delta:[f64;2],pub multipliers:[f64;2]}
#[derive(Clone,Copy)]pub(super) struct Residual{pub stationarity:f64,pub complementarity:f64,pub cone_violation:f64,pub maximum:f64,pub radius:f64,pub multiplier:[f64;2],pub basis_residual:f64}
impl Update{pub fn bytes(&self)->Result<u64>{let mut amount=0u64;for vector in self.gradients.iter().chain(&self.directions){amount=amount.checked_add(bytes(vector.capacity(),std::mem::size_of::<(usize,f64)>())?).ok_or("E_LIMIT: actual friction update retention")?;}Ok(amount)}}
fn sparse_dot(a:&[(usize,f64)],z:&[(usize,f64)],b:&mut Budget,c:&AtomicBool)->Result<f64>{let(mut first,mut second)=(0,0);let mut sum=0.;
    while first<a.len()&&second<z.len(){b.charge(1,c)?;if a[first].0<z[second].0{first+=1;}else if z[second].0<a[first].0{second+=1;}else{sum+=a[first].1*z[second].1;first+=1;second+=1;if !sum.is_finite(){return Err("E_NUMERIC: actual tangent-metric pairing".into());}}}Ok(sum)}
fn norm(value:[f64;2])->f64{libm::hypot(value[0],value[1])}
fn same(a:&Value,z:&Value,b:&mut Budget,c:&AtomicBool)->Result<bool>{let extent=super::held(a,b,c)?.checked_add(super::held(z,b,c)?).ok_or("E_LIMIT: actual friction equation binding")?;b.charge(extent/16+1,c)?;Ok(a==z)}
fn dot_binding(value:&Value,basis:&[Value],displacement:&[Value],b:&mut Budget,c:&AtomicBool)->Result<bool>{
    if value["op"]!="add"{return Ok(false);}let Some(args)=value["args"].as_array().filter(|v|v.len()==3)else{return Ok(false);};
    for axis in 0..3{b.charge(1,c)?;if args[axis]["op"]!="mul"{return Ok(false);}let Some(pair)=args[axis]["args"].as_array().filter(|v|v.len()==2)else{return Ok(false);};
        if !same(&pair[0],&basis[axis],b,c)?||!same(&pair[1],&displacement[axis],b,c)?{return Ok(false);}}
    Ok(true)
}
fn basis(source:&Value,normal:&Value,state:expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    // The full displacement and basis are actual source terms, not a string
    // claiming orthogonality. Binding the equations to them prevents a normal
    // or tangent expression from being silently substituted in the solve.
    let vectors=source["basisVectors"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual two material tangent vectors")?;
    let normal_vector=source["normalVector"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual material contact normal")?;
    let displacement=source["relativeDisplacement"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual anchored relative contact displacement")?;
    if source.get("frame").is_none_or(|v|v.as_str().is_none_or(str::is_empty)&&v.as_object().is_none_or(serde_json::Map::is_empty)){
        return Err("E_UNITS: actual contact material frame declaration".into());}
    let tolerance=real(&program["frictionSolve"]["basisTolerance"])?;if tolerance<0.||tolerance>=1.{return Err("E_TYPE: actual tangent-frame verification tolerance".into());}
    let equations=source["expressions"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual tangent displacement equations")?;
    let mut actual=[[0.;3];3];
    for row in 0..3{let vector=if row==2{normal_vector.as_slice()}else{vectors[row].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual tangent-vector extent")?.as_slice()};
        if row<2&&!dot_binding(&equations[row],vector,displacement,b,c)?{return Err("E_BINDING: tangent equation is not its declared material displacement projection".into());}
        for axis in 0..3{actual[row][axis]=expression::scalar(&vector[axis],state,program,b,c)?;}}
    let normal_equation=&normal["expression"];let terms=normal_equation["args"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: actual normal gap must retain its displacement projection and offset")?;
    if normal_equation["op"]!="add"||!dot_binding(&terms[0],normal_vector,displacement,b,c)?||!same(&terms[1],&source["normalOffset"],b,c)?{
        return Err("E_BINDING: actual normal equation and friction contact displacement disagree".into());}
    let mut maximum=0f64;for row in 0..3{for column in 0..3{b.charge(8,c)?;let value=super::dot(&actual[row],&actual[column])?;maximum=maximum.max((value-if row==column{1.}else{0.}).abs());}}
    let cross=[actual[0][1]*actual[1][2]-actual[0][2]*actual[1][1],actual[0][2]*actual[1][0]-actual[0][0]*actual[1][2],actual[0][0]*actual[1][1]-actual[0][1]*actual[1][0]];
    b.charge(24,c)?;maximum=maximum.max((super::dot(&cross,&actual[2])?-1.).abs());
    if !maximum.is_finite()||maximum>tolerance{return Err("E_UNACCEPTED: actual contact basis is outside its declared orthonormal proper-frame tolerance".into());}Ok(maximum)
}
fn solve(matrix:[f64;3],right:[f64;2],shift:f64,pivot:f64)->Result<Option<[f64;2]>>{
    let a=matrix[0]+shift;let d=matrix[2]+shift;let scale=a.abs().max(d.abs()).max(matrix[1].abs());if !scale.is_finite(){return Err("E_NUMERIC: actual friction shifted metric overflow".into());}if scale==0.{return Ok(None);}
    let aa=a/scale;let zz=matrix[1]/scale;let dd=d/scale;let determinant=aa*dd-zz*zz;
    if determinant<=pivot||!determinant.is_finite(){return Ok(None);}let right=[right[0]/scale,right[1]/scale];
    let result=[(dd*right[0]-zz*right[1])/determinant,(aa*right[1]-zz*right[0])/determinant];
    if result.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual bounded friction solution".into());}Ok(Some(result))
}
fn data<'a>(source:&'a Value,normal:&Value,dt:f64)->Result<(&'a[Value],f64,f64,f64,f64)>{
    if normal["kind"]!="nonnegative"{return Err("E_TYPE: friction requires its actual unilateral normal equation".into());}
    if source["basis"]!="orthonormal-material-displacement"||source["unit"].as_str().filter(|v|!v.is_empty()).is_none()||source["unit"]!=normal["unit"]{
        return Err("E_UNITS: actual tangent displacement basis must share its declared normal length unit".into());}
    let expressions=source["expressions"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual two-component tangent displacement law")?;
    let coefficient=real(&source["coefficient"])?;let compliance=real(&source["compliance"])?;let scale=real(&source["residualScale"])?;let multiplier_scale=real(&source["multiplierScale"])?;
    let alpha=compliance/(dt*dt);if coefficient<0.||compliance<0.||scale<=0.||multiplier_scale<=0.||!alpha.is_finite(){return Err("E_TYPE: actual friction coefficient/compliance/residual units".into());}
    Ok((expressions,coefficient,alpha,scale,multiplier_scale))
}
pub(super) fn project(source:&Value,normal:&Value,normal_multiplier:f64,old:[f64;2],state:expression::State<'_>,mass:&metric::Metric,dt:f64,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Update>{
    let(expressions,coefficient,alpha,_,_)=data(source,normal,dt)?;basis(source,normal,state,program,b,c)?;let radius=coefficient*normal_multiplier;
    if radius<0.||!radius.is_finite()||old.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual Coulomb cone radius or retained multiplier".into());}
    let (a,g0)=expression::position_gradient(&expressions[0],state,1./dt,program,b,c)?;let(z,g1)=expression::position_gradient(&expressions[1],state,1./dt,program,b,c)?;
    let(w0,d0)=mass.direction(&g0,b,c)?;let(w1,d1)=mass.direction(&g1,b,c)?;let cross0=sparse_dot(&g0,&d1,b,c)?;let cross1=sparse_dot(&g1,&d0,b,c)?;
    // Both pairings are retained in a symmetric numerical metric; final KKT
    // residuals are re-evaluated from the actual corrected state below.
    let cross=cross0*0.5+cross1*0.5;let matrix=[w0+alpha,cross,w1+alpha];
    if matrix.iter().any(|v|!v.is_finite())||w0<0.||w1<0.{return Err("E_NUMERIC: actual tangent metric is outside its finite positive domain".into());}
    let right=[w0*old[0]+cross*old[1]-a,cross*old[0]+w1*old[1]-z];if right.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual tangent right-hand side".into());}
    let policy=&program["frictionSolve"];let pivot=real(&policy["pivotTolerance"])?;let iterations=size(&policy["maximumIterations"])?;let tolerance=real(&policy["multiplierTolerance"])?;
    if pivot<=0.||pivot>=1.||iterations==0||tolerance<=0.{return Err("E_TYPE: actual friction solve admission and numerical policy".into());}
    let mut next=[0.;2];
    if radius>0.&&norm(right)>0.{
        if let Some(unconstrained)=solve(matrix,right,0.,pivot)?{if norm(unconstrained)<=radius{next=unconstrained;}}
        if next==[0.;2]{
            let mut high=norm(right)/radius;if !high.is_finite()||high<=0.{return Err("E_NUMERIC: representable actual friction cone shift".into());}let mut upper=None;
            for _ in 0..iterations{b.charge(32,c)?;if let Some(value)=solve(matrix,right,high,pivot)?{if norm(value)<=radius{upper=Some(value);break;}}high*=2.;if !high.is_finite(){break;}}
            next=upper.ok_or("E_NUMERIC: actual friction disk bracket could not be established within its policy")?;let mut low=0.;
            for _ in 0..iterations{b.charge(32,c)?;let middle=low+(high-low)*0.5;if middle<=low||middle>=high{break;}
                match solve(matrix,right,middle,pivot)?{Some(value) if norm(value)<=radius=>{high=middle;next=value;},_=>low=middle,}
                if (radius-norm(next)).abs()<=tolerance*radius{break;}
            }
        }
    }
    let delta=[next[0]-old[0],next[1]-old[1]];if delta.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual friction increment".into());}
    Ok(Update{gradients:[g0,g1],directions:[d0,d1],delta,multipliers:next})
}
pub(super) fn residual(source:&Value,normal:&Value,normal_multiplier:f64,multiplier:[f64;2],state:expression::State<'_>,dt:f64,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Residual>{
    let(expressions,coefficient,alpha,scale,multiplier_scale)=data(source,normal,dt)?;let basis_residual=basis(source,normal,state,program,b,c)?;let radius=coefficient*normal_multiplier;let magnitude=norm(multiplier);
    if !radius.is_finite()||!magnitude.is_finite()||radius<0.{return Err("E_NUMERIC: actual friction verification extent".into());}
    let actual=[expression::scalar(&expressions[0],state,program,b,c)?+alpha*multiplier[0],expression::scalar(&expressions[1],state,program,b,c)?+alpha*multiplier[1]];
    b.charge(32,c)?;let cone_violation=(magnitude-radius).max(0.)/multiplier_scale;
    let(stationarity,complementarity)=if radius==0.{(0.,0.)}else{
        let eta=if magnitude>0.{(-(actual[0]*(multiplier[0]/magnitude)+actual[1]*(multiplier[1]/magnitude))/magnitude).max(0.)}else{0.};
        (norm([actual[0]+eta*multiplier[0],actual[1]+eta*multiplier[1]])/scale,eta*(radius-magnitude).abs()/scale)
    };
    let maximum=stationarity.max(complementarity).max(cone_violation);if [maximum,stationarity,complementarity,cone_violation].iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual friction KKT residual".into());}
    Ok(Residual{stationarity,complementarity,cone_violation,maximum,radius,multiplier,basis_residual})
}

fn term(op:&str,args:Vec<Value>,b:&mut Budget,c:&AtomicBool)->Result<Value>{b.charge(args.len()as u64+1,c)?;b.reserve(768)?;
    let mut value=serde_json::Map::new();value.insert("op".into(),Value::String(op.into()));value.insert("args".into(),Value::Array(args));Ok(Value::Object(value))}
fn scalar(value:f64,b:&mut Budget)->Result<Value>{b.reserve(512)?;Ok(json!({"op":"constant","value":value}))}
fn dot_term(first:&[Value],second:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.reserve(bytes(3,std::mem::size_of::<Value>())?)?;let mut terms=Vec::new();terms.try_reserve_exact(3)?;
    for axis in 0..3{let a=super::copy(&first[axis],b,c)?;let z=super::copy(&second[axis],b,c)?;terms.push(term("mul",vec![a,z],b,c)?);}term("add",terms,b,c)
}
pub(super) fn verify_frame_path(program:&Value,inputs:&Value,previous:&[f64],previous_velocity:&[f64],current:&[f64],current_velocity:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<Value>>{
    let source=inputs["constraints"].as_array().ok_or("E_TYPE: actual friction frame source constraints")?;let count=source.iter().filter(|row|super::optional(row,"friction").is_some()).count();
    b.charge(source.len()as u64,c)?;if count==0{return Ok(None);}let tolerance=real(&program["frictionSolve"]["basisTolerance"])?;
    if tolerance<0.||tolerance>=1.{return Err("E_TYPE: actual continuous material-frame tolerance".into());}
    let baseline=b.live_bytes;
    let result=(||->Result<Value>{
        b.reserve(bytes(count,16*std::mem::size_of::<Value>())?.checked_add(32768).ok_or("E_LIMIT: actual friction frame certificate admission")?)?;
        let mut predicates=Vec::new();predicates.try_reserve_exact(count.checked_mul(7).ok_or("E_LIMIT: material frame predicates")?)?;
        let mut originals=Vec::new();originals.try_reserve_exact(count)?;
        for(index,normal)in source.iter().enumerate(){let Some(law)=super::optional(normal,"friction")else{continue;};b.charge(1,c)?;
            let vectors=law["basisVectors"].as_array().filter(|v|v.len()==2).ok_or("E_TYPE: actual continuous tangent basis")?;
            let first=vectors[0].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual first tangent extent")?;
            let second=vectors[1].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual second tangent extent")?;
            let normal_vector=law["normalVector"].as_array().filter(|v|v.len()==3).ok_or("E_TYPE: actual continuous normal extent")?;let basis=[first.as_slice(),second.as_slice(),normal_vector.as_slice()];
            let id=normal["id"].as_str().ok_or("E_TYPE: source contact identity")?;
            let mut add=|expression:Value,invariant:String,b:&mut Budget|->Result<()>{b.reserve(4096u64.checked_add(id.len()as u64*4).ok_or("E_LIMIT: actual contact invariant identity")?)?;
                let mut predicate=json!({"id":format!("contact-frame:{index}:{invariant}"),"kind":"equal","compliance":0.,"residualScale":1.,"continuousTolerance":tolerance,
                    "sourceConstraint":{"index":index,"id":id},"invariant":invariant});
                predicate.as_object_mut().ok_or("E_INVARIANT: actual frame predicate record")?.insert("expression".into(),expression);predicates.push(predicate);Ok(())};
            for row in 0..3{for column in row..3{let value=dot_term(basis[row],basis[column],b,c)?;let target=scalar(if row==column{1.}else{0.},b)?;
                add(term("sub",vec![value,target],b,c)?,format!("gram-{row}-{column}"),b)?;}}
            b.reserve(bytes(3,std::mem::size_of::<Value>())?)?;let mut cross=Vec::new();cross.try_reserve_exact(3)?;
            for axis in 0..3{let j=(axis+1)%3;let k=(axis+2)%3;
                let a=super::copy(&first[j],b,c)?;let z=super::copy(&second[k],b,c)?;let positive=term("mul",vec![a,z],b,c)?;
                let a=super::copy(&first[k],b,c)?;let z=super::copy(&second[j],b,c)?;let negative=term("mul",vec![a,z],b,c)?;
                cross.push(term("sub",vec![positive,negative],b,c)?);}
            let orientation=dot_term(&cross,normal_vector,b,c)?;let one=scalar(1.,b)?;add(term("sub",vec![orientation,one],b,c)?,"proper-orientation".into(),b)?;drop(add);
            let actual=super::copy(law,b,c)?;b.reserve(2048+id.len()as u64*2)?;let mut original=json!({"index":index,"id":id});
            original.as_object_mut().ok_or("E_INVARIANT: actual contact source record")?.insert("friction".into(),actual);originals.push(original);
        }
        let mut subprogram=serde_json::Map::new();for key in["continuous","maximumExpressionDepth","maximumExpressionNodes"]{subprogram.insert(key.into(),super::copy(&program[key],b,c)?);}
        let mut subinput=serde_json::Map::new();for key in["trajectory","time","dt","coordinateUnits","clock"]{if let Some(value)=inputs.get(key){subinput.insert(key.into(),super::copy(value,b,c)?);}}
        subinput.insert("constraints".into(),Value::Array(predicates));
        let proof=super::continuous::verify_basis(&Value::Object(subprogram),&Value::Object(subinput),previous,previous_velocity,current,current_velocity,b,c)?;
        let state=proof["state"].as_str().ok_or("E_INVARIANT: actual frame proof state")?.to_owned();b.reserve(4096)?;
        let mut result=json!({"schema":"asterion.mechanical-friction-frame-verification/1","state":state,
            "scope":"actual-material-frame-orthonormality-over-the-retained-coordinate-path","continuousFrictionForceBalance":"not-established-by-frame-proof"});
        let output=result.as_object_mut().ok_or("E_INVARIANT: actual material-frame certificate")?;output.insert("sourceContacts".into(),Value::Array(originals));output.insert("proof".into(),proof);Ok(result)
    })();
    b.live_bytes=baseline;if let Ok(value)=&result{let retained=super::held(value,b,c)?;b.reserve(retained)?;}result.map(Some)
}
