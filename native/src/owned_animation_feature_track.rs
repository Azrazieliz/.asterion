//! Independently observe a calibrated local feature through the actual
//! committed native raster. No producer keypoints or replacement pixels.
use super::*;
use crate::owned_mechanics::interval::Range;
use std::collections::BTreeSet;

type Pixel=[usize;2];
fn pixel(v:&Value)->Result<Pixel>{
    let a=v.as_array().filter(|x|x.len()==2).ok_or("E_TYPE: exact planar feature pixel")?;
    Ok([count(&a[0])?,count(&a[1])?])
}
fn digest(v:&Value)->bool{
    v.as_str().is_some_and(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
}

struct Track<'a>{
    label:&'a str,feature:&'a Value,pin:&'a Value,seed:Pixel,radius:usize,step:usize,turn:usize,
    subdivisions:usize,minimum:usize,maximum:Pixel,
    contrast:f64,limit:f64,margin:f64,alpha:f64,
}
impl<'a> Track<'a>{
    fn read(v:&'a Value,width:usize,height:usize)->Result<Self>{
        let pin=&v["independentCalibration"];
        let label=v["role"].as_str().filter(|s|!s.is_empty()).ok_or("E_EVIDENCE: actual calibrated feature role")?;
        let seed=pixel(&v["firstFramePixel"])?;
        let radius=count(&v["patchRadius"])?;
        let step=count(&v["maximumStepPixels"])?;
        let turn=count(&v["maximumSecondDifferencePixels"])?;
        let contrast=finite(&v["minimumMeanSquaredContrast"])?;
        let limit=finite(&v["maximumMeanSquaredPatchError"])?;
        let margin=finite(&v["minimumDistinctMatchSeparation"])?;
        let alpha=finite(&v["minimumAlpha"])?;
        if v["feature"].as_str().is_none_or(|s|s.is_empty())||
            !digest(&pin["mediaSha256"])||pin["revision"].as_str().is_none_or(|s|s.is_empty()||s=="self")||
            pin["partition"]!="protected-independent"||radius==0||step==0||contrast<=0.||limit<=0.||
            margin<=0.||!(0. ..=1.).contains(&alpha)||seed[0]<radius||seed[1]<radius||
            seed[0].checked_add(radius).is_none_or(|z|z>=width)||seed[1].checked_add(radius).is_none_or(|z|z>=height)||
            step>width.max(height)||turn>width.max(height).checked_mul(2).ok_or("E_LIMIT: feature motion envelope")?{
            return Err("E_EVIDENCE: signed source-pinned local planar feature domain".into());
        }
        let subdivisions=v.get("pixelSubdivisions").map(count).transpose()?.unwrap_or(1);
        if !subdivisions.is_power_of_two(){return Err("E_NUMERIC: exact dyadic raster feature lattice".into());}
        let ticks=|x:usize|x.checked_mul(subdivisions).filter(|v|(*v as u128)<=(1u128<<53))
            .ok_or("E_LIMIT: exact binary64 and addressable native feature lattice");
        let minimum=ticks(radius)?;
        let maximum=[ticks(width-1-radius)?,ticks(height-1-radius)?];
        let seed=[ticks(seed[0])?,ticks(seed[1])?];
        Ok(Self{label,feature:&v["feature"],pin,seed,radius,step:ticks(step)?,turn:ticks(turn)?,
            subdivisions,minimum,maximum,contrast,limit,margin,alpha})
    }
}
struct Raster<'a>{values:&'a[Value],channels:usize,frames:usize,width:usize,height:usize}
impl Raster<'_>{
    fn sample(&self,ch:usize,frame:usize,xy:Pixel)->Result<f64>{
        finite(&self.values[(ch*self.frames+frame)*self.width*self.height+xy[1]*self.width+xy[0]])
    }
    fn sample_lattice(&self,ch:usize,frame:usize,at:Pixel,q:usize)->Result<Range>{
        let [x,y]=at.map(|n|n/q);
        let [u,v]=at.map(|n|n%q);
        let at=|x,y|->Result<Range>{Ok(Range::exact(self.sample(ch,frame,[x,y])?))};
        let fraction=|n|Range::exact(n as f64/q as f64);
        let blend=|a:Range,z:Range,t:Range|{
            if a.defined&&z.defined&&a.low==a.high&&a.low==z.low&&z.low==z.high{a}
            else{a.mul(Range::exact(1.).sub(t)).add(z.mul(t))}
        };
        let row=|y|->Result<Range>{
            let a=at(x,y)?;
            if u==0{Ok(a)}else{Ok(blend(a,at(x+1,y)?,fraction(u)))}
        };
        let a=row(y)?;
        if v==0{Ok(a)}else{Ok(blend(a,row(y+1)?,fraction(v)))}
    }
}
fn visit(
    r:usize,channels:usize,sample_cost:u64,mut f:impl FnMut(usize,Pixel)->Result<()>,b:&mut Budget<'_>,
)->Result<()>{
    let side=r.checked_mul(2).and_then(|n|n.checked_add(1)).ok_or("E_LIMIT: complete original feature patch span")?;
    b.charge(u64::try_from(product(&[channels,side,side])?)?.checked_mul(sample_cost).ok_or("E_LIMIT: actual dense local feature comparison")?,0)?;
    for ch in 0..channels{for y in 0..side{for x in 0..side{f(ch,[x,y])?;}}}
    Ok(())
}
fn shifted(center:Pixel,local:Pixel,t:&Track<'_>)->Pixel{
    [center[0]-t.minimum+local[0]*t.subdivisions,center[1]-t.minimum+local[1]*t.subdivisions]
}
fn contains(point:Pixel,t:&Track<'_>)->bool{
    (0..2).all(|axis|point[axis]>=t.minimum&&point[axis]<=t.maximum[axis])
}

fn template(row:&Value,channels:usize,t:&Track<'_>,b:&mut Budget<'_>)->Result<Vec<f64>>{
    let side=t.radius*2+1;
    let cells=product(&[side,side])?;
    let count=product(&[channels,cells])?;
    let original=&row["observedOriginalPatch"];
    if original["shape"]!=json!([channels,side,side]){return Err("E_TYPE: actual exact pinned original CHW feature patch".into());}
    let reference=original["samples"].as_array().filter(|v|v.len()==count)
        .ok_or("E_EVIDENCE: actual pinned observed native feature pixels")?;
    let mut anchor=Vec::new();
    anchor.try_reserve_exact(count)?;
    for v in reference{
        b.charge(96,0)?;
        let value=finite(v)?;
        if !(-1. ..=1.).contains(&value){return Err("E_EVIDENCE: original feature sample outside its signed raster units".into());}
        anchor.push(value);
    }
    let mut sum=Range::exact(0.);
    for channel in anchor.chunks_exact(cells){
        for i in 0..channel.len(){
            let val=Range::exact(channel[i]);
            if i%side+1<side{sum=sum.add(val.sub(Range::exact(channel[i+1])).square());}
            if i+side<channel.len(){sum=sum.add(val.sub(Range::exact(channel[i+side])).square());}
        }
    }
    let edges=product(&[channels,side,side-1,2])?;
    if !sum.defined||sum.div(Range::exact(edges as f64)).low<t.contrast{
        return Err("E_UNACCEPTED: calibrated original feature has no independently distinguishing local contrast".into());
    }
    Ok(anchor)
}

fn discrepancy(r:&Raster<'_>,frame:usize,center:Pixel,t:&Track<'_>,anchor:&[f64],b:&mut Budget<'_>)->Result<Option<Range>>{
    let mut sum=Range::exact(0.);
    let mut current=0usize;
    let mut alpha_good=true;
    visit(t.radius,r.channels.min(3),if t.subdivisions==1{96}else{384},|ch,pos|{
        let p=shifted(center,pos,t);
        if r.channels==4&&ch==0{
            let alpha=r.sample_lattice(3,frame,p,t.subdivisions)?;
            // Exact multiplication by two, and Sterbenz subtraction for
            // alpha in [0.5,1], preserves the opaque boundary.
            let threshold=if t.alpha==0.||t.alpha>=0.5{Range::exact(2.*t.alpha-1.)}
                else{Range::exact(t.alpha).mul(Range::exact(2.)).sub(Range::exact(1.))};
            alpha_good&=alpha.defined&&threshold.defined&&alpha.low>=threshold.high;
        }
        let a=r.sample_lattice(ch,frame,p,t.subdivisions)?;
        sum=sum.add(a.sub(Range::exact(anchor[current])).square());
        current+=1;
        Ok(())
    },b)?;
    if !alpha_good{return Ok(None);}
    let error=sum.div(Range::exact(u64::try_from(current)? as f64));
    if !error.defined||!error.high.is_finite(){return Err("E_NUMERIC: unresolved native feature appearance comparison".into());}
    Ok(Some(error))
}

fn select(
    r:&Raster<'_>,frame:usize,t:&Track<'_>,anchor:&[f64],older:Option<Pixel>,last:Pixel,b:&mut Budget<'_>,
)->Result<(Pixel,Range,Option<f64>)>{
    let floor=last.map(|n|n.saturating_sub(t.step).max(t.minimum));
    let ceiling:[usize;2]=std::array::from_fn(|i|last[i].saturating_add(t.step).min(t.maximum[i]));
    let mut best:Option<(Pixel,Range)>=None;
    let mut other_lower=f64::INFINITY;
    for y in floor[1]..=ceiling[1]{for x in floor[0]..=ceiling[0]{
        b.charge(32,0)?;
        let hit=[x,y];
        if let Some(previous)=older{
            let turn=|i:usize|(hit[i] as i128-2*last[i] as i128+previous[i] as i128).unsigned_abs();
            if (0..2).any(|axis|turn(axis)>t.turn as u128){continue;}
        }
        let Some(error)=discrepancy(r,frame,hit,t,anchor,b)?else{continue;};
        if best.is_none_or(|(_,prior)|error.high<prior.high){
            if let Some((_,prior))=best{other_lower=other_lower.min(prior.low);}
            best=Some((hit,error));
        }else{other_lower=other_lower.min(error.low);}
    }}
    let (found,error)=best.ok_or("E_UNACCEPTED: no visible admissible match for actual native monitored feature")?;
    if error.high>t.limit{return Err("E_UNACCEPTED: actual native feature appearance exceeds signed source tolerance".into());}
    let gap=if other_lower.is_infinite(){None}else{Some(Range::exact(other_lower).sub(Range::exact(error.high)).low)};
    if gap.is_some_and(|gap|gap<t.margin){
        return Err("E_UNACCEPTED: actual calibrated planar feature is ambiguous across candidate pixels".into());
    }
    Ok((found,error,gap))
}

pub(super) fn workspace(policy:&Value,channels:usize,append:usize,b:&mut Budget<'_>)->Result<u64>{
    let rows=policy.as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: signed local feature observation set")?;
    rows.iter().try_fold(0u64,|sum,row|->Result<u64>{
        b.charge(16,0)?;
        let r=count(&row["patchRadius"])?;
        let side=r.checked_mul(2).and_then(|n|n.checked_add(1)).ok_or("E_LIMIT: tracked feature patch size")?;
        let bytes=u64::try_from(product(&[side,side,channels.min(3),384])?)?
            .checked_add(u64::try_from(append)?.checked_mul(192).ok_or("E_LIMIT: local feature simultaneous frame cross-checks")?)
            .ok_or("E_LIMIT: local feature buffers")?;
        Ok(sum.checked_add(bytes).and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: simultaneous signed feature tracking state")?)
    })
}
/// Advance after native overlap comparison and before persistent sample writes.
pub(super) fn observe(
    policy:&Value,samples:&[Value],prior:&Value,shape:[usize;4],clock:[usize;3],b:&mut Budget<'_>,
)->Result<(Value,Value)>{
    let [channels,frames,width,height]=shape;
    let [offset,skip,append]=clock;
    let rows=policy.as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: signed nonempty committed feature observation set")?;
    let raster=Raster{values:samples,channels,frames,width,height};
    if samples.len()!=product(&[channels,frames,width,height])?||append==0||skip.checked_add(append).is_none_or(|n|n>frames){
        return Err("E_BINDING: actual raster extent for committed local feature monitoring".into());
    }
    let prior_rows=if offset==0{
        if !prior.is_null(){return Err("E_BINDING: initial tracker cannot invent a committed feature frontier".into());}
        None
    }else{
        if prior["schema"]!="asterion.native-committed-feature-frontier/2"||count(&prior["nextFrame"])?!=offset{
            return Err("E_BINDING: interrupted feature track must resume at its agreed committed clock".into());
        }
        Some(prior["features"].as_array().filter(|v|v.len()==rows.len()).ok_or("E_BINDING: original complete feature roster")?)
    };
    let mut ids=BTreeSet::new();
    let mut common_subdivisions=None;
    let mut occupied=BTreeSet::new();
    let checked_occupancy=|set:&mut BTreeSet<(usize,Pixel)>,frame:usize,point:Pixel|->Result<()>{
        if !set.insert((frame,point)){
            return Err("E_UNACCEPTED: distinct calibrated features cannot consume one actual raster correspondence".into());
        }
        Ok(())
    };
    let mut frontier=Vec::new();
    let mut receipts=Vec::new();
    for (index,row) in rows.iter().enumerate(){
        let t=Track::read(row,width,height)?;
        if common_subdivisions.replace(t.subdivisions).is_some_and(|prior|prior!=t.subdivisions){
            return Err("E_EVIDENCE: cooperating local features need one exact raster lattice in the same scene".into());
        }
        if !ids.insert(t.label){return Err("E_EVIDENCE: duplicate calibrated local feature role".into());}
        let anchor=template(row,channels.min(3),&t,b)?;
        let (mut older,mut last,from)=if let Some(previous)=prior_rows{
            let previous=&previous[index];
            if previous["role"]!=t.label||previous["feature"]!=*t.feature||previous["independentCalibration"]!=*t.pin
                ||count(&previous["pixelSubdivisions"])?!=t.subdivisions{
                return Err("E_BINDING: original committed feature authority changed during continuation".into());
            }
            let older=if previous["olderLattice"].is_null(){None}else{Some(pixel(&previous["olderLattice"])?)};
            let last=pixel(&previous["lastLattice"])?;
            if !contains(last,&t)||older.is_some_and(|v|!contains(v,&t)){
                return Err("E_BINDING: restored native feature centres outside signed patch support".into());
            }
            (older,last,skip)
        }else{
            // Admission requires that this appearance is initially unique
            // in the actual permitted neighborhood, not only high contrast.
            let (best,_,_)=select(&raster,skip,&t,&anchor,None,t.seed,b)?;
            if best!=t.seed{return Err("E_UNACCEPTED: feature seed not unique in actual initial raster".into());}
            checked_occupancy(&mut occupied,skip,t.seed)?;
            (None,t.seed,skip+1)
        };
        let entering=last;
        let mut first_committed=(offset==0).then_some(last);
        let mut second_committed=None;
        let mut worst=0f64;
        let mut smallest=f64::INFINITY;
        for frame in from..skip+append{
            let (point,error,gap)=select(&raster,frame,&t,&anchor,older,last,b)?;
            checked_occupancy(&mut occupied,frame,point)?;
            older=Some(last);last=point;
            if first_committed.is_none(){first_committed=Some(point);}
            else if second_committed.is_none(){second_committed=Some(point);}
            worst=worst.max(error.high);
            if let Some(gap)=gap{smallest=smallest.min(gap);}
        }
        frontier.push(json!({"role":t.label,"feature":t.feature,"independentCalibration":t.pin,
            "pixelSubdivisions":t.subdivisions,"olderLattice":older,"lastLattice":last}));
        receipts.push(json!({"role":t.label,"feature":t.feature,"independentCalibration":t.pin,
            "pixelSubdivisions":t.subdivisions,"enteringLattice":entering,"lastLattice":last,
            "penultimateLattice":older,"firstCommittedLattice":first_committed,"secondCommittedLattice":second_committed,
            "enteringPixel":entering.map(|n|n as f64/t.subdivisions as f64),
            "lastPixel":last.map(|n|n as f64/t.subdivisions as f64),"maximumMeanSquaredErrorUpper":worst,
            "minimumDistinctCandidateSeparationLower":smallest.is_finite().then_some(smallest)}));
    }
    Ok((json!({"schema":"asterion.native-committed-feature-frontier/2","nextFrame":offset.checked_add(append).ok_or("E_LIMIT: feature clock")?,
        "features":frontier}),json!({"schema":"asterion.native-committed-local-feature-observation/1",
        "firstFrame":offset,"frameCount":append,"features":receipts,
        "reading":"actual published raster continuity over an exact dyadic position lattice with directed bilinear image reads",
        "canonicalIdentityProved":false,"crossOcclusionRecoveryProved":false})))
}

pub(super) fn observe_phase_cut(policy:&Value,values:&[Value],request:&Value,shape:[usize;4],start:usize,period:usize,
    b:&mut Budget<'_>)->Result<Value>{
    b.charge(96,0)?;
    let first=&request["first"];
    let last=&request["last"];
    if count(&first["firstFrame"])?!=0||count(&first["frameCount"])?<2
        ||count(&last["firstFrame"])?.checked_add(count(&last["frameCount"])? )!=Some(period)
        ||count(&request["period"])?!=period{
        return Err("E_BINDING: actual first and final committed feature windows of one native period".into());
    }
    let extent=workspace(policy,shape[0],2,b)?;
    if extent.checked_add(8192).is_none_or(|v|v>b.limits.memory_bytes){
        return Err("E_RESOURCE_EXHAUSTED: simultaneous feature cut and original raster observation".into());
    }
    let rows=last["features"].as_array().ok_or("E_BINDING: actual terminal raster feature roster")?;
    let beginning=first["features"].as_array().filter(|v|v.len()==rows.len()).ok_or("E_BINDING: actual first raster feature roster")?;
    let frontier=json!({"schema":"asterion.native-committed-feature-frontier/2","nextFrame":period,"features":rows.iter().map(|row|{
        json!({"role":row["role"],"feature":row["feature"],"independentCalibration":row["independentCalibration"],
            "pixelSubdivisions":row["pixelSubdivisions"],"olderLattice":row["penultimateLattice"],"lastLattice":row["lastLattice"]})
    }).collect::<Vec<_>>()});
    let (_,actual)=observe(policy,values,&frontier,shape,[period,start,2],b)?;
    let actual=actual["features"].as_array().filter(|v|v.len()==beginning.len()).ok_or("E_INTEGRITY: actual readback of cut features")?;
    let mut matched=Vec::new();
    let mut complete=true;
    for (begin,decoded) in beginning.iter().zip(actual){
        b.charge(128,0)?;
        let same_identity=["role","feature","independentCalibration","pixelSubdivisions"].into_iter().all(|field|begin[field]==decoded[field]);
        let close=begin["firstCommittedLattice"]==decoded["firstCommittedLattice"]&&begin["secondCommittedLattice"]==decoded["secondCommittedLattice"];
        let exact=same_identity&&close&&!begin["secondCommittedLattice"].is_null();
        complete&=exact;
        matched.push(json!({"role":begin["role"],"actualCutPosition":decoded["firstCommittedLattice"],
            "independentlyReadNextPosition":decoded["secondCommittedLattice"],"actualPublishedCorrespondenceMatches":exact}));
    }
    Ok(json!({"schema":"asterion.native-raster-feature-cut-observation/1","passed":complete,"periodFrames":period,
        "comparedEntrySamples":2,"usesActualTerminalTrajectory":true,"features":matched,
        "continuousTrajectoryProved":false,"conventionalRepeatAuthorized":false}))
}

#[cfg(test)]
mod future_local_feature_fixtures{
    use super::*;
    use std::sync::atomic::AtomicBool;
    // Authored deterministic local crop with no repeated raster motif.
    fn generated(centres:&[usize],duplicate:Option<(usize,usize)>)->Vec<Value>{
        let mut samples=vec![json!(-1.);centres.len()*15*9];
        let stamp=|samples:&mut [Value],f:usize,x:usize|{
            let pattern=[0.6,0.2,0.9,0.1,0.8,0.3,0.4,0.7,0.5];
            for dy in 0..3{for dx in 0..3{
                samples[(f*9+3+dy)*15+x-1+dx]=json!(pattern[dy*3+dx]);
            }}
        };
        for(f,&x)in centres.iter().enumerate(){stamp(&mut samples,f,x);}
        if let Some((frame,other))=duplicate{stamp(&mut samples,frame,other);}
        samples
    }
    fn policy()->Value{json!([{"role":"retained-field-mark","feature":"calibration-marker",
        "firstFramePixel":[3,4],"patchRadius":1,"maximumStepPixels":4,"maximumSecondDifferencePixels":2,
        "minimumMeanSquaredContrast":0.005,"maximumMeanSquaredPatchError":1e-10,"minimumDistinctMatchSeparation":1e-4,
        "minimumAlpha":1.,"observedOriginalPatch":{"shape":[1,3,3],"samples":[0.6,0.2,0.9,0.1,0.8,0.3,0.4,0.7,0.5]},
        "independentCalibration":{"partition":"protected-independent","revision":"source-calibration-r1",
            "mediaSha256":"a".repeat(64),"evidenceRoot":"actual-calibration-source"}}])}

    #[test]
    fn uninterrupted_committed_centres_are_recovered_and_ties_or_changed_features_are_rejected()->Result<()>{
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{
            work:10_000_000,memory_bytes:1<<24,read_bytes:1<<22,output_bytes:1<<22,depth:64,branches:10_000,
        },&cancel);
        let policy=policy();
        let initial=generated(&[3,4,5],None);
        let(frontier,first)=observe(&policy,&initial,&Value::Null,[1,3,15,9],[0,0,3],&mut b)?;
        assert_eq!(frontier["nextFrame"],3);
        assert_eq!(first["features"][0]["lastLattice"],json!([5,4]));
        let resumed=generated(&[4,5,6,7],None);
        let(later,receipt)=observe(&policy,&resumed,&frontier,[1,4,15,9],[3,2,2],&mut b)?;
        assert_eq!(later["features"][0]["lastLattice"],json!([7,4]));
        assert_eq!(receipt["canonicalIdentityProved"],false);
        let duplicate=generated(&[4,5,8,7],Some((2,4)));
        // At the first new frame both candidate centers fit the retained
        // motion envelope equally; selecting either would invent identity.
        assert!(observe(&policy,&duplicate,&frontier,[1,4,15,9],[3,2,2],&mut b).is_err());
        let lost=generated(&[4,5,12,7],None);
        assert!(observe(&policy,&lost,&frontier,[1,4,15,9],[3,2,2],&mut b).is_err());
        assert!(observe(&policy,&resumed,&frontier,[1,4,15,9],[4,2,2],&mut b).is_err());
        Ok(())
    }

    #[test]
    fn exact_subpixel_trajectory_matches_real_bilinear_rendered_values_not_integer_rounding()->Result<()>{
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{
            work:40_000_000,memory_bytes:1<<24,read_bytes:1<<22,output_bytes:1<<22,depth:64,branches:10_000,
        },&cancel);
        let field=|ch,dx:f64,dy:f64|match ch{0=>dx*0.0625,1=>dy*0.0625,_=>(dx+dy)*0.03125};
        let trace=[[3.,4.],[3.5,4.25],[4.,4.5]];
        let mut samples=Vec::new();
        let mut original=Vec::new();
        for ch in 0..3{
            for point in trace{for y in 0..9{for x in 0..15{
                samples.push(json!(field(ch,x as f64-point[0],y as f64-point[1])));
            }}}
            for y in -1..=1{for x in -1..=1{original.push(field(ch,x as f64,y as f64));}}
        }
        let mut p=policy();
        p[0]["pixelSubdivisions"]=json!(4);
        p[0]["maximumStepPixels"]=json!(1);
        p[0]["minimumMeanSquaredContrast"]=json!(0.001);
        p[0]["minimumDistinctMatchSeparation"]=json!(0.000001);
        p[0]["observedOriginalPatch"]=json!({"shape":[3,3,3],"samples":original});
        let(frontier,reading)=observe(&p,&samples,&Value::Null,[3,3,15,9],[0,0,3],&mut b)?;
        assert_eq!(frontier["features"][0]["olderLattice"],json!([14,17]));
        assert_eq!(frontier["features"][0]["lastLattice"],json!([16,18]));
        assert_eq!(reading["features"][0]["lastPixel"],json!([4.,4.5]));
        assert!(reading["features"][0]["maximumMeanSquaredErrorUpper"].as_f64().unwrap()<1e-24);
        Ok(())
    }


    #[test]
    fn actual_alternate_cut_must_recover_the_same_measured_feature_over_two_entry_samples()->Result<()>{
        let cancel=AtomicBool::new(false);
        let mut b=Budget::new(crate::operative::Limits{work:10_000_000,memory_bytes:1<<24,read_bytes:1<<22,
            output_bytes:1<<22,depth:64,branches:10_000},&cancel);
        let p=policy();
        let start=generated(&[3,4],None);
        let (frontier,first)=observe(&p,&start,&Value::Null,[1,2,15,9],[0,0,2],&mut b)?;
        let end=generated(&[4,3],None);
        let (_,last)=observe(&p,&end,&frontier,[1,2,15,9],[2,0,2],&mut b)?;
        let req=json!({"first":first,"last":last,"period":4});
        let separate=generated(&[4,3,3,4],None);
        let accepted=observe_phase_cut(&p,&separate,&req,[1,4,15,9],2,4,&mut b)?;
        assert_eq!(accepted["passed"],true);
        assert_eq!(accepted["comparedEntrySamples"],2);
        let shifted=generated(&[4,3,4,5],None);
        let invalid=observe_phase_cut(&p,&shifted,&req,[1,4,15,9],2,4,&mut b)?;
        assert_eq!(invalid["passed"],false);
        assert_eq!(invalid["conventionalRepeatAuthorized"],false);
        Ok(())
    }

}
