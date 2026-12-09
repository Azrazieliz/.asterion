//! K01 world-space bank of original open observed surfaces. Distinct camera
//! apertures may contribute separated geometry. Only a byte-exact reversed
//! boundary may join charts; no extrapolated bridges or position averaging.
use super::*;

type Face=[usize;3];
fn oriented(ids:Face)->Face{
    let i=if ids[0]<ids[1]&&ids[0]<ids[2]{0}else if ids[1]<ids[2]{1}else{2};
    [ids[i],ids[(i+1)%3],ids[(i+2)%3]]
}
struct Atlas{
    vertices:Vec<Point>,faces:Vec<Face>,face_sources:Vec<Vec<Value>>,
    coords:BTreeMap<[u64;3],usize>,by_face:BTreeMap<Face,usize>,
}
impl Atlas{
    fn new()->Self{
        Self{vertices:Vec::new(),faces:Vec::new(),face_sources:Vec::new(),coords:BTreeMap::new(),by_face:BTreeMap::new()}
    }

    fn add(&mut self,part:&Value,original:&Value,source:usize,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        let points=array(&part["vertices"])?;let faces=array(&part["triangles"])?;
        let kept=&part["reconstructionEvidence"];
        let fit_pixels=array(&kept["fitPixels"])?;
        let candidates=array(&kept["fittingOriginalSubsetCoverage"]["retainedFittingRasterFaceIds"])?;
        if points.len()!=fit_pixels.len()||faces.len()!=candidates.len()||count(&kept["fittingView"])?!=source{
            return Err("E_BINDING: complete original complementary Character face and pixel ownership".into());
        }
        let before=self.faces.len();
        for (local,value) in faces.iter().enumerate(){
            b.charge(64,c)?;
            if array(value)?.len()!=3{return Err("E_BINDING: actual directed original observed face".into());}
            let mut ids=[0;3];let mut pixels=[0;3];
            for i in 0..3{
                b.charge(48,c)?;
                let old=count(&value[i])?;
                let point=vector(points.get(old).ok_or("E_BINDING: actual observed source vertex")?)?;
                pixels[i]=count(fit_pixels.get(old).ok_or("E_BINDING: original calibrated raster vertex")?)?;
                let key=point.map(|v|if v==0.{0}else{v.to_bits()});
                ids[i]=if let Some(&index)=self.coords.get(&key){index}else{
                    if self.vertices.len()>=p.vertices{return Err("E_LIMIT: actual union Character vertices".into());}
                    b.reserve(224)?;
                    let index=self.vertices.len();self.coords.insert(key,index);self.vertices.push(point);index
                };
            }
            let mut sorted=ids;sorted.sort_unstable();
            let authenticated=json!({"fittingSource":source,"originalSha256":original["sha256"],
                "originalFittingRasterFace":candidates[local],"originalOrderedVertexPixels":pixels,
                "orderedWorldVertexIds":ids});
            b.reserve(1280)?;
            if let Some(&index)=self.by_face.get(&sorted){
                if oriented(self.faces[index])!=oriented(ids){
                    return Err("E_UNACCEPTED: complementary originals disagree on an exactly coincident oriented Character face".into());
                }
                self.face_sources[index].push(authenticated);
            }else{
                if self.faces.len()>=p.faces{return Err("E_LIMIT: actual union Character faces".into());}
                self.by_face.insert(sorted,self.faces.len());self.faces.push(ids);self.face_sources.push(vec![authenticated]);
            }
        }
        Ok(self.faces.len()-before)
    }

    fn exact_cross_source_seams(&self,b:&mut Budget,c:&AtomicBool)->Result<usize>{
        b.with_live_scope(|b|{
            let mut edges=BTreeMap::new();let mut count=0usize;
            for (face_id,face) in self.faces.iter().enumerate(){
                for k in 0..3{
                    b.charge(32,c)?;
                    let key=edge(face[k],face[(k+1)%3]);
                    if let Some(&prior)=edges.get(&key){
                        let left:&Vec<Value>=self.face_sources.get(prior).ok_or("E_INVARIANT: exact original seam face")?;
                        let right=&self.face_sources[face_id];
                        let mut shared=false;
                        for a in left{for z in right{
                            b.charge(8,c)?;
                            shared|=a["fittingSource"]==z["fittingSource"];
                        }}
                        if !shared{count+=1;}
                    }else{b.reserve(144)?;edges.insert(key,face_id);}
                }
            }
            Ok(count)
        })
    }
}

pub(crate) fn character_surface_bank(evidence:&Evidence,sources:&Value,domain:Domain,original:&Value,
    request:&Value,role:&str,p:&Policy,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if request["retainObservedCharacterPatch"]!=true||request["keepIndependentlyObservedSubset"]!=true||
        !original["material"].is_null(){
        return Err("E_SCOPE: an original Character chart bank must not replace a different appearance or specimen".into());
    }
    let bank=array(&request["characterObservedChartSources"])?;
    let primary=count(&request["topologySource"])?;
    if bank.len()<2||bank.len()>p.sources||count(&bank[0])?!=primary{
        return Err("E_SCOPE: distinct measured Character chart bank with its exact primary registered original".into());
    }
    let original_sources=array(sources)?;
    let alternatives=independent_fit_representatives(&evidence.reports,original_sources,primary,b,c)?;
    let authorized_source=|i:usize|evidence.reports.iter().find(|r|
        r["source"].as_u64()==Some(i as u64)&&r["state"]=="source-asserted-measured"&&r["partition"]=="fit");
    let mut selected=BTreeSet::new();
    let mut atlas=Atlas::new();let mut export=Value::Null;let mut chart_reports=Vec::new();
    let mut total_chart_extent=[0usize;2];
    for entry in bank{
        b.charge(96,c)?;
        let id=count(entry)?;
        let original_report=authorized_source(id).ok_or("E_EVIDENCE: signed measured complementary fitting original")?;
        if !selected.insert(id)||(id!=primary&&!alternatives.iter().any(|v|v["source"]==*entry)){
            return Err("E_EVIDENCE: duplicate, aliased or same-lineage complementary Character original".into());
        }
        let requested=b.with_live_scope(|b|{
            let extent=crate::native_program::value_bytes(request,b.max_bytes.saturating_sub(b.live_bytes),0)?;
            b.reserve(extent.checked_add(512).ok_or("E_LIMIT: bounded one-camera observed patch request")?)?;
            let mut local=request.clone();
            local["topologySource"]=json!(id);local["connectedComponents"]=json!(1);
            local["boundaryLoops"]=Value::Null;local["genusSum"]=Value::Null;
            surface(evidence,sources,domain,original,&local,role,p,None,b,c)
        })?;
        let size=crate::native_program::value_bytes(&requested,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        b.reserve(size)?;b.charge(size.div_ceil(16)+1,c)?;
        let transient_processed=atlas.add(&requested["component"],original_report,id,p,b,c)?;
        if transient_processed==0{
            return Err("E_UNACCEPTED: a complementary original contributed no separately observed Character geometry".into());
        }
        for (position,key) in ["vertices","triangles"].iter().enumerate(){
            total_chart_extent[position]=total_chart_extent[position].checked_add(array(&requested["component"][*key])?.len())
                .ok_or("E_LIMIT: all independently acquired source chart incidences")?;
        }
        if total_chart_extent[0]>p.vertices||total_chart_extent[1]>p.faces{
            return Err("E_LIMIT: combined independently acquired source chart incidences".into());
        }
        let witness=&requested["exportEvidence"];
        if export.is_null(){
            b.reserve(crate::native_program::value_bytes(witness,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
            export=witness.clone();
        }else if witness!=&export{
            return Err("E_BINDING: complementary charts cannot select different original evaluation or free-space rays".into());
        }
        let chart_report=json!({"fittingSource":id,"originalSha256":original_report["sha256"],
            "originalPin":original_report["resourcePin"],"originalIndependentCapture":original_report["independentCaptureScope"],
            "sourceCoverage":requested["component"]["reconstructionEvidence"]["fittingOriginalSubsetCoverage"],
            "exactUniqueUnionFacesAdded":transient_processed});
        b.reserve(crate::native_program::value_bytes(&chart_report,b.max_bytes.saturating_sub(b.live_bytes),0)?)?;
        chart_reports.push(chart_report);
        drop(requested);b.release(size);
    }
    let topology=crate::owned_surface::inspect_measured_open_topology(&atlas.vertices,&atlas.faces,b,c)?;
    for (i,key) in ["connectedComponents","boundaryLoops","genusSum"].iter().enumerate(){
        if !request[*key].is_null()&&count(&request[*key])?!=topology[i]{
            return Err("E_UNACCEPTED: actual complementary Character topology differs from its signed scope".into());
        }
    }
    let n=atlas.faces.len();let v=atlas.vertices.len();
    b.reserve(u64::try_from(n)?.checked_mul(224).and_then(|n|n.checked_add(u64::try_from(v).ok()?.checked_mul(240)?))
        .ok_or("E_LIMIT: complete observed Character bank indexed mesh and output tables")?)?;
    let intersection_checks=b.with_live_scope(|b|{
        let tree=Bvh::build(n,8,|i|Ok(atlas.faces[i].map(|v|atlas.vertices[v])),b,c)?;
        let (checks,hits)=tree.surface_intersections(&atlas.faces,p.pairs,1,b,c)?;
        if !hits.is_empty(){return Err("E_UNACCEPTED: independently observed Character charts overlap or cross without supported exact composition".into());}
        Ok(checks)
    })?;
    let heldout=observe_reopened(&export,&atlas.vertices,&atlas.faces,b,c)?;
    let seams=atlas.exact_cross_source_seams(b,c)?;
    let mut normals=vec![[0.;3];v];
    for ids in &atlas.faces{
        b.charge(48,c)?;
        let [a,z,u]=ids.map(|i|atlas.vertices[i]);
        let area=cross(sub(z,a),sub(u,a));
        for &i in ids{normals[i]=add(normals[i],area);}
    }
    for normal in &mut normals{
        b.charge(16,c)?;
        let length=norm(*normal);
        if !length.is_finite()||length==0.{return Err("E_UNACCEPTED: exact combined original surface has unresolved shading normal".into());}
        *normal=scale(*normal,1./length);
    }
    let boundaries=topology[1];
    let coverage=json!({"selectedFittingCharts":chart_reports,"retainedOriginalFaceSources":atlas.face_sources,
        "combinedExactCrossOriginalSeams":seams,"disconnectedObservedRegions":topology[0],
        "unobservedBridgeConstructed":false,"omittedGeometryState":"not-constructed-in-retained-representation",
        "wholeCharacterCoverageCertified":false});
    Ok(json!({"component":{"id":original["id"],"vertices":atlas.vertices,"triangles":atlas.faces,"normals":normals,
        "uv":vec![[0.;2];v],"material":null,"weights":[],"joint_indices":[],"faceLabels":vec![role;n],
        "reconstructionEvidence":{"schema":"asterion.open-depth-sheet-kept-observations/1",
            "fittingOriginalSubsetCoverage":coverage,"heldoutHitsPerFace":heldout["strictInteriorHeldoutHitsPerDecodedFace"],
            "maximumHeldoutRaySigma":heldout["maximumHeldoutRayErrorSigma"],
            "canonicalFact":false,"unobservedRegionAuthority":"not constructed by observed original chart bank"}},
        "exportEvidence":export,
        "report":{"kind":"registered-complementary-original-character-open-patches",
            "verifiedObservedCharacterTopology":{"connectedComponents":topology[0],"boundaryLoops":boundaries,
                "genusSum":topology[2],"closedVertexLinkTopology":false},
            "eachTriangleIndependentlyObserved":true,"actualSelfIntersectionPairChecks":intersection_checks,
            "combinedExactCrossOriginalSeams":seams,"heldoutReopenedAgainstCompleteNativeUnion":heldout,
            "unobservedBridgeConstructed":false,"independentAcceptance":"pending"}}))
}

#[cfg(test)]
mod future_fixtures{
    use super::*;
    #[test]
    fn two_original_apertures_keep_verified_disconnected_geometry_without_a_bridge(){
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<26,1<<25);
        let ray=|point,pixel,source,heldout|Sample{point,depth_camera:None,pixel,source,heldout,
            normal:[0.,0.,-1.],area:0.01,sigma:0.01,weight:1.};
        let samples=vec![
            ray([0.15,0.15,0.5],0,0,false),ray([0.32,0.15,0.5],1,0,false),ray([0.15,0.32,0.5],3,0,false),
            ray([0.52,0.15,0.5],0,1,false),ray([0.72,0.15,0.5],1,1,false),ray([0.52,0.32,0.5],3,1,false),
            ray([0.20,0.22,0.5],0,2,true),ray([0.57,0.22,0.5],1,2,true),
        ];
        let captures=(0..3).map(|i|{
            let heldout=i==2;let group=format!("source-{i}");
            let sha=["a","b","c"][i].repeat(64);
            let projection=json!([[1.,0.,0.,if i==1{-0.1}else{0.}],[0.,1.,0.,0.],[0.,0.,1.,0.]]);
            let pin=json!({"namespace":"original-fixture","object":group,"revision":"precise","sha256":sha});
            let report=json!({"source":i,"partition":if heldout{"heldout"}else{"fit"},"width":3,"height":3,
                "state":"source-asserted-measured","frame":"world","sourceGroup":group,"resourcePin":pin,"sha256":sha,"camera":projection});
            let raw=json!({"value":{"projection":projection},"sha256":sha,"resourcePin":pin});
            (report,raw)
        }).collect::<Vec<_>>();
        let evidence=Evidence{samples,rays:vec![],reports:captures.iter().map(|(r,_)|r.clone()).collect()};
        let sources=Value::Array(captures.into_iter().map(|(_,v)|v).collect());
        let policy=Policy::read(&super::super::super::tests::policy()).unwrap();
        let owner=json!({"id":"body","material":null});
        let mut signed=json!({"retainObservedCharacterPatch":true,"keepIndependentlyObservedSubset":true,
            "topologySource":0,"characterObservedChartSources":[0,1],"allowTriangularObservedCells":true,
            "maximumPatchEdgeMetres":0.4,"maximumHeldoutRayErrorSigma":2.0});
        let domain=Domain{origin:[0.;3],size:1.};
        let actual=character_surface_bank(&evidence,&sources,domain,&owner,&signed,"observed-body",&policy,&mut b,&c).unwrap();
        let report=&actual["report"];
        assert_eq!(report["verifiedObservedCharacterTopology"]["connectedComponents"],2);
        assert_eq!(report["combinedExactCrossOriginalSeams"],0);
        assert_eq!(report["unobservedBridgeConstructed"],false);
        assert_eq!(report["heldoutReopenedAgainstCompleteNativeUnion"]["strictInteriorHeldoutHitsPerDecodedFace"],json!([1,1]));
        let coverage=&actual["component"]["reconstructionEvidence"]["fittingOriginalSubsetCoverage"];
        assert_eq!(coverage["retainedOriginalFaceSources"][0][0]["fittingSource"],0);
        assert_eq!(coverage["retainedOriginalFaceSources"][1][0]["fittingSource"],1);
        signed["connectedComponents"]=json!(1);
        assert!(character_surface_bank(&evidence,&sources,domain,&owner,&signed,"observed-body",&policy,&mut b,&c).is_err());
    }
}
