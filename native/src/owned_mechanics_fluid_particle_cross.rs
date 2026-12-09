//! Prescribed cross-column motion of an independently proved fully
//! submerged rigid solid. A pressure/transport/pressure split moves
//! solid occupancy without adding water mass. External actuator work
//! is independent of the inviscid finite-volume transport ledger.
use super::*;
use super::displacement::occupancy::{self,Column,WaterColumn};
use crate::native_geometry::Triangle;

pub(super) struct Cross{
    cells:Vec<usize>,columns:Vec<Column>,world_axis:usize,speed:f64,volume_error:f64,
    work_limit:f64,minimum_clearance:f64,area:f64,entry_bounds:[f64;2],upper_y:f64,lower_y:f64,
}
#[derive(Clone,Copy)]
pub(super) struct Ledger{count:usize,work:Range,moved:Range,absolute:Range}
impl Ledger{
    pub(super) fn new()->Self{Self{count:0,work:Range::exact(0.),moved:Range::exact(0.),absolute:Range::exact(0.)}}
}
pub(super) const LAW:&str="prescribed horizontal pressure-transport-pressure split, exact swept clipped occupancy, water mass unchanged by actuator";
impl Cross{
    pub(super) fn read(record:&Value,policy:&Value,input:&Value,world_axis:usize,vertical:usize,
        min_clearance:f64,upper:[f64;3],lower:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<Self>{
        if record["schema"]!="asterion.native-prescribed-immersed-solid-cross-column/1"||
            record.as_object().is_none_or(|v|v.len()!=5)||policy["allowPrescribedCrossColumn"]!=true||
            !input["channel"]["grid"]["stationaryBaffles"].is_null(){
            return Err("E_SCOPE: original prescribed solid cross-column actuator requires unobstructed native hydraulic lanes".into());
        }
        let speed=real(&record["speedMetresPerSecond"])?;
        let volume_error=real(&record["maximumPartitionErrorCubicMetres"])?;
        let work_limit=real(&record["maximumCumulativeActuatorWorkJoules"])?;
        if speed==0.||speed.abs()>real(&policy["maximumPrescribedCrossColumnSpeedMetresPerSecond"])?
            ||volume_error<=0.||volume_error>real(&policy["maximumCrossColumnPartitionErrorCubicMetres"])?
            ||work_limit<=0.||work_limit>real(&policy["maximumCrossColumnCumulativeActuatorWorkJoules"])?{
            return Err("E_SCOPE: actual finite prescribed immersed-solid speed and independent volume/work tolerances".into());
        }
        let cells=array(&record["cells"])?;
        let maximum=size(&policy["maximumCrossColumnCells"])?;
        if cells.len()<2||cells.len()>maximum{return Err("E_LIMIT: actual enrolled cross-column lane extent".into());}
        b.reserve(bytes(cells.len(),160)?)?;
        let mut ids=Vec::with_capacity(cells.len());
        for v in cells{
            b.charge(20,c)?;
            let id=size(v)?;
            if ids.last().is_some_and(|p|*p>=id){return Err("E_BINDING: original contiguous cross-column lane order".into());}
            ids.push(id);
        }
        let name=&input["channel"]["immersedParticle"]["component"];let water=&input["channel"]["component"];
        for v in array(&input["collisionGeometry"]["vertices"])?{
            b.charge(14,c)?;
            let actual=&v["source"]["component"];
            if actual!=name&&actual!=water{return Err("E_SCOPE: prescribed cross-column clearance cannot stand in for other native obstructing geometry".into());}
        }
        Ok(Self{cells:ids,columns:Vec::new(),world_axis,speed,volume_error,work_limit,minimum_clearance:min_clearance,
            area:0.,entry_bounds:[0.;2],upper_y:upper[vertical],lower_y:lower[vertical]})
    }
    pub(super) fn bounds(&self)->[f64;2]{self.entry_bounds}
    pub(super) fn locate(&mut self,cell:usize,origin:[f64;2],spacing:[f64;2],axes:[usize;2],extent:[usize;2],
        lower:[f64;3],upper:[f64;3],b:&mut Budget,c:&AtomicBool)->Result<()>{
        let [cols,rows]=extent;
        if cols==0||self.cells.binary_search(&cell).is_err(){return Err("E_BINDING: original displaced solid home cell in enrolled lane".into());}
        let lane=axes.iter().position(|x|*x==self.world_axis).ok_or("E_BINDING: original cross-column horizontal direction")?;
        for pair in self.cells.windows(2){
            b.charge(30,c)?;
            if pair[1]/cols>=rows||(if lane==0{pair[1]-pair[0]!=1||pair[0]/cols!=pair[1]/cols}else{pair[1]-pair[0]!=cols}){
                return Err("E_BINDING: original signed slab cells must make one exact contiguous world lane".into());
            }
        }
        self.columns.clear();
        let other=1-lane;
        for &id in &self.cells{
            b.charge(40,c)?;
            let index=[id%cols,id/cols];
            let extent=std::array::from_fn(|i|{
                let center=origin[i]+index[i]as f64*spacing[i];
                [center-0.5*spacing[i],center+0.5*spacing[i]]
            });
            if extent[other][0]>=lower[axes[other]]||extent[other][1]<=upper[axes[other]]||
                self.columns.last().is_some_and(|p|p.extents[lane][1]!=extent[lane][0]){
                return Err("E_EVIDENCE: independently observed solid transverse clearance or exact lane interface".into());
            }
            self.columns.push(Column{axes,extents:extent});
        }
        let start=self.columns.first().ok_or("E_BINDING: authored cross-column source lane")?.extents[lane][0];
        let end=self.columns.last().ok_or("E_BINDING: authored cross-column destination lane")?.extents[lane][1];
        let e=Range::exact;
        self.entry_bounds=[e(start).sub(e(lower[self.world_axis])).high,e(end).sub(e(upper[self.world_axis])).low];
        self.area=spacing[0]*spacing[1];
        if self.entry_bounds[0]>=self.entry_bounds[1]||!self.area.is_finite()||self.area<=0.{
            return Err("E_EVIDENCE: physical cross-column rigid hull clearance".into());
        }
        Ok(())
    }
    pub(super) fn substep_bound(&self,duration:f64)->f64{
        let Some(head)=self.columns.first()else{return 0.;};
        let Some(lane)=head.axes.iter().position(|&x|x==self.world_axis)else{return 0.;};
        let cell=head.extents[lane];
        duration.min(0.25*(cell[1]-cell[0])/self.speed.abs())
    }
    pub(super) fn state_at(&self,seconds:f64)->Result<State>{
        let displacement=seconds*self.speed;
        if !seconds.is_finite()||seconds<0.||!displacement.is_finite(){return Err("E_CLOCK: original prescribed cross-column trajectory clock".into());}
        Ok(State{displacement,velocity:self.speed})
    }
    pub(super) fn key_state(&self,when:&Value)->Result<State>{
        let t=crate::owned_mechanics::cycle::rational(when)?;
        self.state_at(t.numerator as f64/t.denominator as f64)
    }
    fn occupies(&self,source:&[Triangle],solid:Range,state:State,b:&mut Budget,c:&AtomicBool)->Result<Vec<Range>>{
        let rows=b.with_live_scope(|b|{
            b.reserve(bytes(source.len(),128)?)?;
            let mut placed=Vec::with_capacity(source.len());
            for face in source{
                b.charge(30,c)?;
                let t=face.map(|mut p|{p[self.world_axis]+=state.displacement;p});
                placed.push(t);
            }
            occupancy::partition(&placed,&self.columns,solid,self.volume_error,b,c)
        })?;
        b.reserve(bytes(rows.len(),std::mem::size_of::<Range>())?)?;
        Ok(rows)
    }
    pub(super) fn pressure_split(&self,source:&[Triangle],solid:Range,previous:State,next:State,water:&[[f64;4]],bed:&[f64],
        density:f64,gravity:f64,head_error:f64,ledger:&mut Ledger,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        let (occupancy,updated)=b.with_live_scope(|b|{
            let e=Range::exact;
            let path=Range::interval(previous.displacement.min(next.displacement),previous.displacement.max(next.displacement));
            if !path.defined||path.low<=self.entry_bounds[0]||path.high>=self.entry_bounds[1]
                ||previous.velocity!=self.speed||next.velocity!=self.speed{
                return Err("E_EVIDENCE: actual prescribed rigid trajectory can outrun its proved wet-column lane".into());
            }
            let before=self.occupies(source,solid,previous,b,c)?;
            let after=self.occupies(source,solid,next,b,c)?;
            b.reserve(bytes(self.cells.len(),100)?)?;
            let mut affected=Vec::with_capacity(self.cells.len());
            for (&cell,&column) in self.cells.iter().zip(&self.columns){
                b.charge(34,c)?;
                let q=water.get(cell).ok_or("E_BINDING: original actual actuator water column")?;
                let datum=*bed.get(cell).ok_or("E_BINDING: original actual actuator physical floor")?;
                let swept=occupancy::swept(source,column,self.world_axis,path,b,c)?;
                if swept.high>0.{
                    // The undisplaced water head is a conservative floor
                    // for the actual liquid free surface in every reached
                    // cell and for every t in this physical actuator sweep.
                    let head=e(datum).add(e(q[0])).sub(e(self.upper_y));
                    let floor=e(self.lower_y).sub(e(datum));
                    if !head.defined||head.low<self.minimum_clearance||!floor.defined||floor.low<=0.{
                        return Err("E_EVIDENCE: actual continuous displaced solid path does not clear original floors and free surfaces".into());
                    }
                }
                affected.push(WaterColumn{area:self.area,original_floor:datum,water_depth:q[0]});
            }
            let observe=occupancy::exchange(&before,&after,&affected,solid,density,gravity,self.volume_error,head_error,b,c)?;
            let mut updated=*ledger;
            updated.work=updated.work.add(observe.prescribed_work);updated.moved=updated.moved.add(observe.moved_volume);
            updated.absolute=updated.absolute.add(e(observe.prescribed_work.high.abs().max(observe.prescribed_work.low.abs())));
            updated.count=updated.count.checked_add(1).ok_or("E_LIMIT: actual counted solid actuator pressure half steps")?;
            if !updated.work.defined||!updated.moved.defined||!updated.absolute.defined||updated.absolute.high>self.work_limit{
                return Err("E_EVIDENCE: actual submerged-solid cumulative actuator work grant exceeded".into());
            }
            b.reserve(bytes(bed.len(),8)?)?;
            let mut effective=bed.to_vec();
            for (&id,&height) in self.cells.iter().zip(&observe.represented_after){effective[id]=height;}
            Ok::<_,Box<dyn std::error::Error>>((effective,updated))
        })?;
        b.reserve(bytes(occupancy.len(),8)?)?;
        *ledger=updated;
        Ok(occupancy)
    }
    pub(super) fn initial_beds(&self,source:&[Triangle],solid:Range,state:State,water:&[[f64;4]],bed:&[f64],density:f64,
        gravity:f64,head_error:f64,b:&mut Budget,c:&AtomicBool)->Result<Vec<f64>>{
        self.pressure_split(source,solid,state,state,water,bed,density,gravity,head_error,&mut Ledger::new(),b,c)
    }
    pub(super) fn receipt(&self,l:Ledger)->Value{
        let interval=|v:Range|[v.low,v.high];
        json!({"schema":"asterion.native-cross-column-immersed-solid-exchange/1","law":LAW,
            "originalCoveredCells":self.cells,"prescribedSpeedMetresPerSecond":self.speed,
            "maximumPartitionErrorCubicMetres":self.volume_error,"maximumCumulativeActuatorWorkJoules":self.work_limit,
            "physicalActuatorWorkJoules":interval(l.work),"absoluteActuatorWorkJoules":interval(l.absolute),
            "movedSolidVolumeCubicMetres":interval(l.moved),"observedPressureHalfSteps":l.count,
            "fluidDrivenTorqueOrReciprocalForceOnActuator":false})
    }
}
pub(super) fn bind(config:&Value,conservation:&Value,steps:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let source=&config["immersedParticle"]["residentDisplacedSolid"]["prescribedCrossColumn"];
    let receipt=&conservation["immersedParticleExchange"]["prescribedCrossColumnExchange"];
    if source.is_null() {
        if !receipt.is_null(){return Err("E_BINDING: native cross-column evidence has no original source actuator".into());}
        return Ok(());
    }
    let count=steps.checked_mul(2).ok_or("E_LIMIT: actual independent pressure half-step population")?;
    let limit=real(&source["maximumCumulativeActuatorWorkJoules"])?;
    if receipt["schema"]!="asterion.native-cross-column-immersed-solid-exchange/1"||receipt["law"]!=LAW
        ||receipt["originalCoveredCells"]!=source["cells"]
        ||real(&receipt["prescribedSpeedMetresPerSecond"])?!=real(&source["speedMetresPerSecond"])?
        ||real(&receipt["maximumPartitionErrorCubicMetres"])?!=real(&source["maximumPartitionErrorCubicMetres"])?
        ||real(&receipt["maximumCumulativeActuatorWorkJoules"])?!=limit
        ||receipt["fluidDrivenTorqueOrReciprocalForceOnActuator"]!=false||size(&receipt["observedPressureHalfSteps"])?!=count{
        return Err("E_BINDING: actual prescribed cross-column actuator authority and independent half-step population".into());
    }
    for (field,positive) in [("physicalActuatorWorkJoules",false),("absoluteActuatorWorkJoules",true),("movedSolidVolumeCubicMetres",true)]{
        let v=array(&receipt[field])?;
        if v.len()!=2{return Err("E_BINDING: exact independent actuator bound width".into());}
        let (lo,hi)=(real(&v[0])?,real(&v[1])?);
        if lo>hi||positive&&lo<0.||field=="absoluteActuatorWorkJoules"&&hi>limit{
            return Err("E_EVIDENCE: actual prescribed immersed-solid actuator interval or work exceeds original grant".into());
        }
    }
    let cells=array(&source["cells"])?;
    let base=array(&conservation["actualCellBedLevelsMetres"])?;
    let water_rows=size(&config["grid"]["rows"])?;
    let dx=real(&config["cellLengthMetres"])?;
    let dz=real(&config["channelWidthMetres"])?/water_rows as f64;
    let area=Range::exact(dx).mul(Range::exact(dz));
    let solid=array(&conservation["immersedParticleExchange"]["residentDisplacedSolid"]["actualSolidVolumeCubicMetres"])?;
    if !area.defined||area.low<=0.||solid.len()!=2{return Err("E_BINDING: actual native cross-column original occupied-volume authority".into());}
    let solid=Range::interval(real(&solid[0])?,real(&solid[1])?);
    let allowed=Range::exact(real(&source["maximumPartitionErrorCubicMetres"])?).add(area.mul(Range::exact(
        real(&config["immersedParticle"]["residentDisplacedSolid"]["maximumEquivalentBedErrorMetres"])?))
        .mul(Range::exact(cells.len() as f64));
    let speed=real(&source["speedMetresPerSecond"])?;
    b.with_live_scope(|b|{
        b.reserve(bytes(cells.len(),64)?)?;
        let mut covered=std::collections::BTreeSet::new();
        for cell in cells{
            b.charge(20,c)?;
            if !covered.insert(size(cell)?)||size(cell)?>=base.len(){return Err("E_BINDING: actual preserved actuator lane cells".into());}
        }
        let check=|levels:&Value,b:&mut Budget|->Result<()>{
            let levels=array(levels)?;
            if levels.len()!=base.len(){return Err("E_BINDING: retained original and displaced bed field extent".into());}
            let mut accumulated=Range::exact(0.);
            for (i,(before,after)) in base.iter().zip(levels).enumerate(){
                b.charge(28,c)?;
                let (before,after)=(real(before)?,real(after)?);
                if after<before||after!=before&&!covered.contains(&i){
                    return Err("E_BINDING: retained actuator column pressures claim unoccupied original physical cells".into());
                }
                accumulated=accumulated.add(Range::exact(after).sub(Range::exact(before)).mul(area));
            }
            let residual=accumulated.sub(solid);
            if !allowed.defined||!residual.defined||residual.low< -allowed.low||residual.high>allowed.low{
                return Err("E_EVIDENCE: retained actuator equivalent beds do not conserve actual solid volume".into());
            }
            Ok(())
        };
        check(&conservation["initialActualBedLevelsMetres"],b)?;
        for row in array(&conservation["frames"])?{
            let clock=crate::owned_mechanics::cycle::rational(&row["time"])?;
            let wanted=speed*(clock.numerator as f64/clock.denominator as f64);
            let actual=State::read(&row["immersedParticle"])?;
            if actual.velocity!=speed||actual.displacement!=wanted{
                return Err("E_BINDING: retained actuator placement differs from original exact clock law".into());
            }
            check(&row["actualBedLevelsMetres"],b)?;
        }
        Ok(())
    })
}

pub(super) fn merge(before:&mut Value,after:&Value)->Result<()>{
    if before.is_null()&&after.is_null(){return Ok(());}
    for field in ["schema","law","originalCoveredCells","prescribedSpeedMetresPerSecond","maximumPartitionErrorCubicMetres",
        "maximumCumulativeActuatorWorkJoules","fluidDrivenTorqueOrReciprocalForceOnActuator"]{
        if before[field]!=after[field]{return Err("E_BINDING: immutable authored cross-column immersed solid authority changed".into());}
    }
    let count=size(&before["observedPressureHalfSteps"])?.checked_add(size(&after["observedPressureHalfSteps"])?)
        .ok_or("E_LIMIT: total actual authored solid actuator pressure substeps")?;
    before["observedPressureHalfSteps"]=json!(count);
    let read=|row:&Value|->Result<Range>{let row=array(row)?;if row.len()!=2{return Err("E_BINDING: actual actuator interval extent".into());}
        let v=Range::interval(real(&row[0])?,real(&row[1])?);if !v.defined{return Err("E_BINDING: actual ordered actuator interval".into());}Ok(v)};
    for key in ["physicalActuatorWorkJoules","absoluteActuatorWorkJoules","movedSolidVolumeCubicMetres"]{
        let merged=read(&before[key])?.add(read(&after[key])?);
        if !merged.defined||key=="absoluteActuatorWorkJoules"&&merged.high>real(&before["maximumCumulativeActuatorWorkJoules"])?{
            return Err("E_EVIDENCE: independent cross-column immersed solid cumulative actuator work".into());
        }
        before[key]=json!([merged.low,merged.high]);
    }
    Ok(())
}
