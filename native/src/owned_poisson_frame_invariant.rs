//! Proper pose proposals from original depth without a camera-pose prior.
//! Find descriptor pairs in a local metric frame, then enumerate their
//! two-point, oriented-normal bases. A camera-check original is not an input.
use super::*;
use crate::owned_character_completion::fit_original_metric_seed;

pub(super) fn principal(center:Point,normal:Point,tangent:Point,points:[Point;8],p:&Policy,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<[f64;2]>>{
    b.charge(896,c)?;
    let projected=sub(tangent,scale(normal,dot(normal,tangent)));
    let norm_t=norm(projected);
    if !norm_t.is_finite()||norm_t<=0.{return Ok(None);}
    let u=scale(projected,1./norm_t);let v=cross(normal,u);
    let delta=points.map(|point|sub(point,center));
    let radius=delta.iter().map(|&d|norm(d)).fold(0.,f64::max);
    if !radius.is_finite()||radius<=0.{return Ok(None);}
    // The local height Hessian is represented in an arbitrary metric tangent
    // basis. Its two signed principal curvatures do not encode camera roll.
    let mut matrix=[[0.;3];3];let mut rhs=[0.;3];
    for d in delta{
        let d=scale(d,1./radius);
        let x=dot(d,u);let y=dot(d,v);
        let a=[0.5*x*x,x*y,0.5*y*y];
        for i in 0..3{
            rhs[i]+=a[i]*dot(d,normal);
            for j in 0..3{matrix[i][j]+=a[i]*a[j];}
        }
    }
    let Ok(solved)=inverse(matrix,p)else{return Ok(None);};
    let [a,h,z]=scale(mul(solved,rhs),1./radius);
    let center=(a+z)*0.5;let spread=((a-z)*0.5).hypot(h);
    let principal=[center-spread,center+spread];
    Ok(principal.iter().all(|v|v.is_finite()).then_some(principal))
}

pub(super) struct Search{comparisons:usize,hypotheses:usize,base:f64,length:f64,normal:f64,sine:f64}
impl Search{
    pub(super) fn read(spec:&Value)->Result<Self>{
        if spec.as_object().map_or(0,|v|v.len())!=6{return Err("E_SCOPE: exact signed prior-free metric search".into());}
        let result=Self{comparisons:count(&spec["maximumInvariantComparisons"])?,hypotheses:count(&spec["maximumPoseHypotheses"])?,
            base:positive(&spec["minimumBasisLengthMetres"])?,length:positive(&spec["maximumBasisLengthErrorMetres"])?,
            normal:positive(&spec["maximumBasisNormalInvariantError"])?,sine:positive(&spec["minimumBasisNormalSine"])?};
        if !(6..=33_554_432).contains(&result.comparisons)||!(1..=65_536).contains(&result.hypotheses)||
            result.base>2.||result.length>0.2||result.length>=result.base||result.normal>0.5||result.sine>=1.{
            return Err("E_SCOPE: prior-free metric correspondence and oriented basis work bounds".into());
        }
        Ok(result)
    }
}
#[derive(Clone,Copy)]
struct Pair{from:usize,to:usize,error:f64}
struct Basis{point:Point,x:Point,y:Point,z:Point,length:f64,angles:Point}
fn basis(a:Feature,z:Feature,s:&Search)->Option<Basis>{
    let d=sub(z.point,a.point);let length=norm(d);
    if !length.is_finite()||length<s.base{return None;}
    let x=scale(d,1./length);
    let raw=cross(add(a.normal,z.normal),x);let sine=norm(raw)*0.5;
    if !sine.is_finite()||sine<s.sine{return None;}
    let y=scale(raw,0.5/sine);
    let point=add(a.point,scale(d,0.5));
    Some(Basis{point,x,y,z:cross(x,y),length,
        angles:[dot(a.normal,x),dot(z.normal,x),dot(a.normal,z.normal)]})
}
fn proposal(first:Basis,second:Basis,s:&Search)->Option<Seed>{
    if (first.length-second.length).abs()>s.length||
        first.angles.into_iter().zip(second.angles).any(|(a,z)|(a-z).abs()>s.normal){return None;}
    let world=[second.x,second.y,second.z];let local=[first.x,first.y,first.z];
    let rotation=std::array::from_fn(|i|
        std::array::from_fn(|j|(0..3).map(|k|world[k][i]*local[k][j]).sum()));
    let translation=sub(second.point,mul(rotation,first.point));
    if translation.iter().any(|v|!v.is_finite()){return None;}
    Some(Seed{rotation,translation})
}
fn rows(first:&Bank,second:&Bank,edges:&[Pair],seed:&Seed,plan:&Plan,length:f64,
    remaining:&mut usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<(usize,usize,f64)>>{
    *remaining=remaining.checked_sub(edges.len()).ok_or("E_LIMIT: complete signed native fit-only pair comparisons")?;
    let result=b.with_live_scope(|b|{
        b.reserve(u64::try_from(first.features.len()+second.features.len())?.checked_mul(96)
            .ok_or("E_LIMIT: prior-free inlier assignment tables")?)?;
        let mut a=vec![Best::none();first.features.len()];let mut z=vec![Best::none();second.features.len()];
        for &edge in edges{
            b.charge(128,c)?;
            let l=first.features[edge.from];let r=second.features[edge.to];
            let d=norm(sub(seed.position(l.point),r.point));
            if !d.is_finite()||d>length||dot(seed.direction(l.normal),r.normal)<plan.cosine{continue;}
            let score=(d/length).powi(2)+(edge.error/plan.signature_error).powi(2);
            a[edge.from].add(edge.to,score);z[edge.to].add(edge.from,score);
        }
        let mut out=Vec::new();
        for (i,pick) in a.into_iter().enumerate(){
            b.charge(24,c)?;
            if pick.unique(plan.ratio){
                let reverse=z[pick.candidate];
                if reverse.candidate==i&&reverse.unique(plan.ratio){
                    b.reserve(48)?;out.push((i,pick.candidate,pick.score));
                }
            }
        }
        let n=u64::try_from(out.len())?;
        b.charge(n.checked_mul(u64::from(n.checked_ilog2().unwrap_or(0)+1)*16)
            .ok_or("E_LIMIT: prior-free complete fit ordering")?,c)?;
        out.sort_unstable_by(|a,z|a.2.total_cmp(&z.2).then(a.0.cmp(&z.0)).then(a.1.cmp(&z.1)));
        Ok(out)
    })?;
    b.reserve(u64::try_from(result.capacity())?.checked_mul(48).ok_or("E_LIMIT: fit-only candidate assignments")?)?;
    Ok(result)
}
fn assignments(rows:&[(usize,usize,f64)],cap:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<(usize,usize)>>{
    let n=rows.len().min(cap);
    b.reserve(u64::try_from(n)?.checked_mul(32).ok_or("E_LIMIT: fitted original assignment roster")?)?;
    b.charge(u64::try_from(n)?.checked_mul(96).ok_or("E_LIMIT: order fitted original roster")?,c)?;
    let mut out=rows.iter().take(cap).map(|r|(r.0,r.1)).collect::<Vec<_>>();
    out.sort_unstable();
    Ok(out)
}
pub(super) fn fit(local:&Bank,world:&Bank,plan:&Plan,s:&Search,policy:&Value,remaining:&mut usize,
    b:&mut Budget,c:&AtomicBool)->Result<(Seed,Value,Vec<(usize,usize,f64)>,usize)>{
    let before=*remaining;
    let (seed,proof,selected)=b.with_live_scope(|b|{
        let robust=&policy["robustOriginalConsensus"];
        let floor=count(&robust["minimumInliers"])?;
        let margin=count(&robust["minimumConsensusMargin"])?;
        let tolerance=positive(&robust["maximumConsensusResidualMetres"])?;
        let uncertainty=positive(&robust["maximumEquivalentActionMetres"])?;
        if !(4..=plan.fit_matches).contains(&floor)||!(1..=32).contains(&margin)||
            uncertainty>tolerance||tolerance>plan.seed_distance{
            return Err("E_SCOPE: native metric support must be observable inside the admitted correspondence aperture".into());
        }
        let count=local.features.len().checked_mul(world.features.len()).ok_or("E_LIMIT: complete original descriptor comparisons")?;
        *remaining=remaining.checked_sub(count).ok_or("E_LIMIT: signed prior-free original descriptor comparisons")?;
        let mut edges=Vec::new();
        for (from,a) in local.features.iter().enumerate(){for (to,z) in world.features.iter().enumerate(){
            b.charge(96,c)?;
            let error=descriptor(a,z);
            if error<=plan.signature_error{b.reserve(64)?;edges.push(Pair{from,to,error});}
        }}
        let edge_count=edges.len();
        let comparisons=edge_count.checked_mul(edge_count.saturating_sub(1)).ok_or("E_LIMIT: complete oriented basis comparison count")?/2;
        if comparisons>s.comparisons{return Err("E_LIMIT: signed invariant search excludes possible original bases; pose remains unresolved".into());}
        let mut tested=0usize;
        let mut known=BTreeSet::<Vec<(usize,usize)>>::new();
        let mut accepted=Vec::<(Seed,usize)>::new();
        for (i,first) in edges.iter().enumerate(){for second in &edges[i+1..]{
            b.charge(256,c)?;
            if first.from==second.from||first.to==second.to{continue;}
            let (Some(a),Some(z))=(basis(local.features[first.from],local.features[second.from],s),
                basis(world.features[first.to],world.features[second.to],s))else{continue;};
            let Some(rough)=proposal(a,z,s)else{continue;};
            tested+=1;
            if tested>s.hypotheses{return Err("E_LIMIT: signed prior-free pose work exhausted; no fit-only pose was selected".into());}
            let candidate=b.with_live_scope(|b|{
                let initial=rows(local,world,&edges,&rough,plan,plan.seed_distance,remaining,b,c)?;
                if initial.len()<floor{return Ok(None);}
                let ids=assignments(&initial,plan.fit_matches,b,c)?;
                if known.contains(&ids){return Ok(None);}
                b.reserve(u64::try_from(ids.len())?.checked_mul(32).ok_or("E_LIMIT: current fit-only assignment")?)?;
                let mut proposed=ids.clone();
                let mut result=None;
                // Deterministic bounded correspondence/refit iteration.
                // A nonconvergent discrete assignment contributes no pose.
                for _ in 0..4{
                    let estimate=b.with_live_scope(|b|{
                        b.reserve(u64::try_from(proposed.len())?.checked_mul(96).ok_or("E_LIMIT: active fit-only cohort")?)?;
                        let x=proposed.iter().map(|p|local.features[p.0].point).collect::<Vec<_>>();
                        let y=proposed.iter().map(|p|world.features[p.1].point).collect::<Vec<_>>();
                        let Some((rotation,translation))=fit_original_metric_seed(&x,&y,policy,b,c)?else{return Ok(None);};
                        let model=Seed{rotation,translation};
                        let fitted=rows(local,world,&edges,&model,plan,tolerance,remaining,b,c)?;
                        if fitted.len()<floor{return Ok(None);}
                        let fitted_ids=assignments(&fitted,plan.fit_matches,b,c)?;
                        Ok(Some((model,fitted_ids,fitted.len())))
                    })?;
                    let Some((model,fitted_ids,support))=estimate else{break;};
                    // Charge the returned roster before comparing or
                    // replacing the previous one; both are live here.
                    b.reserve(u64::try_from(fitted_ids.capacity())?.checked_mul(32).ok_or("E_LIMIT: retained fit-only reassignment")?)?;
                    if proposed==fitted_ids{result=Some((model,support));break;}
                    let before=u64::try_from(proposed.capacity())?.checked_mul(32).ok_or("E_LIMIT: retired fit-only reassignment")?;
                    proposed=fitted_ids;b.release(before);
                }
                Ok(Some((ids,result)))
            })?;
            let Some((ids,model))=candidate else{continue;};
            b.reserve(u64::try_from(ids.len())?.checked_mul(32).and_then(|v|v.checked_add(160))
                .ok_or("E_LIMIT: independent fit-only hypothesis catalog")?)?;
            known.insert(ids);
            if let Some(model)=model{b.reserve(192)?;accepted.push(model);}
        }}
        let mut winner=None::<(usize,Seed,usize)>;
        for (i,&(seed,support)) in accepted.iter().enumerate(){
            b.charge(24,c)?;
            if winner.is_none_or(|(_,_,previous)|support>previous){winner=Some((i,seed,support));}
        }
        let Some((best,seed,support))=winner else{return Err("E_UNACCEPTED: insufficient distinctive original-shape overlap for prior-free registration".into());};
        let mut equivalent=0;
        for (i,&(other,count)) in accepted.iter().enumerate(){
            b.charge(32,c)?;
            if i==best||count.saturating_add(margin)<=support{continue;}
            for &feature in &local.features{
                b.charge(160,c)?;
                // Compare without subtracting two identical global origins;
                // use directed action intervals at every retained fit feature.
                use crate::owned_mechanics::interval::{Range,sqrt_range};
                let r=Range::exact;
                let norm=(0..3).fold(r(0.),|sum,i|{
                    let translation=r(seed.translation[i]).sub(r(other.translation[i]));
                    let delta=(0..3).fold(translation,|d,j|d.add(r(seed.rotation[i][j]).sub(r(other.rotation[i][j])).mul(r(feature.point[j]))));
                    sum.add(delta.square())
                });
                let extent=sqrt_range(norm,b,c)?;
                if !extent.defined||extent.high>uncertainty{
                    return Err("E_UNACCEPTED: competing original-fit metric camera poses are not equivalent".into());
                }
            }
            equivalent+=1;
        }
        let result=rows(local,world,&edges,&seed,plan,tolerance,remaining,b,c)?;
        let proof=json!({"schema":"asterion.native-original-depth-invariant-search/1","signedCoarsePoseUsed":false,
            "observedDescriptorPairs":edge_count,"testedBasisPairComparisons":comparisons,
            "testedProperPoseHypotheses":tested,"distinctFitAssignmentsExamined":known.len(),
            "nearConsensusEquivalentFitPoses":equivalent,"winningOriginalFitPairs":support,
            "ambiguityScope":"admissible oriented original-depth pair bases and stable fit-only assignments",
            "worldCheckUsedForSearchScoringOrRefit":false,"actualMetricScalePreserved":true});
        Ok((seed,proof,result))
    })?;
    b.reserve(u64::try_from(selected.capacity())?.checked_mul(48)
        .and_then(|v|v.checked_add(2048)).ok_or("E_LIMIT: actual retained fit-only search evidence")?)?;
    Ok((seed,proof,selected,before-*remaining))
}
