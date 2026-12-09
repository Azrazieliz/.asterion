//! Rebind a signed pair's material impact law at actual finite support.
//! Plane roots only nominate clocks. All three original point features are
//! checked again on the finite deforming face before any impulse is used.
use super::*;
use std::collections::BTreeMap;

pub(super) struct Policy{pub maximum_features:usize,pub maximum_roots:usize}
impl Policy{
    pub(super) fn read(program:&Value)->Result<Option<Self>>{
        let Some(row)=optional(&program["continuous"],"automaticFiniteFaceFeatures")else{return Ok(None);};
        let features=size(&row["maximumPointFeatures"])?;
        let roots=size(&row["maximumPlaneRoots"])?;
        if row.as_object().is_none_or(|v|v.len()!=2)||features==0||features>12_288||roots==0||roots>73_728||
            program["continuous"]["allowVariableContactNormalization"]!=true||
            program["continuous"]["forceBalance"]["requireFiniteLoadSupportWindows"]==true{
            return Err("E_SCOPE: signed independent finite-feature discovery needs bounded original plane isolation, not a simultaneous sustained clock policy".into());
        }
        Ok(Some(Self{maximum_features:features,maximum_roots:roots}))
    }
}

type Corners<'a>=[[&'a [Value];3];2];
fn corners<'a>(geometry:&'a Value,binding:&Value,b:&mut Budget,c:&AtomicBool)->Result<Corners<'a>>{
    let triangles=geometry["triangles"].as_array().ok_or("E_BINDING: original finite witness triangles")?;
    let vertices=geometry["vertices"].as_array().ok_or("E_BINDING: original finite witness vertices")?;
    let mut result=[[&[][..];3];2];
    for (side,key) in ["first","second"].into_iter().enumerate(){
        let mut selected=None;
        for row in triangles{
            b.charge(32,c)?;
            if row["source"]==binding[key]&&selected.replace(row).is_some(){
                return Err("E_BINDING: exact finite feature triangle must be uniquely identified".into());
            }
        }
        let row=selected.ok_or("E_BINDING: actual nominated face is not in the original collision mesh")?;
        if real(&row["thickness"])?!=0.{return Err("E_SCOPE: automatic point-to-face rebinding requires a zero-offset sheet law".into());}
        let ids=row["vertices"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: exact finite triangle extent")?;
        for (local,id) in ids.iter().enumerate(){
            result[side][local]=vertices.get(size(id)?).ok_or("E_BINDING: original auto-contact corner identity")?["position"]
                .as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual original world coordinates")?;
        }
    }
    Ok(result)
}
fn arithmetic(op:&str,args:Vec<Value>,b:&mut Budget)->Result<Value>{
    b.reserve(bytes(args.capacity(),std::mem::size_of::<Value>())?.checked_add(512).ok_or("E_LIMIT: auto-contact expression node")?)?;
    Ok(json!({"op":op,"args":args}))
}
fn constant(v:f64,b:&mut Budget)->Result<Value>{b.reserve(512)?;Ok(json!({"op":"constant","value":v}))}
fn point(face:[&[Value];3],weights:[f64;3],axis:usize,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let mut terms=Vec::new();terms.try_reserve_exact(3)?;
    for (i,w) in weights.into_iter().enumerate(){
        let coefficient=constant(w,b)?;
        let term=copy(&face[i][axis],b,c)?;
        terms.push(arithmetic("mul",vec![coefficient,term],b)?);
    }
    arithmetic("add",terms,b)
}
fn displacement(corners:Corners<'_>,corner:usize,w:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<Vec<Value>>{
    let mut a=[0.;3];a[corner]=1.;
    let mut result=Vec::new();result.try_reserve_exact(3)?;
    for axis in 0..3{
        let first=point(corners[0],a,axis,b,c)?;
        let second=point(corners[1],w,axis,b,c)?;
        result.push(arithmetic("sub",vec![first,second],b)?);
    }
    Ok(result)
}
fn projected(axes:&Value,delta:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let axes=axes.as_array().filter(|v|v.len()==3).ok_or("E_BINDING: actual original signed material frame extent")?;
    let mut product=Vec::new();product.try_reserve_exact(3)?;
    for (a,z) in axes.iter().zip(delta){
        let first=copy(a,b,c)?;let second=copy(z,b,c)?;
        product.push(arithmetic("mul",vec![first,second],b)?);
    }
    arithmetic("add",product,b)
}
fn gap(law:&Value,delta:&[Value],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let projected=projected(&law["normalVector"],delta,b,c)?;
    let offset=copy(&law["normalOffset"],b,c)?;
    arithmetic("add",vec![projected,offset],b)
}
fn rebound(source:&Value,geometry:&Value,corners:Corners<'_>,corner:usize,w:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let delta=displacement(corners,corner,w,b,c)?;
    let mut actual=copy(source,b,c)?;
    let law=&mut actual["friction"];
    let terms=law["basisVectors"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: actual authorized material tangent frame")?;
    let tangent=[projected(&terms[0],&delta,b,c)?,projected(&terms[1],&delta,b,c)?];
    let equation=gap(law,&delta,b,c)?;
    let mut first=[0.;3];first[corner]=1.;
    law["relativeDisplacement"]=Value::Array(delta);
    law["expressions"]=Value::Array(Vec::from(tangent));
    law["geometryBinding"]["anchors"]["first"]["barycentric"]=json!(first);
    law["geometryBinding"]["anchors"]["second"]["barycentric"]=json!(w);
    actual["expression"]=equation;
    if !super::super::friction::independently_admits_boundary(&actual,geometry,b,c)?{
        return Err("E_BINDING: independently rebound finite feature did not preserve original authority".into());
    }
    Ok(actual)
}

fn time_offset(start:&Value,at:&Value)->Result<(BigInt,BigInt)>{
    let a=cycle::rational(start)?;let z=cycle::rational(at)?;
    Ok((BigInt::from(z.numerator)*BigInt::from(a.denominator)-BigInt::from(a.numerator)*BigInt::from(z.denominator),
        BigInt::from(a.denominator)*BigInt::from(z.denominator)))
}
fn inward_derivative(p:&Polynomial,numerator:&BigInt,denominator:&BigInt,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let order=degree(p);
    let mut value=BigInt::from(0u8);
    for (i,coefficient) in p.iter().enumerate().take(order+1).skip(1){
        b.charge(768,c)?;
        value+=coefficient*BigInt::from(i)*numerator.pow((i-1)as u32)*denominator.pow((order-i)as u32);
    }
    Ok(value.sign()==Sign::Minus)
}
fn native_exact_pose(preview:&Value,acceleration:&[f64],jerk:&[f64],start:&Value,at:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<(Vec<f64>,f64)>{
    let extent=acceleration.len();
    let position=super::super::vector(&preview["coordinates"],extent,b)?;
    let velocity=super::super::vector(&preview["velocity"],extent,b)?;
    let (t,den)=time_offset(start,at)?;
    let key=super::super::interval::rational_clock_key(cycle::rational(at)?);
    let from=super::super::interval::rational_clock_key(cycle::rational(start)?);
    let (begin,dt)=cycle::clock_projection(start,at)?;
    let shift=BigInt::from(1u8)<<1074usize;
    if !key.defined||key.low!=key.high||!from.defined||from.low!=from.high||from.low!=begin||
        begin+dt!=key.low||dyadic_scaled(dt)*&den!=&t*&shift{
        return Err("E_UNIDENTIFIED: finite automatic feature needs an actual exact runtime pose clock".into());
    }
    let denominator=den.pow(3)*6u8;
    let v_factor=&t*den.pow(2)*6u8;
    let a_factor=t.pow(2)*&den*3u8;
    let j_factor=t.pow(3);
    b.reserve(bytes(extent,8)?)?;
    let mut pose=Vec::new();pose.try_reserve_exact(extent)?;
    let ballistic=acceleration.iter().any(|a|*a!=0.);
    for (i,((x,v),a)) in position.into_iter().zip(velocity).zip(acceleration.iter().copied()).enumerate(){
        b.charge(1024,c)?;
        let j=jerk.get(i).copied().unwrap_or(0.);
        let q=if !jerk.is_empty(){x+dt*(v+dt*(0.5*a+dt/6.*j))}
            else if ballistic{x+dt*v+(0.5*dt*dt)*a}else{x+dt*v};
        let exact=dyadic_scaled(x)*&denominator+dyadic_scaled(v)*&v_factor+dyadic_scaled(a)*&a_factor+dyadic_scaled(j)*&j_factor;
        if !q.is_finite()||dyadic_scaled(q)*&denominator!=exact{
            return Err("E_UNIDENTIFIED: native candidate pose is not the exact original finite-body drift".into());
        }
        pose.push(q);
    }
    Ok((pose,key.low))
}

fn source_triangle(source:[&[Value];3],state:super::super::expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<[[f64;3];3]>{
    let mut result=[[0.;3];3];
    for (original,target) in source.into_iter().zip(&mut result){
        for (expr,q) in original.iter().zip(target){
            *q=super::super::initial_impact::rest_position(expr,state,true,program,b,c)?;
        }
    }
    Ok(result)
}

pub(super) struct Feature<'a>{pub clock:Value,pub request:&'a Value,pub constraint:Value,pub witness:Value}

#[allow(clippy::too_many_arguments)]
fn nearest_feature<'a>(request:&'a Value,source:&Value,geometry:&Value,program:&Value,preview:&Value,
    acceleration:&[f64],jerk:&[f64],clock:[&Value;2],limits:[usize;2],plan:(usize,usize,usize),
    roots:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Option<Feature<'a>>>{
    let law=&source["friction"];let binding=&law["geometryBinding"];
    if binding["normal"]!="oriented-second-face"||binding["first"]["component"]==binding["second"]["component"]||
        real(&law["normalOffset"]["value"])?!=0.{
        return Err("E_SCOPE: automatic finite features require the original signed distinct zero-offset face pair".into());
    }
    let material=corners(geometry,binding,b,c)?;
    let mut selected:Option<Feature<'a>>=None;
    for corner in 0..3{
        let prefix=selected.as_ref().map_or(clock[1],|one|&one.clock);
        // The orientation equation does not depend on the choice of point
        // ON the second plane. Use a provably affine one-hot point while
        // searching, then rebind exact finite barycentrics only after hit.
        let candidate=b.with_live_scope(|b|->Result<Option<Feature<'a>>>{
            b.reserve(98304)?;
            let shift=displacement(material,corner,[1.,0.,0.],b,c)?;
            let equation=gap(law,&shift,b,c)?;
            let origin=cycle::rational(clock[0])?;
            let original=normalized_contact_polynomial(&equation,preview,acceleration,jerk,[clock[0],prefix],
                origin,limits,plan,b,c)?;
            let mut search=original.clone();
            let start_order=search.iter().position(|v|v.sign()!=Sign::NoSign);
            let Some(start_order)=start_order else{return Ok(None);};
            if start_order>0{
                // The caller handles an explicitly signed leading
                // impact. Crossing at the start without one cannot be
                // mislabeled a later supported event.
                if search[start_order].sign()==Sign::Minus{
                    return Err("E_EVIDENCE: incoming original feature already at its oriented plane boundary".into());
                }
                search.rotate_left(start_order);
            }
            // Deflate every independently resolved sign change, including
            // outward roots and passes outside the finite support. Positive
            // deflation preserves the remaining actual root set; derivative
            // direction is always checked on the undeflated original law.
            while degree(&search)>0{
                b.charge(512,c)?;
                if search[0].sign()==Sign::Minus{for coefficient in &mut search{*coefficient=-std::mem::take(coefficient);}}
                let Some(at)=b.with_live_scope(|b|polynomial_clock(clock[0],prefix,search.clone(),plan.0,plan.1,b,c))?
                    else{return Ok(None);};
                *roots=roots.checked_sub(1).ok_or("E_LIMIT: signed automatic finite feature plane-root grant exhausted")?;
                let (t,den)=time_offset(clock[0],&at)?;
                if inward_derivative(&original,&t,&den,b,c)?{
                    let (q,time)=native_exact_pose(preview,acceleration,jerk,clock[0],&at,b,c)?;
                    let zeros=vec![0.;q.len()];b.reserve(bytes(q.len(),8)?)?;
                    let state=super::super::expression::State{coordinates:&q,velocity:&zeros,time:Some(time)};
                    let a=source_triangle(material[0],state,program,b,c)?;
                    let z=source_triangle(material[1],state,program,b,c)?;
                    if let Some(bounds)=crate::native_geometry::exact_triangle_weights(a[corner],z,b,c)?{
                        if bounds.iter().any(|v|v[0]<=0.||v[0]!=v[1]){
                            return Err("E_UNIDENTIFIED: finite feature changes to an edge/vertex or requires nonrepresentable original face weights".into());
                        }
                        let weights=bounds.map(|v|v[0]);
                        if !crate::native_geometry::exact_barycentric_point(a[corner],z,weights,b,c)?{
                            return Err("E_BINDING: exact original finite witness did not reopen attributed support".into());
                        }
                        let actual=rebound(source,geometry,material,corner,weights,b,c)?;
                        let witness=json!({"constraint":request["constraint"],"clock":at,"first":binding["first"],"second":binding["second"],
                            "actualFirstVertexCorner":corner,"actualSecondFaceWeights":weights,"strictFiniteFaceInterior":true,
                            "frame":"original-world","sourceVerticesReopenedExactly":true,"earlierUnsupportedPlanePassesExcluded":true});
                        return Ok(Some(Feature{clock:at,request,constraint:actual,witness}));
                    }
                    // Lack of an interior point is not absence of all
                    // physical contact. Only independently separated
                    // entire finite sheets permit discarding this pass.
                    let envelope=crate::native_geometry::exact_triangle_envelopes(a,z,[0.;2],None,None,b,c)?;
                    if envelope.thickness!=std::cmp::Ordering::Greater&&
                        selected.as_ref().is_none_or(|proved|proved.clock!=at){
                        return Err("E_UNIDENTIFIED: actual sheets meet at an unsupported or ambiguous feature of the nominated plane pass".into());
                    }
                }
                let factor=RationalGap::sparse([(0,-t),(1,den)],BigInt::from(1u8)).numerators;
                search=positive_divisor_quotient(&search,&factor,b,c)?
                    .ok_or("E_INVARIANT: independently certified automatic plane root does not reconstruct its exact factor")?;
            }
            Ok(None)
        })?;
        if let Some(candidate)=candidate{
            let keep=if let Some(current)=&selected{
                match cycle::rational(&candidate.clock)?.compare(&cycle::rational(&current.clock)?)?{
                    std::cmp::Ordering::Less=>true,
                    std::cmp::Ordering::Equal=>return Err("E_UNIDENTIFIED: one signed face pair has simultaneous distinct vertex contacts without a unique finite impulse allocation".into()),
                    std::cmp::Ordering::Greater=>false,
                }
            }else{true};
            if keep{
                b.reserve(super::super::held(&candidate.constraint,b,c)?.checked_add(super::super::held(&candidate.witness,b,c)?)
                    .and_then(|v|v.checked_add(1024)).ok_or("E_LIMIT: original selected finite witness retention")?)?;
                selected=Some(candidate);
            }
        }
    }
    Ok(selected)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn nominate<'a>(authored:&[(&'a Value,&Value)],catalog:&BTreeMap<&str,&Value>,interval:&Value,
    program:&Value,preview:&Value,acceleration:&[f64],jerk:&[f64],limits:[usize;2],plan:(usize,usize,usize),
    policy:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Vec<Feature<'a>>>{
    if authored.len().checked_mul(3).is_none_or(|size|size>policy.maximum_features){
        return Err("E_LIMIT: complete original finite feature roster exceeds its signed work bound".into());
    }
    let current=cycle::rational(&interval["clock"]["start"])?;
    let forces=interval["forces"].as_array().ok_or("E_BINDING: actual finite contact force vector")?;
    let mut nonzero=false;
    for force in forces{b.charge(4,c)?;nonzero|=real(force)?!=0.;}
    if !jerk.is_empty()||nonzero{
        let inverse=super::super::vector(&interval["inverseMass"]["diagonal"],acceleration.len(),b)?;
        let forces=super::super::vector(&interval["forces"],acceleration.len(),b)?;
        bounded_event::exact_source_accelerations(interval,current,&inverse,&forces,acceleration,jerk,limits,b,c)?;
    }
    let mut remaining=policy.maximum_roots;
    let mut candidates=Vec::new();candidates.try_reserve_exact(authored.len())?;b.reserve(bytes(authored.len(),128)?)?;
    let mut deferred=Vec::new();deferred.try_reserve_exact(authored.len())?;b.reserve(bytes(authored.len(),256)?)?;
    let original_end=&interval["clock"]["end"];
    let earlier=|rows:&[Feature<'a>]|->Result<Option<Value>>{
        let mut selected:Option<&Value>=None;
        for row in rows{
            if let Some(old)=selected{
                if !cycle::rational(&row.clock)?.compare(&cycle::rational(old)?)?.is_lt(){continue;}
            }
            selected=Some(&row.clock);
        }
        Ok(selected.cloned())
    };
    let mut observe=|request:&'a Value,end:&Value,b:&mut Budget|->Result<Option<Feature<'a>>>{
        let id=request["constraint"].as_str().ok_or("E_BINDING: original finite material law id")?;
        let source=*catalog.get(id).ok_or("E_BINDING: original finite material law")?;
        nearest_feature(request,source,&interval["collisionGeometry"],program,preview,acceleration,jerk,
            [&interval["clock"]["start"],end],limits,plan,&mut remaining,b,c)
    };
    for &(request,_) in authored{
        b.charge(64,c)?;
        let limit=earlier(&candidates)?;
        match observe(request,limit.as_ref().unwrap_or(original_end),b){
            Ok(Some(candidate))=>candidates.push(candidate),
            Ok(None)=>{},
            Err(error) if limit.is_none()&&is_unrepresentable_contact_clock(error.as_ref())=>{
                b.reserve(2048)?;deferred.push((request,error));
            }
            Err(error)=>return Err(error),
        }
    }
    for (request,error) in deferred{
        // A later unresolved root may not mask a fully checked earlier
        // physical event, but prove the entire preceding window including
        // its endpoint. A tied or earlier unresolved event blocks publication.
        let prefix=earlier(&candidates)?.ok_or(error)?;
        if let Some(candidate)=observe(request,&prefix,b)?{candidates.push(candidate);}
    }

    Ok(candidates)
}

pub(super) fn install(interval:&mut Value,incoming:&[Value],outgoing:&[Feature<'_>],
    boundary:Option<&Value>,b:&mut Budget,c:&AtomicBool)->Result<Vec<Value>>{
    let mut active=BTreeMap::<&str,&Value>::new();
    for row in incoming{
        let id=row["id"].as_str().ok_or("E_BINDING: retained actual incoming finite material identity")?;
        if active.insert(id,row).is_some(){return Err("E_BINDING: duplicate retained actual finite contact".into());}
    }
    let mut next=Vec::new();
    for feature in outgoing.iter().filter(|v|boundary.is_some_and(|end|end==&v.clock)){
        let id=feature.constraint["id"].as_str().ok_or("E_BINDING: actual outgoing finite material identity")?;
        if let Some(prior)=active.insert(id,&feature.constraint){
            if prior!=&feature.constraint{
                return Err("E_UNIDENTIFIED: one flight requires different retained material witnesses for the same signed pair".into());
            }
        }
        next.push(copy(&feature.constraint,b,c)?);
    }
    let mut rows=Vec::new();rows.try_reserve_exact(active.len())?;
    for row in active.into_values(){rows.push(copy(row,b,c)?);}
    interval["constraints"]=Value::Array(rows);
    Ok(next)
}

#[cfg(test)]
mod future_owned_workflow {
    use super::*;

    fn source_fixture()->(Value,Value){
        let e=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let c=|value:f64|json!({"op":"constant","value":value});
        let q=json!({"op":"coordinate","index":0});
        let time=json!({"op":"time"});
        let mut vertices=Vec::new();let mut triangles=Vec::new();let mut constraints=Vec::new();let mut laws=Vec::new();
        let mut physics=serde_json::Map::new();
        for pair in 0..2{
            let offset=if pair==0{0.}else{18.};
            let face_origin=if pair==0{0.}else{40.};
            let shift=if pair==0{0.}else{-0.5};
            let vertex=[[c(offset+0.515625),c(0.5),e("add",vec![q.clone(),c(shift)])],
                [c(offset+0.765625),c(0.5),e("add",vec![q.clone(),c(1.+shift)])],
                [c(offset+0.515625),c(0.75),e("add",vec![q.clone(),c(1.+shift)])]];
            let face=[[c(face_origin),c(0.),c(0.)],
                [e("add",vec![c(face_origin+2.),e("mul",vec![c(0.125),time.clone()])]),c(0.),c(0.)],
                [c(face_origin),c(2.),c(0.)]];
            let body=format!("body-{pair}");let support=format!("support-{pair}");
            physics.insert(body.clone(),json!({"domain":"surface"}));
            physics.insert(support.clone(),json!({"domain":"surface"}));
            for (p,point) in vertex.iter().chain(&face).enumerate(){
                vertices.push(json!({"id":pair*6+p,"position":point,"source":{"component":if p<3{&body}else{&support}}}));
            }
            let first=json!({"component":body,"triangle":0});let second=json!({"component":support,"triangle":0});
            for (side,row) in [&first,&second].into_iter().enumerate(){
                let at=pair*6+side*3;
                triangles.push(json!({"id":pair*2+side,"source":row,"vertices":[at,at+1,at+2],"thickness":0.}));
            }
            let nominal=[1.,0.,0.];
            let weighted=|f:&[[Value;3];3],k:usize|e("add",(0..3).map(|i|
                e("mul",vec![c(nominal[i]),f[i][k].clone()])).collect());
            let signed=(0..3).map(|k|e("sub",vec![weighted(&vertex,k),weighted(&face,k)])).collect::<Vec<_>>();
            let edge=|i:usize,k:usize|e("sub",vec![face[i][k].clone(),face[0][k].clone()]);
            let cross=(0..3).map(|k|{
                let (i,j)=((k+1)%3,(k+2)%3);
                e("sub",vec![e("mul",vec![edge(1,i),edge(2,j)]),e("mul",vec![edge(1,j),edge(2,i)])])
            }).collect::<Vec<_>>();
            let norm=e("sqrt",vec![e("add",cross.iter().map(|n|e("mul",vec![n.clone(),n.clone()])).collect())]);
            let normal=cross.into_iter().map(|n|e("div",vec![n,norm.clone()])).collect::<Vec<_>>();
            let basis=[[c(1.),c(0.),c(0.)],[c(0.),c(1.),c(0.)]];
            let dot=|axes:&[Value]|e("add",(0..3).map(|k|e("mul",vec![axes[k].clone(),signed[k].clone()])).collect());
            let id=format!("signed-{pair}");
            constraints.push(json!({"id":id,"kind":"nonnegative","unit":"m","compliance":0.,"residualScale":1.,
                "expression":e("add",vec![dot(&normal),c(0.)]),
                "friction":{"coefficient":0.,"unit":"m","basis":"orthonormal-material-displacement","compliance":0.,
                    "residualScale":1.,"multiplierScale":1.,"frame":"native-material","normalOffset":c(0.),
                    "normalVector":normal,"relativeDisplacement":signed,"basisVectors":basis,
                    "expressions":[dot(&basis[0]),dot(&basis[1])],
                    "geometryBinding":{"frame":"world","units":"m","normal":"oriented-second-face","first":first,"second":second,
                        "anchors":{"first":{"component":body,"triangle":0,"barycentric":nominal},
                            "second":{"component":support,"triangle":0,"barycentric":nominal}}}}}));
            laws.push(json!({"constraint":id,"restitution":1.}));
        }
        let start=json!({"numerator":0,"denominator":1});let end=json!({"numerator":1,"denominator":1});
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1",
            "operation":"constrained-step","maximumExpressionDepth":32,"maximumExpressionNodes":4096,
            "maximumIterations":4,"residualTolerance":1e-8,"warmStart":false,
            "frictionSolve":{"basisTolerance":1e-8,"pivotTolerance":1e-9,"maximumIterations":32,"multiplierTolerance":1e-9},
            "continuous":{"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":0.0001,"scaledTolerance":1e-8,
                "allowVariableContactNormalization":true,"allowPolynomialContactDiscovery":true,
                "automaticFiniteFaceFeatures":{"maximumPointFeatures":6,"maximumPlaneRoots":32},
                "maximumContactIsolationCells":512,"maximumContactIsolationDepth":40,"maximumContactPolynomialDegree":6},
            "collision":{"maximumVertices":12,"maximumTriangles":4,"maximumPairs":6,"maximumCoverageCells":16,
                "leafTriangles":2,"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":0.0001,
                "allowBoundSurfaceContact":true}});
        let inputs=json!({"dt":1.,"time":0.,"damping":0.,"clock":{"start":start,"end":end,"units":"s"},
            "coordinateUnits":["m"],"forceUnits":["N"],"forces":[0.],"inverseMass":{"diagonal":[1.]},
            "state":{"coordinates":[1.],"velocity":[-2.]},"trajectory":{"interpolation":"cubic-hermite"},
            "discoverContactImpact":{"schema":"asterion.native-initial-frictionless-impact-manifold/1","contacts":laws,
                "maximumMomentumResidualNewtonSeconds":1e-8,"maximumNormalSpeedResidualMetresPerSecond":1e-8},
            "collisionGeometry":{"schema":"asterion.mechanical-collision-geometry/1","frame":"world","positionUnit":"m",
                "vertices":vertices,"surfacePhysics":physics,"triangles":triangles},
            "constraints":constraints});
        (program,inputs)
    }

    #[test]
    fn actual_deforming_face_rebinds_its_interior_and_ignores_outside_plane_pass_under_direct_and_staged_motion()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<31);
        let (mut program,mut inputs)=source_fixture();
        let direct=super::super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(direct["converged"],true);
        assert_eq!(direct["state"]["velocity"],json!([2.]));
        let pieces=direct["segmentFrames"].as_array().unwrap();assert_eq!(pieces.len(),2);
        let finite=&pieces[0]["integration"]["independentlyReboundFiniteContactFeatures"][0];
        assert_eq!(finite["constraint"],"signed-0");
        assert_eq!(finite["clock"],json!({"numerator":1,"denominator":2}));
        assert_eq!(finite["actualSecondFaceWeights"],json!([0.5,0.25,0.25]));
        assert_eq!(pieces[1]["integration"]["initialContactImpact"]["actualPostImpactVelocity"],json!([2.]));
        assert!(pieces.iter().all(|piece|piece["continuousVerification"]["geometry"]["state"]=="proved"));
        program["operation"]=json!("constrained-step-stage");
        let first=super::super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(first["state"],"yielded");
        inputs["frontier"]=first["frontier"].clone();
        let done=super::super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(done["state"],"completed");
        assert_eq!(done["solution"]["segmentFrames"],direct["segmentFrames"]);
        let mut fabricated=inputs.clone();
        fabricated["frontier"]["frames"][0]["integration"]["independentlyReboundFiniteContactFeatures"][0]
            ["actualSecondFaceWeights"]=json!([1.,0.,0.]);
        assert!(super::super::super::execute(&program,&fabricated,&mut b,&cancel).is_err());
        Ok(())
    }
}
