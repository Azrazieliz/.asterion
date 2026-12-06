//! Generic constrained mechanics over expressions owned by the invoking file.
//! This kernel contains no skeleton, clothing, character, motion repertoire or
//! learned controller. Coordinates, physical units, mass, forces, equations,
//! unilateral conditions and continuation state all come from actual inputs
//! under an immutable file-owned integration profile.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

fn real(value:&Value)->Result<f64>{value.as_f64().filter(|x|x.is_finite()).ok_or_else(||"E_TYPE: finite actual mechanical scalar".into())}
fn size(value:&Value)->Result<usize>{Ok(usize::try_from(value.as_u64().ok_or("E_TYPE: actual mechanical extent")?)?)}
fn bytes(count:usize,width:usize)->Result<u64>{Ok(u64::try_from(count.checked_mul(width).ok_or("E_LIMIT: mechanical allocation extent")?)?)}
fn vector(value:&Value,length:usize,budget:&mut Budget)->Result<Vec<f64>>{
    let rows=value.as_array().filter(|rows|rows.len()==length).ok_or("E_TYPE: actual mechanical vector extent")?;
    budget.reserve(bytes(length,8)?)?;rows.iter().map(real).collect()
}
fn dot(left:&[f64],right:&[f64])->Result<f64>{
    if left.len()!=right.len(){return Err("E_TYPE: mechanical vector pairing".into());}
    let value=left.iter().zip(right).map(|(a,b)|a*b).sum::<f64>();
    if !value.is_finite(){return Err("E_NUMERIC: mechanical dot overflow".into());}Ok(value)
}

struct TapeNode{value:f64,parents:Vec<(usize,f64)>,coordinate:Option<usize>}
struct Tape<'a>{nodes:Vec<TapeNode>,coordinates:&'a[f64],maximum_nodes:usize,maximum_depth:usize,
    memory:u64,budget:&'a mut Budget,cancel:&'a AtomicBool}
impl Tape<'_>{
    fn node(&mut self,value:f64,parents:Vec<(usize,f64)>,coordinate:Option<usize>)->Result<usize>{
        if !value.is_finite()||parents.iter().any(|(_,gradient)|!gradient.is_finite()){
            return Err("E_NUMERIC: owned constraint expression left its finite domain".into());
        }
        if self.nodes.len()>=self.maximum_nodes{return Err("E_BUDGET: owned mechanical expression node admission".into());}
        let memory=bytes(1,std::mem::size_of::<TapeNode>())?.checked_add(bytes(parents.len(),std::mem::size_of::<(usize,f64)>())?).ok_or("E_LIMIT: derivative tape admission")?;
        self.budget.reserve(memory)?;self.memory=self.memory.checked_add(memory).ok_or("E_LIMIT: derivative tape extent")?;
        self.budget.charge(1+parents.len()as u64,self.cancel)?;
        let index=self.nodes.len();self.nodes.push(TapeNode{value,parents,coordinate});Ok(index)
    }
    fn evaluate(&mut self,expression:&Value,depth:usize)->Result<usize>{
        if depth>self.maximum_depth{return Err("E_BUDGET: mechanical expression depth".into());}
        let operation=expression["op"].as_str().ok_or("E_TYPE: owned scalar expression opcode")?;
        if operation=="constant"{return self.node(real(&expression["value"])?,vec![],None);}
        if operation=="coordinate"{
            let index=size(&expression["index"])?;let value=*self.coordinates.get(index).ok_or("E_TYPE: constraint references an absent coordinate")?;
            return self.node(value,vec![],Some(index));
        }
        let arguments=expression["args"].as_array().ok_or("E_TYPE: actual scalar expression operands")?;
        let mut ids=Vec::with_capacity(arguments.len());for argument in arguments{ids.push(self.evaluate(argument,depth+1)?);}
        let values=ids.iter().map(|id|self.nodes[*id].value).collect::<Vec<_>>();
        let unary=|values:&[f64]|->Result<f64>{if values.len()!=1{Err("E_TYPE: unary mechanical expression".into())}else{Ok(values[0])}};
        let binary=|values:&[f64]|->Result<(f64,f64)>{if values.len()!=2{Err("E_TYPE: binary mechanical expression".into())}else{Ok((values[0],values[1]))}};
        let(value,derivatives)=match operation{
            "add"=>{if values.is_empty(){return Err("E_TYPE: empty mechanical sum".into());}(values.iter().sum(),vec![1.;values.len()])},
            "sub"=>{let(a,b)=binary(&values)?;(a-b,vec![1.,-1.])},
            "mul"=>{if values.is_empty(){return Err("E_TYPE: empty mechanical product".into());}
                let mut gradients=Vec::with_capacity(values.len());
                for excluded in 0..values.len(){gradients.push(values.iter().enumerate().filter(|(index,_)|*index!=excluded).map(|(_,value)|*value).product());}
                (values.iter().product(),gradients)},
            "div"=>{let(a,b)=binary(&values)?;if b==0.{return Err("E_NUMERIC: mechanical division by zero".into());}(a/b,vec![1./b,-a/(b*b)])},
            "neg"=>(-unary(&values)?,vec![-1.]),
            "sqrt"=>{let value=unary(&values)?;if value<=0.{return Err("E_NUMERIC: singular mechanical square root derivative".into());}let root=libm::sqrt(value);(root,vec![0.5/root])},
            "sin"=>{let value=unary(&values)?;(libm::sin(value),vec![libm::cos(value)])},
            "cos"=>{let value=unary(&values)?;(libm::cos(value),vec![-libm::sin(value)])},
            "exp"=>{let value=libm::exp(unary(&values)?);(value,vec![value])},
            "log"=>{let value=unary(&values)?;if value<=0.{return Err("E_NUMERIC: mechanical logarithm domain".into());}(libm::log(value),vec![1./value])},
            "atan2"=>{let(y,x)=binary(&values)?;let norm=x*x+y*y;if norm==0.{return Err("E_NUMERIC: undefined mechanical angle".into());}(libm::atan2(y,x),vec![x/norm,-y/norm])},
            "min"|"max"=>{let(a,b)=binary(&values)?;
                if a==b&&expression["tieDerivative"]!="left"{return Err("E_NUMERIC: nondifferentiable owned constraint needs an explicit subgradient policy".into());}
                let left=if operation=="min"{a<=b}else{a>=b};(if left{a}else{b},if left{vec![1.,0.]}else{vec![0.,1.]})},
            _=>return Err("E_UNSUPPORTED: actual mechanical scalar expression".into()),
        };
        self.node(value,ids.into_iter().zip(derivatives).collect(),None)
    }
    fn gradient(mut self,expression:&Value)->Result<(f64,Vec<f64>)>{
        let root=self.evaluate(expression,0)?;let value=self.nodes[root].value;
        let memory=bytes(self.nodes.len().checked_add(self.coordinates.len()).ok_or("E_LIMIT: reverse derivative work")?,8)?;
        self.budget.reserve(memory)?;
        let mut adjoint=vec![0.;self.nodes.len()];let mut gradient=vec![0.;self.coordinates.len()];adjoint[root]=1.;
        for index in(0..self.nodes.len()).rev(){self.budget.charge(1+self.nodes[index].parents.len()as u64,self.cancel)?;
            let derivative=adjoint[index];
            if let Some(coordinate)=self.nodes[index].coordinate{gradient[coordinate]+=derivative;}
            for(parent,weight)in &self.nodes[index].parents{adjoint[*parent]+=derivative*weight;}
        }
        if gradient.iter().any(|value|!value.is_finite()){return Err("E_NUMERIC: actual constraint gradient overflow".into());}
        self.budget.release(self.memory+bytes(adjoint.len(),8)?);
        Ok((value,gradient))
    }
}

fn constraint_gradient(expression:&Value,coordinates:&[f64],program:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<(f64,Vec<f64>)>{
    Tape{nodes:Vec::new(),coordinates,maximum_nodes:size(&program["maximumExpressionNodes"] )?,maximum_depth:size(&program["maximumExpressionDepth"] )?,
        memory:0,budget,cancel}.gradient(expression)
}

enum InverseMass{Diagonal(Vec<f64>),Dense{values:Vec<f64>,length:usize}}
impl InverseMass{
    fn parse(value:&Value,n:usize,budget:&mut Budget,cancel:&AtomicBool)->Result<Self>{
        if let Some(diagonal)=value.get("diagonal"){
            let values=vector(diagonal,n,budget)?;if values.iter().any(|value|*value<0.){return Err("E_TYPE: inverse mass must be nonnegative".into());}return Ok(Self::Diagonal(values));
        }
        let rows=value["matrix"].as_array().filter(|rows|rows.len()==n).ok_or("E_TYPE: actual inverse-mass matrix")?;
        let count=n.checked_mul(n).ok_or("E_LIMIT: inverse-mass extent")?;budget.reserve(bytes(count,16)?)?;
        let mut values=Vec::with_capacity(count);
        for row in rows{let row=row.as_array().filter(|row|row.len()==n).ok_or("E_TYPE: square inverse-mass matrix")?;for item in row{values.push(real(item)?);}}
        let mut factor=vec![0.;count];
        // A dense generalized-coordinate metric must be strictly positive
        // definite. Fixed coordinates use the explicit diagonal-zero form.
        for i in 0..n{budget.charge(n as u64,cancel)?;for j in 0..=i{
            if values[i*n+j]!=values[j*n+i]{return Err("E_TYPE: actual inverse mass must be exactly symmetric".into());}
            let mut item=values[i*n+j];for k in 0..j{item-=factor[i*n+k]*factor[j*n+k];}
            if i==j{if item<=0.{return Err("E_TYPE: dense inverse mass is not positive definite".into());}factor[i*n+j]=libm::sqrt(item);}
            else{factor[i*n+j]=item/factor[j*n+j];}
        }}budget.release(bytes(count,8)?);Ok(Self::Dense{values,length:n})
    }
    fn product(&self,vector:&[f64],budget:&mut Budget,cancel:&AtomicBool)->Result<Vec<f64>>{
        budget.reserve(bytes(vector.len(),8)?)?;
        match self{
            Self::Diagonal(values)=>{budget.charge(values.len()as u64,cancel)?;Ok(values.iter().zip(vector).map(|(a,b)|a*b).collect())},
            Self::Dense{values,length}=>{let mut result=Vec::with_capacity(*length);for row in values.chunks_exact(*length){budget.charge(*length as u64,cancel)?;result.push(dot(row,vector)?);}Ok(result)},
        }
    }
}

fn step(program:&Value,inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    let source=inputs["state"]["coordinates"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: actual mechanical coordinates")?;
    let n=source.len();let previous=vector(&inputs["state"]["coordinates"],n,budget)?;
    let velocity=vector(&inputs["state"]["velocity"],n,budget)?;let forces=vector(&inputs["forces"],n,budget)?;
    let units=inputs["coordinateUnits"].as_array().filter(|rows|rows.len()==n&&rows.iter().all(|row|row.as_str().is_some_and(|s|!s.is_empty()))).ok_or("E_TYPE: explicit native coordinate units")?;
    let dt=real(&inputs["dt"])?;let damping=real(&inputs["damping"])?;
    let tolerance=real(&program["residualTolerance"])?;let iterations=size(&program["maximumIterations"])?;
    if dt<=0.||damping<0.||tolerance<=0.||iterations==0{return Err("E_TYPE: actual mechanical integration policy".into());}
    let mass=InverseMass::parse(&inputs["inverseMass"],n,budget,cancel)?;
    let acceleration=mass.product(&forces,budget,cancel)?;
    budget.reserve(bytes(n,16)?)?;
    let predicted_velocity=velocity.iter().zip(&acceleration).map(|(v,a)|v*libm::exp(-damping*dt)+dt*a).collect::<Vec<_>>();
    let mut coordinates=previous.iter().zip(&predicted_velocity).map(|(x,v)|x+dt*v).collect::<Vec<_>>();
    if coordinates.iter().any(|x|!x.is_finite()){return Err("E_NUMERIC: unconstrained mechanical prediction overflow".into());}
    let constraints=inputs["constraints"].as_array().ok_or("E_TYPE: actual owned constraints")?;
    let mut identities=std::collections::BTreeSet::new();
    let mut multipliers=vec![0.;constraints.len()];budget.reserve(bytes(constraints.len(),16)?)?;
    if program["warmStart"]==true{
        multipliers=vector(&inputs["state"]["multipliers"],constraints.len(),budget)?;
    }
    for(index,constraint)in constraints.iter().enumerate(){
        let id=constraint["id"].as_str().filter(|id|!id.is_empty()).ok_or("E_TYPE: actual constraint identity")?;
        if !identities.insert(id){return Err("E_TYPE: actual mechanical constraint identity repeats".into());}
        if !matches!(constraint["kind"].as_str(),Some("equal"|"nonnegative"))||real(&constraint["compliance"])?<0.||real(&constraint["residualScale"])?<=0.{
            return Err("E_TYPE: actual constraint kind/compliance/residual units".into());
        }
        if constraint["kind"]=="nonnegative"&&multipliers[index]<0.{return Err("E_TYPE: unilateral contact multiplier".into());}
    }
    let mut trace=Vec::new();let mut residuals=Vec::new();let mut converged=false;
    for iteration in 0..iterations{
        budget.charge(1,cancel)?;
        for(index,constraint)in constraints.iter().enumerate(){
            let(value,gradient)=constraint_gradient(&constraint["expression"],&coordinates,program,budget,cancel)?;
            let direction=mass.product(&gradient,budget,cancel)?;
            let alpha=real(&constraint["compliance"])?/(dt*dt);let denominator=dot(&gradient,&direction)?+alpha;
            let unilateral=constraint["kind"]=="nonnegative";
            let desired=-value-alpha*multipliers[index];
            if denominator<=0.{
                if (if unilateral{value.min(0.)}else{value}).abs()>tolerance*real(&constraint["residualScale"])?{
                    return Err("E_INCONSISTENT: a fixed mechanical system cannot satisfy the actual constraint".into());
                }
            }else{
                let next=if unilateral{(multipliers[index]+desired/denominator).max(0.)}else{multipliers[index]+desired/denominator};
                let delta=next-multipliers[index];multipliers[index]=next;
                for(coordinate,direction)in coordinates.iter_mut().zip(&direction){*coordinate+=direction*delta;if !coordinate.is_finite(){return Err("E_NUMERIC: constrained mechanical update overflow".into());}}
            }
            budget.release(bytes(gradient.len()+direction.len(),8)?);
        }
        residuals.clear();let mut maximum=0f64;
        for(index,constraint)in constraints.iter().enumerate(){
            let(value,gradient)=constraint_gradient(&constraint["expression"],&coordinates,program,budget,cancel)?;budget.release(bytes(gradient.len(),8)?);
            let compliant=value+real(&constraint["compliance"])?/(dt*dt)*multipliers[index];
            let residual=if constraint["kind"]=="nonnegative"&&multipliers[index]==0.{compliant.min(0.).abs()}else{compliant.abs()};
            let scaled=residual/real(&constraint["residualScale"])?;maximum=maximum.max(scaled);
            residuals.push(json!({"id":constraint["id"],"value":value,"compliantResidual":compliant,"scaledResidual":scaled,
                "multiplier":multipliers[index],"geometricallySatisfied":if constraint["kind"]=="nonnegative"{value>=0.}else{value==0.}}));
        }
        trace.push(json!({"iteration":iteration,"maximumScaledResidual":maximum}));
        if maximum<=tolerance{converged=true;break;}
    }
    let velocity=coordinates.iter().zip(&previous).map(|(x,p)|(x-p)/dt).collect::<Vec<_>>();
    let impulses=velocity.iter().zip(&predicted_velocity).map(|(v,p)|v-p).collect::<Vec<_>>();
    Ok(json!({"state":{"coordinates":coordinates,"velocity":velocity,"multipliers":multipliers},"coordinateUnits":units,
        "converged":converged,"residuals":residuals,"trace":trace,"constraintVelocityChange":impulses,
        "integration":{"method":"compliant-position-projection","dt":dt,"forceOwnership":"actual-input",
            "expressionOwnership":"file-owned-native-construction","empiricalAcceptance":"pending"}}))
}

fn solve(matrix:&mut[f64],right:&mut[f64],n:usize,tolerance:f64,budget:&mut Budget,cancel:&AtomicBool)->Result<()>{
    for column in 0..n{
        budget.charge(n.checked_mul(n).ok_or("E_LIMIT: mechanical Newton elimination")? as u64,cancel)?;
        let pivot=(column..n).max_by(|a,b|matrix[*a*n+column].abs().total_cmp(&matrix[*b*n+column].abs())).ok_or("E_TYPE: Newton pivot")?;
        let scale=matrix[pivot*n..(pivot+1)*n].iter().map(|value|value.abs()).fold(0.,f64::max);
        if scale==0.||matrix[pivot*n+column].abs()<=tolerance*scale{return Err("E_NUMERIC: periodic mechanical Jacobian is singular or ill-conditioned".into());}
        if pivot!=column{for item in 0..n{matrix.swap(column*n+item,pivot*n+item);}right.swap(column,pivot);}
        for row in column+1..n{
            let multiplier=matrix[row*n+column]/matrix[column*n+column];
            for item in column+1..n{let value=matrix[row*n+item]-multiplier*matrix[column*n+item];if !value.is_finite(){return Err("E_NUMERIC: periodic Newton elimination overflow".into());}matrix[row*n+item]=value;}
            matrix[row*n+column]=0.;let value=right[row]-multiplier*right[column];right[row]=value;
        }
    }
    for row in(0..n).rev(){let mut value=right[row];for column in row+1..n{value-=matrix[row*n+column]*right[column];}right[row]=value/matrix[row*n+row];
        if !right[row].is_finite(){return Err("E_NUMERIC: periodic Newton solution overflow".into());}}
    Ok(())
}

/// A fixed native schedule is integrated repeatedly by the same constrained
/// equations. This is a true nonlinear shooting residual Phi_T(s)-s, not an
/// endpoint blend. All trial states and failed residuals remain distinguishable
/// from the converged candidate; no loop-quality claim is manufactured here.
fn periodic_cycle(program:&Value,inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    let rows=inputs["initial"]["coordinates"].as_array().filter(|rows|!rows.is_empty()).ok_or("E_TYPE: periodic native coordinates")?;
    let n=rows.len();let variables=n.checked_mul(2).ok_or("E_LIMIT: periodic phase space")?;
    let mut initial=vector(&inputs["initial"]["coordinates"],n,budget)?;
    initial.extend(vector(&inputs["initial"]["velocity"],n,budget)?);
    let steps=inputs["steps"].as_array().filter(|steps|!steps.is_empty()).ok_or("E_TYPE: actual complete cycle schedule")?;
    let settings=&program["shooting"];
    let tolerance=real(&settings["residualTolerance"])?;let difference=real(&settings["differenceStep"])?;
    let pivot=real(&settings["pivotTolerance"])?;let iterations=size(&settings["maximumIterations"])?;let searches=size(&settings["maximumLineSearch"])?;
    if tolerance<=0.||difference<=0.||pivot<=0.||pivot>=1.||iterations==0||searches==0{return Err("E_TYPE: explicit periodic solve policy".into());}
    let scale=vector(&inputs["stateScale"],variables,budget)?;
    if scale.iter().any(|value|*value<=0.){return Err("E_TYPE: explicit positive phase-space residual scale".into());}
    let fixed=inputs["fixed"].as_array().ok_or("E_TYPE: actual periodic gauge/boundary conditions")?;
    let mut fixed_values=Vec::new();let mut unique=std::collections::BTreeSet::new();
    for boundary in fixed{let index=size(&boundary["index"])?;let value=real(&boundary["value"])?;
        if index>=variables||!unique.insert(index){return Err("E_TYPE: periodic boundary coordinate identity".into());}fixed_values.push((index,value));}
    let integrate=|state:&[f64],retain:bool,budget:&mut Budget|->Result<(Vec<f64>,Vec<Value>)>{
        let mut current=state.to_vec();let mut history=Vec::new();
        for(sample,definition)in steps.iter().enumerate(){
            let live=budget.live_bytes;
            let mut input=definition.clone();
            input["state"]=json!({"coordinates":&current[..n],"velocity":&current[n..],"multipliers":vec![0.;definition["constraints"].as_array().ok_or("E_TYPE: actual cycle constraints")?.len()]});
            let response=step(program,&input,budget,cancel)?;
            if response["converged"]!=true{return Err(format!("E_UNACCEPTED: actual periodic substep {sample} did not satisfy its constraint residual").into());}
            let coordinates=response["state"]["coordinates"].as_array().ok_or("E_INVARIANT: actual integrated coordinates")?;
            let velocity=response["state"]["velocity"].as_array().ok_or("E_INVARIANT: actual integrated velocity")?;
            if coordinates.len()!=n||velocity.len()!=n{return Err("E_INVARIANT: cycle changed its phase-space extent".into());}
            for(index,value)in coordinates.iter().chain(velocity).enumerate(){current[index]=real(value)?;}
            if retain{
                history.push(json!({"step":sample,"dt":definition["dt"],"state":response["state"],"residuals":response["residuals"],"integration":response["integration"]}));
            }
            // All temporary tapes, predictions and the replaced step input
            // are dead here. Retained actual phase-space rows are admitted
            // separately; peak/work counters are never reset.
            budget.release(budget.live_bytes.saturating_sub(live));
            if retain{budget.reserve(bytes(variables,80)?.checked_add(bytes(definition["constraints"].as_array().ok_or("E_TYPE: actual constraints")?.len(),384)?).ok_or("E_LIMIT: retained cycle residuals")?)?;}
        }Ok((current,history))
    };
    let residual=|state:&[f64],budget:&mut Budget|->Result<Vec<f64>>{
        let(returned,_)=integrate(state,false,budget)?;
        let mut error=returned.iter().zip(state).zip(&scale).map(|((returned,initial),scale)|(returned-initial)/scale).collect::<Vec<_>>();
        for(index,value)in &fixed_values{error[*index]=(state[*index]-value)/scale[*index];}
        Ok(error)
    };
    let matrix_count=variables.checked_mul(variables).ok_or("E_LIMIT: periodic Jacobian extent")?;
    budget.reserve(bytes(matrix_count.checked_add(variables.checked_mul(8).ok_or("E_LIMIT: periodic solve vectors")?).ok_or("E_LIMIT: periodic solve scratch")?,8)?)?;
    let mut trace=Vec::new();
    for iteration in 0..iterations{
        let error=residual(&initial,budget)?;let maximum=error.iter().map(|value|value.abs()).fold(0.,f64::max);
        trace.push(json!({"iteration":iteration,"maximumScaledShootingResidual":maximum}));
        if maximum<=tolerance{break;}
        let mut jacobian=vec![0.;matrix_count];
        for column in 0..variables{
            budget.charge(variables as u64,cancel)?;
            let delta=difference*scale[column].max(initial[column].abs());
            let mut high=initial.clone();let mut low=initial.clone();high[column]+=delta;low[column]-=delta;
            let high=residual(&high,budget)?;let low=residual(&low,budget)?;
            for row in 0..variables{jacobian[row*variables+column]=(high[row]-low[row])/(2.*delta);}
        }
        let mut change=error.iter().map(|value|-value).collect::<Vec<_>>();
        solve(&mut jacobian,&mut change,variables,pivot,budget,cancel)?;
        let previous=dot(&error,&error)?;let mut accepted=false;
        for level in 0..searches{
            let fraction=libm::pow(0.5,level as f64);
            let proposal=initial.iter().zip(&change).map(|(value,change)|value+fraction*change).collect::<Vec<_>>();
            let candidate=residual(&proposal,budget)?;
            if dot(&candidate,&candidate)?<previous{initial=proposal;accepted=true;break;}
        }
        if !accepted{break;}
    }
    let error=residual(&initial,budget)?;let shooting_maximum=error.iter().map(|value|value.abs()).fold(0.,f64::max);
    let(final_state,history)=integrate(&initial,true,budget)?;
    // Gauge rows replace equations only while locating a candidate. They may
    // never suppress an actual phase-space seam in the returned acceptance.
    let closure=final_state.iter().zip(&initial).zip(&scale).map(|((returned,initial),scale)|(returned-initial)/scale).collect::<Vec<_>>();
    let maximum=closure.iter().map(|value|value.abs()).fold(0.,f64::max);
    let converged=shooting_maximum<=tolerance&&maximum<=tolerance;
    Ok(json!({"initial":{"coordinates":&initial[..n],"velocity":&initial[n..]},
        "final":{"coordinates":&final_state[..n],"velocity":&final_state[n..]},"converged":converged,
        "maximumScaledClosureResidual":maximum,"scaledClosureResidual":closure,
        "maximumScaledShootingResidual":shooting_maximum,"scaledShootingResidual":error,"trace":trace,"frames":history,
        "method":"nonlinear-periodic-shooting","endpointBlending":false,"empiricalAcceptance":"pending"}))
}

pub fn execute(program:&Value,inputs:&Value,budget:&mut Budget,cancel:&AtomicBool)->Result<Value>{
    budget.charge(1,cancel)?;
    if program["schema"]!="asterion.mechanics/1"||program["numericPolicy"]!="strict-reference-v1"{
        return Err("E_TYPE: actual owned mechanical integration program".into());
    }
    match program["operation"].as_str(){
        Some("constrained-step")=>step(program,inputs,budget,cancel),
        Some("periodic-cycle")=>periodic_cycle(program,inputs,budget,cancel),
        Some("expression-gradient")=>{
            let source=inputs["coordinates"].as_array().ok_or("E_TYPE: actual expression coordinates")?;
            let coordinates=vector(&inputs["coordinates"],source.len(),budget)?;
            let(value,gradient)=constraint_gradient(&inputs["expression"],&coordinates,program,budget,cancel)?;
            Ok(json!({"value":value,"gradient":gradient}))
        },
        _=>Err("E_UNSUPPORTED: owned mechanical numerical operation".into()),
    }
}
