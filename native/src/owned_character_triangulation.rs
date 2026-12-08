//! Local metric K01 landmark triangulation with independent held-out sources.
use super::{count,positive,projection,tuple,values,Matrix,Point};
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

struct View<'a>{camera:Matrix,source:&'a str,heldout:bool,observations:&'a serde_json::Map<String,Value>}
#[derive(Clone,Copy)]struct Sample{view:usize,image:[f64;2],sigma:[f64;2]}

fn solve(mut rows:[[f64;4];3],minimum:f64)->Option<(Point,f64)>{
    let mut smallest=f64::INFINITY;let mut largest=0f64;
    for k in 0..3{
        let pivot=(k..3).max_by(|a,z|rows[*a][k].abs().total_cmp(&rows[*z][k].abs()))?;
        rows.swap(k,pivot);
        let diagonal=rows[k][k].abs();if !diagonal.is_finite()||diagonal<=minimum{return None;}
        smallest=smallest.min(diagonal);largest=largest.max(diagonal);
        for i in k+1..3{
            let scale=rows[i][k]/rows[k][k];
            for j in k+1..4{let next=rows[i][j]-scale*rows[k][j];rows[i][j]=next;}
        }
    }
    let mut value=[0.;3];
    for i in (0..3).rev(){
        let next=rows[i][3]-(i+1..3).map(|k|rows[i][k]*value[k]).sum::<f64>();
        value[i]=next/rows[i][i];if !value[i].is_finite(){return None;}
    }
    (smallest/largest>=minimum).then_some((value,smallest/largest))
}
fn residual(point:Point,matrix:&Matrix,observed:Sample,near:f64)->Option<f64>{
    let p=projection(matrix,point);
    if p.iter().any(|v|!v.is_finite())||p[2]<=near{return None;}
    let x=(p[0]/p[2]-observed.image[0])/observed.sigma[0];
    let y=(p[1]/p[2]-observed.image[1])/observed.sigma[1];
    let error=x.hypot(y);error.is_finite().then_some(error)
}
pub(super) fn triangulate(request:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    b.charge(0,c)?;
    let min_pivot=positive(&policy["minimumRelativePivot"])?;
    if min_pivot>=1.{return Err("E_TYPE: actual metric triangulation rank tolerance".into());}
    let near=positive(&policy["minimumDepth"])?;
    let fit_limit=positive(&policy["maximumFitErrorSigma"])?;
    let heldout_limit=positive(&policy["maximumHeldoutErrorSigma"])?;
    let frame=request["frame"].as_str().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual metric capture frame")?;
    let ids=request["landmarks"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: actual requested landmark identities")?;
    let raw=request["views"].as_array().filter(|v|v.len()>=3).ok_or("E_SCOPE: actual fit and heldout sources")?;
    if raw.len()>count(&policy["maximumViews"])?||ids.len()>count(&policy["maximumLandmarks"])?{
        return Err("E_LIMIT: admitted landmark and camera extent".into());
    }
    b.reserve(u64::try_from(raw.len())?.checked_mul(384).and_then(|v|v.checked_add(u64::try_from(ids.len()).ok()?.checked_mul(768)?))
        .and_then(|v|v.checked_add(8192)).ok_or("E_LIMIT: actual triangulation result scratch")?)?;
    let mut views=Vec::new();let mut hashes=BTreeSet::new();
    let mut fitted_captures=BTreeSet::new();let mut independent_captures=BTreeSet::new();
    let mut fitted_works=BTreeSet::new();let mut independent_works=BTreeSet::new();
    for row in raw{
        b.charge(32,c)?;
        if row["schema"]!="asterion.character-calibrated-landmark-observations/1"||row["frame"]!=frame||row["units"]!="m"{
            return Err("E_EVIDENCE: exact registered 2D landmark and metric camera authority".into());
        }
        let source=row["evidenceRoot"].as_str().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("E_EVIDENCE: actual landmark capture pin")?;
        if !hashes.insert(source){return Err("E_EVIDENCE: duplicate geometric witness source root".into());}
        let heldout=match row["partition"].as_str(){Some("fit")=>false,Some("heldout")=>true,_=>return Err("E_EVIDENCE: explicit multi-view partition".into())};
        let (captures,works)=if heldout{(&mut independent_captures,&mut independent_works)}else{(&mut fitted_captures,&mut fitted_works)};
        let work=row["sourceWork"].as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_EVIDENCE: actual calibrated capture work")?;
        if works.insert(work){b.reserve(384)?;}
        let capture=row["captureLineage"].as_array().filter(|v|!v.is_empty()).ok_or("E_EVIDENCE: exact observation lineage")?;
        for entry in capture{
            b.charge(32,c)?;
            let id=entry.as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_EVIDENCE: known original observation lineage")?;
            if captures.insert(id){b.reserve(384)?;}
        }
        let camera=values(&row["camera"],3)?;
        let camera=[tuple(&camera[0])?,tuple(&camera[1])?,tuple(&camera[2])?];
        let observations=row["observations"].as_object().ok_or("E_EVIDENCE: actual registered landmark map")?;
        views.push(View{camera,source,heldout,observations});
    }
    if fitted_works.is_empty()||independent_works.is_empty()||
        !fitted_captures.is_disjoint(&independent_captures)||!fitted_works.is_disjoint(&independent_works){
        return Err("E_EVIDENCE: heldout metric observation cannot reuse fitting work or original captures".into());
    }
    let mut seen=BTreeSet::new();let mut output=serde_json::Map::new();let mut resolved=0usize;
    for id in ids{
        b.charge(16,c)?;
        let id=id.as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("E_TYPE: stable actual landmark identity")?;
        if !seen.insert(id){return Err("E_IDENTITY: duplicate requested landmark identity".into());}
        let mut fit=Vec::new();let mut heldout=Vec::new();
        let scratch=u64::try_from(views.len())?.checked_mul(192).ok_or("E_LIMIT: actual landmark view scratch")?;
        b.reserve(scratch)?;
        for (i,view) in views.iter().enumerate(){
            b.charge(32,c)?;
            let Some(row)=view.observations.get(id).filter(|row|row["visibility"]=="observed")else{continue;};
            if row["vertex"]!=id{return Err("E_EVIDENCE: requested landmark and signed correspondence differ".into());}
            let sigma=tuple::<2>(&row["sigma"])?;
            if sigma.iter().any(|v|*v<=0.){return Err("E_EVIDENCE: actual positive landmark measurement uncertainty".into());}
            let sample=Sample{view:i,image:tuple(&row["image"])?,sigma};
            if view.heldout{heldout.push(sample);}else{fit.push(sample);}
        }
        if fit.len()<2||heldout.is_empty(){
            output.insert(id.into(),json!({"state":"insufficient-independent-visible-views","vertex":id,"position":null,
                "fitCount":fit.len(),"heldoutCount":heldout.len()}));
            drop(fit);drop(heldout);b.release(scratch);continue;
        }
        let mut normal=[[0f64;4];3];
        let mut weight_sum=0f64;
        for observed in &fit{
            let camera=views[observed.view].camera;
            for k in 0..2{
                b.charge(64,c)?;
                let row:[f64;4]=std::array::from_fn(|axis|camera[k][axis]-observed.image[k]*camera[2][axis]);
                let length=row[0].hypot(row[1]).hypot(row[2]);
                let divisor=length*observed.sigma[k];
                if !divisor.is_finite()||divisor<=0.{continue;}
                let normal_row=row.map(|value|value/divisor);
                weight_sum+=(0..3).map(|i|normal_row[i]*normal_row[i]).sum::<f64>();
                for i in 0..3{for j in 0..4{normal[i][j]+=normal_row[i]*normal_row[j]*if j==3{-1.}else{1.};}}
            }
        }
        if weight_sum.is_finite()&&weight_sum>0.{for row in &mut normal{for value in row{*value/=weight_sum;}}}
        let result=if let Some((point,rank))=solve(normal,min_pivot){
            let mut max_fit=0f64;let mut max_check=0f64;let mut visible=true;
            for (samples,worst) in [(&fit,&mut max_fit),(&heldout,&mut max_check)]{
                for &sample in samples{
                    b.charge(48,c)?;
                    if let Some(error)=residual(point,&views[sample.view].camera,sample,near){*worst=(*worst).max(error);}
                    else{visible=false;}
                }
            }
            if visible&&max_fit<=fit_limit&&max_check<=heldout_limit{
                resolved+=1;
                json!({"state":"independently-supported-metric-candidate","vertex":id,"position":point,"visibility":"observed",
                    "metricOrigin":"triangulated-from-pinned-observations","relativePivot":rank,
                    "maximumFitSigma":max_fit,"maximumHeldoutSigma":max_check,
                    "fitSources":fit.iter().map(|sample|views[sample.view].source).collect::<Vec<_>>(),
                    "heldoutSources":heldout.iter().map(|sample|views[sample.view].source).collect::<Vec<_>>()})
            }else{
                json!({"state":"candidate-disagrees-with-independent-projection","vertex":id,"position":null,"visible":visible,
                    "maximumFitSigma":max_fit,"maximumHeldoutSigma":max_check})
            }
        }else{json!({"state":"rank-deficient-camera-geometry","vertex":id,"position":null})};
        output.insert(id.into(),result);
        drop(fit);drop(heldout);b.release(scratch);
    }
    Ok(json!({"state":if resolved==ids.len(){"all-requested-landmarks-supported"}else{"incomplete-landmark-evidence"},
        "frame":frame,"units":"m","landmarks":output,"resolved":resolved,"canonicalMutation":false,
        "method":"weighted calibrated projection triangulation; heldout never affects the candidate"}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_metric_landmark_uses_distinct_fitting_cameras_and_never_uses_heldout_as_a_target(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<20,1<<20);
        let source=|pin:&str,camera:Value,image:[f64;2],partition:&str|json!({
            "schema":"asterion.character-calibrated-landmark-observations/1","frame":"part","units":"m","evidenceRoot":pin,
            "sourceWork":pin,"captureLineage":[pin],"partition":partition,"camera":camera,
            "observations":{"neck":{"vertex":"neck","image":image,"sigma":[1.,1.],"visibility":"observed"}}});
        let mut input=json!({"frame":"part","landmarks":["neck","unsupported"],"views":[
            source("xy",json!([[1,0,0,0],[0,1,0,0],[0,0,0,1]]),[1.,2.],"fit"),
            source("xz",json!([[1,0,0,0],[0,0,1,0],[0,0,0,1]]),[1.,3.],"fit"),
            source("yz",json!([[0,1,0,0],[0,0,1,0],[0,0,0,1]]),[2.,3.],"heldout")]});
        let policy=json!({"maximumViews":4,"maximumLandmarks":8,"minimumRelativePivot":1e-8,"minimumDepth":0.001,
            "maximumFitErrorSigma":0.1,"maximumHeldoutErrorSigma":0.1});
        let report=triangulate(&input,&policy,&mut b,&c).unwrap();
        assert_eq!(report["landmarks"]["neck"]["position"],json!([1.,2.,3.]));
        assert!(report["landmarks"]["unsupported"]["position"].is_null());
        input["views"][2]["observations"]["neck"]["image"]=json!([2.,4.]);
        let report=triangulate(&input,&policy,&mut b,&c).unwrap();
        assert!(report["landmarks"]["neck"]["position"].is_null());
        assert_eq!(report["landmarks"]["neck"]["maximumHeldoutSigma"],1.);
    }
}
