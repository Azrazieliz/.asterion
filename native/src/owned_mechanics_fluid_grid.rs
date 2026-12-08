//! Two-dimensional native shallow liquid on a signed rectangular material
//! grid. It shares the one-dimensional hydrostatic interface law and
//! independent liquid/tracer ledger; transverse momentum adds the second
//! spatial equation instead of inventing visual motion.
use super::*;
type Cell=[f64;4]; // depth, x discharge, tracer depth, z discharge

fn cell(v:&Value)->Result<Cell>{
    let row=v.as_array().filter(|v|v.len()==4).ok_or("E_SHAPE: real grid depth, x discharge, tracer and z discharge")?;
    Ok([real(&row[0])?,real(&row[1])?,real(&row[2])?,real(&row[3])?])
}
fn axis(q:Cell,direction:usize)->State{[q[0],q[if direction==0{1}else{3}],q[2]]}
fn tangent(q:Cell,direction:usize)->f64{q[if direction==0{3}else{1}]}
fn reflected(mut q:Cell,direction:usize)->Cell{let d=if direction==0{1}else{3};q[d]=-q[d];q}
fn face(a:Cell,z:Cell,beds:[f64;2],direction:usize,g:f64,floor:f64)->Result<[Cell;2]>{
    let l=axis(a,direction);let r=axis(z,direction);
    let base=bed_interface(l,r,beds,g,floor)?;
    let crown=beds[0].max(beds[1]);
    let dl=(l[0]+(beds[0]-crown)).max(0.);let dr=(r[0]+(beds[1]-crown)).max(0.);
    let recover=|cell:Cell,h:f64|->Result<(f64,f64,f64)>{
        let q=axis(cell,direction);
        if q[0]==0.{
            if tangent(cell,direction)!=0.{return Err("E_EVIDENCE: actual dry grid transverse momentum".into());}
            return Ok((0.,0.,0.));
        }
        if h==0.{return Ok((0.,0.,0.));}
        let v=q[1]/q[0];
        let z=tangent(cell,direction)*(h/q[0]);
        Ok((v,z,v.abs()+libm::sqrt(g*h)))
    };
    let (ul,tl,al)=recover(a,dl)?;let (ur,tr,ar)=recover(z,dr)?;
    let side=0.5*(ul*tl+ur*tr-al.max(ar)*(tr-tl));
    if !side.is_finite(){return Err("E_NUMERIC: actual transverse finite-volume momentum flux".into());}
    Ok(base.map(|f|if direction==0{[f[0],f[1],f[2],side]}else{[f[0],side,f[2],f[1]]}))
}
fn wall(value:Cell,bed:f64,direction:usize,upper:bool,g:f64,floor:f64)->Result<[Cell;2]>{
    let ghost=reflected(value,direction);
    let mut result=if upper{face(value,ghost,[bed;2],direction,g,floor)?}
        else{face(ghost,value,[bed;2],direction,g,floor)?};
    for row in &mut result{row[0]=0.;row[2]=0.;}
    Ok(result)
}
fn totals(water:&[Cell],area:f64,b:&mut Budget,c:&AtomicBool)->Result<[interval::Range;2]>{
    let mut result=[interval::Range::exact(0.);2];
    for q in water{
        b.charge(24,c)?;
        result[0]=result[0].add(interval::Range::exact(q[0]));
        result[1]=result[1].add(interval::Range::exact(q[2]));
    }
    Ok(result.map(|sum|sum.mul(interval::Range::exact(area))))
}

pub(super) fn solve(program:&Value,config:&Value,clock:&[Value],bed:&[f64],periodic:bool,b:&mut Budget,c:&AtomicBool)
    ->Result<(Value,Vec<Value>,Value)>{
    let grid=&config["grid"];
    if grid["schema"]!="asterion.native-conserved-shallow-liquid-rectangular-grid/1"||
        grid.as_object().is_none_or(|v|v.len()!=5){
        return Err("E_SCOPE: actual native rectangular liquid grid scope".into());
    }
    let columns=size(&grid["columns"])?;let rows=size(&grid["rows"])?;
    let n=columns.checked_mul(rows).filter(|n|*n<=4096&&rows>=2&&columns>=2).ok_or("E_LIMIT: complete rectangular liquid cell domain")?;
    if n!=bed.len()||n>size(&program["fluid"]["maximumCells"])?{
        return Err("E_BINDING: actual rectangular liquid grid and bed extents".into());
    }
    let values=config["initialState"].as_array().filter(|v|v.len()==n).ok_or("E_SHAPE: actual grid liquid start state incidence")?;
    let cross=grid["accelerationAcrossMetresPerSecondSquared"].as_array().filter(|v|v.len()+1==clock.len())
        .ok_or("E_CLOCK: actual transverse fluid forcing follows the native clip clock")?;
    let dx=real(&config["cellLengthMetres"])?;let dz=real(&config["channelWidthMetres"])?/rows as f64;
    let area=dx*dz;let gravity=real(&config["gravityMetresPerSecondSquared"])?;
    let admitted_depth=real(&config["minimumDepthMetres"])?;
    let floor=if config["allowDryCells"]==true{0.}else{admitted_depth};
    let drag=real(&config["linearDragPerSecond"])?;
    let cfl=real(&config["courantLimit"])?;
    let conservation=[real(&config["maximumVolumeResidualCubicMetres"])?,real(&config["maximumTracerResidualCubicMetres"])?];
    let tolerance=[real(&config["maximumPeriodicDepthDifferenceMetres"])?,real(&config["maximumPeriodicDischargeDifference"])?,
        real(&config["maximumPeriodicDyeDifference"])?,real(&config["maximumPeriodicDischargeDifference"])?];
    let wrapped=config["boundary"]=="periodic";
    let max_steps=size(&program["fluid"]["maximumSubsteps"])?;
    let warm=config.get("maximumWarmCycles").map(size).transpose()?.unwrap_or(0);
    if !wrapped&&config["boundary"]!="reflecting"||dx<=0.||dz<=0.||area<=0.||!area.is_finite()||
        gravity<=0.||admitted_depth<=0.||drag<0.||!(0.<cfl&&cfl<=0.45)||conservation.iter().chain(&tolerance).any(|v|*v<=0.)||max_steps==0||
        warm>64||!periodic&&warm!=0{
        return Err("E_SCOPE: admitted conservative rectangular liquid numerics".into());
    }
    b.reserve(bytes(n,1024)?.checked_add(8192).ok_or("E_LIMIT: simultaneously retained actual liquid grid fluxes")?)?;
    let mut entry=values.iter().map(cell).collect::<Result<Vec<_>>>()?;
    let original=totals(&entry,area,b,c)?;
    let mut total_steps=0usize;let mut cycles=0usize;
    let horizontal=columns.checked_add(1).and_then(|v|v.checked_mul(rows)).ok_or("E_LIMIT: actual grid horizontal face count")?;
    let vertical=rows.checked_add(1).and_then(|v|v.checked_mul(columns)).ok_or("E_LIMIT: actual grid vertical face count")?;
    let mut xflux=vec![[[0.;4];2];horizontal];let mut zflux=vec![[[0.;4];2];vertical];
    let mut updated=vec![[0.;4];n];
    loop{
        let (final_state,frames,residual,seam)=b.with_live_scope(|b|->Result<_>{
            b.reserve(bytes(n,64)?)?;
            let mut water=entry.clone();
            let mut frames=Vec::new();
            let mut residual=[0f64;2];
            for (i,times) in clock.windows(2).enumerate(){
                let (_,duration)=cycle::clock_projection(&times[0],&times[1])?;
                let ax=real(config["accelerationMetresPerSecondSquared"].get(i).ok_or("E_CLOCK: actual longitudinal liquid acceleration")?)?;
                let az=real(&cross[i])?;
                let mut elapsed=0.;
                while elapsed<duration{
                    if total_steps==max_steps{return Err("E_LIMIT: actual bounded rectangular liquid substep work".into());}
                    total_steps+=1;
                    let mut speed=[0f64;2];
                    for &q in &water{
                        b.charge(128,c)?;
                        for k in 0..2{speed[k]=speed[k].max(primitive(axis(q,k),gravity,floor)?.1);}
                    }
                    let remaining=duration-elapsed;
                    let rate=(speed[0]+ax.abs()*remaining)/dx+(speed[1]+az.abs()*remaining)/dz;
                    let dt=(cfl/rate).min(remaining);
                    if !dt.is_finite()||dt<=0.||elapsed+dt<=elapsed{return Err("E_NUMERIC: actual shared two-axis CFL clock".into());}
                    for row in 0..rows{
                        let begin=row*columns;let right=begin+columns-1;let out=row*(columns+1);
                        xflux[out]=if wrapped{face(water[right],water[begin],[bed[right],bed[begin]],0,gravity,floor)?}
                            else{wall(water[begin],bed[begin],0,false,gravity,floor)?};
                        for i in 1..columns{
                            b.charge(224,c)?;
                            xflux[out+i]=face(water[begin+i-1],water[begin+i],[bed[begin+i-1],bed[begin+i]],0,gravity,floor)?;
                        }
                        xflux[out+columns]=if wrapped{xflux[out]}else{wall(water[right],bed[right],0,true,gravity,floor)?};
                    }
                    for col in 0..columns{
                        let last=(rows-1)*columns+col;
                        zflux[col]=if wrapped{face(water[last],water[col],[bed[last],bed[col]],1,gravity,floor)?}
                            else{wall(water[col],bed[col],1,false,gravity,floor)?};
                        for row in 1..rows{
                            b.charge(224,c)?;
                            let at=row*columns+col;
                            zflux[at]=face(water[at-columns],water[at],[bed[at-columns],bed[at]],1,gravity,floor)?;
                        }
                        zflux[rows*columns+col]=if wrapped{zflux[col]}else{wall(water[last],bed[last],1,true,gravity,floor)?};
                    }
                    let attenuation=libm::exp(-drag*dt);
                    for row in 0..rows{for col in 0..columns{
                        b.charge(160,c)?;
                        let at=row*columns+col;let x=row*(columns+1)+col;
                        let mut q=std::array::from_fn(|k|water[at][k]+dt/dx*(xflux[x][1][k]-xflux[x+1][0][k])+
                            dt/dz*(zflux[at][1][k]-zflux[at+columns][0][k]));
                        q[1]=attenuation*q[1]+dt*ax*q[0];q[3]=attenuation*q[3]+dt*az*q[0];
                        primitive(axis(q,0),gravity,floor)?;primitive(axis(q,1),gravity,floor)?;
                        updated[at]=q;
                    }}
                    let error=check_conserved(original,totals(&updated,area,b,c)?,conservation)?;
                    for k in 0..2{residual[k]=residual[k].max(error[k]);}
                    std::mem::swap(&mut water,&mut updated);
                    elapsed=if dt==remaining{duration}else{elapsed+dt};
                }
                b.reserve(bytes(n,384)?.checked_add(1024).ok_or("E_LIMIT: checked native liquid grid output step")?)?;
                frames.push(json!({"time":times[1],"state":water}));
            }
            let mut seam=[0f64;4];
            for (a,z) in entry.iter().zip(&water){for k in 0..4{
                b.charge(16,c)?;
                let error=interval::Range::exact(a[k]).sub(interval::Range::exact(z[k]));
                if !error.defined{return Err("E_NUMERIC: closed rectangular grid liquid seam".into());}
                seam[k]=seam[k].max(error.low.abs().max(error.high.abs()));
            }}
            Ok((water,frames,residual,seam))
        })?;
        if !periodic||(0..4).all(|k|seam[k]<=tolerance[k]){
            for frame in &frames{let size=super::super::held(frame,b,c)?;b.reserve(size)?;}
            return Ok((json!(entry),frames,json!({"actualGrid":[rows,columns],"warmCycles":cycles,"verifiedSubsteps":total_steps,
                "observedVolumeAndTracerResidualCubicMetres":residual,"observedClosureResidual":seam})));
        }
        if cycles==warm{return Err("E_UNIDENTIFIED: actual four-field liquid grid did not close within its original phase and work grant".into());}
        cycles+=1;entry=final_state;
    }
}

#[cfg(test)]
mod future_grid_channel_fixtures{
    use super::*;
    #[test]
    fn transports_actual_liquid_and_tracer_across_the_second_spatial_axis(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<23,1<<26);
        let clock=[json!({"numerator":0,"denominator":1}),json!({"numerator":1,"denominator":16})];
        let config=json!({"grid":{"schema":"asterion.native-conserved-shallow-liquid-rectangular-grid/1",
                "rows":2,"columns":2,"maximumPlanarCellBindingErrorMetres":0.001,"accelerationAcrossMetresPerSecondSquared":[0.]},
            "boundary":"reflecting","minimumDepthMetres":0.001,"cellLengthMetres":1.,"channelWidthMetres":2.,"gravityMetresPerSecondSquared":8.,
            "linearDragPerSecond":0.,"courantLimit":0.4,"maximumVolumeResidualCubicMetres":1e-8,"maximumTracerResidualCubicMetres":1e-8,
            "maximumPeriodicDepthDifferenceMetres":1e-6,"maximumPeriodicDischargeDifference":1e-6,"maximumPeriodicDyeDifference":1e-6,
            "accelerationMetresPerSecondSquared":[0.],"initialState":[[0.25,0.,0.125,0.03],[0.25,0.,0.125,0.03],
                [0.125,0.,0.,0.],[0.125,0.,0.,0.]]});
        let program=json!({"fluid":{"maximumCells":16,"maximumSubsteps":64}});
        let (_,frames,evidence)=solve(&program,&config,&clock,&[0.;4],false,&mut b,&c).unwrap();
        assert!(frames[0]["state"][2][0].as_f64().unwrap()>0.125);
        assert!(frames[0]["state"][2][2].as_f64().unwrap()>0.);
        assert!(frames[0]["state"][2][3].as_f64().unwrap()>0.);
        assert!(evidence["observedVolumeAndTracerResidualCubicMetres"][0].as_f64().unwrap()<1e-8);
    }
}
