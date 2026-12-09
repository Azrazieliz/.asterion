//! Actual native Beer-Lambert transport through retained posed closed shells.
//! This is homogeneous nonrefracting absorption, not scattering or a
//! substitute for surface material authority.
use super::{position,Asset,NativeView,V3};
use crate::{native_geometry::{orientation_2d,Bvh,Interval,Ray},owned_inference::Budget,owned_mechanics::interval::{self,Range},Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

#[derive(Clone,Copy,Debug)]
pub(super) struct Policy{pairs:usize,crossings:usize,uncertainty:f64}
impl Policy{
    pub(super) fn read(v:&Value)->Result<Self>{
        if v["schema"]!="asterion.native-posed-homogeneous-absorption/1"||v.as_object().is_none_or(|m|m.len()!=4){
            return Err("E_SCOPE: exact signed native homogeneous volume ray policy".into());
        }
        let pairs=usize::try_from(v["maximumIndependentShellPairs"].as_u64().filter(|n|(1..=16_777_216).contains(n))
            .ok_or("E_LIMIT: actual native volume shell pair grant")?)?;
        let crossings=usize::try_from(v["maximumCrossingsPerRay"].as_u64().filter(|n|(2..=64).contains(n))
            .ok_or("E_LIMIT: actual supported homogeneous volume crossing grant")?)?;
        let uncertainty=v["maximumPathLengthUncertaintyMetres"].as_f64().filter(|v|v.is_finite()&&*v>0.)
            .ok_or("E_SCOPE: positive independent native volume metric uncertainty bound")?;
        Ok(Self{pairs,crossings,uncertainty})
    }
    pub(super) fn value(self)->Value{json!({"schema":"asterion.native-posed-homogeneous-absorption/1",
        "maximumIndependentShellPairs":self.pairs,"maximumCrossingsPerRay":self.crossings,"maximumPathLengthUncertaintyMetres":self.uncertainty})}
}

#[derive(Clone,Copy)]struct Surface{instance:usize,triangle:usize,medium:usize}
pub(super) struct Volumes{tree:Bvh,faces:Vec<Surface>,media:Vec<V3>,policy:Policy}
#[derive(Clone,Copy)]struct Crossing{medium:usize,parameter:Range}
#[derive(Clone,Copy)]struct Segment{start:Range,end:Range,coefficient:V3}
pub(super) struct Path{segments:[Option<Segment>;64],used:usize,metric:Range,uncertainty:f64}

fn verify_closed(instance:&super::Instance,grant:usize,remaining:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<()>{
    let g=&instance.geometry;
    b.with_live_scope(|b|{
        b.reserve(u64::try_from(g.positions.len())?.checked_mul(160)
            .and_then(|v|v.checked_add(u64::try_from(g.triangles.len()).ok()?.checked_mul(512)?))
            .ok_or("E_LIMIT: actual posed volume topology and metric proof workspace")?)?;
        let mut edges=BTreeMap::<[u32;2],([u32;2],bool)>::new();
        let mut source=Vec::new();source.try_reserve_exact(g.triangles.len())?;
        for &face in &g.triangles{
            for i in 0..3{
                b.charge(160,c)?;
                let a=face[i];let z=face[(i+1)%3];let key=[a.min(z),a.max(z)];
                if a==z{return Err("E_EVIDENCE: native volume boundary repeats a vertex in one edge".into());}
                if let Some((direction,paired))=edges.get_mut(&key){
                    if *paired||*direction!=[z,a]{return Err("E_EVIDENCE: native volume needs a consistently oriented two-sided shell".into());}
                    *paired=true;
                }else{edges.insert(key,([a,z],false));}
            }
            source.push(face.map(|i|i as usize));
        }
        if source.is_empty()||edges.values().any(|(_,closed)|!*closed){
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
        Ok(())
    })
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
                b.reserve(96)?;scratch+=96;active.push((i,law));
            }
        }
        if active.is_empty(){return Ok(None);}
        let policy=policy.ok_or("E_SCOPE: explicit native volume profile")?;
        b.reserve(u64::try_from(triangles)?.checked_mul(48).ok_or("E_LIMIT: retained native absorbing triangle bindings")?)?;
        let mut faces=Vec::new();faces.try_reserve_exact(triangles)?;
        let mut media=Vec::new();media.try_reserve_exact(active.len())?;
        let mut remaining=policy.pairs;
        for (index,law) in active{
            let instance=&asset.instances[index];
            verify_closed(instance,policy.pairs,&mut remaining,b,c)?;
            let medium=media.len();media.push(law);
            for triangle in 0..instance.geometry.triangles.len(){
                b.charge(24,c)?;faces.push(Surface{instance:index,triangle,medium});
            }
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
            // A tangent or multiple-incident boundary point is not silently
            // treated as a crossing; this profile only certifies interiors.
            if hit.barycentric_bounds.iter().any(|v|v[0]<=0.){
                return Err("E_UNIDENTIFIED: actual volume ray touches an unresolved triangle boundary".into());
            }
            let bound=Range::interval(hit.parameter_bounds[0],hit.parameter_bounds[1]);
            if !bound.defined||bound.low<0.{return Err("E_NUMERIC: directed native volume ray metric parameter".into());}
            hits[count]=Some(Crossing{medium:self.faces[hit.index].medium,parameter:bound});
            let at=excluded[..count].binary_search(&hit.index).err().ok_or("E_INVARIANT: exact volume crossing exclusion")?;
            excluded.copy_within(at..count,at+1);excluded[at]=hit.index;count+=1;
        }
        let metric=if count==0{Range::exact(1.)}else{
            interval::sqrt_range(ray.direction.iter().fold(Range::exact(0.),|sum,v|sum.add(Range::exact(*v).square())),b,c)?
        };
        if !metric.defined||metric.low<=0.{return Err("E_NUMERIC: actual native absorption ray metric norm".into());}
        // A closed bounded shell is outside at infinity, even if the
        // receiver itself starts inside. Work backwards to obtain the
        // exact interior segments without camera-side assumptions.
        let mut open=[None;64];let mut used=0usize;let mut segments=[None;64];let mut retained=0usize;
        for entry in hits[..count].iter().rev().flatten().copied(){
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
        Ok(Path{segments,used:retained,metric,uncertainty:self.policy.uncertainty})
    }
}
impl Path{
    pub(super) fn at(&self,parameter:Option<[f64;2]>,b:&mut Budget,c:&AtomicBool)->Result<V3>{
        let mut depth=[Range::exact(0.);3];
        for segment in self.segments[..self.used].iter().flatten(){
            b.charge(240,c)?;
            let clip=|p:Range|match parameter{
                Some([a,z])=>Range::interval(p.low.min(a),p.high.min(z)),None=>p,
            };
            let length=clip(segment.end).sub(clip(segment.start));
            if !length.defined{return Err("E_NUMERIC: actual finite native absorption interval".into());}
            let length=Range::interval(length.low.max(0.),length.high.max(0.)).mul(self.metric);
            let uncertainty=Range::exact(length.high).sub(Range::exact(length.low));
            if !length.defined||!uncertainty.defined||uncertainty.high>self.uncertainty{
                return Err("E_UNIDENTIFIED: directed native volume path length exceeds its signed uncertainty grant".into());
            }
            for k in 0..3{depth[k]=depth[k].add(length.mul(Range::exact(f64::from(segment.coefficient[k]))));}
        }
        if depth.iter().any(|n|!n.defined){return Err("E_NUMERIC: finite accumulated native absorption".into());}
        Ok(depth.map(|d|libm::exp(-(d.low*0.5+d.high*0.5).max(0.))as f32))
    }
}
