//! An instantaneous, source-bound frictionless restitution impulse at the
//! beginning of a nonrepeating native clip. The subsequent path has its
//! real post-impact velocity; the discontinuity stays a separate witness.
use super::{bytes,expression,friction,interval,metric::Metric,optional,real,size,Budget,Result,Value};
use crate::native_geometry::exact_triangle_envelopes;
use serde_json::json;
use std::{cmp::Ordering,sync::atomic::AtomicBool};

fn exact(v:f64)->interval::Range{interval::Range::exact(v)}
fn position_only(root:&Value,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let max_depth=size(&program["maximumExpressionDepth"])?;
    let max_nodes=size(&program["maximumExpressionNodes"])?;
    fn walk(e:&Value,depth:usize,seen:&mut usize,bounds:[usize;2],b:&mut Budget,c:&AtomicBool)->Result<()>{
        b.charge(4,c)?;*seen=seen.checked_add(1).ok_or("E_LIMIT: initial impact position expression")?;
        if depth>bounds[0]||*seen>bounds[1]{return Err("E_LIMIT: proven position-only impact expression".into());}
        if e["op"]=="velocity"{return Err("E_EVIDENCE: geometry cannot move at a velocity impulse".into());}
        if let Some(args)=e["args"].as_array(){for arg in args{walk(arg,depth+1,seen,bounds,b,c)?;}}
        Ok(())
    }
    let mut seen=0;
    walk(root,0,&mut seen,[max_depth,max_nodes],b,c)
}
fn rest_position(expression:&Value,state:expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    position_only(expression,program,b,c)?;
    let (value,derivative)=expression::sparse(expression,state,program,b,c)?;
    if !derivative.velocity.is_empty(){return Err("E_EVIDENCE: geometry cannot move instantaneously as a function of impact velocity".into());}
    let bytes=derivative.bytes()?;drop(derivative);b.release(bytes);Ok(value)
}
fn impact_surface(binding:&Value,geometry:&Value,state:expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<([[f64;3];3],f64)>{
    let source=geometry["triangles"].as_array().ok_or("E_BINDING: initial impact triangle universe")?;
    let vertices=geometry["vertices"].as_array().ok_or("E_BINDING: initial impact coordinate universe")?;
    let mut resolved=None;
    for triangle in source{
        b.charge(32,c)?;
        if triangle["source"]==*binding&&resolved.replace(triangle).is_some(){
            return Err("E_BINDING: more than one actual initial impact triangle has the same source identity".into());
        }
    }
    let row=resolved.ok_or("E_BINDING: actual bound initial impact triangle was not found")?;
    let ids=row["vertices"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: initial impact triangle shape")?;
    let radius=real(&row["thickness"])?;
    if radius<0.{return Err("E_RANGE: actual bound initial impact thickness".into());}
    let mut triangle=[[0.;3];3];
    for i in 0..3{
        let vertex=vertices.get(size(&ids[i])?).ok_or("E_BINDING: initial impact vertex not found")?;
        let expr=vertex["position"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual initial impact world expression")?;
        for j in 0..3{triangle[i][j]=rest_position(&expr[j],state,program,b,c)?;}
    }
    Ok((triangle,radius))
}
fn anchor(row:&Value)->Result<[f64;3]>{
    let values=row["barycentric"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual initial impact material anchor")?;
    let result=[real(&values[0])?,real(&values[1])?,real(&values[2])?];
    if result.iter().any(|v|*v<0.){return Err("E_RANGE: actual positive material anchor coordinate".into());}Ok(result)
}
pub(super) fn apply(inputs:&Value,program:&Value,position:&[f64],velocity:&[f64],b:&mut Budget,c:&AtomicBool)->Result<Option<(Vec<f64>,Value)>>{
    let Some(law)=optional(inputs,"initialContactImpact")else{return Ok(None);};
    let result=b.with_live_scope(|b|->Result<_>{
        let id=law["constraint"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_BINDING: actual impact constraint identity")?;
        let resilience=real(&law["restitution"])?;
        let momentum_tolerance=real(&law["maximumMomentumResidualNewtonSeconds"])?;
        let speed_tolerance=real(&law["maximumNormalSpeedResidualMetresPerSecond"])?;
        if law["schema"]!="asterion.native-initial-frictionless-contact-impact/1"||law.as_object().is_none_or(|v|v.len()!=5)
            ||!(0.0..=1.0).contains(&resilience)||momentum_tolerance<=0.||speed_tolerance<=0.
            ||inputs["clock"]["units"]!="s"||super::cycle::rational(&inputs["clock"]["start"])?.numerator!=0||real(&inputs["time"])?!=0.
            ||program["collision"]["allowBoundSurfaceContact"]!=true{
            return Err("E_SCOPE: initial impact needs exact zero clock, bounded restitution and signed contact authority".into());
        }
        let length=position.len();
        if length==0||length!=velocity.len()||["coordinateUnits","forceUnits"].iter().zip(["m","N"]).any(|(key,unit)|
            inputs[*key].as_array().is_none_or(|rows|rows.len()!=length||rows.iter().any(|v|v!=unit))){
            return Err("E_SCOPE: independently admitted Cartesian momentum impact".into());
        }
        let constraints=inputs["constraints"].as_array().ok_or("E_BINDING: actual impact constraint catalog")?;
        let mut candidate=None;
        for constraint in constraints{
            b.charge(32,c)?;
            if constraint["id"]==id&&candidate.replace(constraint).is_some(){
                return Err("E_BINDING: duplicate signed initial impact constraint".into());
            }
        }
        let constraint=candidate.ok_or("E_BINDING: exact source impact relation not found")?;
        let geometry=&inputs["collisionGeometry"];
        if constraint["friction"]["coefficient"]!=0.||!friction::independently_admits_boundary(constraint,geometry,b,c)?{
            return Err("E_SCOPE: actual authored initial impact requires a frictionless rigid independent triangle-pair law".into());
        }
        let binding=&constraint["friction"]["geometryBinding"];
        if binding["first"]["component"]==binding["second"]["component"]{
            return Err("E_SCOPE: initial impulse must bind distinct actual material components".into());
        }
        let original=expression::State{coordinates:position,velocity,time:Some(0.)};
        let (first,radius_a)=impact_surface(&binding["first"],geometry,original,program,b,c)?;
        let (second,radius_z)=impact_surface(&binding["second"],geometry,original,program,b,c)?;
        let anchors=[anchor(&binding["anchors"]["first"])?,anchor(&binding["anchors"]["second"])?];
        let exact_surface=exact_triangle_envelopes(first,second,[radius_a,radius_z],None,Some(anchors),b,c)?;
        if exact_surface.thickness!=Ordering::Equal||!exact_surface.author_anchors_at_minimum{
            return Err("E_EVIDENCE: actual enrolled impact anchors are not at an exact finite surface envelope contact".into());
        }
        let equation=&constraint["expression"];
        position_only(equation,program,b,c)?;
        let (gap,gradient)=expression::sparse(equation,original,program,b,c)?;
        if gap!=0.||gradient.coordinates.is_empty()||!gradient.velocity.is_empty(){
            return Err("E_EVIDENCE: initial contact equation has no active velocity-independent normal".into());
        }
        let metric=Metric::parse(inputs,original,program,b,c)?;
        let (inverse_mass,direction)=metric.direction(&gradient.coordinates,b,c)?;
        if inverse_mass<=0.||!inverse_mass.is_finite(){return Err("E_EVIDENCE: supported finite normal impulse effective mass".into());}
        let mut rate=gradient.time;
        for (i,g) in &gradient.coordinates{b.charge(8,c)?;rate+=*g*velocity[*i];}
        if !rate.is_finite()||rate>=0.{return Err("E_EVIDENCE: initial impact requires approaching relative material motion".into());}
        let lambda=-(1.+resilience)*rate/inverse_mass;
        if !lambda.is_finite()||lambda<=0.{return Err("E_EVIDENCE: actual initial normal impulse must be finite compression".into());}
        b.reserve(bytes(length,96)?)?;
        let mut after=velocity.to_vec();
        for (i,v) in direction{b.charge(16,c)?;after[i]+=lambda*v;}
        if after.iter().any(|v|!v.is_finite()){return Err("E_NUMERIC: actual velocity after impact is not finite".into());}
        let position_at=|i|position.get(i).copied().map(exact).ok_or_else(||"E_BINDING: actual independent impact coordinates".into());
        let before_at=|i|velocity.get(i).copied().map(exact).ok_or_else(||"E_BINDING: actual pre-impact speed".into());
        let after_at=|i|after.get(i).copied().map(exact).ok_or_else(||"E_BINDING: actual post-impact speed".into());
        let before_phase=interval::State{coordinate:&position_at,velocity:&before_at,time:Some(exact(0.))};
        let after_phase=interval::State{coordinate:&position_at,velocity:&after_at,time:Some(exact(0.))};
        let (_,approach)=interval::evaluate_with_rate(equation,&before_phase,&|_|Ok(exact(0.)),program,b,c)?;
        let (_,separation)=interval::evaluate_with_rate(equation,&after_phase,&|_|Ok(exact(0.)),program,b,c)?;
        let velocity_residual=separation.add(approach.mul(exact(resilience)));
        if !approach.defined||approach.high>=0.||!separation.defined||separation.low< -speed_tolerance
            ||!velocity_residual.defined||velocity_residual.low< -speed_tolerance||velocity_residual.high>speed_tolerance{
            return Err("E_EVIDENCE: independent normal-speed observation does not validate restitution".into());
        }
        let before_momentum=metric.momentum(velocity,b,c)?;
        let after_momentum=metric.momentum(&after,b,c)?;
        let mut maximum=0f64;
        for i in 0..length{
            b.charge(48,c)?;
            if metric.fixed(i){continue;}
            let (_,partial)=interval::evaluate_with_coordinate_partial(equation,&before_phase,i,program,b,c)?;
            let residual=exact(after_momentum[i]).sub(exact(before_momentum[i])).sub(exact(lambda).mul(partial));
            if !residual.defined||residual.low< -momentum_tolerance||residual.high>momentum_tolerance{
                return Err("E_EVIDENCE: actual momentum jump does not match the independent signed normal wrench".into());
            }
            maximum=maximum.max(residual.high.abs().max(residual.low.abs()));
        }
        let receipt=json!({"state":"independently-observed-native-initial-normal-impulse","signedConstraint":id,"originalClock":inputs["clock"]["start"],
            "restitution":resilience,"effectiveInverseMass":inverse_mass,"impulseNewtonSeconds":lambda,"originalVelocity":velocity,
            "actualPostImpactVelocity":after,"approachSpeed":[approach.low,approach.high],"separationSpeed":[separation.low,separation.high],
            "normalSpeedResidual":[velocity_residual.low,velocity_residual.high],"maximumMomentumResidualNewtonSeconds":maximum,
            "actualTrianglePair":{"first":binding["first"],"second":binding["second"]},
            "exactOriginalFiniteSheetContact":true,"trajectoryStartsWithPostImpactState":true,"solverMultipliersUsed":false,
            "pinnedSupportMomentumIndependentlyInferred":false});
        Ok((after,receipt))
    })?;
    let retained=super::held(&result.1,b,c)?;
    b.reserve(bytes(result.0.capacity(),8)?.checked_add(retained).ok_or("E_LIMIT: retained initial momentum state and witness")?)?;
    Ok(Some(result))
}

#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn exact_original_triangle_contact_resolves_actual_restitution_and_rejects_receding_motion(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let expr=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let constant=|v:f64|json!({"op":"constant","value":v});
        let a=[[0.,0.,1.],[2.,0.,1.],[0.,2.,1.]].map(|p|[constant(p[0]),constant(p[1]),json!({"op":"coordinate","index":0})]);
        let z=[[0.,0.,0.],[2.,0.,0.],[0.,2.,0.]].map(|p|p.map(constant));
        let weights=[0.25,0.25,0.5];
        let anchor=|face:&[[Value;3];3],k:usize|expr("add",(0..3).map(|i|expr("mul",vec![constant(weights[i]),face[i][k].clone()])).collect());
        let edge=|i:usize,k:usize|expr("sub",vec![z[i][k].clone(),z[0][k].clone()]);
        let cross=(0..3).map(|k|{
            let (i,j)=((k+1)%3,(k+2)%3);
            expr("sub",vec![expr("mul",vec![edge(1,i),edge(2,j)]),expr("mul",vec![edge(1,j),edge(2,i)])])
        }).collect::<Vec<_>>();
        let norm=expr("sqrt",vec![expr("add",cross.iter().map(|n|expr("mul",vec![n.clone(),n.clone()])).collect())]);
        let first=json!({"component":"cloth","triangle":0});let second=json!({"component":"body","triangle":0});
        let geometry=json!({"schema":"asterion.mechanical-collision-geometry/1","frame":"world","positionUnit":"m",
            "vertices":a.iter().chain(&z).map(|p|json!({"position":p})).collect::<Vec<_>>(),
            "triangles":[{"source":first,"vertices":[0,1,2],"thickness":0.25},{"source":second,"vertices":[3,4,5],"thickness":0.75}]});
        let normal=cross.iter().map(|n|expr("div",vec![n.clone(),norm.clone()])).collect::<Vec<_>>();
        let displacement=(0..3).map(|k|expr("sub",vec![anchor(&a,k),anchor(&z,k)])).collect::<Vec<_>>();
        let gap=expr("add",vec![expr("add",(0..3).map(|i|expr("mul",vec![normal[i].clone(),displacement[i].clone()])).collect()),constant(-1.)]);
        let constraint=json!({"id":"impact-boundary","kind":"nonnegative","unit":"m","compliance":0.,
            "expression":gap,"friction":{"coefficient":0.,"normalOffset":constant(-1.),
                "normalVector":normal,"relativeDisplacement":displacement,
                "geometryBinding":{"frame":"world","units":"m","normal":"oriented-second-face","first":first,"second":second,
                "anchors":{"first":{"component":"cloth","triangle":0,"barycentric":weights},
                    "second":{"component":"body","triangle":0,"barycentric":weights}}}}});
        let mut inputs=json!({"constraints":[constraint],"collisionGeometry":geometry,"time":0.,
            "coordinateUnits":["m"],"forceUnits":["N"],"inverseMass":{"diagonal":[0.5]},
            "clock":{"start":{"numerator":0,"denominator":1},"end":{"numerator":1,"denominator":1},"units":"s"},
            "initialContactImpact":{"schema":"asterion.native-initial-frictionless-contact-impact/1","constraint":"impact-boundary",
                "restitution":0.5,"maximumMomentumResidualNewtonSeconds":1e-8,"maximumNormalSpeedResidualMetresPerSecond":1e-8}});
        let program=json!({"maximumExpressionNodes":2048,"maximumExpressionDepth":32,"collision":{"allowBoundSurfaceContact":true}});
        let (after,proof)=apply(&inputs,&program,&[1.],&[-2.],&mut b,&c).unwrap().unwrap();
        assert_eq!(after,vec![1.]);
        assert_eq!(proof["impulseNewtonSeconds"],6.);
        assert_eq!(proof["solverMultipliersUsed"],false);
        assert!(apply(&inputs,&program,&[1.],&[2.],&mut b,&c).is_err());
        assert!(apply(&inputs,&program,&[1.125],&[-2.],&mut b,&c).is_err());
        inputs["initialContactImpact"]["restitution"]=json!(0.);
        let (after,_)=apply(&inputs,&program,&[1.],&[-2.],&mut b,&c).unwrap().unwrap();
        assert_eq!(after,vec![0.]);
    }
}
