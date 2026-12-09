//! Reciprocal compliant links between whole-cell rigid bottom bodies. These
//! are internal forces, never prescribed extra liquid or external body work.
use super::*;

pub(super) struct Link{pub a:usize,pub z:usize,pub name_a:String,pub name_z:String,pub k:f64,pub damping:f64,pub rest:f64}
pub(super) fn read(raw:&Value,bodies:&[Body],b:&mut Budget,c:&AtomicBool)->Result<Vec<Link>>{
    if raw.is_null(){return Ok(Vec::new());}
    let rows=array(raw)?;
    let limit=bodies.len().checked_mul(bodies.len().saturating_sub(1)).ok_or("E_LIMIT: moving bottom pair population")?/2;
    if rows.len()>limit{return Err("E_LIMIT: distinct reciprocal bottom pairs".into());}
    b.reserve(bytes(rows.len(),384)?)?;
    let mut keys=BTreeSet::new();
    let mut links=Vec::with_capacity(rows.len());
    for r in rows{
        b.charge(bytes(bodies.len(),8)?.checked_add(48).ok_or("E_LIMIT: moving bottom link lookup")?,c)?;
        let find=|value:&Value|bodies.iter().position(|p|value==p.name).ok_or("E_BINDING: reciprocal link requires actual moving endpoint");
        let(a,z)=(find(&r["firstComponent"])?,find(&r["secondComponent"])?);
        if a==z||!keys.insert((a.min(z),a.max(z))){return Err("E_BINDING: isolated unique unordered moving-bottom link".into());}
        let k=real(&r["stiffnessNewtonsPerMetre"])?;
        let damping=real(&r["dampingNewtonSecondsPerMetre"])?;
        let rest=real(&r["restOffsetDifferenceMetres"])?;
        if k<0.||damping<0.||(k==0.&&damping==0.){return Err("E_SCOPE: passive nontrivial suspension link".into());}
        b.reserve(u64::try_from(bodies[a].name.len().checked_add(bodies[z].name.len()).ok_or("E_LIMIT: reciprocal names")?)?)?;
        links.push(Link{a,z,name_a:bodies[a].name.clone(),name_z:bodies[z].name.clone(),k,damping,rest});
    }
    Ok(links)
}

pub(super) fn trial(p:&Plan,states:&[State],water:&[[f64;4]],gravity:f64,dt:f64,b:&mut Budget,c:&AtomicBool)->Result<Vec<State>>{
    let n=states.len();
    b.reserve(bytes(n,16)?)?;
    b.with_live_scope(|b|{
        let cells=n.checked_mul(n).ok_or("E_LIMIT: linked bottom matrix")?;
        b.reserve(bytes(cells,8)?.checked_add(bytes(n,16)?).ok_or("E_LIMIT: linked bottom matrix and rhs")?)?;
        let mut matrix=vec![0.;cells];
        let mut rhs=vec![0.;n];
        for (i,(body,s)) in p.bodies.iter().zip(states).enumerate(){
            let mut depth=0.;
            for &(cell,_) in &body.faces{b.charge(6,c)?;depth+=water[cell][0];}
            matrix[i*n+i]=body.mass;
            rhs[i]=body.mass*s.velocity+dt*0.5*(body.force-p.density*gravity*p.area*depth);
        }
        let half=dt*0.5;
        for l in &p.links{
            b.charge(26,c)?;
            let(a,z)=(l.a,l.z);
            let weight=half*(l.damping+half*l.k);
            matrix[a*n+a]+=weight;matrix[z*n+z]+=weight;
            matrix[a*n+z]-=weight;matrix[z*n+a]-=weight;
            let load=half*l.k*(states[z].offset-states[a].offset-l.rest);
            rhs[a]+=load;rhs[z]-=load;
        }
        // Positive mass plus a passive graph Laplacian is SPD. Failure to
        // represent that at the actual grant/precision fails closed.
        for i in 0..n{for j in 0..=i{
            b.charge(bytes(j+1,3)?,c)?;
            let r=matrix[i*n+j]-(0..j).map(|k|matrix[i*n+k]*matrix[j*n+k]).sum::<f64>();
            if i==j{
                if !r.is_finite()||r<=0.{return Err("E_NUMERIC: unresolved linked moving bottom midpoint pivot".into());}
                matrix[i*n+i]=r.sqrt();
            }else{matrix[i*n+j]=r/matrix[j*n+j];}
        }}
        for i in 0..n{
            b.charge(bytes(i+1,3)?,c)?;
            rhs[i]=(rhs[i]-(0..i).map(|j|matrix[i*n+j]*rhs[j]).sum::<f64>())/matrix[i*n+i];
        }
        for i in (0..n).rev(){
            b.charge(bytes(n-i,3)?,c)?;
            rhs[i]=(rhs[i]-(i+1..n).map(|j|matrix[j*n+i]*rhs[j]).sum::<f64>())/matrix[i*n+i];
        }
        let out=states.iter().zip(rhs).map(|(s,w)|State{offset:s.offset+dt*w,velocity:2.*w-s.velocity}).collect::<Vec<_>>();
        if out.iter().any(|s|!s.offset.is_finite()||!s.velocity.is_finite()){
            return Err("E_NUMERIC: finite actual linked bottom pose".into());
        }
        Ok(out)
    })
}

/// Bound each body's speed from the entire coupled mechanical energy. All
/// water mass bounds any held hydrostatic load during the split; passive
/// damping cannot feed the suspension. For discrete midpoint steps its
/// work identity gives the same energy increment bound as the continuous law.
pub(super) fn restrict(p:&Plan,states:&[State],volume:Range,g:f64,remaining:f64,b:&mut Budget,c:&AtomicBool)->Result<f64>{
    let e=Range::exact;
    let mut twice_energy=e(0.);
    let mut drive_squared=e(0.);
    let pressure=e(p.density).mul(e(g)).mul(volume);
    for (body,s) in p.bodies.iter().zip(states){
        b.charge(42,c)?;
        twice_energy=twice_energy.add(e(body.mass).mul(e(s.velocity).square()));
        drive_squared=drive_squared.add(e(body.force.abs()).add(pressure).square().div(e(body.mass)));
    }
    for l in &p.links{
        b.charge(24,c)?;
        twice_energy=twice_energy.add(e(l.k).mul(e(states[l.z].offset).sub(e(states[l.a].offset)).sub(e(l.rest)).square()));
    }
    let root=|r:Range,b:&mut Budget|interval::sqrt_range(if r.defined{Range::interval(r.low.max(0.),r.high)}else{r},b,c);
    let s=root(twice_energy,b)?.add(e(remaining).mul(root(drive_squared,b)?));
    if !s.defined{return Err("E_NUMERIC: conservative suspension travel energy".into());}
    let mut dt=p.step.min(remaining);
    for body in &p.bodies{
        let speed=s.div(root(e(body.mass),b)?);
        if !speed.defined{return Err("E_NUMERIC: conservative linked bottom body speed".into());}
        if speed.high>0.{dt=dt.min(p.travel/speed.high);}
    }
    Ok(dt)
}

#[derive(Clone,Copy)]
pub(super) struct Exchange{pub impulse:Range,pub stores:Range,pub dissipation:Range,pub residual:Range,pub count:usize}
impl Exchange{
    pub(super) fn new()->Self{let z=Range::exact(0.);Self{impulse:z,stores:z,dissipation:z,residual:z,count:0}}
    pub(super) fn wire(self)->Value{
        let w=|x:Range|json!([x.low,x.high]);
        json!({"schema":"asterion.native-reciprocal-bottom-suspension-observation/1","observedLinkHalfUpdates":self.count,
            "signedFirstEndpointImpulseNewtonSeconds":w(self.impulse),"signedElasticEnergyChangeJoules":w(self.stores),
            "dissipatedEnergyJoules":w(self.dissipation),"absolutePairWorkResidualJoules":w(self.residual)})
    }
}
pub(super) fn observe(p:&Plan,old:&[State],new:&[State],dt:f64,ledger:&mut Exchange,
    impulse:&mut[Range],work:&mut[Range],b:&mut Budget,c:&AtomicBool)->Result<()>{
    let e=Range::exact;
    for l in &p.links{
        b.charge(158,c)?;
        let(a,z)=(l.a,l.z);
        let extension=|s:&[State]|e(s[z].offset).sub(e(s[a].offset)).sub(e(l.rest));
        let x=extension(old);
        let y=extension(new);
        let midpoint=|i:usize|e(old[i].velocity).add(e(new[i].velocity)).mul(e(0.5));
        let relative=midpoint(z).sub(midpoint(a));
        let half_stiffness=e(0.5).mul(e(l.k));
        let force=half_stiffness.mul(x.add(y)).add(e(l.damping).mul(relative));
        let j=force.mul(e(dt));
        let wa=force.mul(e(new[a].offset).sub(e(old[a].offset)));
        let wz=force.neg().mul(e(new[z].offset).sub(e(old[z].offset)));
        let elastic=half_stiffness.mul(y.square().sub(x.square()));
        let mut diss=e(l.damping).mul(relative.square()).mul(e(dt));
        if diss.defined{diss.low=diss.low.max(0.);}
        let balance=wa.add(wz).add(elastic).add(diss);
        if [j,wa,wz,elastic,diss,balance].iter().any(|v|!v.defined)||balance.low.abs().max(balance.high.abs())>p.work_limit{
            return Err("E_EVIDENCE: independently observed reciprocal suspension work and dissipation".into());
        }
        impulse[a]=impulse[a].add(j);impulse[z]=impulse[z].sub(j);
        work[a]=work[a].add(wa);work[z]=work[z].add(wz);
        ledger.impulse=ledger.impulse.add(j);
        ledger.stores=ledger.stores.add(elastic);
        ledger.dissipation=ledger.dissipation.add(diss);
        ledger.residual=ledger.residual.add(e(balance.low.abs().max(balance.high.abs())));
        ledger.count=ledger.count.checked_add(1).ok_or("E_LIMIT: suspension observation population")?;
        if [ledger.impulse,ledger.stores,ledger.dissipation,ledger.residual].iter().any(|r|!r.defined)||ledger.residual.high>p.total_work_limit{
            return Err("E_EVIDENCE: cumulative independent suspension energy closure".into());
        }
    }
    Ok(())
}
pub(super) fn bind(receipt:&Value,policy:&Value,steps:usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let raw=&policy["suspensionLinks"];
    if raw.is_null()||raw.as_array().is_some_and(Vec::is_empty){
        if !receipt.is_null(){return Err("E_BINDING: unauthored reciprocal suspension evidence".into());}
        return Ok(());
    }
    let rows=array(raw)?;
    let count=steps.checked_mul(rows.len()).and_then(|v|v.checked_mul(2)).ok_or("E_LIMIT: retained reciprocal suspension half updates")?;
    if receipt["schema"]!="asterion.native-reciprocal-bottom-suspension-observation/1"||size(&receipt["observedLinkHalfUpdates"])?!=count||
        array(&receipt["orderedEndpoints"])?.len()!=rows.len(){return Err("E_BINDING: reciprocal suspension frontier population".into());}
    for (r,observed) in rows.iter().zip(array(&receipt["orderedEndpoints"])?){
        b.charge(16,c)?;
        if observed[0]!=r["firstComponent"]||observed[1]!=r["secondComponent"]{return Err("E_BINDING: original reciprocal suspension endpoints changed".into());}
    }
    for key in ["signedFirstEndpointImpulseNewtonSeconds","signedElasticEnergyChangeJoules","dissipatedEnergyJoules","absolutePairWorkResidualJoules"]{
        let v=array(&receipt[key])?;
        if v.len()!=2||real(&v[0])?>real(&v[1])?||(key=="dissipatedEnergyJoules"||key=="absolutePairWorkResidualJoules")&&real(&v[0])?<0.||
            key=="absolutePairWorkResidualJoules"&&real(&v[1])?>real(&policy["maximumCumulativeWorkResidualJoules"])?{
            return Err("E_BINDING: authentic retained suspension exchange enclosure".into());
        }
    }
    Ok(())
}
pub(super) fn merge(before:&mut Value,after:&Value,limit:f64)->Result<()>{
    if before.is_null()&&after.is_null(){return Ok(());}
    if before["schema"]!=after["schema"]||before["orderedEndpoints"]!=after["orderedEndpoints"]{return Err("E_BINDING: shared reciprocal suspension authority".into());}
    before["observedLinkHalfUpdates"]=json!(size(&before["observedLinkHalfUpdates"])?.checked_add(size(&after["observedLinkHalfUpdates"])?).ok_or("E_LIMIT: total reciprocal link updates")?);
    for key in ["signedFirstEndpointImpulseNewtonSeconds","signedElasticEnergyChangeJoules","dissipatedEnergyJoules","absolutePairWorkResidualJoules"]{
        let parse=|v:&Value|->Result<Range>{Ok(Range::interval(real(&v[0])?,real(&v[1])?))};
        let r=parse(&before[key])?.add(parse(&after[key])?);
        if !r.defined||key=="absolutePairWorkResidualJoules"&&r.high>limit{return Err("E_EVIDENCE: cumulative suspended bottom link exchange".into());}
        before[key]=json!([r.low,r.high]);
    }
    Ok(())
}
