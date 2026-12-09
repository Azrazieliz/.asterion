//! Automatic measured-depth workspace. The fitting capture group determines
//! the domain and resolution; held-out originals cannot move the fitting grid.
use super::{admitted_depth_partitions,array,count,digest,finite,inverse,label,mul,norm,positive,real,vector,Point,Policy};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::sync::atomic::AtomicBool;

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
        let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
        let mut steps=Vec::<f64>::new();let mut fit=Vec::new();let mut check=Vec::new();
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
            if heldout[index]{check.push(pin);continue;}
            let width=count(&original["width"])?;let height=count(&original["height"])?;
            let n=width.checked_mul(height).filter(|_|width>=3&&height>=3).ok_or("E_LIMIT: actual RGB-D plan raster extent")?;
            remaining=remaining.checked_sub(n).ok_or("E_LIMIT: original fitting raster budget")?;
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
            let before=steps.len();
            b.reserve(u64::try_from(n)?.checked_mul(16).ok_or("E_LIMIT: sampled raster calibration workspace")?)?;
            steps.try_reserve(n)?;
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
                    lo[k]=lo[k].min(finite(position[k]-error)?);
                    hi[k]=hi[k].max(finite(position[k]+error)?);
                }
                steps.push(spatial_pitch.max(error));
            }
            if before==steps.len(){return Err("E_EVIDENCE: fitting original contributes no usable measured depth to the reconstruction".into());}
            fit.push(pin);
        }
        if steps.len()<p.minimum_fit{return Err("E_EVIDENCE: automatic reconstruction has insufficient original fitting samples".into());}
        let len=u64::try_from(steps.len())?;
        b.charge(len.checked_mul(1+u64::from(len.ilog2())).ok_or("E_LIMIT: measured resolution ordering")?,c)?;
        steps.sort_unstable_by(f64::total_cmp);
        let representative=steps[steps.len()/2];
        let span=(0..3).map(|k|hi[k]-lo[k]).fold(0.,f64::max);
        if !span.is_finite()||span<=0.{return Err("E_EVIDENCE: original fitting depth has no resolved spatial extent".into());}
        // One octave of padding keeps all bounded fitting observations off the
        // FEM boundary. The cell scale comes from sampling/noise and is never
        // reported as recovered resolution of an unseen part.
        let margin=representative.max(span*0.125);
        let size=finite(span+2.*margin)?;
        let origin:Point=std::array::from_fn(|k|lo[k]-(size-(hi[k]-lo[k]))*0.5);
        let cell=representative.max(size/f64::from(1u32<<p.depth));
        if cell>=size||origin.iter().zip(lo).zip(hi).any(|((&o,l),h)|!o.is_finite()||o>=l||o+size<=h){
            return Err("E_NUMERIC: measurable source extent cannot fit an open metric source domain".into());
        }
        let component=label(&json!("reconstructed-surface"),&p)?;
        Ok(json!({
            "scope":{"schema":"asterion.direct-original-depth-construction/1","frame":frame},
            "solidReconstruction":{"components":[{"component":component,"surfaceRole":"observed-subject",
                "depthSources":(0..sources.len()).collect::<Vec<_>>(),
                "domain":{"origin":origin,"size":size},"targetCellSize":cell,"targetEdgeLength":cell,
                "connectedComponents":null,"genusSum":null}]},
            "sourcePlan":{"fittingCaptureSha256":fit,"heldoutCaptureSha256":check,"fitSampleCount":steps.len(),
                "measuredMedianRaySamplingOrUncertaintyMetres":representative,"fittedGridFromHeldout":false,"canonicalFactsCreated":false}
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
        assert_eq!(first["sourcePlan"]["fitSampleCount"],25);
        assert_ne!(first["sourcePlan"]["heldoutCaptureSha256"],other["sourcePlan"]["heldoutCaptureSha256"]);
        let restored=plan(&json!([&fitting,original("fit",'d',2.)]),&policy,&mut b,&c);
        assert!(restored.is_err());
        Ok(())
    }
}
