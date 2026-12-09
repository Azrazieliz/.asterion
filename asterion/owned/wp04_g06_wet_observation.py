"""Independent replay of E04 whole-cell wet geometry and signed rendered probes."""
from fractions import Fraction

from .conformance import rational, reserved
from .wp04_continuous_observation import _number, fail


SCHEMA="asterion.native-wet-cell-footprints/1"


def _inside(value,limits):
    return isinstance(limits,list) and len(limits)==2 and _number(limits[0])<=value<=_number(limits[1])


def _rectangle_cell(config,binding,point,cell,vertex,initial,planes):
    if (binding.get("kind")!="component" or binding.get("id")!=config["component"] or binding.get("vertex")!=vertex
            or binding.get("axis")!=config["verticalAxis"] or binding.get("frame")!="world" or binding.get("unit")!="m"):
        fail("G06 actual swept water cell does not use its original world-metric owner coordinate")
    if (not isinstance(point,list) or len(point)!=3
            or any(not isinstance(term,dict) or term.get("op")!="coordinate" for term in point)):
        fail("G06 whole-cell source vertices must bind their actual three retained world coordinates")
    indices=[axis["index"] for axis in point]
    if any(type(i) is not int or not 0<=i<len(initial) for i in indices) or len(set(indices))!=3:
        fail("G06 actual water vertex coordinate incidence is unbound")
    return indices[config["verticalAxis"]],tuple(_number(initial[indices[axis]]) for axis in planes)


def observe_wet_trajectory(construction,policy,budget):
    """Recompute every displayed wet-cell footprint from the independent clock and raw physical state."""
    required={"maximumCells","maximumFaces","maximumKeys","maximumVolumeDriftCubicMetres","maximumDyeDriftCubicMetres",
              "maximumCoordinateErrorMetres"}
    if (not isinstance(policy,dict) or set(policy)!=required or any(type(policy[k]) is not int or not 0<policy[k]<=2**31
            for k in ("maximumCells","maximumFaces","maximumKeys"))
            or any(not 0<_number(policy[k])<=1 for k in required if k not in ("maximumCells","maximumFaces","maximumKeys"))):
        fail("G06 independent wet reconstruction needs preregistered physical tolerances and bounded workspace")
    plan=construction["mechanicalPlan"]
    config=plan["liquidChannel"]
    solved=construction["mechanicalResult"]
    fluid=solved["solution"]["conservation"]
    topology=fluid["wetTopology"]
    if (config.get("boundary")!="reflecting" or config.get("allowDryCells") is not True
            or config.get("wetTopology",{}).get("schema")!=SCHEMA or plan.get("periodic") is not False
            or topology.get("schema")!=SCHEMA):
        fail("G06 wet observation here is scoped to whole-cell reflecting open trajectories, not periodic or inferred shorelines")
    clock=[rational(t) for t in fluid["exactSourceClock"]]
    native=construction["scene"]["timeline"]["coordinatePath"]
    keys=topology["keys"]
    poses=native["states"]
    if (not 3<=len(clock)<=policy["maximumKeys"] or clock[0]!=0 or clock!=sorted(set(clock))
            or len(poses)!=len(clock) or len(keys)!=len(clock) or len(fluid["frames"])+1!=len(clock)
            or native["interpolation"]!="linear"
            or [rational(t) for t in construction["scene"]["timeline"]["times"]]!=clock):
        fail("G06 wet finite volume, original poses, and exact raster-material clock diverged")
    config_rows,config_cols=(config["grid"][k] for k in ("rows","columns"))
    if any(type(v) is not int or v<2 for v in (config_rows,config_cols)):
        fail("G06 actual wet grid has invalid row or column extent")
    cell_count=config_rows*config_cols
    if (cell_count>policy["maximumCells"] or 2*cell_count>policy["maximumFaces"]
            or (topology["rows"],topology["columns"])!=(config_rows,config_cols)
            or topology.get("component")!=config["component"]):
        fail("G06 actual retained wet table changes the original finite domain")
    geometry=solved["collisionGeometry"]
    bindings=native["bindings"]
    if geometry.get("sourceBindings")!=bindings or geometry.get("positionUnit")!="m":
        fail("G06 wet motion must keep exact original metric ownership")
    axis=config.get("verticalAxis")
    if type(axis) is not int or not 0<=axis<3:
        fail("G06 conserved depth lacks exact world vertical orientation")
    plane=tuple(k for k in range(3) if k!=axis)
    extent=_number(policy["maximumCoordinateErrorMetres"])
    dx=_number(config["cellLengthMetres"])
    dz=_number(config["channelWidthMetres"])/config_rows
    if dx<=0 or dz<=0 or min(dx,dz)<=16*extent:
        fail("G06 actual cell spacing must discriminate neighbouring wet footprints")
    material_count=0
    with reserved(budget,cell_count*32768+len(geometry["vertices"])*4096+(len(keys)+1)*4096):
        by_cell={i:{} for i in range(cell_count)}
        target_by_height={}
        for target in config["coordinateTargets"]:
            budget.charge(work=32)
            c=target["cell"]
            i=target["coordinate"]
            if type(c) is not int or c not in by_cell or type(i) is not int or not 0<=i<len(bindings) or i in target_by_height:
                fail("G06 finite original source admission repeats or misplaces a cell height coordinate")
            target_by_height[i]=c
        for idx,vertex in enumerate(geometry["vertices"]):
            budget.charge(work=32)
            source=vertex["source"]
            if source["component"]!=config["component"]:
                continue
            field=vertex["position"]
            terms=field[axis]
            if terms.get("op")!="coordinate" or terms.get("index") not in target_by_height:
                fail("a real original wet vertex has no finite-volume height owner")
            c=target_by_height[terms["index"]]
            height,xz=_rectangle_cell(config,bindings[terms["index"]],field,c,source["vertex"],poses[0]["coordinates"],plane)
            by_cell[c][idx]={"vertex":source["vertex"],"height":height,"xz":xz}
        if any(len(corners)!=4 or len({v["xz"] for v in corners.values()})!=4 for corners in by_cell.values()):
            fail("G06 exact original wet-cell footprint needs four distinct metric corners per cell")
        reference_low=tuple(min(v["xz"][k] for v in by_cell[0].values()) for k in range(2))
        local_by_index={}
        by_position={}
        area_by_cell={}
        for cell,corners in by_cell.items():
            low=(reference_low[0]+cell%config_cols*dx,reference_low[1]+cell//config_cols*dz)
            surveyed=((low[0],low[1]),(low[0]+dx,low[1]),(low[0]+dx,low[1]+dz),(low[0],low[1]+dz))
            for ix,value in corners.items():
                budget.charge(work=64)
                matched=[j for j,(x,z) in enumerate(surveyed) if abs(x-value["xz"][0])<=extent and abs(z-value["xz"][1])<=extent]
                if len(matched)!=1 or ix in local_by_index:
                    fail("G06 actual original surveyed water corner overlaps or escapes its closed physical cell")
                local_by_index[ix]=(cell,matched[0])
                by_position[cell,matched[0]]=value["xz"]
        faces={}
        cell_faces={}
        winding=set()
        for face in geometry["triangles"]:
            budget.charge(work=64)
            if face["source"]["component"]!=config["component"]:
                continue
            identity=face["source"]["triangle"]
            material=face["sourceMaterial"]
            indices=face["vertices"]
            if (type(identity) is not int or identity in faces or type(material) is not int or not 0<=material
                    or len(indices)!=3 or any(i not in local_by_index for i in indices)):
                fail("G06 water cell owns neither a unique finite original triangle nor per-face material")
            cell=local_by_index[indices[0]][0]
            if any(local_by_index[i][0]!=cell for i in indices):
                fail("G06 native displayed wet triangle spans unrelated original physical cells")
            ids=tuple(local_by_index[i][1] for i in indices)
            a,b,c=(by_position[cell,i] for i in ids)
            area=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
            if not area or len(set(ids))!=3:
                fail("G06 actual water primitive footprint is degenerate")
            winding.add(area>0)
            area_by_cell[cell]=area_by_cell.get(cell,Fraction(0))+abs(area)/2
            faces[identity]=(cell,material)
            cell_faces.setdefault(cell,[]).append(set(ids))
        if (set(faces)!=set(range(cell_count*2)) or len({v[1] for v in faces.values()})!=len(faces)
                or len(winding)!=1 or any(len(f)!=2 or set.union(*f)!={0,1,2,3} or set.intersection(*f) not in ({0,2},{1,3})
                    for f in cell_faces.values())
                or any(abs(area-dx*dz)>extent*(dx+dz) for area in area_by_cell.values())):
            fail("G06 actual oriented original wet triangle cover has overlaps, islands or physical holes")
        observed=[]
        base=None
        worst=[Fraction(0),Fraction(0)]
        changes=0
        for k,(when,key,native_pose) in enumerate(zip(clock,keys,poses,strict=True)):
            row=fluid["frames"][k-1] if k else None
            values=fluid["initialState"] if row is None else row["state"]
            beds=fluid.get("initialActualBedLevelsMetres",fluid["actualCellBedLevelsMetres"]) if row is None else row.get(
                "actualBedLevelsMetres",fluid["actualCellBedLevelsMetres"])
            if len(values)!=cell_count or len(beds)!=cell_count or rational(key["time"])!=when or row is not None and rational(row["time"])!=when:
                fail("G06 retained actual depth field or its stage clock is incomplete")
            wet=set()
            totals=[Fraction(0),Fraction(0)]
            rendered_volume=Fraction(0)
            world=native_pose["coordinates"]
            for cell,(state,bed) in enumerate(zip(values,beds,strict=True)):
                budget.charge(work=128)
                if not isinstance(state,list) or len(state)!=4:
                    fail("G06 original physical grid state omitted volume, discharge or conserved dye")
                depth,dye=_number(state[0]),_number(state[2])
                if depth<0 or dye<0 or dye>depth+_number(policy["maximumDyeDriftCubicMetres"])/(dx*dz):
                    fail("G06 actual conserved cell contains inadmissible liquid or dye")
                if depth>0:
                    wet.add(cell)
                totals[0]+=depth*dx*dz
                totals[1]+=dye*dx*dz
                heights={_number(world[v["height"]]) for v in by_cell[cell].values()}
                if len(heights)!=1 or any(abs(height-(_number(bed)+depth))>extent for height in heights):
                    fail("G06 actual renderer geometry does not follow its original solved liquid level")
                if depth>0:
                    elevation=next(iter(heights))
                    if elevation<=_number(bed):
                        fail("G06 actual rendered wet surface collapses at the bed")
                    rendered_volume+=(elevation-_number(bed))*area_by_cell[cell]
            active=sorted(face for face,(cell,_) in faces.items() if cell in wet)
            area=sum(area_by_cell[cell] for cell in wet)
            if (key.get("activeFaces")!=active or key.get("wetCells")!=sorted(wet)
                    or not _inside(area,key.get("wetHorizontalAreaSquareMetresEnclosure"))
                    or not _inside(rendered_volume,key.get("reconstructedVolumeCubicMetresEnclosure"))):
                fail("G06 independently reconstructed original wet triangles/volume disagree with retained phase evidence")
            if observed:
                changes+=observed[-1]["activeFaces"]!=active
            observed.append({"time":when,"activeFaces":active})
            if base is None:
                base=totals
            worst=[max(a,abs(b-c)) for a,b,c in zip(worst,base,totals,strict=True)]
        if (not changes or worst[0]>_number(policy["maximumVolumeDriftCubicMetres"])
                or worst[1]>_number(policy["maximumDyeDriftCubicMetres"])):
            fail("G06 actual physical pixels were not driven by a changing conserved wet front")
        material_count=len(faces)
        return {"actualWetPhaseCount":len(observed),"actualWetFrontChanges":changes,"actualWaterDriftCubicMetres":float(worst[0]),
                "actualDyeDriftCubicMetres":float(worst[1]),"actualWetMaterialIncidence":material_count,"wetPhases":observed}


def observe_wet_pixels(construction,wet,frames,pixel_policy,budget):
    """Read independently decoded actual export bytes at frozen source probes."""
    if (not isinstance(pixel_policy,list) or len(pixel_policy)<2 or not frames):
        fail("G06 actual wet pixel effect needs positive and negative source observations")
    actual=[]
    journal=construction["frameJournal"]
    phases=wet["wetPhases"]
    component=construction["mechanicalPlan"]["liquidChannel"]["component"]
    for unit in pixel_policy:
        if not isinstance(unit,dict) or set(unit)!={"index","probe","triangle","wet","rgba"}:
            fail("G06 ordinary wet render needs exact independent full pixel/calibration selector")
        i,identity,face,expected=unit["index"],unit["probe"],unit["triangle"],unit["wet"]
        if type(i) is not int or not 0<=i<len(frames) or type(face) is not int or face<0 or type(expected) is not bool:
            fail("G06 independently enrolled wet pixel selector escapes the actual permitted playback")
        rows=journal[i]["sampledSurfacePointObservation"]["points"]
        matches=[row for row in rows if row["id"]==identity and row["component"]==component and row["triangle"]==face]
        phase=rational(journal[i]["time"])
        key=max((key for key in phases if key["time"]<=phase),key=lambda key:key["time"])
        if len(matches)!=1 or ((face in key["activeFaces"])!=expected):
            fail("G06 actual wet/dry raster sample was detached from its original mechanical source")
        checked=matches[0]
        winner=checked.get("winningFace") or {}
        pixel=checked.get("pixel")
        measurements=frames[i].get("selectedPixels",{})
        if not isinstance(pixel,list) or len(pixel)!=2 or tuple(pixel) not in measurements:
            fail("G06 native wet optical target did not locate an independently reopened candidate pixel")
        if ((winner.get("component")==component and winner.get("triangle")==face)!=expected
                or expected and checked.get("state")!="observed-target-raster-fragment"):
            fail("G06 actual wet optical winner disagrees with the scoped geometry's independently calculated active faces")
        rgba=measurements[tuple(pixel)]
        intervals=unit["rgba"]
        budget.charge(work=64)
        if (not isinstance(intervals,list) or len(intervals)!=4 or list(rgba)!=checked.get("actualRgba")
                or any(not _inside(Fraction(value),limits) for value,limits in zip(rgba,intervals,strict=True))):
            fail("G06 actual independently reopened animation pixel differs from the calibrated wet/dry appearance")
        actual.append((face,expected))
    groups={face:{value for got,value in actual if got==face} for face,_ in actual}
    if not any(states=={True,False} for states in groups.values()):
        fail("G06 wet optical fixture must observe the same finite original face both dry and wetted")
    return {"actualWetOpticalPixels":len(actual),"actualWetDryFaceTransitions":sum(v=={True,False} for v in groups.values())}
