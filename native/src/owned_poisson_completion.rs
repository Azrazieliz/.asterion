//! A finite, explicitly scoped family of competing hidden-wall completions.
//! Thickness is not inferred from absence of a depth hit. Each actual mesh is
//! checked separately; an ordering or smaller displacement never selects it.
use super::*;
use crate::native_geometry::{Bvh,Interval,Ray as MeshRay};
use extract::{checked_depth_hit,DepthHit};

pub(super) fn split(
    evidence:&mut Evidence,spec:&Value,p:&Policy,b:&mut Budget,c:&AtomicBool,
)->Result<Evidence>{
    if spec["schema"]!="asterion.hidden-solid-completions/1"||p.closed_heldout_first_hit_sigma.is_none(){
        return Err("E_EVIDENCE: hidden completions require independent original first-hit verification".into());
    }
    let indices=array(&spec["selectionDepthSources"])?;
    let mut ids=BTreeSet::new();
    for index in indices{
        b.charge(96,c)?;
        let id=count(index)?;
        if !ids.insert(id)||!evidence.reports.iter().any(|r|r["source"]==id&&r["partition"]=="heldout"){
            return Err("E_EVIDENCE: distinct selected original depth captures must already be held out".into());
        }
    }
    let mut lineages=BTreeMap::new();
    for report in &evidence.reports{
        let selecting=ids.contains(&count(&report["source"])?);
        let scope=&report["independentCaptureScope"];
        for (kind,v) in [(0,&report["sourceGroup"]),(1,&scope["sourceWork"])].into_iter()
            .chain(array(&scope["captureLineage"])?.iter().map(|x|(2,x))){
            b.charge(32,c)?;
            if lineages.insert((kind,original_depth_label(v,p)?),selecting).is_some_and(|prior|prior!=selecting){
                return Err("E_EVIDENCE: selection view shares original work or capture lineage with base reconstruction".into());
            }
        }
        if selecting&&!evidence.samples.iter().any(|s|report["source"]==s.source&&s.depth_camera.is_some()){
            return Err("E_EVIDENCE: no usable original interior depth in a selection capture".into());
        }
    }
    drop(lineages);
    let mut selection=Evidence{samples:vec![],rays:vec![],reports:vec![]};
    evidence.samples.retain(|s|{if ids.contains(&s.source){selection.samples.push(s.clone());false}else{true}});
    evidence.rays.retain(|r|{if ids.contains(&r.source){selection.rays.push(r.clone());false}else{true}});
    evidence.reports.retain(|r|{if count(&r["source"]).is_ok_and(|i|ids.contains(&i)){selection.reports.push(r.clone());false}else{true}});
    if evidence.samples.iter().filter(|s|s.heldout).count()<p.minimum_heldout{
        return Err("E_EVIDENCE: selection cannot remove the required original base held-out support".into());
    }
    Ok(selection)
}

struct Geometry{vertices:Vec<Point>,normals:Vec<Point>,volume:f64,pairs:usize}
fn validate(
    vertices:Vec<Point>,base:&[Point],faces:&[[usize;3]],domain:Domain,p:&Policy,b:&mut Budget,c:&AtomicBool,
)->Result<Option<Geometry>>{
    let mut normals=vec![[0.;3];vertices.len()];
    let mut volume=0.;
    let anchor=domain.origin;
    for face in faces{
        b.charge(64,c)?;
        let old=face.map(|i|base[i]);
        let current=face.map(|i|vertices[i]);
        let n=cross(sub(current[1],current[0]),sub(current[2],current[0]));
        let prior=cross(sub(old[1],old[0]),sub(old[2],old[0]));
        if norm(n)/domain.size/domain.size<=p.min_area||finite(dot(n,prior))?<=0.{return Ok(None);}
        let q=current.map(|v|sub(v,anchor));
        volume=finite(volume+dot(q[0],cross(q[1],q[2]))/6.)?;
        for &i in face{normals[i]=add(normals[i],n);}
    }
    if volume/domain.size/domain.size/domain.size<p.minimum_component_volume{return Ok(None);}
    for n in &mut normals{
        b.charge(16,c)?;
        let a=finite(norm(*n))?;
        if a==0.{return Ok(None);}
        *n=scale(*n,1./a);
    }
    let bv=Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|v|vertices[v])),b,c)?;
    let result=bv.surface_intersections(faces,p.pairs,1,b,c);
    b.release(bv.resident_bytes());
    let(pairs,findings)=result?;
    if !findings.is_empty(){return Ok(None);}
    Ok(Some(Geometry{vertices,normals,volume,pairs}))
}

fn original_checks(
    h:&Bvh,reference:Option<&Bvh>,evidence:&Evidence,domain:Domain,limit:f64,b:&mut Budget,c:&AtomicBool,
)->Result<Option<Value>>{
    let mut rays=vec![];
    let mut max_error=0f64;
    let mut fit=0;
    for sample in &evidence.samples{
        b.charge(16,c)?;
        let Some(origin)=sample.depth_camera else{continue};
        let point=domain.world(sample.point)?;
        let sigma=finite(sample.sigma*domain.size)?;
        if !sample.heldout{
            // Preserve each already-supported frontmost fitting face, not
            // merely a point elsewhere within the same depth tolerance.
            if let Some(base)=reference{
                if let DepthHit::Exact{hit:prior,..}=checked_depth_hit(base,origin,point,sigma,limit,b,c)?{
                    if !matches!(checked_depth_hit(h,origin,point,sigma,limit,b,c)?,DepthHit::Exact{hit,..} if hit.index==prior.index){
                        return Ok(None);
                    }
                    fit+=1;
                }
            }
            continue;
        }
        let DepthHit::Exact{error,..}=checked_depth_hit(h,origin,point,sigma,limit,b,c)? else{return Ok(None);};
        max_error=max_error.max(error);
        rays.push(json!({"originalSourceIndex":sample.source,"originalPixel":sample.pixel,
            "cameraMetres":origin,"pointMetres":point,"coordinateSigmaMetres":sigma}));
    }
    for ray in &evidence.rays{
        b.charge(16,c)?;
        let origin=domain.world(ray.origin)?;
        let direction=sub(domain.world(ray.end)?,origin);
        if direction==[0.;3]{return Err("E_NUMERIC: unresolved original hidden-completion free-space interval".into());}
        if h.closest(MeshRay{origin,direction},Interval::closed(0.,1.),&[],b,c)?.is_some(){return Ok(None);}
    }
    Ok(Some(json!({"originalHeldoutRays":rays,"maximumErrorSigma":limit,"observedMaximumErrorSigma":max_error,
        "retainedFirstHitFitFaces":fit,"verifiedOriginalFreeSpaceRays":evidence.rays.len()})))
}

pub(super) fn apply(
    extracted:&mut Value,spec:&Value,base_evidence:&Evidence,selection:&Evidence,domain:Domain,p:&Policy,b:&mut Budget,c:&AtomicBool,
)->Result<Value>{
    b.with_live_scope(|b|{
        let component=&extracted["component"];
        let baseline_rows=array(&component["vertices"])?;
        let face_rows=array(&component["triangles"])?;
        let states=array(&component["reconstructionEvidence"]["faceState"])?;
        if states.len()!=face_rows.len(){return Err("E_INVARIANT: actual fitted face provenance".into());}
        let variants=array(&spec["offsetsMetres"])?;
        let count_of=|n:usize| -> Result<u64> {Ok(u64::try_from(n)?)};
        let observed=base_evidence.samples.len().checked_add(selection.samples.len()).ok_or("E_LIMIT: actual combined hidden-completion observations")?;
        let extent=count_of(baseline_rows.len())?.checked_mul(384)
            .and_then(|v|v.checked_add(u64::try_from(face_rows.len()).ok()?.checked_mul(144)?))
            .and_then(|v|v.checked_add(u64::try_from(observed).ok()?.checked_mul(768)?))
            .ok_or("E_LIMIT: simultaneous hidden completion geometry and original ray witnesses")?;
        b.reserve(extent)?;
        let center=vector(&spec["centreMetres"])?;
        let inner=positive(&spec["fullOffsetRadiusMetres"])?;
        let outer=positive(&spec["fixedRimRadiusMetres"])?;
        let direction=vector(&spec["wallDirection"])?;
        let length=finite(norm(direction))?;
        if variants.len()<2||outer<=inner||length<=0.||!(1./length).is_finite(){return Err("E_SCOPE: independent hidden wall offsets and a resolved local fixed rim".into());}
        let axis=scale(direction,1./length);
        let mut baseline=Vec::with_capacity(baseline_rows.len());
        let mut faces=Vec::with_capacity(face_rows.len());
        for v in baseline_rows{b.charge(16,c)?;baseline.push(vector(v)?);}
        let mut anchored=vec![false;baseline.len()];
        for (row,state) in face_rows.iter().zip(states){
            b.charge(32,c)?;
            let indices=array(row)?;
            if indices.len()!=3{return Err("E_INVARIANT: actual hidden solid triangle".into());}
            let face=[count(&indices[0])?,count(&indices[1])?,count(&indices[2])?];
            if face.iter().any(|&v|v>=baseline.len()){return Err("E_INVARIANT: actual hidden solid point ownership".into());}
            if state!="constructed-completion"{for &v in &face{anchored[v]=true;}}
            faces.push(face);
        }
        let mut weights=Vec::with_capacity(baseline.len());
        for (point,fixed) in baseline.iter().zip(anchored){
            b.charge(32,c)?;
            let radius=finite(norm(sub(*point,center)))?;
            let u=((outer-radius)/(outer-inner)).clamp(0.,1.);
            weights.push(if fixed{0.}else{u*u*(3.-2.*u)});
        }
        if weights.iter().all(|x|*x==0.){return Err("E_EVIDENCE: hidden wall scope moves no unobserved surface".into());}
        let reference=Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|j|baseline[j])),b,c)?;
        let limit=p.closed_heldout_first_hit_sigma.ok_or("E_EVIDENCE: missing original depth comparison grant")?;
        let assumption=if let Some(row)=spec.get("designAssumption"){
            if !selection.reports.is_empty()||row.as_object().is_none_or(|v|v.len()!=2){
                return Err("E_SCOPE: explicit design assumption cannot override a selection capture or imply original recovery".into());
            }
            Some((real(&row["offsetMetres"])?,label(&row["reason"],p)?))
        }else{None};
        let mut offsets=BTreeSet::new();
        let mut outcomes=Vec::new();
        let mut winner=None;
        let mut accepted=0usize;
        for offset in variants{
            b.charge(48,c)?;
            let amount=real(offset)?;
            if !offsets.insert(if amount==0.{0}else{amount.to_bits()}){
                return Err("E_SCOPE: duplicate physical hidden-wall hypothesis".into());
            }
            let candidate=b.with_live_scope(|b|->Result<Option<(Geometry,Value,Value)>>{
                let mut vertices=Vec::with_capacity(baseline.len());
                let mut changed=false;
                for (point,w) in baseline.iter().zip(&weights){
                    b.charge(32,c)?;
                    let v=if *w==0.||amount==0.{*point}else{add(*point,scale(axis,amount*w))};
                    changed|=v!=*point;
                    if v!=*point&&domain.local(v).iter().any(|v|!v.is_finite()||*v<=0.||*v>=1.){return Ok(None);}
                    vertices.push(v);
                }
                if amount!=0.&&!changed{return Err("E_RESOLUTION: distinct hidden offset rounds to identical geometry".into());}
                let Some(mesh)=validate(vertices,&baseline,&faces,domain,p,b,c)?else{return Ok(None);};
                let h=Bvh::build(faces.len(),8,|i|Ok(faces[i].map(|j|mesh.vertices[j])),b,c)?;
                let Some(common)=original_checks(&h,Some(&reference),base_evidence,domain,limit,b,c)? else{return Ok(None);};
                let followup=original_checks(&h,None,selection,domain,limit,b,c)?.unwrap_or(Value::Null);
                Ok(Some((mesh,common,followup)))
            })?;
            let Some((mesh,common,followup))=candidate else{
                b.reserve(384)?;outcomes.push(json!({"offsetMetres":amount,"state":"incompatible-topology-or-base-originals"}));continue;
            };
            let compatible=!followup.is_null();
            let receipt=json!({"offsetMetres":amount,"state":if compatible{"compatible"}else{"incompatible-selection-originals"},
                "checkedPairCount":mesh.pairs,"worldSignedVolume":mesh.volume});
            // Only the unique winner can flow to preparation/export. Retain
            // each compatible geometry compactly via its exact native recipe.
            b.reserve(384)?;
            outcomes.push(receipt);
            if compatible{
                accepted+=1;
                if let Some((exact,_))=&assumption{
                    if amount==*exact{winner=Some((amount,mesh,common,followup));}
                }else if accepted==1{winner=Some((amount,mesh,common,followup));}
                else{winner=None;}
            }
        }
        if assumption.is_some()&&winner.is_none(){
            return Err("E_UNACCEPTED: declared design alternative is outside the actual compatible completion family".into());
        }
        let unique=if let Some((amount,mesh,mut common,mut followup))=winner{
            let original=extracted["component"].as_object_mut().ok_or("E_INVARIANT: explicit completion component")?;
            original.insert("vertices".into(),json!(mesh.vertices));
            original.insert("normals".into(),json!(mesh.normals));
            original.insert("hiddenCompletionOffsetMetres".into(),json!(amount));
            original.get_mut("reconstructionEvidence").ok_or("E_INVARIANT: actual completion face provenance")?["unobservedRegionAuthority"]=json!(if assumption.is_some(){"declared design assumption; not recovered original geometry"}
                    else{"selected bounded hypothesis; non-observed geometry is not a canonical fact"});
            if let Some((_,reason))=&assumption{
                original.insert("hiddenCompletionDesignAssumption".into(),json!({"offsetMetres":amount,"reason":reason,"isRecoveredOriginal":false}));
            }
            let rows=followup["originalHeldoutRays"].as_array_mut().ok_or("E_INVARIANT: selection depth ray witness")?;
            common["originalHeldoutRays"].as_array_mut().ok_or("E_INVARIANT: base depth ray witness")?.append(rows);
            extracted["closedDepthWitness"]=common;
            extracted["report"]["worldVolume"]=json!(mesh.volume);
            extracted["report"]["normalizedSignedVolume"]=json!(mesh.volume/domain.size/domain.size/domain.size);
            extracted["report"]["exactSelfIntersectionPairChecks"]=json!(mesh.pairs);
            extracted["report"]["selectedMeshOriginalEvidence"]=json!({"actualFirstHitRays":extracted["closedDepthWitness"]["originalHeldoutRays"].as_array().map(Vec::len),
                "heldoutUsedForFieldFit":false,"selectionWasRestrictedToDeclaredFamily":true,"baseFieldObservationsDescribeBaseline":true});
            Some(amount)
        }else{None};
        Ok(json!({"mode":"local-hidden-wall-offset-with-fixed-measured-faces","compatibleCount":accepted,"selectedOffsetMetres":unique,
            "selectionCaptures":selection.reports,"candidateOffsets":outcomes,"recipe":spec,
            "selectionAuthority":if unique.is_none(){"unresolved"}else if assumption.is_some(){"explicit-design-assumption"}else if selection.samples.is_empty(){"unique-under-original-base-and-geometry-constraints"}else{"bounded-original-selection-comparison"},
            "comparisonScope":"explicit candidate family only; compatible does not establish original ground truth",
            "canonicalFact":false}))
    })
}

#[cfg(test)]
mod future_hidden_completion_fixtures{
    use super::*;
    fn rectilinear_solid()->Value{
        // Bottom y/x face is independently measured; the four upper
        // corners form an initially hidden wall with two thickness options.
        json!({"component":{"vertices":[[0.2,0.2,0.2],[0.8,0.2,0.2],[0.8,0.8,0.2],[0.2,0.8,0.2],
                [0.2,0.2,0.8],[0.8,0.2,0.8],[0.8,0.8,0.8],[0.2,0.8,0.8]],
            "triangles":[[0,2,1],[0,3,2],[4,5,6],[4,6,7],[0,1,5],[0,5,4],
                [1,2,6],[1,6,5],[2,3,7],[2,7,6],[3,0,4],[3,4,7]],
            "reconstructionEvidence":{"faceState":(0..12).map(|i|if i<2{"measured-first-hit-fit"}else{"constructed-completion"}).collect::<Vec<_>>()}},
            "report":{}})
    }
    fn depth(source:usize,heldout:bool,camera:Point,point:Point)->Sample{
        Sample{source,pixel:7,point,depth_camera:Some(camera),sigma:0.0001,heldout,
            normal:[0.,0.,if camera[2]<point[2]{-1.}else{1.}],area:1.,weight:1.}
    }
    #[test]
    fn exact_hidden_alternatives_are_not_order_ranked_but_original_interior_resolves_one()->Result<()>{
        let domain=Domain{origin:[0.;3],size:1.};
        let spec=json!({"schema":"asterion.hidden-solid-completions/1","centreMetres":[0.5,0.5,0.8],
            "wallDirection":[0.,0.,1.],"fullOffsetRadiusMetres":0.45,"fixedRimRadiusMetres":0.56,
            "offsetsMetres":[0.,0.04],"selectionDepthSources":[]});
        let base=Evidence{samples:vec![depth(0,false,[0.4,0.5,-1.],[0.4,0.5,0.2]),
            depth(1,true,[0.4,0.5,-1.],[0.4,0.5,0.2])],rays:vec![],reports:vec![]};
        let mut selection=Evidence{samples:vec![],rays:vec![],reports:vec![]};
        let mut p=Policy::read(&tests::policy())?;p.closed_heldout_first_hit_sigma=Some(3.);
        let c=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<25);
        let original=rectilinear_solid();
        let mut ambiguous=original.clone();
        let unresolved=apply(&mut ambiguous,&spec,&base,&selection,domain,&p,&mut b,&c)?;
        assert_eq!(unresolved["compatibleCount"],2);
        assert!(unresolved["selectedOffsetMetres"].is_null());
        assert_eq!(ambiguous,original);
        // Truly independent ray uses the analytic upper-wall coordinate
        // from the fixture, not a value derived from emitted vertices.
        let mut chosen_spec=spec.clone();
        chosen_spec["designAssumption"]=json!({"offsetMetres":0.04,"reason":"deliberately thicker new design"});
        let mut chosen=original.clone();
        let authored=apply(&mut chosen,&chosen_spec,&base,&selection,domain,&p,&mut b,&c)?;
        assert_eq!(authored["selectionAuthority"],"explicit-design-assumption");
        assert_eq!(chosen["component"]["hiddenCompletionDesignAssumption"]["isRecoveredOriginal"],false);
        selection.samples.push(depth(2,true,[0.4,0.5,2.],[0.4,0.5,0.84]));
        let mut resolved=original.clone();
        let picked=apply(&mut resolved,&spec,&base,&selection,domain,&p,&mut b,&c)?;
        assert_eq!(picked["compatibleCount"],1);
        assert_eq!(picked["selectedOffsetMetres"],0.04);
        let a=array(&original["component"]["vertices"])?;
        let z=array(&resolved["component"]["vertices"])?;
        assert_eq!(a[..4],z[..4]);
        for v in &z[4..]{assert!((real(&v[2])?-0.84).abs()<2e-15);}
        assert_eq!(array(&resolved["closedDepthWitness"]["originalHeldoutRays"])?.len(),2);
        selection.samples[0]=depth(2,true,[0.4,0.5,2.],[0.4,0.5,0.86]);
        let mut contradicted=original.clone();
        let none=apply(&mut contradicted,&spec,&base,&selection,domain,&p,&mut b,&c)?;
        assert_eq!(none["compatibleCount"],0);
        assert!(none["selectedOffsetMetres"].is_null());
        assert_eq!(contradicted,original);
        assert!(apply(&mut contradicted,&spec,&base,&selection,domain,&p,&mut b,&AtomicBool::new(true)).is_err());
        Ok(())
    }

    #[test]
    fn shared_original_work_cannot_select_a_hidden_wall_hypothesis()->Result<()>{
        let mut p=Policy::read(&tests::policy())?;
        p.closed_heldout_first_hit_sigma=Some(3.);p.minimum_heldout=1;
        let desc=|id:usize,work:&str|json!({"source":id,"partition":"heldout","sourceGroup":format!("source:{id}"),
            "independentCaptureScope":{"sourceWork":work,"captureLineage":[format!("capture:{id}")] }});
        let mut e=Evidence{samples:vec![depth(0,true,[0.,0.,-1.],[0.,0.,0.2]),depth(1,true,[0.,0.,2.],[0.,0.,0.8])],
            rays:vec![],reports:vec![desc(0,"same"),desc(1,"same")]};
        let spec=json!({"schema":"asterion.hidden-solid-completions/1","selectionDepthSources":[1]});
        let c=AtomicBool::new(false);
        let mut b=Budget::new(1<<24,1<<25);
        assert!(split(&mut e,&spec,&p,&mut b,&c).is_err());
        e.reports[1]=desc(1,"different");
        let selected=split(&mut e,&spec,&p,&mut b,&c)?;
        assert_eq!(selected.samples[0].source,1);
        assert_eq!(e.samples[0].source,0);
        Ok(())
    }
}
