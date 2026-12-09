"""Release-plan enrollment for ordinary E04 paired durable mechanics scenes."""
from contextlib import contextmanager
from copy import deepcopy
from dataclasses import replace
from fractions import Fraction
from hashlib import sha256

from .conformance import NativeIndependentInstrument, rational
from .contracts import OwnedFault
from .independent_metrics import compile_instrument
from .native_evaluation import observed_fingerprint
from .wp04_continuous_observation import fail
from .wp04_g06_swept_observation import observe_swept_triangles
from .wp04_g06_wet_observation import observe_wet_pixels, observe_wet_trajectory


SCHEMA="asterion.wp04.g06-ordinary-spatial-mechanics/1"
OUTPUT="wp04-g06-ordinary-spatial-mechanics"
ROOT="/conventional/"+OUTPUT
PINS=("namespace","revision","signedManifestChunk","closureDigest")


def _measure_keys(binding):
    return ("playback",) if binding["kind"]=="wet" else ("between_sample_contact","playback")


def _metric(binding,key):
    return "G06/E04/ordinary-"+binding["kind"]+"/"+key


def _finite_integer(v):
    return type(v) is int and 0<v<=2**31


def _sha(value):
    return isinstance(value,str) and len(value)==64 and all(c in "0123456789abcdef" for c in value)


def _adverse(spec,velocity):
    """One valid authored inertial intervention with an observable free predictor."""
    motion=spec["request"]["nativeDynamics"]
    values=motion["initialCoordinates"]
    if (motion.get("liquidChannel") is not None or motion["constraints"] or motion["fixed"]
            or any(any(s["forces"]) or s["damping"]!=0 or s.get("forceRoots") is not None or s.get("boundaryContactImpact") is not None
                   for s in motion["steps"])
            or any(motion.get(v) is not None for v in ("potentialRoot","initialContactImpact","viscousMetric"))
            or motion["trajectory"]["interpolation"]!="cubic-hermite" or not isinstance(velocity,list)
            or len(velocity)!=len(values) or velocity==motion["initialVelocity"]
            or any(type(v) not in (int,float) for v in velocity)):
        fail("G06 adverse source must change only an ordinary inertial initial velocity, not file authority or schema")
    other=deepcopy(spec)
    other["request"]["nativeDynamics"]["initialVelocity"]=velocity
    clocks=[Fraction(0),*(rational(step["time"]) for step in motion["steps"])]
    states=[]
    for clock in clocks:
        exact=[Fraction(q)+clock*Fraction(v) for q,v in zip(values,velocity,strict=True)]
        wire=list(map(float,exact))
        if [Fraction(v) for v in wire]!=exact:
            fail("G06 held-out adverse initial velocities need a reproducible exact free trajectory")
        states.append({"coordinates":wire,"velocity":velocity})
    return other,clocks,states


def _recipe(binding):
    if not isinstance(binding,dict) or set(binding)!={"kind","source","spec","controllers","reader","mechanics","adverseVelocity","wetPixels"}:
        fail("G06 needs a separately frozen actual signed ordinary task and independent mechanical observation")
    kind,source,spec,codec=(binding[k] for k in ("kind","source","spec","reader"))
    if (kind not in {"wet","sweep"} or not isinstance(source,dict) or set(source)!=set(PINS)|{"mechanism","operation"}
            or not isinstance(source["namespace"],str) or not source["namespace"] or not all(_sha(source[k]) for k in PINS[1:])
            or not isinstance(source["operation"],str) or not source["operation"].startswith("produce/spatial-render-task/")
            or not isinstance(source["mechanism"],str) or not source["mechanism"].startswith(source["namespace"]+":")
            or not isinstance(spec,dict) or spec.get("continuation_protocol")!="asterion.continuation/1"
            or not isinstance(spec.get("id"),str) or not spec["id"] or not isinstance(spec.get("entry"),dict)
            or any(spec["entry"].get(k)!=source[k] for k in ("namespace","revision","mechanism","operation"))):
        fail("actual ordinary staged E04 must be pinned to one exact immutable owner mechanism and revision")
    actual=spec.get("request")
    motion=actual.get("nativeDynamics") if isinstance(actual,dict) else None
    if (not isinstance(motion,dict) or not isinstance(actual.get("nativeScene"),dict) or actual.get("revision")!=source["revision"]
            or motion.get("periodic") is not False or actual.get("outputFormat")!="apng" or len(motion.get("steps",()))<2
            or not _finite_integer(actual.get("frameCount")) or actual["frameCount"]<3
            or actual.get("motionSources") not in (None,[]) or actual.get("nativeSpatialCorrection") is not None
            or actual.get("nativeCharacterScene") is not None or actual.get("nativeEditableCharacterScene") is not None):
        fail("G06 staged cohort needs the complete authored original nonperiodic native mechanics and APNG")
    if (not isinstance(codec,dict) or set(codec)!={"maximumBytes","maximumFrameBytes","maximumFramePixels","maximumPixels"}
            or not all(_finite_integer(v) for v in codec.values())):
        fail("G06 conventional qualified output requires independently bounded frames, pixels and bytes")
    frames=actual["frameCount"]
    if kind=="wet":
        probes=binding["wetPixels"]
        if (binding["adverseVelocity"] is not None or not isinstance(motion.get("liquidChannel"),dict)
                or not isinstance(probes,list) or not 2<=len(probes)<=256):
            fail("G06 wet cohort needs independently scoped original optical pixels and the ordinary physical liquid path")
        for row in probes:
            if (not isinstance(row,dict) or set(row)!={"index","probe","triangle","wet","rgba","pixel"}
                    or type(row["index"]) is not int or not 0<=row["index"]<frames or not isinstance(row["pixel"],list)
                    or len(row["pixel"])!=2 or any(type(v) is not int or v<0 for v in row["pixel"])):
                fail("G06 wet playback byte observation must select a frozen actual observed pixel")
        adverse=None
    else:
        if binding["wetPixels"]!=[]:
            fail("G06 dry mechanics cannot supply a different scope's wet optical result")
        adverse,_,_=_adverse(spec,binding["adverseVelocity"])
    readers={"apng":{"mediaTypes":["image/apng"],"maximumBytes":codec["maximumBytes"],"maximumPixels":codec["maximumPixels"],
                     "maximumFrames":frames}}
    captures=[{"id":"apng","pointer":"/result/artifacts/0","kind":"g06-task-codec","mediaTypes":["image/apng"],"maximumBytes":codec["maximumBytes"]}]
    for i in range(frames):
        name="journal-frame-"+str(i)
        readers[name]={"mediaTypes":["image/png"],"maximumBytes":codec["maximumFrameBytes"],"maximumPixels":codec["maximumFramePixels"],"maximumFrames":1}
        captures.append({"id":name,"pointer":"/result/artifacts/"+str(i+1),"kind":"g06-task-codec","mediaTypes":["image/png"],"maximumBytes":codec["maximumFrameBytes"]})
    task={"id":"ordinary-mechanics","kind":"g06Task","file":"producer","recipe":{"spec":spec,"controllers":binding["controllers"],
          "adverseSpec":adverse,"exportLimit":frames},"artifacts":captures}
    return {"wp04Qualification":SCHEMA,"wp04G06Mechanics":deepcopy(binding),
            "experiments":{"candidate":{"schema":"asterion.native-experiment/1","immutableReceivers":["producer"],"steps":[task]}},
            "outputObservations":{"candidate":readers}}


def wp04_g06_projection(binding,budget):
    choices={}
    for row in binding["wetPixels"]:
        choices.setdefault(row["index"],set()).add(tuple(row["pixel"]))
    def select(identity,_):
        @contextmanager
        def manager():
            def consume(i,frame):
                width,height=frame["width"],frame["height"]
                raw=frame["rgba"]
                budget.charge(work=len(raw))
                cells={}
                for x,y in choices.get(i,()) if identity=="apng" else ():
                    if not 0<=x<width or not 0<=y<height:
                        fail("G06 independent selected calibration lies outside the actual decoded image")
                    offset=(y*width+x)*4
                    cells[f"{x}:{y}"]=list(raw[offset:offset+4])
                return {"width":width,"height":height,"rgbaSha256":sha256(raw).hexdigest(),"selectedPixels":cells}
            yield consume
        return manager()
    return select


def _swept(construction,policy,budget):
    solved=construction["mechanicalResult"]
    timeline=construction["scene"]["timeline"]
    source=timeline["coordinatePath"]
    frame_clock=[Fraction(0),*(rational(frame["integration"]["sourceClock"]["end"]) for frame in solved["frames"])]
    if (frame_clock!=[rational(t) for t in timeline["times"]] or
            any(a["coordinates"]!=b["coordinates"] for a,b in zip(
                [solved["initial"],*(v["state"] for v in solved["frames"])],source["states"],strict=True))):
        fail("G06 actual original collision interpolation diverged from the renderer's complete retained trajectory")
    return observe_swept_triangles(solved["collisionGeometry"],source["bindings"],frame_clock,source["states"],
                                   source["interpolation"],policy,budget)


def _observe_playback(result,records,construction,maximum,budget):
    journal=construction["frameJournal"]
    decoded=records["apng"]["decoded"]
    if (len(journal)!=maximum or len(decoded["frames"])!=maximum or len(decoded["envelope"]["frames"])!=maximum
            or result["artifacts"][0]["sha256"]!=records["apng"]["sha256"]):
        fail("G06 separately decoded complete conventional animation does not match its authenticated rendered population")
    elapsed=Fraction(0)
    frames=[]
    for i,(row,apng) in enumerate(zip(journal,decoded["frames"],strict=True)):
        record=records["journal-frame-"+str(i)]
        native_png=result["artifacts"][i+1]
        actual=record["decoded"]["frames"]
        if (row["index"]!=i or row["name"]!=native_png["taskArtifactName"] or row["sha256"]!=record["sha256"]
                or row["sha256"]!=native_png["sha256"] or len(actual)!=1 or rational(row["time"])!=elapsed
                or rational(row["duration"])!=rational(apng["duration"])
                or any(actual[0][k]!=apng[k] for k in ("width","height","rgbaSha256"))):
            fail("G06 actual conventional APNG bytes differ from the exact committed native raster frame or physical stage")
        elapsed+=rational(apng["duration"])
        frames.append({"selectedPixels":{tuple(map(int,coord.split(":"))):value for coord,value in apng["selectedPixels"].items()}})
        budget.charge(work=64)
    if elapsed!=rational(construction["mechanicalPlan"]["duration"]):
        fail("G06 actual complete conventional playback changes the operating time domain")
    return frames


def observe_g06_mechanics(native,records,binding,budget):
    source=binding["source"]
    before=native["receiversBefore"]
    if (set(before)!={"producer"} or before!=native["receiversAfter"] or before["producer"].get("materialized") is not True
            or before["producer"].get("authority")!="authorized-for-observation"
            or any(before["producer"].get(k)!=source[k] for k in PINS)):
        fail("G06 actual independent mechanics used another immutable source")
    native_result=native["steps"]["ordinary-mechanics"]["result"]
    native_task=native_result["terminalNativeTask"]
    if any(native_task.get(k)!=source[k] for k in ("namespace","revision","mechanism","operation")):
        fail("G06 real terminal renderer was not the exact ordinary signed task")
    replay=native_result["ordinaryTaskReplay"]
    result=native_result["result"]
    construction=next(row["payload"] for row in result["objects"] if row["id"]==result["construction"])
    if construction["spatialRevision"]["producer"]!=source["operation"]:
        fail("G06 actual retained renderer construction is not the authored ordinary spatial producer")
    count=binding["spec"]["request"]["frameCount"]
    captured_frames=_observe_playback(result,records,construction,count,budget)
    summary={"actualCheckpointDigest":replay["actualReopenedCheckpoint"],"actualReopenedStage":replay["actualReopenedStage"],
             "actualTerminalStage":replay["stage"],"actualConventionalFrameCount":len(captured_frames)}
    policy=binding["mechanics"]
    if binding["kind"]=="wet":
        physics=observe_wet_trajectory(construction,policy,budget)
        for row in binding["wetPixels"]:
            actual=construction["frameJournal"][row["index"]]["sampledSurfacePointObservation"]["points"]
            if len([p for p in actual if p["id"]==row["probe"] and p["pixel"]==row["pixel"]])!=1:
                fail("G06 actual wet probe moved away from the independently frozen pixel observation")
        calibrated=[{k:v for k,v in row.items() if k!="pixel"} for row in binding["wetPixels"]]
        return {**summary,**{k:v for k,v in physics.items() if k!="wetPhases"},
                **observe_wet_pixels(construction,physics,captured_frames,calibrated,budget)}
    observed=_swept(construction,policy,budget)
    _,clocks,free=_adverse(binding["spec"],binding["adverseVelocity"])
    geometry=construction["mechanicalResult"]["collisionGeometry"]
    try:
        observe_swept_triangles(geometry,geometry["sourceBindings"],clocks,free,"cubic-hermite",{**policy,"contacts":[]},budget)
    except OwnedFault as error:
        if error.code!="independent_between_key_piercing":
            raise
        piercing=error.details["phase"]
    else:
        fail("G06 adverse case did not independently produce between-key finite penetration")
    adverse=native_result["adverse"]
    if adverse["terminal"]=="completed":
        row=adverse["result"]
        corrected=next(item["payload"] for item in row["objects"] if item["id"]==row["construction"])
        _swept(corrected,policy,budget)
    elif adverse["terminal"]!="rejected" or adverse["continuousEvidence"]["state"] not in ("unresolved","violating"):
        fail("G06 adverse source must fail actual continuous geometry or solve to a newly independently safe path")
    return {**summary,**observed,"actualAdverseBetweenKeyPhase":piercing,"actualAdverseDisposition":adverse["terminal"]}


def compile_g06_mechanics_qualification(*,binding,owner_policy,max_input_bytes):
    request=_recipe(binding)
    tests={"playback":[{"actual":"/actualConventionalFrameCount","relation":"equal","truth":"/frames"},
                        {"actual":"/actualReopenedStage","relation":"greater-or-equal","literal":1}]}
    if binding["kind"]=="wet":
        tests["playback"].extend([{"actual":"/actualWetDryFaceTransitions","relation":"greater-or-equal","literal":1},
                                  {"actual":"/actualWetFrontChanges","relation":"greater-or-equal","literal":1}])
    else:
        tests["between_sample_contact"]=[{"actual":"/actualCheckedFacetIntervals","relation":"greater-or-equal","literal":1},
                                         {"actual":"/actualAdverseDisposition","relation":"member","literal":["rejected","completed"]}]
    instruments=[]
    for key in _measure_keys(binding):
        name=_metric(binding,key)
        descriptor={"operation":"evaluation.measure/"+name,"export_policy":deepcopy(owner_policy),"max_input_bytes":max_input_bytes,
                    "specification":{"schema":"asterion.independent-measurement/1","metric":name,"measure":"assertions","kind":"exact",
                       "actual":ROOT,"truth":"/wp04G06MechanicsAdmission","maximumElements":4096,"maximumChecks":len(tests[key]),
                       "maximumLoss":0,"checks":tests[key],"observationScope":"Exact native paused ordinary spatial task and complete APK-independent conventional artifact observation."}}
        compile_instrument(descriptor)
        instruments.append(descriptor)
    return {"schema":SCHEMA,"request":request,"independent_measurements":instruments,
            "truth":{"wp04G06MechanicsTruth":deepcopy(binding),"wp04G06MechanicsAdmission":{"frames":binding["spec"]["request"]["frameCount"]}}}


def validate_g06_mechanics_request(request,frozen,truth):
    binding=request.get("wp04G06Mechanics")
    if binding is None:
        if request.get("wp04Qualification")==SCHEMA or "wp04G06MechanicsTruth" in truth:
            fail("unbound G06 mechanics trial has no frozen normal native execution")
        return None
    expected=_recipe(binding)
    if (frozen.get("profile")!="E04" or frozen.get("gate")!="G06" or frozen.get("fixtures")!=[]
            or binding!=truth.get("wp04G06MechanicsTruth") or any(expected[k]!=request.get(k) for k in expected)):
        fail("frozen G06 spawned trial changed its exact ordinary native producer or independent evaluation")
    return binding


def seal_g06_mechanics_task(compiled,*,identity,evidence,independent_group,stratum,annex_clauses,instruments,budget):
    from .wp04_instrument_enrollment import seal_verified_wp04_request
    binding=compiled["request"]["wp04G06Mechanics"]
    keys=_measure_keys(binding)
    if (compiled["schema"]!=SCHEMA or not evidence or not all(isinstance(v,str) and v for v in (identity,independent_group,stratum))
            or set(instruments)!={_metric(binding,key) for key in keys}):
        fail("G06 independent authored exact signed instruments and scope are required")
    measured={}
    for key in keys:
        name=_metric(binding,key)
        entry=instruments[name]
        if not isinstance(entry,NativeIndependentInstrument) or entry.metric!=name:
            fail("G06 independent operative instrument differs from its frozen scope")
        measured[key]={"identity":name,"owner":entry.owner,"revision":entry.revision,"kind":"exact"}
    task={"identity":identity,"evidence":evidence,"independent_group":independent_group,"stratum":stratum,"profile":"E04",
          "request":seal_verified_wp04_request(compiled,instruments,budget),"truth":compiled["truth"]}
    row={key:task[key] for key in ("identity","evidence","independent_group","stratum","profile")}
    row.update(gate="G06",fixtures=[],observables=list(keys),instruments=measured,annexClauses=list(annex_clauses),
               requestDigest=observed_fingerprint(task["request"],budget),truthDigest=observed_fingerprint(task["truth"],budget))
    return row,task


def g06_mechanics_measurement_input(task,frozen,observed):
    binding=task["request"]["wp04G06Mechanics"]
    keys=_measure_keys(binding)
    if (task["request"].get("wp04Qualification")!=SCHEMA or frozen.get("profile")!="E04" or frozen.get("gate")!="G06"
            or frozen.get("fixtures")!=[] or set(frozen.get("observables",()))!=set(keys)
            or any(frozen["instruments"].get(key,{}).get("identity")!=_metric(binding,key) for key in keys)
            or any(entry["kind"]!="exact" for entry in frozen["instruments"].values())):
        fail("G06 subset of native observables cannot masquerade as whole architectural acceptance")
    value=observed.conventional.get(OUTPUT)
    if not isinstance(value,dict):
        fail("no actual resumed native mechanics and independent complete conventional output")
    return {**task,"truth":{"wp04G06MechanicsAdmission":task["truth"]["wp04G06MechanicsAdmission"]},
            "request":{"qualification":SCHEMA,"fullRequestDigest":frozen["requestDigest"],"fullTruthDigest":frozen["truthDigest"]}},replace(
                observed,native_state={"files":observed.native_state["files"],"receiversBefore":observed.native_state["receiversBefore"],
                "receiversAfter":observed.native_state["receiversAfter"]},receipts=[],conventional={OUTPUT:value})
