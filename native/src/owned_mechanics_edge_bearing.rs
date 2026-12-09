//! Two independently loaded original edge corners on one finite support
//! sheet. Their verified straight edge is the complete contact locus;
//! the two normal resultants do not identify a distributed pressure law.
use super::{BoundaryLaw,Budget,Path,Point,Range,Result,Segment,TimedLaw,Triangle,Value,bytes,
    contact_gap,correlated_narrow,dot,interval,json,real,size,vertex_face_anchors};
use std::sync::atomic::AtomicBool;

pub(in crate::owned_mechanics) const FINITE_COUPLED_EDGE_NORMAL_KIND:&str="exact-two-lane-original-edge-normal-resultant";
pub(in crate::owned_mechanics) const FINITE_COUPLED_EDGE_COULOMB_KIND:&str="exact-two-lane-original-edge-coulomb-resultant";
const SCOPE:&str="two distinct original corner resultants; intermediate geometric edge contact does not identify a pressure distribution";

pub(super) struct Bearing<'a>{
    chart:super::super::cartesian_face_slide::Chart,
    side:usize,
    coulomb:bool,
    lanes:[(&'a str,usize);2],
}
pub(super) fn admitted<'a>(program:&Value,laws:&[TimedLaw<'a>])->Option<Bearing<'a>>{
    if program["collision"]["allowSignedSimultaneousFiniteEdgeSeats"]!=true||
        program["continuous"]["forceBalance"]["requireFiniteLoadSupportWindows"]!=true{return None;}
    let [first,second]=laws else{return None;};
    if first.law.id==second.law.id{return None;}
    let read=|row:&TimedLaw<'a>|->Option<(BoundaryLaw<'a>,super::super::cartesian_face_slide::Chart,usize,usize)>{
        let law=row.law;
        if row.range!=[0.,1.]||law.transition_endpoint.is_some()||
            law.impact_rotation_chart.is_some()||law.rotating_deforming_bearing.is_some()||law.moving_edge_event.is_some(){
            return None;
        }
        let chart=law.moving_cartesian_face?;
        if chart.material_carrier(){return None;}
        let (side,corner,_)=vertex_face_anchors(law)?;
        (law.ordered_second_face==Some(1-side)).then_some((law,chart,side,corner))
    };
    let (a,chart,side,p)=read(first)?;
    let (z,other,z_side,q)=read(second)?;
    if p==q||side!=z_side||chart.axis!=other.axis||chart.sign!=other.sign||chart.direction!=other.direction||
        a.frictionless_finite_patch!=z.frictionless_finite_patch{return None;}
    let coulomb=!a.frictionless_finite_patch;
    if coulomb&&program["collision"]["allowSignedSimultaneousFiniteEdgeTraction"]!=true{return None;}
    let mut lanes=[(a.id,p),(z.id,q)];
    lanes.sort_unstable_by_key(|lane|lane.1);
    Some(Bearing{chart,side,coulomb,lanes})
}

struct Seat{weights:[Range;3],gradient:Vec<Range>}
struct Proof{rows:[Seat;2],remaining:usize,clear:Range,edge:Range,minor:([usize;2],Range)}
fn independent_minor(a:&[Range],z:&[Range],b:&mut Budget,c:&AtomicBool)->Result<Option<([usize;2],Range)>>{
    if a.len()!=z.len(){return Err("E_INVARIANT: original coupled edge covector extent".into());}
    for i in 0..a.len(){
        for j in i+1..a.len(){
            b.charge(32,c)?;
            let det=a[i].mul(z[j]).sub(a[j].mul(z[i]));
            if det.defined&&(det.low>0.||det.high<0.){return Ok(Some(([i,j],det)));}
        }
    }
    Ok(None)
}
fn observe_cell(model:&correlated_narrow::Source<'_>,state:&interval::State<'_>,bearing:&Bearing<'_>,coordinates:usize,
    program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Proof>>{
    let Some(cell)=model.enclose(state,program,b,c)?else{return Ok(None);};
    let side=bearing.side;let chart=bearing.chart;
    let [p,q]=bearing.lanes.map(|lane|lane.1);
    let remaining=3-p-q; // corner identities 0+1+2=3
    let body=3*side;
    let support=3*(1-side);
    let direction:Point=chart.direction().map(Range::exact);
    let norm=interval::sqrt_range(dot(direction,direction),b,c)?;
    if !norm.defined||norm.low<=0.{return Ok(None);}
    let clear=dot(direction,cell.coupled_corner_difference(support,body+remaining)).div(norm);
    let vector=cell.coupled_corner_difference(body+q,body+p);
    let edge=interval::sqrt_range(vector.into_iter().fold(Range::exact(0.),|sum,x|sum.add(x.square())),b,c)?;
    if !clear.defined||clear.low<=0.||!edge.defined||edge.low<=0.{return Ok(None);}
    let row=|v:usize,b:&mut Budget|->Result<Option<Seat>>{
        let Some(weights)=cell.sliding_fixed_normal_barycentric(side,v,chart.axis,chart.sign,b,c)?else{return Ok(None);};
        let Some(gradient)=model.fixed_normal_focal(side,v,chart,coordinates,state,program,b,c)?else{return Ok(None);};
        Ok(Some(Seat{weights,gradient}))
    };
    let (Some(a),Some(z))=(row(p,b)?,row(q,b)?)else{return Ok(None);};
    let Some(minor)=independent_minor(&a.gradient,&z.gradient,b,c)?else{return Ok(None);};
    Ok(Some(Proof{rows:[a,z],remaining,clear,edge,minor}))
}
fn bounds(value:Range)->[f64;2]{[value.low,value.high]}
fn witness(proof:Proof,bearing:&Bearing<'_>,ordered:[usize;2],window:[f64;2],depth:usize,
    b:&mut Budget)->Result<Value>{
    b.reserve(bytes(proof.rows[0].gradient.len(),256)?.checked_add(8192).ok_or("E_LIMIT: actual coupled edge certificate")?)?;
    let [body,support]=[ordered[bearing.side],ordered[1-bearing.side]];
    let lanes=proof.rows.into_iter().zip(bearing.lanes).map(|(row,(id,corner))|json!({
        "kind":if bearing.coulomb{FINITE_COUPLED_EDGE_COULOMB_KIND}else{FINITE_COUPLED_EDGE_NORMAL_KIND},"constraint":id,"actualTriangles":ordered,"parameter":window,
        "vertexTriangle":body,"faceTriangle":support,"vertexCorner":corner,
        "actualSourceClockFocalCoincidence":true,
        "actualSlidingFaceMaterialWeights":row.weights.map(bounds),
        "actualFixedWorldNormalDirection":bearing.chart.direction(),
        "lawUsesExplicitWorldNormalDirection":bearing.chart.direction.is_some(),
        "focalNormalGradientBounds":row.gradient.into_iter().map(bounds).collect::<Vec<_>>(),
        "forceNotYetProved":true
    })).collect::<Vec<_>>();
    Ok(json!({"parameter":window,"depth":depth,"classification":"proved-exact-two-lane-original-edge-bearing",
        "exactCoupledFiniteEdgeSupport":{
            "actualTriangles":ordered,"bodyTriangle":body,"supportTriangle":support,
            "originalCornerOrder":bearing.lanes.map(|lane|lane.1),"unsupportedCorner":proof.remaining,
            "remainingCornerPositiveNormalClearanceMetres":bounds(proof.clear),
            "contactEdgeLengthMetres":bounds(proof.edge),"independentNormalWorkMinor":{
                "coordinates":proof.minor.0,"determinant":bounds(proof.minor.1)},
            "scope":SCOPE,"pressureDistributionIdentified":false,
            "requiresCommonCoulombMaterialAndSlipReopening":bearing.coulomb,"lanes":lanes
        }}))
}

pub(super) fn observe(first:usize,second:usize,triangles:&[Triangle],sources:&[Value],path:&Path<'_>,time:f64,
    program:&Value,policy:&Value,bearing:Bearing<'_>,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let maximum=size(&policy["maximumIntervals"])?;let depth=size(&policy["maximumDepth"])?;
    let width=real(&policy["minimumParameterWidth"])?;
    if maximum==0||depth==0||depth>53||width<=0.||width>1.{return Err("E_TYPE: actual coupled finite edge proof partition".into());}
    if triangles[first].radius!=0.||triangles[second].radius!=0.||contact_gap(policy)?.is_some(){
        return Err("E_SCOPE: coupled edge lane proof admits actual zero-thickness finite source surfaces without a proximity substitute".into());
    }
    let coords=path.previous.len();
    let limit=size(&program["continuous"]["forceBalance"]["maximumCoordinates"])?;
    if coords<2||coords>limit{return Err("E_SCOPE: actual separate finite work coordinates outside their manifold grant".into());}
    let mut positions=[[&Value::Null;3];6];
    for (row,vertex) in positions.iter_mut().zip(triangles[first].vertices.into_iter().chain(triangles[second].vertices)){
        let p=sources[vertex]["position"].as_array().filter(|v|v.len()==3).ok_or("E_BINDING: original finite edge and support corners")?;
        *row=[&p[0],&p[1],&p[2]];
    }
    let model=correlated_narrow::Source::read_bound_positions(positions,size(&program["maximumExpressionDepth"])?,b,c)?;
    let capacity=maximum.checked_add(depth).and_then(|v|v.checked_add(1)).ok_or("E_LIMIT: coupled edge interval capacity")?;
    b.reserve(bytes(capacity,std::mem::size_of::<Value>())?
        .checked_add(bytes(depth+1,std::mem::size_of::<Segment>())?).ok_or("E_LIMIT: actual coupled edge partition")?)?;
    let mut pending=Vec::new();pending.try_reserve_exact(depth+1)?;
    let mut cells=Vec::new();cells.try_reserve_exact(capacity)?;
    pending.push(Segment{low:0.,high:1.,depth:0});
    let mut tested=0usize;let mut all_proved=true;let mut cursor=0.;
    while let Some(cell)=pending.pop(){
        b.charge(24,c)?;
        let proof=if tested<maximum{
            tested+=1;
            b.with_live_scope(|b|{
                let Some(model)=&model else{return Ok(None);};
                let u=Range::interval(cell.low,cell.high);
                let coordinate=|i|path.value(i,u,false);let velocity=|i|path.value(i,u,true);
                let state=interval::State{coordinate:&coordinate,velocity:&velocity,time:Some(Range::exact(time).add(u.mul(Range::exact(path.dt))))};
                for position in positions{
                    for term in position{if !interval::evaluate(term,&state,program,b,c)?.defined{return Ok(None);}}
                }
                observe_cell(model,&state,&bearing,coords,program,b,c)?
                    .map(|proof|witness(proof,&bearing,[first,second],[cell.low,cell.high],cell.depth,b)).transpose()
            })?
        }else{None};
        if proof.is_none()&&tested<maximum&&cell.depth<depth&&(cell.high-cell.low)>width{
            let mid=cell.low+(cell.high-cell.low)*0.5;
            if cell.low<mid&&mid<cell.high{
                pending.push(Segment{low:mid,high:cell.high,depth:cell.depth+1});
                pending.push(Segment{low:cell.low,high:mid,depth:cell.depth+1});
                continue;
            }
        }
        if cell.low!=cursor||cell.low>=cell.high{return Err("E_INVARIANT: actual coupled edge proof coverage gap".into());}
        cursor=cell.high;
        if let Some(value)=proof{let retained=super::super::held(&value,b,c)?;b.reserve(retained)?;cells.push(value);}
        else{
            b.reserve(1024)?;all_proved=false;
            cells.push(json!({"parameter":[cell.low,cell.high],"depth":cell.depth,"classification":"unresolved-actual-coupled-finite-edge-seat"}));
        }
    }
    if cursor!=1.{return Err("E_INVARIANT: actual coupled edge proof lacks full clock coverage".into());}
    b.reserve(2048)?;
    Ok(json!({"triangles":[first,second],"intervals":cells,"coverageComplete":true,
        "parameter":[0.,1.],"testedTemporalCells":tested,"state":if all_proved{"proved"}else{"unresolved"}}))
}

fn read_range(value:&Value)->Result<Range>{
    let row=value.as_array().filter(|v|v.len()==2).ok_or("E_INVARIANT: actual coupled edge directed bounds")?;
    Ok(Range::interval(real(&row[0])?,real(&row[1])?))
}
pub(in crate::owned_mechanics) fn coupled_lanes<'a>(cell:&'a Value,pair:&Value,b:&mut Budget,c:&AtomicBool)->Result<&'a[Value]>{
    let patch=&cell["exactCoupledFiniteEdgeSupport"];
    if patch.is_null(){return Ok(&[]);}
    b.charge(96,c)?;
    if cell["classification"]!="proved-exact-two-lane-original-edge-bearing"||!cell["exactFiniteLoadSupport"].is_null()||
        patch["actualTriangles"]!=pair["triangles"]||patch["scope"]!=SCOPE||patch["pressureDistributionIdentified"]!=false{
        return Err("E_INVARIANT: actual coupled edge provenance and independent collision cell".into());
    }
    let kind=match patch["requiresCommonCoulombMaterialAndSlipReopening"].as_bool(){
        Some(true)=>FINITE_COUPLED_EDGE_COULOMB_KIND,
        Some(false)=>FINITE_COUPLED_EDGE_NORMAL_KIND,
        None=>return Err("E_INVARIANT: actual two-lane material law kind".into()),
    };
    let body=&patch["bodyTriangle"];let support=&patch["supportTriangle"];
    if body==support||[body,support].into_iter().any(|v|v!=&pair["triangles"][0]&&v!=&pair["triangles"][1]){
        return Err("E_INVARIANT: actual paired finite body and support for both seats".into());
    }
    let lanes=patch["lanes"].as_array().filter(|v|v.len()==2).ok_or("E_INVARIANT: two actual distinct source seats")?;
    let corners=&patch["originalCornerOrder"];
    let [p,q,r]=[size(&corners[0])?,size(&corners[1])?,size(&patch["unsupportedCorner"])?];
    let edge=read_range(&patch["contactEdgeLengthMetres"])?;
    let gap=read_range(&patch["remainingCornerPositiveNormalClearanceMetres"])?;
    if !(p<q&&q<3&&r<3&&r!=p&&r!=q&&edge.defined&&edge.low>0.&&gap.defined&&gap.low>0.)||
        lanes[0]["constraint"]==lanes[1]["constraint"]{
        return Err("E_INVARIANT: exact edge incidence cannot duplicate a physical load feature".into());
    }
    let minor=&patch["independentNormalWorkMinor"];
    let [i,j]=[size(&minor["coordinates"][0])?,size(&minor["coordinates"][1])?];
    let mut columns=[[Range::exact(0.);2];2];
    let mut direction=None;let mut explicit=None;let mut n=None;
    for (k,lane) in lanes.iter().enumerate(){
        let gradient=lane["focalNormalGradientBounds"].as_array().filter(|v|i<j&&j<v.len()).ok_or("E_INVARIANT: two actual source work covectors")?;
        if n.replace(gradient.len()).is_some_and(|prior|prior!=gradient.len())||
            size(&lane["vertexCorner"])?!=[p,q][k]||lane["kind"]!=kind||
            &lane["vertexTriangle"]!=body||&lane["faceTriangle"]!=support||lane["actualTriangles"]!=pair["triangles"]||
            lane["parameter"]!=cell["parameter"]||lane["actualSourceClockFocalCoincidence"]!=true||lane["forceNotYetProved"]!=true||
            lane["constraint"].as_str().is_none_or(str::is_empty){
            return Err("E_INVARIANT: actual coupled edge seat row does not match signed original feature".into());
        }
        let world=lane["actualFixedWorldNormalDirection"].as_array().filter(|v|v.len()==3).ok_or("E_INVARIANT: exact shared finite support direction")?;
        let current=[real(&world[0])?,real(&world[1])?,real(&world[2])?];
        let mode=lane["lawUsesExplicitWorldNormalDirection"].as_bool().ok_or("E_INVARIANT: actual exact support normal law chart")?;
        if current==[0.;3]||direction.replace(current).is_some_and(|value|value!=current)||
            explicit.replace(mode).is_some_and(|value|value!=mode){
            return Err("E_INVARIANT: both genuine edge normal lanes require the same nonzero original support orientation".into());
        }
        let weights=lane["actualSlidingFaceMaterialWeights"].as_array().filter(|v|v.len()==3).ok_or("E_INVARIANT: finite edge corner directed face material weights")?;
        for weight in weights{
            let w=read_range(weight)?;
            if !w.defined||w.low<=0.||w.high>=1.{return Err("E_INVARIANT: actual edge endpoint outside finite support".into());}
        }
        columns[k]=[read_range(&gradient[i])?,read_range(&gradient[j])?];
    }
    let det=columns[0][0].mul(columns[1][1]).sub(columns[0][1].mul(columns[1][0]));
    let claimed=read_range(&minor["determinant"])?;
    if !det.defined||det.low<=0.&&det.high>=0.||!claimed.defined||det.low!=claimed.low||det.high!=claimed.high{
        return Err("E_INVARIANT: exact independently readable coupled normal work rank".into());
    }
    Ok(lanes)
}
pub(in crate::owned_mechanics) fn coupled_seat_matches_cell(seat:&Value,cell:&Value,pair:&Value,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    Ok(coupled_lanes(cell,pair,b,c)?.iter().any(|member|std::ptr::eq(seat,member)))
}
