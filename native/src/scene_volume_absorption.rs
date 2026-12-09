//! Actual native Beer-Lambert transport through retained posed closed shells.
//! Homogeneous or spatially affine nonrefracting absorption, not scattering
//! or a substitute for surface material authority.
use super::{position,Asset,NativeView,V3};
use crate::{native_geometry::{exact_affine_enclosure,orientation_2d,Bvh,Interval,Ray},owned_inference::Budget,owned_mechanics::interval::{self,Range},Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

#[derive(Clone,Copy,Debug)]
pub(super) struct Policy{pairs:usize,crossings:usize,uncertainty:f64,optical:Option<f64>}
impl Policy{
    pub(super) fn read(v:&Value)->Result<Self>{
        let optical=match v["schema"].as_str(){
            Some("asterion.native-posed-homogeneous-absorption/1") if v.as_object().is_some_and(|m|m.len()==4)=>None,
            Some("asterion.native-posed-affine-absorption/1") if v.as_object().is_some_and(|m|m.len()==5)=>
                Some(v["maximumOpticalDepthUncertainty"].as_f64().filter(|v|v.is_finite()&&*v>0.)
                    .ok_or("E_SCOPE: independently directed affine optical uncertainty grant")?),
            _=>return Err("E_SCOPE: exact signed native volume ray policy".into()),
        };
        let pairs=usize::try_from(v["maximumIndependentShellPairs"].as_u64().filter(|n|(1..=16_777_216).contains(n))
            .ok_or("E_LIMIT: actual native volume shell pair grant")?)?;
        let crossings=usize::try_from(v["maximumCrossingsPerRay"].as_u64().filter(|n|(2..=64).contains(n))
            .ok_or("E_LIMIT: actual supported homogeneous volume crossing grant")?)?;
        let uncertainty=v["maximumPathLengthUncertaintyMetres"].as_f64().filter(|v|v.is_finite()&&*v>0.)
            .ok_or("E_SCOPE: positive independent native volume metric uncertainty bound")?;
        Ok(Self{pairs,crossings,uncertainty,optical})
    }
    pub(super) fn value(self)->Value{
        let mut result=json!({"schema":if self.optical.is_some(){"asterion.native-posed-affine-absorption/1"}
                else{"asterion.native-posed-homogeneous-absorption/1"},
            "maximumIndependentShellPairs":self.pairs,"maximumCrossingsPerRay":self.crossings,"maximumPathLengthUncertaintyMetres":self.uncertainty});
        if let Some(optical)=self.optical{result["maximumOpticalDepthUncertainty"]=json!(optical);}
        result
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Law{
    Homogeneous(V3),
    Affine{base:V3,origin:V3,gradients:[V3;3]},
}
impl Law{
    fn admit(self,instance:&super::Instance,policy:Policy,b:&mut Budget,c:&AtomicBool)->Result<()>{
        let Self::Affine{base,origin,gradients}=self else{return Ok(());};
        if policy.optical.is_none(){return Err("E_SCOPE: actual spatially affine absorption needs the separate optical depth grant".into());}
        b.with_live_scope(|b|{
            let geometry=&instance.geometry;
            b.reserve(u64::try_from(geometry.positions.len())?.checked_add(128).ok_or("E_LIMIT: posed affine shell vertex use")?)?;
            let mut seen=vec![false;geometry.positions.len()];
            for face in &geometry.triangles{for &i in face{
                b.charge(48,c)?;
                if std::mem::replace(&mut seen[i as usize],true){continue;}
                let p=position(instance.world,geometry.positions[i as usize]).map(f64::from);
                for (k,g) in gradients.iter().enumerate(){
                    let g=g.map(f64::from);
                    let coeff=[g[0],g[1],g[2],-g[0],-g[1],-g[2]];
                    let at=[p[0],p[1],p[2],f64::from(origin[0]),f64::from(origin[1]),f64::from(origin[2])];
                    let [lo,_]=exact_affine_enclosure(&coeff,&at,f64::from(base[k]),b,c)?;
                    // The actual occupied interior lies in the convex hull
                    // of its independently closed indexed boundary.
                    if lo<0.{return Err("E_EVIDENCE: signed spatial absorption becomes negative on the actual posed volume".into());}
                }
            }}
            Ok(())
        })?;
        Ok(())
    }
    fn at(self,k:usize,point:[Range;3])->Result<Range>{
        match self{
            Self::Homogeneous(coefficient)=>Ok(Range::exact(f64::from(coefficient[k]))),
            Self::Affine{base,origin,gradients}=>{
                let value=(0..3).fold(Range::exact(f64::from(base[k])),|sum,axis|
                    sum.add(Range::exact(f64::from(gradients[k][axis])).mul(point[axis].sub(Range::exact(f64::from(origin[axis]))))));
                if !value.defined||value.high<0.{return Err("E_NUMERIC: actual directed affine absorption coefficient".into());}
                // Nonnegative on each admitted posed shell by its exact
                // world vertex certificate, including a true zero density.
                Ok(Range::interval(value.low.max(0.),value.high))
            }
        }
    }
}

#[derive(Clone,Copy)]struct Surface{instance:usize,triangle:usize,medium:usize,edge_mates:[usize;3]}
pub(super) struct Volumes{tree:Bvh,faces:Vec<Surface>,media:Vec<Law>,policy:Policy}
#[derive(Clone,Copy)]struct Crossing{medium:usize,parameter:Range,face:usize,mate:Option<usize>,front_facing:bool}
#[derive(Clone,Copy)]struct Segment{start:Range,end:Range,coefficient:Law}
pub(super) struct Path{segments:[Option<Segment>;64],used:usize,metric:Range,uncertainty:f64,optical:Option<f64>,ray:Ray}

fn verify_closed(instance:&super::Instance,grant:usize,remaining:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<[usize;3]>>{
    let g=&instance.geometry;
    let mates=b.with_live_scope(|b|{
        b.reserve(u64::try_from(g.positions.len())?.checked_mul(160)
            .and_then(|v|v.checked_add(u64::try_from(g.triangles.len()).ok()?.checked_mul(512)?))
            .ok_or("E_LIMIT: actual posed volume topology and metric proof workspace")?)?;
        let mut edges=BTreeMap::<[u32;2],([u32;2],usize,usize)>::new();
        let mut mates=vec![[usize::MAX;3];g.triangles.len()];
        let mut source=Vec::new();source.try_reserve_exact(g.triangles.len())?;
        for (face_index,&face) in g.triangles.iter().enumerate(){
            for i in 0..3{
                b.charge(160,c)?;
                let a=face[(i+1)%3];let z=face[(i+2)%3];let key=[a.min(z),a.max(z)];
                if a==z{return Err("E_EVIDENCE: native volume boundary repeats a vertex in one edge".into());}
                if let Some(&(direction,earlier,opposite))=edges.get(&key){
                    if mates[earlier][opposite]!=usize::MAX||direction!=[z,a]{
                        return Err("E_EVIDENCE: native volume needs a consistently oriented two-sided shell".into());
                    }
                    mates[earlier][opposite]=face_index;mates[face_index][i]=earlier;
                }else{edges.insert(key,([a,z],face_index,i));}
            }
            source.push(face.map(|i|i as usize));
        }
        if source.is_empty()||mates.iter().any(|row|row.contains(&usize::MAX)){
            return Err("E_EVIDENCE: actual native absorbing boundary is not closed".into());
        }
        let vertex=|i:usize|position(instance.world,g.positions[i]).map(f64::from);
        for face in &source{
            let points=face.map(vertex);
            let mut binary_nondegenerate=false;
            for axis in 0..3{
                if !orientation_2d(points.map(|q|[q[(axis+1)%3],q[(axis+2)%3]]),b,c)?.is_eq(){
                    binary_nondegenerate=true;break;
                }
            }
            if !binary_nondegenerate{return Err("E_EVIDENCE: actual posed absorbing shell has a degenerate triangle".into());}
        }
        let tree=Bvh::build(source.len(),8,|i|Ok(source[i].map(vertex)),b,c)?;
        let (actual,conflicts)=tree.surface_intersections(&source,grant.min(*remaining),1,b,c)?;
        *remaining=remaining.checked_sub(actual).ok_or("E_LIMIT: cumulative independent volume pairs")?;
        if !conflicts.is_empty(){return Err("E_EVIDENCE: actual native absorbing shell self-intersects".into());}
        Ok(mates)
    })?;
    b.reserve(u64::try_from(mates.capacity())?.checked_mul(24).ok_or("E_LIMIT: retained exact volume adjacency")?)?;
    Ok(mates)
}
impl Volumes{
    pub(super) fn prepare(asset:&Asset,view:&NativeView,policy:Option<Policy>,b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let mut active=Vec::new();let mut triangles=0usize;let mut scratch=0u64;
        for (i,instance) in asset.instances.iter().enumerate().filter(|(_,i)|view.includes(i)){
            let mut law=None;let mut found=0usize;
            for t in 0..instance.geometry.triangles.len(){
                b.charge(32,c)?;
                let material=&asset.materials[instance.face_material(t)];
                let Some(coefficient)=material.volume_absorption else{continue;};
                if material.base[3]!=0.||!material.blend{
                    return Err("E_SCOPE: material animation cannot give an enrolled clear volume boundary a competing surface opacity".into());
                }
                if law.is_some_and(|v|v!=coefficient){return Err("E_SCOPE: one homogeneous absorbing law per closed native instance".into());}
                law=Some(coefficient);found+=1;
            }
            if let Some(law)=law{
                if policy.is_none(){return Err("E_SCOPE: actual absorbing geometry needs explicitly admitted native volume transport".into());}
                if found!=instance.geometry.triangles.len(){return Err("E_SCOPE: entire exact native boundary must use one enrolled homogeneous absorbing law".into());}
                triangles=triangles.checked_add(found).ok_or("E_LIMIT: actual native absorbing triangle population")?;
                b.reserve(192)?;scratch+=192;active.push((i,law));
            }
        }
        if active.is_empty(){return Ok(None);}
        let policy=policy.ok_or("E_SCOPE: explicit native volume profile")?;
        b.reserve(u64::try_from(triangles)?.checked_mul(80).ok_or("E_LIMIT: retained native absorbing triangle bindings")?)?;
        let mut faces=Vec::new();faces.try_reserve_exact(triangles)?;
        b.reserve(u64::try_from(active.len())?.checked_mul(112).ok_or("E_LIMIT: retained actual absorption laws")?)?;
        let mut media=Vec::new();media.try_reserve_exact(active.len())?;
        let mut remaining=policy.pairs;
        for (index,law) in active{
            let instance=&asset.instances[index];
            let mates=verify_closed(instance,policy.pairs,&mut remaining,b,c)?;
            law.admit(instance,policy,b,c)?;
            let retained=u64::try_from(mates.capacity())?.checked_mul(24).ok_or("E_LIMIT: actual checked volume adjacency bytes")?;
            let medium=media.len();media.push(law);let first=faces.len();
            for (triangle,edge_mates) in mates.into_iter().enumerate(){
                b.charge(56,c)?;faces.push(Surface{instance:index,triangle,medium,edge_mates:edge_mates.map(|v|first+v)});
            }
            b.release(retained);
        }
        b.release(scratch);
        let tree=Bvh::build(faces.len(),8,|i|{
            let row=faces[i];let instance=&asset.instances[row.instance];let g=&instance.geometry;
            Ok(g.triangles[row.triangle].map(|i|position(instance.world,g.positions[i as usize]).map(f64::from)))
        },b,c)?;
        Ok(Some(Self{tree,faces,media,policy}))
    }
    pub(super) fn trace(&self,ray:Ray,b:&mut Budget,c:&AtomicBool)->Result<Path>{
        let mut excluded=[usize::MAX;64];let mut hits=[None;64];let mut count=0usize;
        let parameter=Interval::open(0.,f64::INFINITY);
        loop{
            let hit=self.tree.closest(ray,parameter,&excluded[..count],b,c)?;
            let Some(hit)=hit else{break;};
            if count==self.policy.crossings{return Err("E_RESOURCE_EXHAUSTED: actual native absorption crossing grant".into());}
            b.charge(224,c)?;
            let surface=self.faces[hit.index];
            let mut edge=None;
            for (i,bound) in hit.barycentric_bounds.iter().enumerate(){
                if bound[0]>0.{continue;}
                if *bound!=[0.;2]||edge.replace(i).is_some(){
                    return Err("E_UNIDENTIFIED: actual volume ray touches an unresolved original vertex".into());
                }
            }
            let bound=Range::interval(hit.parameter_bounds[0],hit.parameter_bounds[1]);
            if !bound.defined||bound.low<0.{return Err("E_NUMERIC: directed native volume ray metric parameter".into());}
            hits[count]=Some(Crossing{medium:surface.medium,parameter:bound,face:hit.index,
                mate:edge.map(|i|surface.edge_mates[i]),front_facing:hit.front_facing});
            let at=excluded[..count].binary_search(&hit.index).err().ok_or("E_INVARIANT: exact volume crossing exclusion")?;
            excluded.copy_within(at..count,at+1);excluded[at]=hit.index;count+=1;
        }
        // Two exact transversal hits on the same original indexed edge
        // describe one crossing when facing agrees, or a tangent when it
        // opposes. No closeness epsilon merges nearby independent shells.
        let mut keep=[true;64];
        for (index,entry) in hits[..count].iter().enumerate(){
            let Some(entry)=entry else{continue;};
            let Some(mate)=entry.mate else{continue;};
            if !keep[index]{continue;}
            let mut partner=None;
            for (i,other) in hits[..count].iter().enumerate(){
                b.charge(32,c)?;
                if let Some(other)=other{
                    if other.face==mate&&other.medium==entry.medium&&other.mate==Some(entry.face){
                        partner=Some((i,other));break;
                    }
                }
            }
            let (i,other)=partner.ok_or("E_UNIDENTIFIED: actual volume ray lacks the second transverse side of its shared edge")?;
            if i<=index||other.parameter.low!=entry.parameter.low||other.parameter.high!=entry.parameter.high{
                return Err("E_INTEGRITY: actual exact volume edge hit order and metric parameter disagree".into());
            }
            keep[i]=false;keep[index]=entry.front_facing==other.front_facing;
        }
        let metric=if count==0{Range::exact(1.)}else{
            interval::sqrt_range(ray.direction.iter().fold(Range::exact(0.),|sum,v|sum.add(Range::exact(*v).square())),b,c)?
        };
        if !metric.defined||metric.low<=0.{return Err("E_NUMERIC: actual native absorption ray metric norm".into());}
        // A closed bounded shell is outside at infinity, even if the
        // receiver itself starts inside. Work backwards to obtain the
        // exact interior segments without camera-side assumptions.
        let mut open=[None;64];let mut used=0usize;let mut segments=[None;64];let mut retained=0usize;
        for (index,entry) in hits[..count].iter().enumerate().rev(){
            if !keep[index]{continue;}
            let Some(entry)=*entry else{continue;};
            b.charge(96+u64::try_from(used)?*16,c)?;
            let paired=open[..used].iter().position(|x:&Option<Crossing>|x.is_some_and(|v|v.medium==entry.medium));
            if let Some(i)=paired{
                let other=open[i].take().ok_or("E_INVARIANT: actual paired original volume crossings")?;
                open[i]=open[used-1].take();used-=1;
                segments[retained]=Some(Segment{start:entry.parameter,end:other.parameter,coefficient:self.media[entry.medium]});retained+=1;
            }else{open[used]=Some(entry);used+=1;}
        }
        for entry in open[..used].iter().flatten(){
            b.charge(48,c)?;
            segments[retained]=Some(Segment{start:Range::exact(0.),end:entry.parameter,coefficient:self.media[entry.medium]});retained+=1;
        }
        Ok(Path{segments,used:retained,metric,uncertainty:self.policy.uncertainty,optical:self.policy.optical,ray})
    }
}
impl Path{
    pub(super) fn at(&self,parameter:Option<[f64;2]>,b:&mut Budget,c:&AtomicBool)->Result<V3>{
        let mut depth=[Range::exact(0.);3];
        for segment in self.segments[..self.used].iter().flatten(){
            b.charge(240,c)?;
            if parameter.is_some_and(|[_,upper]|upper<=segment.start.low){continue;}
            let clip=|p:Range|match parameter{
                Some([a,z])=>Range::interval(p.low.min(a),p.high.min(z)),None=>p,
            };
            let [start,end]=[clip(segment.start),clip(segment.end)];
            let length=end.sub(start);
            if !length.defined{return Err("E_NUMERIC: actual finite native absorption interval".into());}
            let length=Range::interval(length.low.max(0.),length.high.max(0.)).mul(self.metric);
            let uncertainty=Range::exact(length.high).sub(Range::exact(length.low));
            if !length.defined||!uncertainty.defined||uncertainty.high>self.uncertainty{
                return Err("E_UNIDENTIFIED: directed native volume path length exceeds its signed uncertainty grant".into());
            }
            if length.high==0.{continue;}
            let point=if matches!(segment.coefficient,Law::Affine{..}){
                b.charge(224,c)?;
                let centre=start.mul(Range::exact(0.5)).add(end.mul(Range::exact(0.5)));
                std::array::from_fn(|axis|Range::exact(self.ray.origin[axis]).add(Range::exact(self.ray.direction[axis]).mul(centre)))
            }else{[Range::exact(0.);3]};
            // The mean of an affine law along a straight segment is its
            // exact law at the midpoint. No sampling/step bias is hidden.
            for (k,section) in depth.iter_mut().enumerate(){*section=section.add(length.mul(segment.coefficient.at(k,point)?));}
        }
        for range in &depth{
            if !range.defined{return Err("E_NUMERIC: finite accumulated native absorption".into());}
            if let Some(maximum)=self.optical{
                let spread=Range::exact(range.high).sub(Range::exact(range.low));
                if !spread.defined||spread.high>maximum{return Err("E_UNIDENTIFIED: independently directed affine optical depth exceeds its signed uncertainty".into());}
            }
        }
        Ok(depth.map(|d|libm::exp(-(d.low*0.5+d.high*0.5).max(0.))as f32))
    }
}
