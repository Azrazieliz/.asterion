//! Independently measured flat moving bed patches over a stated stationary
//! datum. A cell free surface is horizontal and shared by two submerged
//! subareas. Crossing a local wet/dry front is not represented by this law.
use super::*;

pub(super) struct Patch{pub cell:usize,pub fraction:f64,triangles:Vec<usize>}
pub(super) fn read(raw:&Value,cells:usize,maximum_triangles:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Patch>>{
    if raw["stationaryRemainderAtOriginalDatum"]!=true{return Err("E_SCOPE: stated stationary partial-floor complement".into());}
    let rows=array(&raw["patches"])?;
    if rows.is_empty()||rows.len()>cells{return Err("E_LIMIT: actual partial cell footprint population".into());}
    b.reserve(bytes(rows.len(),192)?)?;
    let(mut used,mut faces)=(BTreeSet::new(),BTreeSet::new());
    let mut out=Vec::with_capacity(rows.len());
    for r in rows{
        b.charge(42,c)?;
        let cell=size(&r["cell"])?;
        let fraction=real(&r["areaFraction"])?;
        let raw=array(&r["triangles"])?;
        if cell>=cells||fraction<=0.||fraction>=1.||raw.is_empty()||raw.len()>maximum_triangles||!used.insert(cell){
            return Err("E_SCOPE: unique, strictly partial hydraulic cell and actual original patch faces".into());
        }
        b.reserve(bytes(raw.len(),96)?)?;
        let mut triangles=Vec::with_capacity(raw.len());
        for tri in raw{
            b.charge(21,c)?;
            let id=size(tri)?;
            if !faces.insert(id){return Err("E_BINDING: duplicated original partial-floor geometry".into());}
            triangles.push(id);
        }
        out.push(Patch{cell,fraction,triangles});
    }
    Ok(out)
}

pub(super) fn locate(body:&Body,map:&BTreeMap<(&str,usize),&Value>,vertices:&[Value],q:&[f64],axes:[usize;2],vertical:usize,
    origin:[f64;2],spacing:[f64;2],columns:usize,base:&[f64],b:&mut Budget,c:&AtomicBool)->Result<()>{
    for patch in &body.partial_faces{
        b.with_live_scope(|b|{
            b.reserve(bytes(patch.triangles.len(),192)?)?;
            let plane=base[patch.cell]+body.entry.offset;
            let mut selected=Vec::with_capacity(patch.triangles.len());
            for &id in &patch.triangles{
                let face=map.get(&(body.name.as_str(),id)).ok_or("E_BINDING: original partial moving floor face is missing")?;
                if real(&face["thickness"])?!=0.{return Err("E_UNIDENTIFIED: planar impermeable partial patch thickness".into());}
                selected.push(project_footprint(body,face,vertices,q,axes,vertical,b,c)?
                    .filter(|v|v.1==[plane;3]).ok_or("E_BINDING: original partial floor plane mismatch")?.0);
            }
            footprint::prove_fraction(&selected,patch.cell,patch.fraction,base.len(),columns,origin,spacing,b,c)?;
            let ids=patch.triangles.iter().copied().collect::<BTreeSet<_>>();
            for (&(name,index),&face) in map{
                b.charge(19,c)?;
                if name!=body.name||ids.contains(&index){continue;}
                let Some((projected,elevations))=project_footprint(body,face,vertices,q,axes,vertical,b,c)?else{continue;};
                if elevations==[plane;3]{footprint::reject_extra_in_cell(projected,patch.cell,columns,origin,spacing,b,c)?;}
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub(super) fn stable_clock(p:&Plan,g:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let e=Range::exact;
    let factor=e(p.area).mul(e(p.density)).mul(e(g));
    let mut time=p.step;
    for body in &p.bodies{
        let mut slope=e(0.);
        for patch in &body.partial_faces{
            b.charge(22,c)?;
            slope=slope.add(factor.mul(e(patch.fraction)).mul(e(1.).sub(e(patch.fraction))));
        }
        if !slope.defined{return Err("E_NUMERIC: valid hydrostatic partial-floor depth slope".into());}
        if slope.high>0.{
            // The midpoint matrix subtracts dt²*slope/4. Keep at least
            // half the positive body inertia even before link stiffness.
            let ratio=e(2.).mul(e(body.mass)).div(e(slope.high));
            let grant=interval::sqrt_range(ratio,b,c)?;
            if !grant.defined||grant.low<=0.{return Err("E_NUMERIC: partial-floor midpoint stable clock".into());}
            time=time.min(grant.low);
        }
    }
    Ok(time)
}
pub(super) fn load(p:&Plan,body:&Body,state:State,water:&[[f64;4]],gravity:f64,b:&mut Budget,c:&AtomicBool)->Result<(f64,f64)>{
    if body.partial_faces.is_empty(){
        let mut depth=0.;
        for &(cell,_) in &body.faces{b.charge(6,c)?;depth+=water[cell][0];}
        return Ok((p.density*gravity*p.area*depth,0.));
    }
    let mut pressure=0.;
    let mut slope=0.;
    let factor=p.area*p.density*gravity;
    for &(cell,_) in &body.faces{
        b.charge(20,c)?;
        let fraction=p.fraction(cell);
        let wet=water[cell][0]-(1.-fraction)*state.offset;
        pressure+=factor*fraction*wet;
        slope+=factor*fraction*(1.-fraction);
    }
    if !pressure.is_finite()||!slope.is_finite()||pressure<0.||slope<0.||factor<=0.{
        return Err("E_NUMERIC: finite physical partial-floor pressure and depth derivative".into());
    }
    Ok((pressure,slope))
}

#[derive(Clone,Copy)]
pub(super) struct Ledger{count:usize,moving:f64,stationary:f64,maximum_volume_residual:f64}
impl Ledger{
    pub(super) fn new()->Self{Self{count:0,moving:f64::MAX,stationary:f64::MAX,maximum_volume_residual:0.}}
}
pub(super) fn observe(p:&Plan,cell:usize,depth:f64,old:State,new:State,g:f64,dt:f64,record:&mut Ledger,
    b:&mut Budget,c:&AtomicBool)->Result<(Range,Range,Range)>{
    b.charge(136,c)?;
    let e=Range::exact;
    let f=p.fraction(cell);
    let z=p.base[cell];
    let section=|s:State|{
        let moving=z+s.offset;
        let effective=z+f*s.offset;
        let head=e(effective).add(e(depth));
        (head.sub(e(moving)),head.sub(e(z)),moving,effective)
    };
    let(a,b0,p0,z0)=section(old);
    let(d,b1,p1,z1)=section(new);
    // Linear displacement within the split midpoint half-step and one
    // fixed volume/free-surface plane per cell make both local depths
    // affine. Strictly wet endpoints prove no unresolved interior front.
    if [a,b0,d,b1].iter().any(|r|!r.defined||r.low<=0.){
        return Err("E_UNIDENTIFIED: partial-floor subarea reaches a continuous wet/dry boundary".into());
    }
    let area=e(p.area).mul(e(f));
    let load=e(p.density).mul(e(g)).mul(area).mul(e(0.5).mul(a.add(d)));
    let displacement=e(p1).sub(e(p0));
    let volume=area.mul(displacement);
    let mean_volume=e(p.area).mul(e(z1).sub(e(z0)));
    let closure=volume.sub(mean_volume);
    let residual=closure.low.abs().max(closure.high.abs());
    let work=load.mul(displacement);
    let reaction=load.neg().mul(e(dt));
    if [work,reaction,volume,closure].iter().any(|x|!x.defined)||residual>p.volume_limit{
        return Err("E_EVIDENCE: partial moving-floor volume and pressure-work closure".into());
    }
    record.count=record.count.checked_add(1).ok_or("E_LIMIT: partial hydraulic observation population")?;
    record.moving=record.moving.min(a.low.min(d.low));
    record.stationary=record.stationary.min(b0.low.min(b1.low));
    record.maximum_volume_residual=record.maximum_volume_residual.max(residual);
    Ok((volume,work,reaction))
}

pub(super) fn receipt(p:&Plan,l:Ledger,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.reserve(3072)?;
    let mut patches=Vec::new();
    for body in &p.bodies{
        for wall in &body.partial_faces{
            b.reserve(bytes(wall.triangles.len(),72)?.checked_add(1024).ok_or("E_LIMIT: retained partial-floor footprint proof")?)?;
            b.charge(bytes(wall.triangles.len(),8)?.checked_add(30).ok_or("E_LIMIT: retained partial-floor source coverage")?,c)?;
            patches.push(json!({"component":body.name,"cell":wall.cell,"areaFraction":wall.fraction,"triangles":wall.triangles}));
        }
    }
    Ok(json!({"schema":"asterion.native-partial-hydrostatic-bottom-observation/1",
        "observedPatchHalfUpdates":l.count,"minimumMovingSubareaDepthMetres":l.moving,
        "minimumStationarySubareaDepthMetres":l.stationary,"maximumSubcellVolumeResidualCubicMetres":l.maximum_volume_residual,
        "maximumAllowedVolumeResidualCubicMetres":p.volume_limit,"exactPatchAreaBindings":patches,
        "law":"hydrostatic shared cell free surface; both native subareas strictly wet; stationary remainder at authored datum; lateral flux uses equivalent mean bed"}))
}
pub(super) fn bind(receipt:&Value,config:&Value,steps:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let mut count=0usize;
    for body in array(&config["movingBottomCoupling"]["bodies"])?{
        if !body["partialFootprint"].is_null(){
            count=count.checked_add(array(&body["partialFootprint"]["patches"])?.len()).ok_or("E_LIMIT: retained partial hydrostatic patch population")?;
        }
    }
    if count==0{
        if !receipt.is_null(){return Err("E_BINDING: no admitted partial hydraulic patch".into());}
        return Ok(());
    }
    let limit=real(&config["maximumVolumeResidualCubicMetres"])?;
    let samples=count.checked_mul(steps).and_then(|n|n.checked_mul(2)).ok_or("E_LIMIT: retained partial hydraulic half updates")?;
    let rows=array(&receipt["exactPatchAreaBindings"])?;
    let residual=real(&receipt["maximumSubcellVolumeResidualCubicMetres"])?;
    if receipt["schema"]!="asterion.native-partial-hydrostatic-bottom-observation/1"||rows.len()!=count
        ||size(&receipt["observedPatchHalfUpdates"])?!=samples||residual<0.||residual>limit
        ||real(&receipt["maximumAllowedVolumeResidualCubicMetres"])?!=limit
        ||real(&receipt["minimumMovingSubareaDepthMetres"])?<=0.||real(&receipt["minimumStationarySubareaDepthMetres"])?<=0.{
        return Err("E_BINDING: retained partial hydrostatic split population or conservation policy".into());
    }
    let mut matching=rows.iter();
    for body in array(&config["movingBottomCoupling"]["bodies"])?{
        if body["partialFootprint"].is_null(){continue;}
        for r in array(&body["partialFootprint"]["patches"])?{
            b.charge(28,c)?;
            let actual=matching.next().ok_or("E_BINDING: original partial patch coverage")?;
            if actual["component"]!=body["component"]||["cell","areaFraction","triangles"].iter().any(|&n|actual[n]!=r[n]){
                return Err("E_BINDING: retained original actual partial-floor area and face identities".into());
            }
        }
    }
    Ok(())
}
pub(super) fn merge(before:&mut Value,after:&Value)->Result<()>{
    for key in ["schema","law","exactPatchAreaBindings","maximumAllowedVolumeResidualCubicMetres"]{
        if before[key]!=after[key]{return Err("E_BINDING: shared partial moving floor proof".into());}
    }
    before["observedPatchHalfUpdates"]=json!(size(&before["observedPatchHalfUpdates"])?.checked_add(size(&after["observedPatchHalfUpdates"])?)
        .ok_or("E_LIMIT: staged partial moving floor observation population")?);
    for key in ["minimumMovingSubareaDepthMetres","minimumStationarySubareaDepthMetres"]{
        before[key]=json!(real(&before[key])?.min(real(&after[key])?));
    }
    before["maximumSubcellVolumeResidualCubicMetres"]=json!(real(&before["maximumSubcellVolumeResidualCubicMetres"])?
        .max(real(&after["maximumSubcellVolumeResidualCubicMetres"])?));
    Ok(())
}
