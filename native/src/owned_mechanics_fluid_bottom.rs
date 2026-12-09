//! Reciprocal vertical displacement by actual rigid moving bottom panels.
//! The Saint-Venant cell stores fluid depth above the moving impermeable
//! bottom. Hydrostatic pressure is integrated over the independently
//! recovered original panel areas, not inferred from a tracer drag law.
//! Split transport/pressure work preserves water and dye mass. This is a
//! hydrostatic moving-boundary model, not a three-dimensional inertial fluid.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
use interval::Range;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct State{pub offset:f64,pub velocity:f64}
impl State{
    fn read(v:&Value)->Result<Self>{Ok(Self{offset:real(&v["offsetMetres"])?,velocity:real(&v["velocityMetresPerSecond"])?})}
    fn wire(self)->Value{json!({"offsetMetres":self.offset,"velocityMetresPerSecond":self.velocity})}
}
pub(super) struct Resume<'a>{pub states:&'a Value,pub original_coordinates:&'a [Value]}
struct Body{
    name:String,mass:f64,force:f64,entry:State,coordinates:Vec<(usize,f64)>,
    faces:Vec<(usize,[usize;2])>,vertices:BTreeMap<usize,[usize;3]>,
}
pub(super) struct Plan{
    bodies:Vec<Body>,density:f64,step:f64,travel:f64,impulse_limit:f64,work_limit:f64,
    total_work_limit:f64,axis:usize,base:Vec<f64>,area:f64,
}
impl Plan{
    pub(super) fn read(input:&Value,axis:usize,bindings:&[Value],q:&[f64],v:&[f64],
        resume:Option<Resume<'_>>,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let config=&input["channel"];let raw=&config["movingBottomCoupling"];
        if raw.is_null(){if resume.is_some(){return Err("E_BINDING: unauthored moving bottom frontier".into());}return Ok(None);}
        if raw["schema"]!="asterion.native-reciprocal-moving-bottom/1"||input["periodic"]!=false||
            config["grid"].is_null()||config["energyVerification"].is_null()||config["momentumVerification"].is_null(){
            return Err("E_SCOPE: moving bottom needs actual grid and independent fluid energy and momentum laws; periodic body closure is not established".into());
        }
        let density=real(&raw["liquidDensityKgPerCubicMetre"])?;
        let step=real(&raw["maximumStepSeconds"])?;
        let travel=real(&raw["maximumBottomTravelMetresPerSubstep"])?;
        let impulse_limit=real(&raw["maximumImpulseResidualNewtonSeconds"])?;
        let work_limit=real(&raw["maximumWorkResidualJoules"])?;
        let total_work_limit=real(&raw["maximumCumulativeWorkResidualJoules"])?;
        if [density,step,travel,impulse_limit,work_limit,total_work_limit].into_iter().any(|x|x<=0.){
            return Err("E_SCOPE: explicit positive reciprocal moving-bottom work, clock and physical parameters".into());
        }
        let cells=array(&config["initialState"])?.len();
        let rows=array(&raw["bodies"])?.len();
        if rows==0||rows>cells{return Err("E_LIMIT: actual moving-bottom body population".into());}
        let targets=array(&config["coordinateTargets"])?;
        b.reserve(bytes(cells,128)?.checked_add(bytes(bindings.len(),192)?).and_then(|v|v.checked_add(bytes(rows,512).ok()?))
            .ok_or("E_LIMIT: original moving-bottom incidence")?)?;
        let mut base=vec![None;cells];
        for row in targets{
            b.charge(32,c)?;
            let cell=size(&row["cell"])?;let h=real(&row["bedLevelMetres"])?;
            let slot=base.get_mut(cell).ok_or("E_BINDING: original moving-bottom cell")?;
            if slot.is_some_and(|x|x!=h){return Err("E_BINDING: contradictory original bed".into());}*slot=Some(h);
        }
        let base=base.into_iter().collect::<Option<Vec<_>>>().ok_or("E_BINDING: complete original bottom datum")?;
        let mut names=BTreeSet::new();let mut used=BTreeSet::new();let mut bodies=Vec::new();
        let original=resume.as_ref().map(|r|r.original_coordinates);
        if original.is_some_and(|r|r.len()!=q.len())||resume.as_ref().is_some_and(|r|r.states.as_array().is_none_or(|a|a.len()!=rows)){
            return Err("E_BINDING: exact recovered original moving-bottom population".into());
        }
        for (i,row) in array(&raw["bodies"])?.iter().enumerate(){
            b.charge(96,c)?;
            let name=row["component"].as_str().filter(|x|!x.is_empty()).ok_or("E_BINDING: original moving bottom component")?;
            if config["component"]==name||config["immersedParticle"]["component"]==name||!names.insert(name){
                return Err("E_BINDING: exclusive native moving bottom body".into());
            }
            let mass=real(&row["massKg"])?;let force=real(&row["externalForceNewtons"])?;
            if mass<=0.{return Err("E_SCOPE: actual finite moving bottom mass".into());}
            let restored=if let Some(r)=&resume{
                if r.states[i]["component"]!=name{return Err("E_BINDING: recovered moving bottom identity".into());}
                Some(State::read(&r.states[i])?)
            }else{None};
            let mut coordinates=Vec::new();let mut vertices=BTreeMap::new();let mut speed=None;
            for (at,bind) in bindings.iter().enumerate(){
                b.charge(16,c)?;if bind["id"]!=name{continue;}
                let k=size(&bind["axis"])?;
                if bind["kind"]!="component"||bind["frame"]!="world"||bind["unit"]!="m"||k>=3{
                    return Err("E_BINDING: complete actual moving bottom world coordinates".into());
                }
                let index=size(&bind["vertex"])?;let slots=vertices.entry(index).or_insert([usize::MAX;3]);
                if slots[k]!=usize::MAX{return Err("E_BINDING: duplicate original body coordinate".into());}slots[k]=at;
                let origin=if let Some(r)=original{real(&r[at])?}else{q[at]};
                if k==axis{
                    if let Some(state)=restored{if q[at]!=origin+state.offset{return Err("E_BINDING: recovered native bottom pose differs from physical frontier".into());}}
                    else if speed.replace(v[at]).is_some_and(|s|s!=v[at]){return Err("E_BINDING: rigid body vertices require one initial vertical speed".into());}
                    coordinates.push((at,origin));
                }else if q[at]!=origin||v[at]!=0.{return Err("E_BINDING: actual moving bottom has nonvertical body movement".into());}
            }
            if vertices.is_empty()||vertices.values().any(|slots|slots.contains(&usize::MAX)){
                return Err("E_BINDING: actual complete XYZ moving bottom mesh bindings".into());
            }
            let entry=restored.unwrap_or(State{offset:0.,velocity:speed.unwrap_or(0.)});
            let mut faces=Vec::new();let mut triangle_ids=BTreeSet::new();
            for cell in array(&row["cellFaces"])?{
                b.charge(64,c)?;
                let at=size(&cell["cell"])?;
                let tri=array(&cell["triangles"])?;
                if at>=cells||tri.len()!=2||!used.insert(at){return Err("E_BINDING: distinct full-cell moving bottom incidence".into());}
                let pair=[size(&tri[0])?,size(&tri[1])?];
                if !triangle_ids.insert(pair[0])||!triangle_ids.insert(pair[1]){return Err("E_BINDING: repeated original moving bottom triangle".into());}
                faces.push((at,pair));
            }
            if faces.is_empty(){return Err("E_BINDING: original moving bottom needs actual full-cell faces".into());}
            bodies.push(Body{name:name.into(),mass,force,entry,coordinates,faces,vertices});
        }
        Ok(Some(Self{bodies,density,step,travel,impulse_limit,work_limit,total_work_limit,axis,base,area:0.}))
    }
    pub(super) fn owns(&self,id:&Value)->bool{self.bodies.iter().any(|p|id==p.name)}
    pub(super) fn locate(&mut self,geometry:&Value,q:&[f64],origin:[f64;2],spacing:[f64;2],columns:usize,
        b:&mut Budget,c:&AtomicBool)->Result<()>{
        self.area=spacing[0]*spacing[1];
        if !self.area.is_finite()||self.area<=0.||columns==0{return Err("E_NUMERIC: moving bottom actual cell area".into());}
        let axes=(0..3).filter(|k|*k!=self.axis).collect::<Vec<_>>();
        let source_vertices=array(&geometry["vertices"])?;let source_triangles=array(&geometry["triangles"])?;
        b.with_live_scope(|b|{
            b.reserve(bytes(source_vertices.len(),96)?.checked_add(bytes(source_triangles.len(),96)?).ok_or("E_LIMIT: actual moving bottom mesh index")?)?;
            let mut triangle_map=BTreeMap::new();
            for row in source_triangles{
                b.charge(32,c)?;
                let name=row["source"]["component"].as_str().ok_or("E_BINDING: actual collision mesh component")?;
                if self.bodies.iter().any(|p|p.name==name)&&triangle_map.insert((name,size(&row["source"]["triangle"])?),row).is_some(){
                    return Err("E_BINDING: duplicate original moving body triangle".into());
                }
            }
            for body in &self.bodies{
                let mut seen=BTreeSet::new();
                for row in source_vertices{
                    b.charge(32,c)?;if row["source"]["component"]!=body.name{continue;}
                    let vertex=size(&row["source"]["vertex"])?;
                    let slots=body.vertices.get(&vertex).ok_or("E_BINDING: unbound actual moving bottom vertex")?;
                    let p=array(&row["position"])?;
                    if p.len()!=3||!seen.insert(vertex){return Err("E_BINDING: exact moving bottom collision vertex incidence".into());}
                    for k in 0..3{if p[k]["op"]!="coordinate"||size(&p[k]["index"])?!=slots[k]{
                        return Err("E_BINDING: moving bottom collision geometry must track the actual native coordinate".into());
                    }}
                }
                if seen.len()!=body.vertices.len(){return Err("E_BINDING: moving body collision mesh omits native vertices".into());}
                for &(cell,pair) in &body.faces{
                    let center=[origin[0]+(cell%columns)as f64*spacing[0],origin[1]+(cell/columns)as f64*spacing[1]];
                    let limits=[[center[0]-0.5*spacing[0],center[0]+0.5*spacing[0]],[center[1]-0.5*spacing[1],center[1]+0.5*spacing[1]]];
                    let bed=self.base[cell]+body.entry.offset;let mut masks=[0u8;2];
                    for (i,triangle) in pair.into_iter().enumerate(){
                        let face=triangle_map.get(&(body.name.as_str(),triangle)).ok_or("E_BINDING: actual original moving bottom face missing")?;
                        let ids=array(&face["vertices"])?;
                        if ids.len()!=3||real(&face["thickness"])?!=0.{return Err("E_BINDING: actual impermeable moving bottom face".into());}
                        for id in ids{
                            b.charge(64,c)?;
                            let v=source_vertices.get(size(id)?).ok_or("E_BINDING: original bottom vertex ordinal")?;
                            if v["source"]["component"]!=body.name{return Err("E_BINDING: moving bottom face crosses body authority".into());}
                            let slots=body.vertices.get(&size(&v["source"]["vertex"])?).ok_or("E_BINDING: original bottom vertex slots")?;
                            if q[slots[self.axis]]!=bed{return Err("E_BINDING: moving boundary must coincide with the actual cell bed".into());}
                            let mut bit=0;
                            for k in 0..2{
                                let value=q[slots[axes[k]]];
                                if value==limits[k][1]{bit|=1<<k;}else if value!=limits[k][0]{return Err("E_BINDING: moving bottom does not exactly cover a physical cell corner".into());}
                            }
                            masks[i]|=1<<bit;
                        }
                    }
                    if masks.iter().any(|m|m.count_ones()!=3)||(masks[0]|masks[1])!=15||![6,9].contains(&(masks[0]&masks[1])){
                        return Err("E_BINDING: actual moving bottom faces must partition the full cell without overlap".into());
                    }
                }
            }
            Ok(())
        })
    }
    pub(super) fn entry(&self)->Vec<State>{self.bodies.iter().map(|p|p.entry).collect()}
    pub(super) fn states(&self,states:&[State])->Value{
        json!(self.bodies.iter().zip(states).map(|(p,s)|{
            let mut row=s.wire();row["component"]=json!(p.name);row}).collect::<Vec<_>>())
    }
    pub(super) fn beds(&self,states:&[State])->Result<Vec<f64>>{
        if states.len()!=self.bodies.len(){return Err("E_BINDING: moving bottom state population".into());}
        let mut result=self.base.clone();
        for (p,s) in self.bodies.iter().zip(states){for &(cell,_) in &p.faces{result[cell]+=s.offset;}}
        if result.iter().any(|x|!x.is_finite()){return Err("E_NUMERIC: actual moving liquid bed".into());}Ok(result)
    }
    pub(super) fn project(&self,states:&Value,output:&mut[f64],b:&mut Budget,c:&AtomicBool)->Result<()>{
        let rows=array(states)?;
        if rows.len()!=self.bodies.len(){return Err("E_BINDING: solved moving body population".into());}
        for (p,s) in self.bodies.iter().zip(rows){
            if s["component"]!=p.name{return Err("E_BINDING: solved actual moving body identity".into());}
            let s=State::read(s)?;
            for &(at,origin) in &p.coordinates{
                b.charge(16,c)?;
                let q=origin+s.offset;if !q.is_finite(){return Err("E_NUMERIC: actual moving body world pose".into());}
                output[at]=q;
            }
        }
        Ok(())
    }
    pub(super) fn substep(&self,states:&[State],water:&[[f64;4]],gravity:f64,remaining:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
        let mut dt=self.step.min(remaining);
        let mut volume=Range::exact(0.);
        for row in water{b.charge(16,c)?;volume=volume.add(Range::exact(row[0]).mul(Range::exact(self.area)));}
        for (p,s) in self.bodies.iter().zip(states){
            b.charge(64,c)?;
            // All the liquid volume is a conservative upper pressure-force
            // bound even if transport moves water into this body's cells.
            let a=Range::exact(p.force.abs()).add(Range::exact(self.density).mul(Range::exact(gravity)).mul(volume))
                .div(Range::exact(p.mass));
            if !a.defined{return Err("E_NUMERIC: actual bottom acceleration bound".into());}
            let speed=Range::exact(s.velocity.abs()).add(a.mul(Range::exact(remaining)));
            if !speed.defined{return Err("E_NUMERIC: actual bottom speed bound".into());}
            if speed.high>0.{dt=dt.min(self.travel/speed.high);}
        }
        Ok(dt)
    }
    pub(super) fn half(&self,states:&mut[State],water:&[[f64;4]],gravity:f64,dt:f64,ledger:&mut Ledger,b:&mut Budget,c:&AtomicBool)->Result<()>{
        if !dt.is_finite()||dt<=0.{return Err("E_NUMERIC: positive moving boundary half-step clock".into());}
        let e=Range::exact;
        let pressure_factor=e(self.density).mul(e(gravity)).mul(e(self.area));
        let dt_range=e(dt);
        for (p,s) in self.bodies.iter().zip(states){
            let mut depth=0.;let mut independent=Range::exact(0.);
            for &(cell,_) in &p.faces{
                b.charge(64,c)?;
                let h=water[cell][0];
                if !h.is_finite()||h<0.{return Err("E_NUMERIC: actual depth over moving boundary".into());}
                depth+=h;independent=independent.add(e(h));
            }
            let pressure=self.density*gravity*self.area*depth;
            let load=p.force-pressure;let a=load/p.mass;
            let next_v=s.velocity+dt*a;
            let next_q=s.offset+dt*0.5*(s.velocity+next_v);
            if !next_v.is_finite()||!next_q.is_finite(){return Err("E_NUMERIC: actual moving bottom state".into());}
            let shift=e(next_q).sub(e(s.offset));let independent_pressure=pressure_factor.mul(independent);
            let reaction=independent_pressure.neg().mul(dt_range);
            let impulse=e(p.mass).mul(e(next_v).sub(e(s.velocity))).sub(e(p.force).mul(dt_range).add(reaction));
            let mut liquid_work=Range::exact(0.);let mut volume=Range::exact(0.);
            for &(cell,_) in &p.faces{
                b.charge(96,c)?;
                // Independently use the represented actual elevations,
                // rather than the solver's nominal rigid displacement.
                let old=self.base[cell]+s.offset;let new=self.base[cell]+next_q;
                let bed_shift=e(new).sub(e(old));
                volume=volume.add(e(self.area).mul(bed_shift));
                liquid_work=liquid_work.add(pressure_factor.mul(e(water[cell][0])).mul(bed_shift));
            }
            let kinetic=e(0.5).mul(e(p.mass)).mul(e(next_v).square().sub(e(s.velocity).square()));
            let work=kinetic.add(liquid_work).sub(e(p.force).mul(shift));
            let max=|r:Range|r.low.abs().max(r.high.abs());
            if !shift.defined||max(shift)>self.travel||!impulse.defined||max(impulse)>self.impulse_limit||
                !work.defined||max(work)>self.work_limit||!volume.defined||!liquid_work.defined||!reaction.defined{
                return Err("E_EVIDENCE: independent moving-bottom displacement, impulse or exchanged energy residual exceeds its grant".into());
            }
            ledger.pressure_impulse=ledger.pressure_impulse.add(reaction);
            ledger.liquid_work=ledger.liquid_work.add(liquid_work);
            ledger.displaced=ledger.displaced.add(volume);
            ledger.error=ledger.error.add(e(max(work)));
            ledger.max_impulse=ledger.max_impulse.max(max(impulse));
            if !ledger.error.defined||ledger.error.high>self.total_work_limit||
                [ledger.pressure_impulse,ledger.liquid_work,ledger.displaced].iter().any(|r|!r.defined){
                return Err("E_EVIDENCE: cumulative actual reciprocal moving-bottom work".into());
            }
            ledger.half_updates=ledger.half_updates.checked_add(1).ok_or("E_LIMIT: actual moving bottom updates")?;
            *s=State{offset:next_q,velocity:next_v};
        }
        Ok(())
    }
    pub(super) fn receipt(&self,l:Ledger)->Value{
        let wire=|r:Range|json!([r.low,r.high]);
        json!({"schema":"asterion.native-moving-bottom-observation/1",
            "components":self.bodies.iter().map(|p|p.name.as_str()).collect::<Vec<_>>(),
            "observedBodyHalfUpdates":l.half_updates,"bodyPressureImpulseNewtonSeconds":wire(l.pressure_impulse),
            "liquidBoundaryWorkJoules":wire(l.liquid_work),"signedDisplacedVolumeCubicMetres":wire(l.displaced),
            "absoluteWorkResidualJoules":wire(l.error),"maximumMomentumResidualNewtonSeconds":l.max_impulse,
            "maximumCumulativeWorkResidualJoules":self.total_work_limit,
            "model":"hydrostatic finite-volume moving impermeable bottom; no vertical fluid inertial momentum or arbitrary immersed-solid topology claim"})
    }
}
pub(super) struct Ledger{pressure_impulse:Range,liquid_work:Range,displaced:Range,error:Range,max_impulse:f64,half_updates:usize}
impl Ledger{
    pub(super) fn new()->Self{Self{pressure_impulse:Range::exact(0.),liquid_work:Range::exact(0.),displaced:Range::exact(0.),error:Range::exact(0.),max_impulse:0.,half_updates:0}}
}
pub(super) fn bind_receipt(conservation:&Value,config:&Value,steps:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let policy=&config["movingBottomCoupling"];let receipt=&conservation["movingBottomExchange"];
    if policy.is_null(){
        if !receipt.is_null(){return Err("E_BINDING: no original moving bottom exchange authority".into());}return Ok(());
    }
    let bodies=array(&policy["bodies"])?;
    let count=steps.checked_mul(bodies.len()).and_then(|v|v.checked_mul(2)).ok_or("E_LIMIT: actual pressure half-step population")?;
    let limit=real(&policy["maximumCumulativeWorkResidualJoules"])?;
    if receipt["schema"]!="asterion.native-moving-bottom-observation/1"||size(&receipt["observedBodyHalfUpdates"])?!=count||
        real(&receipt["maximumCumulativeWorkResidualJoules"])?!=limit||
        real(&receipt["maximumMomentumResidualNewtonSeconds"])?<0.||
        real(&receipt["maximumMomentumResidualNewtonSeconds"])? >real(&policy["maximumImpulseResidualNewtonSeconds"])?{
        return Err("E_BINDING: retained moving bottom exchange grant or physical substep population changed".into());
    }
    let components=array(&receipt["components"])?;
    if components.len()!=bodies.len()||components.iter().zip(bodies).any(|(a,z)|a!=&z["component"]){
        return Err("E_BINDING: retained moving bottom exchange identity".into());
    }
    for field in ["bodyPressureImpulseNewtonSeconds","liquidBoundaryWorkJoules","signedDisplacedVolumeCubicMetres","absoluteWorkResidualJoules"]{
        let r=array(&receipt[field])?;
        if r.len()!=2||real(&r[0])?>real(&r[1])?||
            field=="absoluteWorkResidualJoules"&&(real(&r[0])?<0.||real(&r[1])?>limit){
            return Err("E_BINDING: retained actual moving bottom impulse and work enclosure".into());
        }
    }
    let base=array(&conservation["actualCellBedLevelsMetres"])?;
    let check=|states:&Value,levels:&Value,b:&mut Budget|->Result<()>{
        let states=array(states)?;let levels=array(levels)?;
        if states.len()!=bodies.len()||levels.len()!=base.len(){return Err("E_BINDING: recovered actual moving bottom field extent".into());}
        b.reserve(bytes(base.len(),16)?)?;
        let mut offsets=vec![0.;base.len()];
        for (row,body) in states.iter().zip(bodies){
            let state=State::read(row)?;
            if row["component"]!=body["component"]{return Err("E_BINDING: recovered actual moving bottom state identity".into());}
            for cell in array(&body["cellFaces"])?{
                b.charge(32,c)?;
                let slot=offsets.get_mut(size(&cell["cell"])?).ok_or("E_BINDING: recovered actual moving bottom cell")?;*slot=state.offset;
            }
        }
        for ((a,z),d) in base.iter().zip(levels).zip(offsets){
            b.charge(16,c)?;
            if real(a)?+d!=real(z)?{return Err("E_BINDING: retained actual moving bottom level differs from its original body pose".into());}
        }
        Ok(())
    };
    b.with_live_scope(|b|check(&conservation["initialMovingBottomStates"],&conservation["initialActualBedLevelsMetres"],b))?;
    for frame in array(&conservation["frames"])?{
        b.with_live_scope(|b|check(&frame["movingBottomStates"],&frame["actualBedLevelsMetres"],b))?;
    }
    Ok(())
}
pub(super) fn merge(before:&mut Value,after:&Value)->Result<()>{
    if before.is_null()&&after.is_null(){return Ok(());}
    for field in ["schema","components","maximumCumulativeWorkResidualJoules","model"]{
        if before[field]!=after[field]{return Err("E_BINDING: moving bottom continuation authority".into());}
    }
    let count=size(&before["observedBodyHalfUpdates"])?.checked_add(size(&after["observedBodyHalfUpdates"])?).ok_or("E_LIMIT: moving bottom total work")?;
    before["observedBodyHalfUpdates"]=json!(count);
    for field in ["bodyPressureImpulseNewtonSeconds","liquidBoundaryWorkJoules","signedDisplacedVolumeCubicMetres","absoluteWorkResidualJoules"]{
        let read=|v:&Value|->Result<Range>{let a=real(&v[0])?;let z=real(&v[1])?;if a>z{return Err("E_BINDING: reversed moving bottom ledger interval".into());}Ok(Range::interval(a,z))};
        let sum=read(&before[field])?.add(read(&after[field])?);
        if !sum.defined||field=="absoluteWorkResidualJoules"&&sum.high>real(&before["maximumCumulativeWorkResidualJoules"])?{
            return Err("E_EVIDENCE: aggregate moving bottom work across actual source windows".into());
        }
        before[field]=json!([sum.low,sum.high]);
    }
    before["maximumMomentumResidualNewtonSeconds"]=json!(real(&before["maximumMomentumResidualNewtonSeconds"])?.max(real(&after["maximumMomentumResidualNewtonSeconds"])?));
    Ok(())
}
#[cfg(test)]
mod fixtures{
    use super::*;
    #[test]
    fn actual_pressure_displaces_volume_and_returns_body_work(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let p=Plan{bodies:vec![Body{name:"floor".into(),mass:2.,force:8.,entry:State{offset:0.,velocity:0.},coordinates:vec![],
            faces:vec![(0,[0,1])],vertices:BTreeMap::new()}],density:1.,step:0.125,travel:0.125,impulse_limit:1e-8,work_limit:1e-8,
            total_work_limit:1e-6,axis:1,base:vec![0.],area:1.};
        let water=[[0.5,0.,0.25,0.]];
        let mut state=p.entry();let mut ledger=Ledger::new();
        p.half(&mut state,&water,8.,0.125,&mut ledger,&mut b,&c).unwrap();
        assert_eq!(state[0].velocity,0.25);assert_eq!(state[0].offset,0.015625);
        assert_eq!(p.beds(&state).unwrap(),vec![0.015625]);
        let evidence=p.receipt(ledger);
        assert!(evidence["bodyPressureImpulseNewtonSeconds"][1].as_f64().unwrap()<0.);
        assert!(evidence["liquidBoundaryWorkJoules"][0].as_f64().unwrap()>0.);
        assert!(evidence["signedDisplacedVolumeCubicMetres"][0].as_f64().unwrap()>0.);
        assert_eq!(water[0][0],0.5);
    }
}
