//! An enrolled static shaft/sleeve interface uses actual geometric separation,
//! not authored radii or an unverified tessellation. The same predicate
//! observes the native surface and separately reopened world-root triangles.
use super::*;
use crate::owned_mechanics::interval::{self,Range};

fn sum_dot(a:[Range;3],z:[Range;3])->Range{
    (0..3).fold(Range::exact(0.),|value,k|value.add(a[k].mul(z[k])))
}
fn project(point:[Range;3],axis:[Range;3],axis_square:Range)->[Range;3]{
    let t=sum_dot(point,axis).div(axis_square);
    std::array::from_fn(|k|point[k].sub(axis[k].mul(t)))
}
fn representative(value:Range)->f64{value.low*0.5+value.high*0.5}
fn minimum_support(triangle:[[Range;3];3],axis:[Range;3],axis_square:Range,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    // Obtain a candidate separating vector from closest edge points of
    // the projected triangle. Candidate arithmetic does not establish a
    // bound; the independent dual inequality below does.
    let points=triangle.map(|row|row.map(representative));
    let mut best=[0.;3];let mut best_squared=f64::INFINITY;
    for i in 0..3{
        let a=points[i];let edge=sub(points[(i+1)%3],a);let extent=dot(edge,edge);
        let t=if extent>0.{(-dot(a,edge)/extent).clamp(0.,1.)}else{0.};
        let candidate=add(a,scale(edge,t));let distance=dot(candidate,candidate);
        if distance<best_squared{best=candidate;best_squared=distance;}
    }
    let direction=project(best.map(Range::exact),axis,axis_square);
    let square=(0..3).fold(Range::exact(0.),|sum,k|sum.add(direction[k].square()));
    let norm=interval::sqrt_range(square,b,c)?;
    if !norm.defined||norm.low<=0.{return Ok(0.);}
    let lower=triangle.into_iter().map(|vertex|sum_dot(vertex,direction).div(norm))
        .try_fold(f64::INFINITY,|lower,s|if s.defined{Ok(lower.min(s.low))}else{
            Err("E_NUMERIC: directed radial support projection")
        })?;
    Ok(lower.max(0.))
}

pub(super) fn observe(interfaces:&Value,components:&[Value],maximum:usize,
    mut triangles:impl FnMut(usize,&mut dyn FnMut([Point;3],&mut Budget)->Result<()>,&mut Budget)->Result<()>,
    b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if interfaces.is_null(){return Ok(Value::Null);}
    let rows=array(interfaces)?;
    if rows.is_empty(){return Ok(Value::Null);}
    b.charge(u64::try_from(rows.len())?,c)?;
    b.reserve(bytes(rows.len(),4096)?)?;
    let mut reports=Vec::new();reports.try_reserve_exact(rows.len())?;
    let mut used=0usize;
    for row in rows{
        b.charge(96,c)?;
        let find=|key:&str,b:&mut Budget|->Result<usize>{
            let label=row[key].as_str().filter(|v|!v.is_empty()).ok_or("E_BINDING: exact radial interface component identity")?;
            let mut selected=None;
            for (i,p) in components.iter().enumerate(){
                b.charge(4+u64::try_from(label.len())?,c)?;
                if p["id"]==label&&selected.replace(i).is_some(){
                    return Err("E_BINDING: ambiguous radial interface component".into());
                }
            }
            selected.ok_or_else(||"E_BINDING: absent radial interface component".into())
        };
        let bore=find("outerComponent",b)?;let shaft=find("innerComponent",b)?;
        if shaft==bore{return Err("E_BINDING: separately authored inner and outer radial interfaces".into());}
        let origin=vector::<3>(&row["axisOriginMetres"])?.map(Range::exact);
        let axis=vector::<3>(&row["axisDirection"])?.map(Range::exact);
        let axis_square=(0..3).fold(Range::exact(0.),|sum,k|sum.add(axis[k].square()));
        if !axis_square.defined||axis_square.low<=0.{return Err("E_EVIDENCE: independently nondegenerate radial interface axis".into());}
        let minimum=positive(&row["minimumRadialClearanceMetres"])?;
        let mut radial=|point:[Point;3],b:&mut Budget|->Result<[[Range;3];3]>{
            b.charge(256,c)?;
            if used>=maximum{return Err("E_LIMIT: complete radial interface triangle observation grant".into());}
            used+=1;
            let coords=point.map(|x|project(std::array::from_fn(|k|Range::exact(x[k]).sub(origin[k])),axis,axis_square));
            if coords.iter().flatten().any(|v|!v.defined){return Err("E_NUMERIC: directed original radial interface positions".into());}
            Ok(coords)
        };
        let mut outer=f64::INFINITY;let mut inner=0f64;let mut counts=[0usize;2];
        triangles(bore,&mut |points,b|{
            let projected=radial(points,b)?;
            outer=outer.min(minimum_support(projected,axis,axis_square,b,c)?);
            counts[0]+=1;
            Ok(())
        },b)?;
        triangles(shaft,&mut |points,b|{
            for point in radial(points,b)?{
                let s=(0..3).fold(Range::exact(0.),|sum,k|sum.add(point[k].square()));
                let r=interval::sqrt_range(s,b,c)?;
                if !r.defined{return Err("E_NUMERIC: full inner radial interface radius".into());}
                inner=inner.max(r.high);
            }
            counts[1]+=1;
            Ok(())
        },b)?;
        let gap=Range::exact(outer).sub(Range::exact(inner));
        if counts.contains(&0)||!gap.defined||gap.low<minimum{
            return Err(format!("E_EVIDENCE: radial clearance at least {minimum} m is not established by the actual component surfaces").into());
        }
        let labels=[&row["outerComponent"],&row["innerComponent"]];
        for label in labels{b.reserve(u64::try_from(label.as_str().unwrap_or("").len())?)?;}
        reports.push(json!({"outerComponent":row["outerComponent"],"innerComponent":row["innerComponent"],"triangleCounts":counts,
            "outerRadiusLowerMetres":outer,"innerRadiusUpperMetres":inner,"radialClearanceLowerMetres":gap.low,
            "requiredMinimumMetres":minimum,"scope":"static radial separation of every triangle about the same enrolled axis"}));
    }
    Ok(json!({"schema":"asterion.native-static-radial-interface-observation/1",
        "interfaces":reports,"triangleObservations":used,"continuousArticulationVerified":false}))
}

pub(super) fn native(asset:&Value,requirements:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let p=Policy::read(policy)?;
    let components=array(&asset["components"])?;
    if asset["lengthUnit"]!="m"||components.len()>p.components{return Err("E_SCOPE: actual world-metre radial interface geometry".into());}
    observe(&requirements["radialInterfaces"],components,p.pairs,|component,consume,b|{
        let part=&components[component];
        if !part["transform"].is_null(){return Err("E_SCOPE: radial interface requires materialized world positions".into());}
        let vertices=array(&part["vertices"])?;let faces=array(&part["triangles"])?;
        if vertices.len()>p.output_vertices||faces.len()>p.faces{return Err("E_LIMIT: actual radial interface surface extent".into());}
        for face in faces{
            let face=array(face)?;
            if face.len()!=3{return Err("E_BINDING: complete radial interface triangle".into());}
            let ids=[count(&face[0])?,count(&face[1])?,count(&face[2])?];
            if ids.iter().any(|i|*i>=vertices.len()){return Err("E_BINDING: complete radial interface triangle".into());}
            consume([vector(&vertices[ids[0]])?,vector(&vertices[ids[1]])?,vector(&vertices[ids[2]])?],b)?;
        }
        Ok(())
    },b,c)
}

#[cfg(test)]
mod future_radial_interface_fixtures{
    use super::*;
    #[test]
    fn actual_bore_mid_edge_clearance_is_not_the_corner_radius(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<25);
        let scope=json!([{"outerComponent":"bore","innerComponent":"pin","axisOriginMetres":[0.,0.,0.],
            "axisDirection":[0.,0.,2.],"minimumRadialClearanceMetres":0.003}]);
        let parts=[json!({"id":"bore"}),json!({"id":"pin"})];
        let observe_at=|bore:f64,b:&mut Budget|observe(&scope,&parts,2,
            |i,visit,b|if i==0{visit([[bore,-0.01,0.],[bore,0.01,0.],[bore,0.01,0.24]],b)}
            else{visit([[0.01,0.,0.],[0.006,0.006,0.],[0.01,0.,0.24]],b)},b,&c);
        let accepted=observe_at(0.014,&mut b).unwrap();
        let lower=number(&accepted["interfaces"][0]["radialClearanceLowerMetres"]).unwrap();
        assert!((0.0039..=0.004001).contains(&lower));
        let bad=observe_at(0.012,&mut b).unwrap_err();
        assert!(bad.to_string().contains("radial clearance"));
        let false_positive=observe(&scope,&parts,2,|i,visit,b|if i==0{
            // The projected triangle contains the signed axis, despite all
            // three corners being outside the pin.
            visit([[0.02,0.02,0.],[-0.02,0.02,0.],[0.,-0.02,0.24]],b)
        }else{visit([[0.01,0.,0.],[0.006,0.006,0.],[0.01,0.,0.24]],b)},&mut b,&c);
        assert!(false_positive.unwrap_err().to_string().contains("radial clearance"));
    }
}
