//! Reciprocal operator-split drag against two actual adjacent wet reservoirs.
//! Spatial weights are frozen within one certified substep and independently
//! limited along its continuous trajectory. This is not a displaced solid.
use super::*;

pub(super) struct Support{
    pub cells:[usize;2],pub residence:[f64;2],maximum_weight_sweep:f64,
    spacing:f64,left_center:Range,body_center:Range,
}
impl Support{
    pub(super) fn read(record:&Value,cell:usize)->Result<Self>{
        let neighbour=size(&record["neighbourCell"])?;
        let sweep=real(&record["maximumWeightSweepPerSubstep"])?;
        if record["schema"]!="asterion.native-two-cell-immersed-drag-support/1"
            ||record.as_object().is_none_or(|v|v.len()!=3)||neighbour==cell||!(0.<sweep&&sweep<=1.){
            return Err("E_SCOPE: actual distinct adjacent wet tracer support and positive signed weight sweep".into());
        }
        let mut cells=[cell,neighbour];cells.sort_unstable();
        Ok(Self{cells,residence:[0.;2],maximum_weight_sweep:sweep,spacing:0.,
            left_center:Range::exact(0.),body_center:Range::exact(0.)})
    }
    pub(super) fn locate(&mut self,grid:&Value,origin:[f64;2],spacing:[f64;2],axes:[usize;2],extent:[usize;2],
        lane:usize,lower:[f64;3],upper:[f64;3])->Result<()>{
        let [left,right]=self.cells;
        let [columns,rows]=extent;
        if left/columns>=rows||right/columns>=rows
            ||if lane==0{right-left!=1||left/columns!=right/columns}else{right-left!=columns}{
            return Err("E_BINDING: actual neighbour on the enrolled native horizontal tracer axis".into());
        }
        if grid["stationaryBaffles"].as_array().is_some_and(|rows|rows.iter().any(|r|
            r["axis"].as_u64()==Some(lane as u64)&&r["lowerCell"].as_u64()==Some(left as u64))){
            return Err("E_SCOPE: adjacent tracer support cannot cross a signed solid baffle".into());
        }
        let s=Range::exact;
        let at=if lane==0{left%columns}else{left/columns};
        self.spacing=spacing[lane];
        let h=s(self.spacing);let half=h.mul(s(0.5));
        self.left_center=s(origin[lane]).add(s(at as f64).mul(h));
        let axis=axes[lane];
        self.body_center=s(lower[axis]).mul(s(0.5)).add(s(upper[axis]).mul(s(0.5)));
        let lower_centre=self.left_center.sub(self.body_center);
        let upper_centre=self.left_center.add(h).sub(self.body_center);
        let lower_surface=self.left_center.sub(half).sub(s(lower[axis]));
        let upper_surface=self.left_center.add(h).add(half).sub(s(upper[axis]));
        if [lower_centre,upper_centre,lower_surface,upper_surface].iter().any(|r|!r.defined){
            return Err("E_NUMERIC: actual ordered two-cell tracer footprint".into());
        }
        self.residence=[lower_centre.high.max(lower_surface.high),upper_centre.low.min(upper_surface.low)];
        if self.residence[0]>=self.residence[1]{return Err("E_EVIDENCE: actual rigid tracer cannot fit its two-cell interpolation span".into());}
        Ok(())
    }
    pub(super) fn substep_bound(&self,body_speed:f64,water_speed:f64,duration:f64)->f64{
        let speed=body_speed.abs().max(water_speed.abs());
        if speed==0.{duration}else{duration.min((0.5*self.maximum_weight_sweep*self.spacing)/speed)}
    }
    pub(super) fn receipt(&self)->Value{
        json!({"cells":self.cells,"maximumWeightSweepPerSubstep":self.maximum_weight_sweep,
            "spatialRule":"source-bound linear interpolation between adjacent native cell centres",
            "eachSubstepFreezesWeights":true,"displacedVolumeModel":false})
    }

    pub(super) fn exchange(&self,plan:&Plan<'_>,before:State,water:&mut [[f64;4]],old:&[[f64;4]],bed:&[f64],
        vertical:usize,area:f64,dt:f64,b:&mut Budget,c:&AtomicBool)->Result<(State,Range,Range)>{
        b.charge(1024,c)?;
        let [left,right]=self.cells;
        let s=Range::exact;
        let mut stages=[[0.;4];2];
        for (slot,id) in self.cells.into_iter().enumerate(){
            let q=water.get(id).ok_or("E_BINDING: actual neighbouring wet reservoir")?;
            let old=old.get(id).ok_or("E_BINDING: actual earlier liquid stage")?;
            let bed=*bed.get(id).ok_or("E_BINDING: actual neighbouring liquid bed")?;
            let clearance=s(bed).add(s(old[0].min(q[0]))).sub(s(plan.upper[vertical]));
            let underside=s(plan.lower[vertical]).sub(s(bed));
            if q[0]<=0.||!clearance.defined||clearance.low<plan.minimum_submersion||!underside.defined||underside.low<=0.{
                return Err("E_EVIDENCE: both actual tracer reservoir footprints must support complete submersion".into());
            }
            stages[slot]=*q;
        }
        let position=self.body_center.add(s(before.displacement)).sub(self.left_center).div(s(self.spacing));
        if !position.defined||position.low<=0.||position.high>=1.{
            return Err("E_EVIDENCE: actual interpolated drag starts outside its signed two-cell span".into());
        }
        let w=position.low*0.5+position.high*0.5;
        let weights=[1.-w,w];
        let directed_weights=[s(1.).sub(position),position];
        let axis=if plan.lane==0{1}else{3};
        let before_water=stages.map(|q|q[axis]/q[0]);
        let m=stages.map(|q|plan.density*area*q[0]);
        let inverse=1./plan.mass+weights[0]*weights[0]/m[0]+weights[1]*weights[1]/m[1];
        let rate=plan.drag*inverse;
        let sample=weights[0]*before_water[0]+weights[1]*before_water[1];
        let difference=sample-before.velocity;
        if [dt,inverse,rate,sample,m[0],m[1],difference].iter().any(|x|!x.is_finite())
            ||dt<=0.||inverse<=0.||rate<=0.||m.iter().any(|x|*x<=0.){
            return Err("E_NUMERIC: actual finite two-cell drag mobility".into());
        }
        let transfer=-libm::expm1(-rate*dt);
        let impulse=difference*transfer/inverse;
        let new_velocity=before.velocity+impulse/plan.mass;
        let equilibrium=before.velocity+difference/(inverse*plan.mass);
        let displacement=before.displacement+equilibrium*dt+(before.velocity-equilibrium)*(transfer/rate);
        let q0=stages.map(|q|q[axis]);
        for i in 0..2{
            stages[i][axis]-=weights[i]*impulse/(plan.density*area);
        }
        if ![displacement,new_velocity,stages[0][axis],stages[1][axis]].iter().all(|v|v.is_finite()){
            return Err("E_NUMERIC: actual coupled two-cell drag outputs".into());
        }
        let mw=stages.map(|q|s(plan.density).mul(s(area)).mul(s(q[0])));
        let u0:[Range;2]=std::array::from_fn(|i|s(q0[i]).div(s(stages[i][0])));
        let u1:[Range;2]=std::array::from_fn(|i|s(stages[i][axis]).div(s(stages[i][0])));
        let velocity=s(before.velocity);let solid=s(plan.mass);
        let mobility=s(1.).div(solid).add(directed_weights[0].square().div(mw[0])).add(directed_weights[1].square().div(mw[1]));
        let decay_rate=s(plan.drag).mul(mobility);
        let decayed=interval::exp_range(decay_rate.mul(s(dt)).neg(),b,c)?;
        let relative=directed_weights[0].mul(u0[0]).add(directed_weights[1].mul(u0[1])).sub(velocity);
        let steady=velocity.add(relative.div(solid.mul(mobility)));
        let relative_after=directed_weights[0].mul(u1[0]).add(directed_weights[1].mul(u1[1])).sub(s(new_velocity));
        let body=solid.mul(s(new_velocity).sub(velocity));
        let water_jump:[Range;2]=std::array::from_fn(|i|mw[i].mul(u1[i].sub(u0[i])));
        let momentum=body.add(water_jump[0]).add(water_jump[1]);
        let law=relative_after.sub(relative.mul(decayed)).div(mobility);
        let balanced=|v:Range,bound:f64|v.defined&&v.low>= -bound&&v.high<=bound;
        if !balanced(momentum,plan.maximum_residual)||!balanced(law,plan.maximum_residual)
            ||(0..2).any(|i|!balanced(water_jump[i].add(directed_weights[i].mul(body)),plan.maximum_residual)){
            return Err("E_EVIDENCE: original two-cell drag shares do not conserve actual physical momentum".into());
        }
        let expected_position=displacement_at(s(before.displacement),velocity,steady,decay_rate,dt,b,c)?;
        if !balanced(s(displacement).sub(expected_position),plan.maximum_position){
            return Err("E_EVIDENCE: independent two-cell coupled trajectory displacement".into());
        }
        let sweep=s(self.spacing).mul(s(self.maximum_weight_sweep));
        let safety=[self.residence[0].max(s(before.displacement).sub(sweep).high),
            self.residence[1].min(s(before.displacement).add(sweep).low)];
        if !sweep.defined||!(safety[0]<displacement&&displacement<safety[1]){
            return Err("E_EVIDENCE: immersed trajectory leaves its signed continuous two-cell weight sweep".into());
        }
        certify_residence(safety,s(before.displacement),velocity,steady,decay_rate,dt,plan.residence_depth,b,c)?;
        let energy_before=solid.mul(velocity.square()).add(mw[0].mul(u0[0].square())).add(mw[1].mul(u0[1].square())).mul(s(0.5));
        let energy_after=solid.mul(s(new_velocity).square()).add(mw[0].mul(u1[0].square())).add(mw[1].mul(u1[1].square())).mul(s(0.5));
        let dissipated=energy_before.sub(energy_after);
        let expected=s(0.5).div(mobility).mul(relative.square()).mul(s(1.).sub(decayed.square()));
        if !balanced(dissipated.sub(expected),plan.maximum_energy)||dissipated.low< -plan.maximum_energy{
            return Err("E_EVIDENCE: actual two-cell drag transition does not establish passive energy exchange".into());
        }
        water[left]=stages[0];water[right]=stages[1];
        Ok((State{displacement,velocity:new_velocity},body,dissipated))
    }
}
