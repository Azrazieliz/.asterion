//! Bounds the actual rounded glTF translation and scale evaluator, not a
//! nominal chord between recorded render frames. Used only by the declared
//! independent original scene guard.
use super::*;
use crate::{owned_inference::Budget,owned_mechanics::interval::Range};
pub(in super::super) type Matrix=[[Range;4];4];
fn round32(x:Range)->Range{if x.defined{Range::interval(f64::from(x.low as f32),f64::from(x.high as f32))}else{x}}
fn exact(m:M4)->Matrix{m.map(|column|column.map(|x|Range::exact(f64::from(x))))}
fn interval_mul(a:Matrix,b:Matrix)->Matrix{
    std::array::from_fn(|col|std::array::from_fn(|row|(0..4).fold(Range::exact(0.),|sum,i|
        round32(sum.add(round32(a[i][row].mul(b[col][i])))))))
}
pub(in super::super) fn position(m:Matrix,p:V3)->[Range;3]{
    std::array::from_fn(|row|{
        let terms:[Range;3]=std::array::from_fn(|i|round32(m[i][row].mul(Range::exact(f64::from(p[i])))));
        round32(round32(round32(terms[0].add(terms[1])).add(terms[2])).add(m[3][row]))
    })
}
fn hull(a:Range,z:Range)->Result<Range>{
    if !a.defined||!z.defined{return Err("E_SCOPE: finite enclosed original authored pose".into());}
    Ok(Range::interval(a.low.min(z.low),a.high.max(z.high)))
}
fn cubic(a:Range,z:Range,m:Range,n:Range,span:Range,u:Range)->Range{
    let f=|value:f64|Range::exact(value);
    let two=|value:Range|round32(value.mul(f(2.)));
    let three=|value:Range|round32(value.mul(f(3.)));
    let u2=round32(u.mul(u));let u3=round32(u2.mul(u));
    let h0=round32(round32(two(u3).sub(three(u2))).add(f(1.)));
    let h1=round32(round32(u3.sub(two(u2))).add(u));
    let h2=round32(two(u3).neg().add(three(u2)));
    let h3=round32(u3.sub(u2));
    round32(h0.mul(a).add(h1.mul(span).mul(m)).add(h2.mul(z)).add(h3.mul(span).mul(n)))
}
fn channel_range(track:&Channel,time:Range,b:&mut Budget,c:&AtomicBool)->Result<[Range;3]>{
    let n=track.times.len();
    if n==0||track.components!=3{return Err("E_BINDING: original timed translation or scale curve".into());}
    let first=track.times.partition_point(|t|*t<=time.low).saturating_sub(1).min(n-1);
    let last=track.times.partition_point(|t|*t<=time.high).saturating_sub(1).min(n-1);
    let slots=if track.interpolation==Interpolation::Cubic{3}else{1};
    let mut result:Option<[Range;3]>=None;
    for i in first..=last{
        b.charge(1024,c)?;
        let j=(i+1).min(n-1);
        let width=track.times[j]-track.times[i];
        let at=|r:usize,lane:usize,k:usize|Range::exact(f64::from(track.values[(r*slots+lane)*3+k]));
        let seen=if width>0.{
            let u=time.sub(Range::exact(track.times[i])).div(Range::exact(width));
            round32(Range::interval(u.low.clamp(0.,1.),u.high.clamp(0.,1.)))
        }else{Range::exact(0.)};
        let next=std::array::from_fn(|k|{
            let a=at(i,usize::from(slots==3),k);
            if j==i||track.interpolation==Interpolation::Step{return a;}
            let z=at(j,usize::from(slots==3),k);
            if slots==3{cubic(a,z,at(i,2,k),at(j,0,k),Range::exact(width),seen)}
            else{round32(round32(a.mul(round32(Range::exact(1.).sub(seen)))).add(round32(z.mul(seen))))}
        });
        result=Some(if let Some(old)=result{[hull(old[0],next[0])?,hull(old[1],next[1])?,hull(old[2],next[2])?]}else{next});
    }
    result.ok_or_else(||"E_BINDING: no original rendered geometry curve intersects the signed time cell".into())
}
pub(in super::super) fn bounds(rig:&Rig,clip:usize,time:Range,active:&[bool],b:&mut Budget,c:&AtomicBool)->Result<Vec<Matrix>>{
    let anim=rig.animations.get(clip).ok_or("E_CLOCK: exact original world guard clip index is absent")?;
    if !time.defined||time.low<anim.start||time.high>anim.end||active.len()!=rig.nodes.len(){
        return Err("E_CLOCK: signed swept guard extent lies outside the actual conventional clip".into());
    }
    if anim.coordinate.is_some()||!anim.surfaces.is_empty(){return Err("E_CAPABILITY: swept GLB translation/scale guard cannot replace a solved deformation law".into());}
    let count=rig.nodes.len();
    b.reserve(u64::try_from(count)?.checked_mul(768).ok_or("E_LIMIT: independent binary32 world matrix interval state")?)?;
    let mut translations=vec![None;count];let mut scales=vec![None;count];
    for channel in &anim.channels{
        b.charge(64,c)?;
        if !active.get(channel.node).copied().unwrap_or(false){continue;}
        match channel.property{
            Property::Translation=>translations[channel.node]=Some(channel_range(channel,time,b,c)?),
            Property::Scale=>scales[channel.node]=Some(channel_range(channel,time,b,c)?),
            _=>return Err("E_CAPABILITY: swept original guard requires translation/scale and static rotational or morph authority".into()),
        }
    }
    let literal=|v:V3|v.map(|n|Range::exact(f64::from(n)));
    let mut world=vec![exact(IDENTITY);count];
    for &i in &rig.order{
        b.charge(1536,c)?;
        if !active[i]{continue;}
        let node=&rig.nodes[i];
        if node.skin.is_some(){return Err("E_CAPABILITY: independently bounded original translation/scale sweep cannot assume a skinning law".into());}
        let local=if let Some(m)=node.matrix{
            if translations[i].is_some()||scales[i].is_some(){return Err("E_BINDING: matrix source and animated TRS conflict".into());}
            exact(m)
        }else{
            let rotation=exact(trs([0.;3],quaternion(node.rotation)?,[1.;3]));
            let scale=scales[i].unwrap_or_else(||literal(node.scale));
            let translation=translations[i].unwrap_or_else(||literal(node.translation));
            let mut local=rotation;
            for col in 0..3{for row in 0..3{local[col][row]=round32(rotation[col][row].mul(scale[col]));}}
            local[3][..3].copy_from_slice(&translation);local
        };
        world[i]=if let Some(parent)=node.parent{interval_mul(world[parent],local)}else{local};
        if world[i].iter().flatten().any(|r|!r.defined){return Err("E_NUMERIC: original world transform enclosure overflow".into());}
    }
    Ok(world)
}
pub(in super::super) fn ancestry(rig:&Rig,asset:&Asset,b:&mut Budget,c:&AtomicBool)->Result<Vec<bool>>{
    b.reserve(rig.nodes.len()as u64+64)?;let mut active=vec![false;rig.nodes.len()];
    for object in &asset.instances{
        if !object.geometry.deformation.morphs.is_empty()||!object.geometry.deformation.influences.is_empty(){
            return Err("E_CAPABILITY: swept translation/scale proof cannot assume an original morph or skin deformation".into());
        }
        let mut node=Some(object.node);
        while let Some(i)=node{
            b.charge(64,c)?;
            let present=active.get_mut(i).ok_or("E_BINDING: active original swept geometry ancestry")?;
            if *present{break;}
            *present=true;node=rig.nodes[i].parent;
        }
    }Ok(active)
}
