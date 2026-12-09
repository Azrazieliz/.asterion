//! Independent verification of authored assembly seats on actual active
//! conventional world triangles, not a purported native success receipt.
use super::*;

struct Seat{point:Point,normal:Point,tangent:Point}
fn direction(v:Point)->Result<Point>{
    let l=length(v);if !l.is_finite()||l<=0.{return Err("E_EXPORT: valid conventional port surface direction".into());}
    Ok(scale(v,l.recip()))
}
fn probe(components:&[Value],scene:&[SceneTriangle],domains:&[DecodedDomain],component:&Value,row:&Value,
         b:&mut Budget,c:&AtomicBool)->Result<Seat>{
    b.charge(u64::try_from(components.len())?.saturating_mul(16)+192,c)?;
    let id=components.iter().position(|v|v["id"]==*component).ok_or("E_EXPORT: actual port component was lost")?;
    let domain=domains.get(id).ok_or("E_EXPORT: actual conventional scene lacks an active port domain")?;
    let face=count(&row["face"])?;
    let index=domain.first.checked_add(face).filter(|i|*i<domain.end).ok_or("E_EXPORT: original port points outside actual reopened geometry")?;
    let (verts,_,owner,ordinal)=scene.get(index).ok_or("E_EXPORT: original port has no observed active triangle")?;
    if *owner!=id||*ordinal!=face{return Err("E_EXPORT: original port selected an unrelated decoded triangle".into());}
    let weights=vector::<3>(&row["barycentric"])?;
    let total:f64=weights.iter().sum();
    if (total-1.).abs()>1.e-12||weights.iter().any(|q|*q<0.||*q>1.){
        return Err("E_EXPORT: conventional seat must be supported by actual mesh incidence".into());
    }
    let [a,z,q]=*verts;
    let edge=match count(&row["tangentEdge"])?{0=>sub(z,a),1=>sub(q,z),2=>sub(a,q),_=>return Err("E_EXPORT: actual port tangent edge ordinal".into())};
    Ok(Seat{point:scale(add(add(scale(a,weights[0]),scale(z,weights[1])),scale(q,weights[2])),total.recip()),
        normal:direction(cross(sub(z,a),sub(q,a)))?,tangent:direction(edge)?})
}
pub(super) fn observe(expected:&Value,decoded:&Value,components:&[Value],scene:&[SceneTriangle],domains:&[DecodedDomain],
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let path="/extras/asterionAxisAssembly/portPlacement";
    let original=expected.pointer(path);
    let observed=decoded["document"].pointer(path);
    if original!=observed{return Err("E_EXPORT: exact native part seat and editable source graph lost in conventional output".into());}
    let Some(rows)=original else{return Ok(Value::Null);};
    let rows=array(rows)?;
    if rows.len()>components.len(){return Err("E_BINDING: bounded distinct conventional attachment roster".into());}
    b.reserve(bytes(rows.len(),4096)?)?;
    let mut report=Vec::new();let mut seen=BTreeSet::new();
    for row in rows{
        b.charge(96,c)?;
        let name=row["component"].as_str().ok_or("E_EXPORT: exact retained attachment part")?;
        if !seen.insert(name)||row["component"]==row["parent"]||row["solvedFromActualPartFaces"]!=true{
            return Err("E_EXPORT: distinct actual independently observed assembly seat relation".into());
        }
        let parent=probe(components,scene,domains,&row["parent"],&row["parentPort"],b,c)?;
        let child=probe(components,scene,domains,&row["component"],&row["ownPort"],b,c)?;
        let gap=number(&row["separationMetres"])?;
        let tol=positive(&row["maximumResidualMetres"])?;
        let twist=number(&row["twistRadians"])?;
        let v=direction(cross(parent.normal,parent.tangent))?;
        let tangent=add(scale(parent.tangent,libm::cos(twist)),scale(v,libm::sin(twist)));
        let predicted=add(parent.point,scale(parent.normal,gap));
        let residual=length(sub(child.point,predicted));
        let orthogonal_error=length(add(parent.normal,child.normal));
        let rotated_error=length(sub(child.tangent,tangent));
        if !residual.is_finite()||residual>tol||orthogonal_error>1.e-4||rotated_error>1.e-4{
            return Err("E_EXPORT: actual world reopened port poses fail the authorized seat separation or orientation".into());
        }
        report.push(json!({"component":name,"parent":row["parent"],"actualChildPointMetres":child.point,
            "actualParentPointMetres":parent.point,"actualMetricResidualMetres":residual,
            "actualOpposedNormalsResidual":orthogonal_error,"actualTangentTwistResidual":rotated_error,
            "supportsReadFromActualActiveWorldTriangles":true}));
    }
    Ok(json!({"schema":"asterion.independent-conventional-assembly-ports/1","attachments":report,
        "movingContactClaimed":false,"actualWorldMeshGrounding":true}))
}
