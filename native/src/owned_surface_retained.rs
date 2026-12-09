//! Observe an already acquired editable surface without changing its authored
//! positions, UVs, shading, skin, components, or face order.
use super::*;

fn identities(part:&Value,field:&str,extent:usize)->Result<Value>{
    if part[field].is_null(){return Ok(json!((0..extent).collect::<Vec<_>>()));}
    let rows=array(&part[field])?;
    if rows.len()!=extent{return Err("E_BINDING: original surface seam identity extent".into());}
    for row in rows{count(row)?;}
    Ok(part[field].clone())
}

fn row_weights(part:&Value)->Result<(Vec<Vec<usize>>,Vec<Vec<f64>>)>{
    let indices=array(&part["joint_indices"])?.iter().map(|row|{
        array(row)?.iter().map(count).collect::<Result<Vec<_>>>()
    }).collect::<Result<Vec<_>>>()?;
    let weights=array(&part["weights"])?.iter().map(|row|{
        array(row)?.iter().map(number).collect::<Result<Vec<_>>>()
    }).collect::<Result<Vec<_>>>()?;
    if indices.len()!=weights.len(){return Err("E_BINDING: exact retained joint and weight incidence".into());}
    let mut joints=Vec::with_capacity(indices.len());let mut positive=Vec::with_capacity(indices.len());
    for (i,w) in indices.into_iter().zip(weights){
        if i.len()!=w.len()||w.iter().any(|n|*n<0.){return Err("E_BINDING: normalized retained native skin pairs".into());}
        let (is,ws)=i.into_iter().zip(w).filter(|(_,n)|*n>0.).unzip::<_,_,Vec<_>,Vec<_>>();
        if is.is_empty(){return Err("E_BINDING: original skinned vertex has no positive authority".into());}
        joints.push(is);positive.push(ws);
    }
    Ok((joints,positive))
}

pub(crate) fn prepare_retained(asset:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let out=b.with_live_scope(|b|{
        let p=Policy::read(policy)?;
        let components=array(&asset["components"])?;let joints=array(&asset["joints"])?;
        if asset["lengthUnit"]!="m"||components.is_empty()||components.len()>p.components{
            return Err("E_BINDING: exact retained original metre scene".into());
        }
        let source_size=crate::native_program::value_bytes(asset,b.max_bytes.saturating_sub(b.live_bytes),0)?;
        let total_vertices=components.iter().try_fold(0usize,|acc,row|->Result<usize>{Ok(acc.checked_add(array(&row["vertices"])?.len()).ok_or("E_LIMIT: retained vertex totals")?)})?;
        let total_faces=components.iter().try_fold(0usize,|acc,row|->Result<usize>{Ok(acc.checked_add(array(&row["triangles"])?.len()).ok_or("E_LIMIT: retained face totals")?)})?;
        if total_vertices>p.vertices||total_vertices>p.output_vertices||total_faces>p.faces{
            return Err("E_LIMIT: complete retained source surface incidence".into());
        }
        b.reserve(source_size.checked_mul(4).and_then(|n|n.checked_add(bytes(total_vertices,512).ok()?))
            .and_then(|n|n.checked_add(bytes(total_faces,p.label_bytes.saturating_add(1024)).ok()?))
            .ok_or("E_LIMIT: simultaneous retained original surface verification")?)?;
        let mut output=asset.clone();
        let mut reports=Vec::new();let mut requirements=Vec::new();let mut ids=BTreeSet::new();
        for part in output["components"].as_array_mut().ok_or("E_BINDING: exact retained body components")?{
            b.charge(1,c)?;
            let id=part["id"].as_str().filter(|n|!n.is_empty()&&n.len()<=p.label_bytes).ok_or("E_BINDING: original component identity")?.to_owned();
            if !ids.insert(id.clone()){return Err("E_IDENTITY: duplicate retained component".into());}
            let extent=array(&part["vertices"])?.len();
            part["topologyVertices"]=identities(part,"topologyVertices",extent)?;
            part["uvVertices"]=identities(part,"uvVertices",extent)?;
            if part["weights"].is_null(){part["weights"]=json!([]);}
            if part["joint_indices"].is_null(){part["joint_indices"]=json!([]);}
            let normals=array(&part["normals"])?;
            if normals.len()!=extent||normals.iter().any(|row|vector::<3>(row).map_or(true,|v|length(v)==0.)){
                return Err("E_BINDING: actual retained normal field incidence".into());
            }
            let faces=array(&part["triangles"])?;
            if faces.is_empty(){return Err("E_GEOMETRY: retained surface contains no faces".into());}
            let original_labels=part["faceLabels"].as_array();
            let labels=if let Some(labels_)=original_labels{
                if labels_.len()!=faces.len(){return Err("E_BINDING: exact retained face labels".into());}
                labels_.clone()
            }else{vec![json!("retained-source-surface");faces.len()]};
            let mut flat=Vec::with_capacity(faces.len().checked_mul(3).ok_or("E_LIMIT: retained surface face incidence")?);
            let mut raster=Vec::with_capacity(faces.len());let mut uv_faces=Vec::with_capacity(faces.len());
            let mut topology_faces=Vec::with_capacity(faces.len());let mut target=0f64;
            let xyz=array(&part["vertices"])?;let uv=array(&part["uv"])?;
            let topology_ids=array(&part["topologyVertices"])?;let uv_ids=array(&part["uvVertices"])?;
            if uv.len()!=extent{return Err("E_UV: actual retained source coordinate incidence".into());}
            let mut identical_uv=BTreeMap::new();
            for(i,value)in uv.iter().enumerate(){
                b.charge(2,c)?;
                let coordinate=vector::<2>(value)?;let id=count(&uv_ids[i])?;
                if identical_uv.insert(id,coordinate).is_some_and(|prior|prior!=coordinate){
                    return Err("E_UV: same original UV identity has differing coordinates".into());
                }
            }
            for face in faces{
                b.charge(72,c)?;
                let ids=array(face)?.iter().map(count).collect::<Result<Vec<_>>>()?;
                let ids:[usize;3]=ids.try_into().map_err(|_|"E_TYPE: actual retained triangle incidence")?;
                if ids.iter().any(|i|*i>=extent){return Err("E_BINDING: retained triangle addresses outside its surface".into());}
                let f=[vector::<3>(&xyz[ids[0]])?,vector::<3>(&xyz[ids[1]])?,vector::<3>(&xyz[ids[2]])?];
                for (i,j) in [(0,1),(1,2),(2,0)]{target=target.max(length(sub(f[i],f[j])));}
                flat.extend(ids.into_iter().map(|id|json!(id)));
                let uv=[vector::<2>(&uv[ids[0]])?,vector::<2>(&uv[ids[1]])?,vector::<2>(&uv[ids[2]])?];
                let orientation=crate::native_geometry::orientation_2d(uv,b,c)?;
                if orientation==std::cmp::Ordering::Equal||p.positive_uv&&orientation!=std::cmp::Ordering::Greater{
                    return Err("E_UV: original explicit surface chart has forbidden orientation".into());
                }
                topology_faces.push(ids.map(|i|topology_ids[i].clone()));
                uv_faces.push([count(&uv_ids[ids[0]])?,count(&uv_ids[ids[1]])?,count(&uv_ids[ids[2]])?]);
                raster.push(uv.map(|row|[row[0],row[1],0.]));
            }
            let tested=if p.unique_uv{
                let tree=crate::native_geometry::Bvh::build(raster.len(),8,|i|Ok(raster[i]),b,c)?;
                let proof=tree.surface_intersections(&uv_faces,p.pairs,1,b,c);
                b.release(tree.resident_bytes());let (tested,overlap)=proof?;
                if !overlap.is_empty(){return Err("E_UV: actual retained source atlas overlap".into());}
                tested
            }else{0};
            let (skin_indices,skin_weights)=row_weights(part)?;
            if skin_indices.len()!=skin_weights.len()||!skin_weights.is_empty()&&skin_weights.len()!=extent{
                return Err("E_BINDING: actual retained skin whole vertex incidence".into());
            }
            // Decode-style welding is only a recall/verification projection.
            // It is never allowed to replace a single authored output vertex.
            let logical=export::collapsed(part,part,&flat,skin_indices,skin_weights,b,c)?;
            let mut wanted=json!({"component":&id,"protectedVertices":[],"featureEdges":[],"faceLabels":labels,
                "uvMode":"preserve","targetEdgeLength":finite(target)?});
            let mesh=admit_internal(&logical,&wanted,joints.len(),&p,true,b,c)?;
            let topo=topology(&mesh,&p,b,c)?;
            wanted["connectedComponents"]=json!(topo.components);
            wanted["boundaryLoops"]=json!(topo.boundaries.len());wanted["genusSum"]=json!(topo.genus);
            let ancestry=(0..faces.len()).map(|i|[i]).collect::<Vec<_>>();
            let origins=(0..extent).map(|i|[(i,1.0)]).collect::<Vec<_>>();
            part["faceLabels"]=wanted["faceLabels"].clone();part["uvMode"]=json!("preserved");
            part["topologyFaces"]=json!(topology_faces);
            part["sourceVertexWeights"]=json!(origins);part["sourceFaces"]=json!(ancestry);
            part["uvCharts"]=json!([{"index":0,"firstFace":0,"faceCount":ancestry.len(),"sourceFaces":(0..ancestry.len()).collect::<Vec<_>>(),
                "sourceVertices":(0..extent).collect::<Vec<_>>(),"sourceBoundary":[],"solverIterations":0,"sourceCoordinatesPreserved":true}]);
            reports.push(json!({"component":id,"retainedNativeTopology":topology_value(&topo),
                "renderPositionsAndIndicesUnchanged":true,"preservedSkinAndAppearance":true,
                "originalUVCoordinatePairsObserved":tested,"independentEmpiricalAcceptance":"pending"}));
            requirements.push(wanted);
        }
        if output["extras"].is_null(){output["extras"]=json!({});}
        if !output["extras"].is_object(){return Err("E_TYPE: retainable native asset extras".into());}
        output["extras"]["asterionSurfaceCorrespondence"]=json!({"schema":"asterion.editable-surface-correspondence/1",
            "components":array(&output["components"])?.iter().map(|part|json!({"id":part["id"],"topologyVertices":part["topologyVertices"],
                "uvVertices":part["uvVertices"],"sourceVertexWeights":part["sourceVertexWeights"],"sourceFaces":part["sourceFaces"],
                "charts":part["uvCharts"]})).collect::<Vec<_>>()});
        let requirements=json!({"components":requirements});
        output["surfaceConstruction"]=requirements.clone();
        Ok(json!({"state":"prepared","asset":output,"requirements":requirements,"observations":reports,
            "canonicalWrite":false,"independentAcceptance":"pending","ownedGeometryRefitted":false}))
    })?;
    let output=crate::native_program::value_bytes(&out,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    b.reserve(output)?;b.charge(output.div_ceil(16)+1,c)?;Ok(out)
}

#[cfg(test)]
mod future_retained_check{
    use super::*;
    #[test]
    fn retained_mesh_observes_actual_topology_without_refitting_positions_or_color(){
        let original=json!({"lengthUnit":"m","joints":[],"materials":[{"id":"display"}],"components":[{
            "id":"surface","material":0,"vertices":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],"triangles":[[0,1,2]],
            "uv":[[0.,0.],[1.,0.],[0.,1.]],"normals":[[0.,0.,1.],[0.,0.,1.],[0.,0.,1.]],
            "colors":[[1.,0.,0.,1.],[0.,1.,0.,1.],[0.,0.,1.,1.]],"joint_indices":[],"weights":[]}]});
        let policy=json!({"maximumVertices":16,"maximumFaces":16,"maximumComponents":4,"maximumOperations":16,
            "maximumSweeps":8,"maximumCharts":8,"maximumChartFaces":16,"maximumPairChecks":128,
            "maximumConstraintEdges":32,"maximumVertexSources":4,"maximumFaceSources":4,"maximumSkinInfluences":4,
            "maximumSolverIterations":20,"maximumOutputVertices":32,"maximumLabelBytes":64,"minimumDoubleArea":1.e-10,
            "splitRatio":1.5,"collapseRatio":0.4,"maximumSurfaceDeviation":0.01,"minimumFaceNormalCosine":0.5,
            "creaseCosine":0.5,"maximumSkinWeightChange":0.2,"minimumFlipImprovement":0.0,"uvTolerance":1.e-10,
            "uvSolverTolerance":1.e-9,"maximumConformalStretch":10.0,"maximumAreaRatio":10.0,
            "maximumSeamLength":100.0,"maximumSeamEdges":32,"atlasPadding":0.04,"requireTargetBand":false,
            "requireUniqueUV":true,"requirePositiveUV":true});
        let c=AtomicBool::new(false);let mut b=Budget::new(1<<24,1<<28);
        let result=prepare_retained(&original,&policy,&mut b,&c).unwrap();
        for field in ["vertices","triangles","uv","normals","colors","weights","joint_indices"]{
            assert_eq!(result["asset"]["components"][0][field],original["components"][0][field]);
        }
        assert_eq!(result["requirements"]["components"][0]["boundaryLoops"],1);
    }
}
