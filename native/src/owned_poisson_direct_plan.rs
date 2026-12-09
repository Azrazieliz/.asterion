//! Automatic measured-depth workspace. The fitting capture group determines
//! the domain and resolution; held-out originals cannot move the fitting grid.
use super::{admitted_depth_partitions,array,count,digest,finite,inverse,label,mul,norm,positive,real,vector,Point,Policy};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};

struct CaptureGroup<'a>{
    lo:Point,hi:Point,spacing:Vec<f64>,fit:Vec<&'a str>,check:Vec<&'a str>,indices:Vec<usize>,
    open:Option<Open<'a>>,
}
impl CaptureGroup<'_>{
    fn new()->Self{Self{lo:[f64::INFINITY;3],hi:[f64::NEG_INFINITY;3],spacing:Vec::new(),
        fit:Vec::new(),check:Vec::new(),indices:Vec::new(),open:None}}
}

struct Open<'a>{source:usize,pin:&'a str,components:usize,boundaries:usize,genus:usize,maximum_edge:f64}
impl<'a> Open<'a>{
    fn read(value:&Value,source:usize,pin:&'a str)->Result<Self>{
        if value["schema"]!="asterion.registered-original-open-surface/1"||value.as_object().is_none_or(|v|v.len()!=5){
            return Err("E_EVIDENCE: exact registered original open surface and boundary scope".into());
        }
        let components=count(&value["connectedComponents"])?;
        let boundaries=count(&value["boundaryLoops"])?;
        let genus=count(&value["genusSum"])?;
        if components==0||boundaries==0{return Err("E_EVIDENCE: identified open-surface components and boundaries".into());}
        Ok(Self{source,pin,components,boundaries,genus,maximum_edge:positive(&value["maximumPatchEdgeMetres"])?})
    }
}

pub(crate) fn plan(sources:&Value,limits:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let out=b.with_live_scope(|b|{
        let p=Policy::read(limits)?;
        let sources=array(sources)?;
        if sources.len()<2||sources.len()>p.sources||!p.explicit_depth_partition||p.closed_heldout_first_hit_sigma.is_none(){
            return Err("E_EVIDENCE: direct reconstruction needs bounded original fitting and independent check captures".into());
        }
        let (_,heldout)=admitted_depth_partitions(sources,&p,b,c)?;
        if heldout.iter().all(|v|*v)||heldout.iter().all(|v|!*v){return Err("E_EVIDENCE: original fit and heldout partitions both mandatory".into());}
        let frame=label(&sources[0]["value"]["frame"],&p)?;
        let mut groups=BTreeMap::<Option<String>,CaptureGroup>::new();
        let mut remaining=p.pixels;
        for (index,source) in sources.iter().enumerate(){
            b.charge(96,c)?;let original=&source["value"];let pin=digest(&source["sha256"])?;
            if source["resourcePin"]["sha256"]!=pin||source["resourcePin"]["revision"].as_str().is_none_or(|v|v.is_empty()||v=="self")||
                original["measurementState"]!="source-asserted-measured"||original["schema"]!="asterion.depth-observations/1"||
                original["depthConvention"]!="projective-denominator"||original["imageOrigin"]!="top-left-pixel-centers"||
                original["lengthUnit"]!="m"||original["frame"]!=frame||
                original["calibration"].as_object().is_none_or(|o|o.is_empty())||
                !source["frameRegistration"].is_null(){
                return Err("E_EVIDENCE: automatic reconstruction requires pinned measured captures already in one registered metric frame".into());
            }
            let group=original.get("reconstructionGroup").filter(|v|!v.is_null()).map(|value|label(value,&p)).transpose()?;
            if !groups.contains_key(&group){
                if groups.len()>=p.components{return Err("E_LIMIT: actual selected spatial group roster".into());}
                b.reserve(512)?;
            }
            b.reserve(192)?;
            let group=groups.entry(group).or_insert_with(CaptureGroup::new);
            group.indices.push(index);
            let width=count(&original["width"])?;let height=count(&original["height"])?;
            let n=width.checked_mul(height).filter(|_|width>=3&&height>=3).ok_or("E_LIMIT: actual RGB-D plan raster extent")?;
            remaining=remaining.checked_sub(n).ok_or("E_LIMIT: aggregate original fitting and heldout raster budget")?;
            let scope=original.get("registeredOpenSurfaceScope").filter(|v|!v.is_null());
            if heldout[index]{
                if scope.is_some(){return Err("E_EVIDENCE: held-out depth cannot select the original topology source".into());}
                group.check.push(pin);continue;
            }
            if let Some(scope)=scope{
                if group.open.is_some(){return Err("E_EVIDENCE: select one original owned topology source for each open measured component".into());}
                group.open=Some(Open::read(scope,index,pin)?);
            }
            let [depth,sigma,confidence,valid]=[array(&original["depth"])?,array(&original["sigma"])?,
                array(&original["confidence"])?,array(&original["valid"])?];
            if [depth.len(),sigma.len(),confidence.len(),valid.len()].into_iter().any(|k|k!=n){
                return Err("E_EVIDENCE: complete original fitting depth and uncertainty lattice".into());
            }
            let camera=array(&original["projection"])?;
            if camera.len()!=3{return Err("E_BINDING: original metric camera rows".into());}
            let rows:[[f64;4];3]=[vector(&camera[0])?,vector(&camera[1])?,vector(&camera[2])?];
            let matrix=inverse(rows.map(|r|[r[0],r[1],r[2]]),&p)?;
            let origin=mul(matrix,rows.map(|r|-r[3]));
            let pitch=norm(mul(matrix,[1.,0.,0.])).max(norm(mul(matrix,[0.,1.,0.])));
            let before=group.spacing.len();
            b.reserve(u64::try_from(n)?.checked_mul(16).ok_or("E_LIMIT: sampled raster calibration workspace")?)?;
            group.spacing.try_reserve(n)?;
            for i in 0..n{
                b.charge(96,c)?;
                if valid[i]!=true{continue;}
                let z=positive(&depth[i])?;
                if z<=p.min_depth||real(&confidence[i])?<p.min_confidence{continue;}
                let sigma=positive(&sigma[i])?;
                let ray=mul(matrix,[(i%width) as f64,(i/width) as f64,1.]);
                let position:Point=std::array::from_fn(|k|origin[k]+z*ray[k]);
                let error=finite(norm(ray)*sigma*p.resolution_sigma)?;
                let spatial_pitch=finite(z*pitch)?;
                if spatial_pitch<=0.||position.iter().any(|x|!x.is_finite()){return Err("E_NUMERIC: original RGB-D planning coordinate".into());}
                for k in 0..3{
                    group.lo[k]=group.lo[k].min(finite(position[k]-error)?);
                    group.hi[k]=group.hi[k].max(finite(position[k]+error)?);
                }
                group.spacing.push(spatial_pitch.max(error));
            }
            if before==group.spacing.len(){return Err("E_EVIDENCE: fitting original contributes no usable measured depth to the reconstruction".into());}
            group.fit.push(pin);
        }
        let mut components=Vec::new();let mut capture_plan=Vec::new();
        if groups.len()>1&&groups.contains_key(&None){
            return Err("E_EVIDENCE: distinguish all registered source groups before composing a multi-component scene".into());
        }
        for (group,record) in groups{
            let CaptureGroup{lo,hi,mut spacing,fit,check,indices,open}=record;
            if spacing.len()<p.minimum_fit||check.is_empty(){
                return Err("E_EVIDENCE: every measured scene component needs actual fitting coverage and independently held-out originals".into());
            }
            let len=u64::try_from(spacing.len())?;
            b.charge(len.checked_mul(1+u64::from(len.ilog2())).ok_or("E_LIMIT: measured resolution ordering")?,c)?;
            spacing.sort_unstable_by(f64::total_cmp);
            let representative=spacing[spacing.len()/2];
            let span=(0..3).map(|k|hi[k]-lo[k]).fold(0.,f64::max);
            if !span.is_finite()||span<=0.{return Err("E_EVIDENCE: original fitting depth has no resolved spatial extent".into());}
            // Keep fitting observations off the FEM boundary without declaring
            // hidden areas measured or changing the calibration.
            let margin=representative.max(span*0.125);
            let size=finite(span+2.*margin)?;
            let origin:Point=std::array::from_fn(|k|lo[k]-(size-(hi[k]-lo[k]))*0.5);
            let cell=representative.max(size/f64::from(1u32<<p.depth));
            if cell>=size||origin.iter().zip(lo).zip(hi).any(|((&o,l),h)|!o.is_finite()||o>=l||o+size<=h){
                return Err("E_NUMERIC: measurable source extent cannot fit an open metric source domain".into());
            }
            let component=match group{Some(name)=>name,None=>label(&json!("reconstructed-surface"),&p)?};
            let mut request=json!({"component":&component,"surfaceRole":"observed-subject","depthSources":indices,
                "domain":{"origin":origin,"size":size},"targetCellSize":cell,"targetEdgeLength":cell,
                "connectedComponents":null,"genusSum":null});
            let mut source_report=json!({"component":component,"fittingCaptureSha256":fit,"heldoutCaptureSha256":check,
                "fitSampleCount":spacing.len(),"measuredMedianRaySamplingOrUncertaintyMetres":representative});
            if let Some(scope)=open{
                request["mode"]=json!("open-depth-patch");request["topologySource"]=json!(scope.source);
                request["connectedComponents"]=json!(scope.components);request["boundaryLoops"]=json!(scope.boundaries);
                request["genusSum"]=json!(scope.genus);request["maximumPatchEdgeMetres"]=json!(scope.maximum_edge);
                request["maximumHeldoutRayErrorSigma"]=json!(p.closed_heldout_first_hit_sigma.ok_or("E_INVARIANT: measured original ray gate")?);
                source_report["originalOpenTopologySha256"]=json!(scope.pin);
            }
            components.push(request);
            capture_plan.push(source_report);
        }
        Ok(json!({
            "scope":{"schema":"asterion.direct-original-depth-construction/1","frame":frame},
            "solidReconstruction":{"components":components},
            "sourcePlan":{"components":capture_plan,"fittedGridFromHeldout":false,"canonicalFactsCreated":false}
        }))
    })?;
    let amount=crate::native_program::value_bytes(&out,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(amount)?;b.charge(amount.div_ceil(16)+1,c)?;
    Ok(out)
}

#[cfg(test)] mod tests{
    use super::*;
    fn original(role:&str,id:char,depth:f64)->Value{
        let sha=id.to_string().repeat(64);
        json!({"sha256":sha,"resourcePin":{"sha256":sha,"revision":"original-r1"},
            "value":{"schema":"asterion.depth-observations/1","frame":"world","measurementState":"source-asserted-measured",
                "depthConvention":"projective-denominator","imageOrigin":"top-left-pixel-centers","lengthUnit":"m",
                "calibration":{"original":true},"sourceGroup":format!("camera-{id}"),
                "independentPartition":{"schema":"asterion.depth-independent-partition/1","role":role,
                    "sourceWork":format!("work-{id}"),"captureLineage":[format!("lineage-{id}")]},
                "width":5,"height":5,"projection":[[10,0,2,0],[0,10,2,0],[0,0,1,0]],
                "depth":vec![depth;25],"sigma":vec![0.0001;25],"confidence":vec![1.;25],"valid":vec![true;25]}})
    }
    #[test]
    fn selected_depth_reconstruction_plans_fit_and_check_without_evidence_leakage()->Result<()>{
        let mut policy=crate::owned_poisson::tests::policy();
        policy["maximumClosedHeldoutFirstHitSigma"]=json!(2.);
        policy["minimumHeldoutSamples"]=json!(1);policy["requireExplicitDepthPartition"]=json!(true);
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<26);
        let fitting=original("fit",'a',2.);
        let first=plan(&json!([&fitting,original("heldout",'b',2.)]),&policy,&mut b,&c)?;
        let other=plan(&json!([&fitting,original("heldout",'c',3.)]),&policy,&mut b,&c)?;
        assert_eq!(first["solidReconstruction"],other["solidReconstruction"]);
        assert_eq!(first["solidReconstruction"]["components"][0]["depthSources"],json!([0,1]));
        assert_eq!(first["sourcePlan"]["components"][0]["fitSampleCount"],25);
        assert_ne!(first["sourcePlan"]["components"][0]["heldoutCaptureSha256"],other["sourcePlan"]["components"][0]["heldoutCaptureSha256"]);
        let restored=plan(&json!([&fitting,original("fit",'d',2.)]),&policy,&mut b,&c);
        assert!(restored.is_err());
        let build=|role,id,depth,group:&str|{
            let mut view=original(role,id,depth);view["value"]["reconstructionGroup"]=json!(group);view
        };
        let scene=plan(&json!([build("fit",'a',2.,"first"),build("heldout",'b',2.,"first"),
            build("fit",'c',3.,"second"),build("heldout",'d',3.,"second")]),&policy,&mut b,&c)?;
        assert_eq!(scene["solidReconstruction"]["components"][1]["depthSources"],json!([2,3]));
        assert_ne!(scene["solidReconstruction"]["components"][0]["domain"],scene["solidReconstruction"]["components"][1]["domain"]);
        let scope=json!({"schema":"asterion.registered-original-open-surface/1","connectedComponents":1,
            "boundaryLoops":1,"genusSum":0,"maximumPatchEdgeMetres":0.5});
        let mut opened=fitting.clone();opened["value"]["registeredOpenSurfaceScope"]=scope.clone();
        let actual=plan(&json!([&opened,original("heldout",'b',2.)]),&policy,&mut b,&c)?;
        assert_eq!(actual["solidReconstruction"]["components"][0]["mode"],"open-depth-patch");
        assert_eq!(actual["solidReconstruction"]["components"][0]["topologySource"],0);
        let mut not_fit=original("heldout",'b',2.);not_fit["value"]["registeredOpenSurfaceScope"]=scope;
        assert!(plan(&json!([&fitting,not_fit]),&policy,&mut b,&c).is_err());
        Ok(())
    }
}
