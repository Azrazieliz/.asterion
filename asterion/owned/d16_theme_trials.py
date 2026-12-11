"""Independent D16 real K03 two-version studies and retained original proof."""
from __future__ import annotations

from copy import deepcopy
from hashlib import sha256
import math
import re

from .contracts import OwnedFault
from .g11_clean_theme import TRUTH as VERSION_SCHEMA, _resolved, _version_selectors, validate_truth as validate_versions
from .native_evaluation import observed_fingerprint
from .native_experiments import exact_pointer

REQUEST="d16NativeThemeStudy"
TRUTH="D16IndependentThemeStudy"
OUTPUT="d16-independent-theme-study"
ROOT="/conventional/"+OUTPUT
GATES={"every_version":"G04/D16/every-version","hard_relations":"G04/D16/hard-relations",
       "intended_interaction":"G04/D16/intended-interaction"}
WORKED={"independent_versions":"every_version","role_gaze_contact":"hard_relations",
        "changed_roles":"hard_relations","native_studies":"intended_interaction"}
MIME="image/png"
ROLES={"theme":"K03","artwork":"E01"}
COORDINATES=("light","sample","normal","candela","eye","gaze","target","contactLeft","contactRight")


def fail(message):
    raise OwnedFault("invalid_d16_theme_study",message)


def _token(v):
    return isinstance(v,str) and 0<len(v)<=256


def _pin(v):
    return isinstance(v,str) and re.fullmatch(r"[a-f0-9]{64}",v) is not None


def _num(v):
    return type(v) in (float,int) and (type(v) is float or v.bit_length()<=53) and math.isfinite(v)


def _path(v):
    return _token(v) and v.startswith("/") and re.search(r"~(?![01])",v) is None


def _tokens(v,minimum,maximum):
    return (isinstance(v,list) and minimum<=len(v)<=maximum and all(_token(x) for x in v) and len(set(v))==len(v))


def _validate(route,brief,truth,evidence,*,dynamic_original=False):
    if (not isinstance(route,dict) or set(route)!={"roles","versions","maximumRules","maximumComponents","maximumSemanticBytes",
              "maximumPixels","maximumBytes"}
            or not isinstance(route["roles"],dict) or set(route["roles"])!=set(ROLES)
            or not _tokens(list(route["roles"].values()),2,2) or not _tokens(route["versions"],2,2)
            or any(type(route[key]) is not int or route[key]<=0 for key in
                   ("maximumRules","maximumComponents","maximumSemanticBytes","maximumPixels","maximumBytes"))
            or route["maximumRules"]>4096 or route["maximumComponents"]>4096 or route["maximumSemanticBytes"]>64<<20):
        fail("D16 needs distinct actual original/producer roles and bounded complete-version and PNG reads")
    if (not isinstance(truth,dict) or set(truth)!={"evidence","sources","semantics","roles","changedRoles","coordinates","gazeCosine","contactMetres"}
            or not _token(evidence) or truth["evidence"]!=evidence or not isinstance(truth["sources"],dict)
            or set(truth["sources"])!=set(ROLES)):
        fail("D16 independently freezes original authority, two authored versions and direct relationships")
    sources=truth["sources"]
    for role,source in sources.items():
        runtime_theme=role=="theme" and dynamic_original
        fields={"namespace"} if runtime_theme else {"namespace","revision","manifestChunk","closureDigest"} | (
            {"resolveMechanism","studyMechanism"} if role=="theme" else {"mechanism","operation"})
        if (not isinstance(source,dict) or set(source)!=fields or not all(_token(x) for x in source.values())
                or (not runtime_theme and any(not _pin(source[key]) for key in ("revision","manifestChunk","closureDigest")))
                or (role=="artwork" and not source["operation"].startswith("produce/"))):
            fail("D16 must enroll exact independently authorized signed original and actual study producer")
    if sources["theme"]["namespace"]==sources["artwork"]["namespace"]:
        fail("D16 may not merge Theme and Artwork owner authority")
    validate_versions({VERSION_SCHEMA:truth["semantics"]},{"evidence":evidence},route)
    versions=route["versions"]
    roles,coords=truth["roles"],truth["coordinates"]
    if (not isinstance(roles,dict) or set(roles)!=set(versions) or not isinstance(coords,dict) or set(coords)!=set(versions)
            or not _tokens(truth["changedRoles"],1,route["maximumComponents"])
            or not _num(truth["gazeCosine"]) or not 0<truth["gazeCosine"]<=1
            or not _num(truth["contactMetres"]) or not 0<truth["contactMetres"]<=.02):
        fail("D16 requires independently chosen changed roles, gaze/contact and physical coordinate observation scope")
    for version in versions:
        selection,paths=roles[version],coords[version]
        if (not isinstance(selection,dict) or not 1<=len(selection)<=route["maximumComponents"]
                or any(not _token(key) or not _tokens(rows,1,route["maximumComponents"]) for key,rows in selection.items())
                or not isinstance(paths,dict) or set(paths)!=set(COORDINATES) or any(not _path(path) for path in paths.values())
                or paths["contactLeft"]==paths["contactRight"] or paths["eye"]==paths["target"]):
            fail("D16 must select actual distinct native anchors and nonempty resolved role bindings")
    left,right=(roles[key] for key in versions)
    if {key for key in left.keys()|right.keys() if left.get(key)!=right.get(key)}!=set(truth["changedRoles"]):
        fail("D16 independently frozen roles do not demonstrate the declared actual version intervention")
    if (not isinstance(brief,dict) or set(brief)!={"title","sides","controlledPaths","changedPaths","seed","maximumBranches",
             "maximumSolutions","maximumFrontierStates","instruction","producerInputs"}
            or not _token(brief["title"]) or not isinstance(brief["instruction"],str) or not brief["instruction"].strip()
            or type(brief["seed"]) not in (int,str) or not isinstance(brief["producerInputs"],dict)
            or set(brief["producerInputs"]) & {"seed","instruction","nativeConstruction","nativeDrawing",
                   "nativeScene","nativeSceneSource","authorityChecks","styleSource","nativeInputs"}
            or any(type(brief[key]) is not int or brief[key]<=0 for key in
                   ("maximumBranches","maximumSolutions","maximumFrontierStates"))
            or not _tokens(brief["controlledPaths"],1,route["maximumComponents"])
            or not _tokens(brief["changedPaths"],0,route["maximumComponents"])
            or any(not _path(value) for key in ("controlledPaths","changedPaths") for value in brief[key])
            or set(brief["controlledPaths"])&set(brief["changedPaths"])
            or not isinstance(brief["sides"],list) or len(brief["sides"])!=len(versions)):
        fail("D16 must preallocate the one controlled native study and ordinary realization inputs")
    for side,version in zip(brief["sides"],versions,strict=True):
        if (not isinstance(side,dict) or set(side)!={"version","context","solutionIndex"}
                or side["version"]!=version or not isinstance(side["context"],dict)
                or type(side["solutionIndex"]) is not int or not 0<=side["solutionIndex"]<brief["maximumSolutions"]):
            fail("D16 each actual study side needs its own complete original version and designated solution")
    a,b=(side["context"] for side in brief["sides"])
    if (any(exact_pointer(a,key)!=exact_pointer(b,key) for key in brief["controlledPaths"])
            or any(exact_pointer(a,key)==exact_pointer(b,key) for key in brief["changedPaths"])):
        fail("D16 declared controlled or varied paths differ from the actual held-out brief")


def _make_request(route,brief,truth):
    roles,sources=route["roles"],truth["sources"]
    theme,art=sources["theme"],sources["artwork"]
    steps=[{"id":"resolve-"+str(i),"file":roles["theme"],"request":{"method":"nativeInvoke",
            "operation":"theme.resolve","revision":theme["revision"],"inputs":{"version":version}}}
           for i,version in enumerate(route["versions"])]
    scope={key:art[key] for key in ("namespace","revision","operation")}
    producer={**scope,"constructionRole":"nativeConstruction","inputs":deepcopy(brief["producerInputs"])}
    study={key:deepcopy(value) for key,value in brief.items() if key!="producerInputs"}
    study["producer"]=producer
    steps.append({"id":"study","file":roles["theme"],"request":{"method":"nativeInvoke","operation":"theme.study",
            "revision":theme["revision"],"seed":brief["seed"],"inputs":study},
        "artifacts":[{"id":"d16-version-"+str(i),"pointer":"/result/artifacts/"+str(i),"kind":"inline-codec",
                      "mediaTypes":[MIME],"maximumBytes":route["maximumBytes"]} for i in range(2)]})
    readers={"d16-version-"+str(i):{"mediaTypes":[MIME],"maximumBytes":route["maximumBytes"],
              "maximumPixels":route["maximumPixels"],"maximumFrames":1} for i in range(2)}
    return {REQUEST:{"route":deepcopy(route),"brief":deepcopy(brief)},"experiments":{"candidate":{
        "schema":"asterion.native-experiment/1","immutableReceivers":[roles[key] for key in ROLES],"steps":steps}},
        "outputObservations":{"candidate":readers}}


def compile_route(*,route,brief,truth,illuminance_tolerance,export_policy,max_input_bytes):
    from .checkpoint19_worked_fixtures import compile_worked_fixture
    from .independent_metrics import compile_instrument
    _validate(route,brief,truth,truth.get("evidence") if isinstance(truth,dict) else None)
    request=_make_request(route,brief,truth)
    equation="guide_scene_illuminance_lux"
    reference=compile_worked_fixture("D16",selectors={equation:ROOT+"/"+equation},
        tolerances={equation:illuminance_tolerance},export_policy=export_policy,max_input_bytes=max_input_bytes,
        maximum_elements=2,maximum_checks=2)
    descriptors=reference["independent_measurements"]
    for observable,checks in (
            ("every_version",("/actualTwoCompleteVersions","/actualUnchangedPersistedOriginal")),
            ("hard_relations",("/actualChangedRoles","/actualHeldOutGazeContact")),
            ("intended_interaction",("/actualControlledNativeStudy","/actualIndependentlyReopenedStudyPNGs"))):
        name=GATES[observable]
        descriptor={"operation":"evaluation.measure/"+name,"export_policy":deepcopy(export_policy),
            "max_input_bytes":max_input_bytes,"specification":{"schema":"asterion.independent-measurement/1","metric":name,
                "measure":"assertions","kind":"exact","actual":ROOT,"truth":"/"+TRUTH,"maximumElements":64,
                "maximumChecks":len(checks),"maximumLoss":0,
                "checks":[{"actual":value,"relation":"equal","literal":True} for value in checks],
                "observationScope":"D16 exact persisted signed Theme version scope, actual independently measured role and study readback"}}
        compile_instrument(descriptor)
        descriptors.append(descriptor)
    return {"request":request,"truth":{TRUTH:deepcopy(truth),**reference["protectedTruth"]},
            "independent_measurements":descriptors}


def seal_task(compiled,*,identity,independent_group,stratum,annex_clauses,instruments,budget):
    from .wp04_instrument_enrollment import seal_trial_request
    if not all(_token(value) for value in (identity,independent_group,stratum)):
        fail("D16 seal requires the independently allocated task, group and stratum")
    descriptors=compiled["independent_measurements"]
    metrics={item["specification"]["metric"] for item in descriptors}
    equations=sorted(metrics-set(GATES.values()))
    assignments={**GATES,**{name:name for name in equations}}
    if not isinstance(instruments,dict) or set(instruments)!=metrics or set(assignments.values())!=metrics:
        fail("D16 actual out-of-participant signed native evaluators must be independently reopened")
    bindings={key:{"identity":name,"owner":instruments[name].owner,"revision":instruments[name].revision,"kind":"exact"}
              for key,name in assignments.items()}
    request=seal_trial_request(compiled["request"],descriptors,instruments=instruments,bindings=bindings,budget=budget)
    truth=compiled["truth"]
    evidence=truth[TRUTH]["evidence"]
    frozen={"identity":identity,"evidence":evidence,"independent_group":independent_group,"stratum":stratum,
        "profile":"K03","gate":"G04","fixtures":["D16"],"observables":list(GATES),"instruments":bindings,
        "annexClauses":list(annex_clauses),"workedObservations":{"D16":dict(WORKED)},"workedEquations":equations,
        "requestDigest":observed_fingerprint(request,budget),"truthDigest":observed_fingerprint(truth,budget)}
    freeze_route(request,frozen,truth,budget)
    return frozen,{**{key:frozen[key] for key in ("identity","evidence","independent_group","stratum","profile")},
                   "request":request,"truth":truth}


def freeze_route(request,frozen,truth,budget):
    from .wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY
    case,held=request.get(REQUEST),truth.get(TRUTH)
    if "D16" not in frozen.get("fixtures",()):
        if case is not None or held is not None:
            fail("An unrelated trial cannot borrow a D16 independent Theme study")
        return None
    if case is None and frozen.get("gate")=="G11":
        from .d16_created_continuation import is_enrolled_request
        if is_enrolled_request(request):
            # The captured-target continuation is checked by the actual
            # G11 original route. Never accept it as a static read-only case.
            return None
    if case is None and held is None and not (set(frozen.get("workedObservations",{}).get("D16",())) & set(WORKED)
            or "D16/guide_scene_illuminance_lux" in frozen.get("workedEquations",())):
        return None
    if (frozen.get("gate")!="G04" or frozen.get("profile")!="K03" or not isinstance(case,dict)
            or set(case)!={"route","brief"} or not isinstance(request.get(TRIAL_ENROLLMENT_KEY),dict) or request.get("processTrials")):
        fail("D16 requires the actual K03/G04 authored study and independently signed frozen evaluator definitions")
    route,brief=case["route"],case["brief"]
    _validate(route,brief,held,frozen.get("evidence"))
    participants={owner["namespace"] for owner in held["sources"].values()}
    if any(row.get("owner") in participants for row in frozen["instruments"].values()):
        fail("D16 original or artwork owner cannot certify its own acceptance")
    expected=_make_request(route,brief,held)
    if any(request.get(key)!=expected[key] for key in ("experiments","outputObservations")):
        fail("D16 actual ordinary resolve/study invocation or PNG reader was substituted")
    budget.charge(work=64+len(brief["controlledPaths"])+len(brief["changedPaths"]))
    return {"route":route,"brief":brief,"held":held,"steps":expected["experiments"]["candidate"]["steps"]}


def validate_session(session,binding):
    roles,sources=binding["route"]["roles"],binding["held"]["sources"]
    if session.primary!=roles["theme"] or set(session.files)!=set(roles.values()):
        fail("D16 actual immutable original is the only acceptable primary")
    for key,role in roles.items():
        file,pin=session.files[role],sources[key]
        if ((file.namespace,file.revision,file.profile)!=(pin["namespace"],pin["revision"],ROLES[key])
                or file.allowed_effects or file.created_package_targets):
            fail("D16 actual Theme or artwork host source is changed or mutable")


def _read_step(state,step,theme,mechanism,budget):
    call=step["request"]
    row=state.get("steps",{}).get(step["id"],{})
    result,proof=row.get("result"),row.get("observation",{})
    if (not isinstance(result,dict) or result.get("namespace")!=theme["namespace"] or result.get("revision")!=theme["revision"]
            or result.get("mechanism")!=mechanism or proof.get("actualNativeDispatch") is not True
            or proof.get("nativeRequestMethod")!="nativeInvoke" or proof.get("nativeOperation")!=call["operation"]
            or proof.get("sourceNamespace")!=theme["namespace"] or proof.get("sourceRevision")!=theme["revision"]
            or proof.get("requestDigest")!=observed_fingerprint(call,budget)
            or proof.get("resultDigest")!=observed_fingerprint(result,budget)):
        fail("D16 independently retained resolve or study differs from its actual original dispatch")
    return result


def _vector(v):
    if not isinstance(v,list) or len(v)!=3 or not all(_num(x) for x in v):
        fail("D16 independent physical sample lacks actual finite native metric coordinates")
    return tuple(map(float,v))


def _sub(a,b):
    return tuple(x-y for x,y in zip(a,b,strict=True))


def _cos(a,b):
    da,db=math.hypot(*a),math.hypot(*b)
    if not (0<da<math.inf and 0<db<math.inf):
        fail("D16 physical role or light direction is degenerate")
    return max(-1.,min(1.,sum((x/da)*(y/db) for x,y in zip(a,b,strict=True))))


def _measure(native,paths,cosine,contact,budget):
    points={key:_vector(exact_pointer(native,paths[key])) for key in COORDINATES if key!="candela"}
    intensity=exact_pointer(native,paths["candela"])
    ray=_sub(points["light"],points["sample"])
    distance=math.hypot(*ray)
    if not _num(intensity) or intensity<0 or not 0<distance<math.inf:
        fail("D16 actual light lacks independently meaningful candela and geometry")
    lumi=(intensity/distance)*(max(0.,_cos(points["normal"],ray))/distance)
    gaze=_cos(points["gaze"],_sub(points["target"],points["eye"]))
    gap=math.hypot(*_sub(points["contactLeft"],points["contactRight"]))
    budget.charge(work=128)
    if not math.isfinite(lumi) or gaze<cosine or gap>contact:
        fail("D16 actual version geometry fails the independently enrolled gaze/contact constraints")
    return lumi,{"observedGazeCosine":gaze,"observedContactMetres":gap}


def _actual_roles(value,expected,bound,budget):
    if not isinstance(value,dict) or set(value)!=set(expected):
        fail("D16 actual version role roster differs from its independently frozen role scope")
    result={}
    for role,rows in value.items():
        if not isinstance(rows,list) or not 1<=len(rows)<=bound or any(
                not isinstance(row,dict) or not _token(row.get("production")) or not isinstance(row.get("candidate"),dict)
                or not _token(row["candidate"].get("id")) for row in rows):
            fail("D16 actual guarded role bindings are unbounded or lack a candidate identity")
        budget.charge(work=len(rows))
        result[role]=[row["candidate"]["id"] for row in rows]
    if result!=expected:
        fail("D16 actual resolved roles were substituted under the same Theme label")
    return result


def observe_trial(outcome,records,binding,budget):
    route,held,steps,state=binding["route"],binding["held"],binding["steps"],outcome.native_state
    sources,roles=held["sources"],route["roles"]
    theme,art=sources["theme"],sources["artwork"]
    before=state.get("receiversBefore")
    if (outcome.profile!="K03" or not isinstance(before,dict) or before!=state.get("receiversAfter")
            or set(before)!=set(roles.values())):
        fail("D16 actual original and study producer must independently reopen unchanged")
    for key,role in roles.items():
        source=sources[key]
        pin={k:source[k] for k in ("namespace","revision")}
        closure=before[role]
        if (state.get("files",{}).get(role)!={**pin,"profile":ROLES[key]} or not isinstance(closure,dict)
                or any(closure.get(k)!=v for k,v in pin.items()) or closure.get("materialized") is not True
                or closure.get("authority")!="authorized-for-observation"
                or closure.get("signedManifestChunk")!=source["manifestChunk"]
                or closure.get("closureDigest")!=source["closureDigest"]):
            fail("D16 independently reopened exact signed original closure or Artwork source differs from enrollment")
    observations=[]
    for version,step in zip(route["versions"],steps[:2],strict=True):
        raw=_read_step(state,step,theme,theme["resolveMechanism"],budget)
        observed=_resolved(raw.get("result"),route,version,budget)
        expected=held["semantics"]["versions"][version]
        if any(observed[key]!=value for key,value in expected.items()):
            fail("D16 original resolved version differs from its actual independently frozen semantics")
        observations.append(observed)
    _version_selectors(*(row["selectors"] for row in observations))
    if len(observations[0]["selectors"]["theme.versions"])!=len(route["versions"]):
        fail("D16 exact authored case must cover every version of this original, not a subset of a larger Theme")
    raw=_read_step(state,steps[2],theme,theme["studyMechanism"],budget)
    result=raw.get("result")
    if (not isinstance(result,dict) or result.get("scope")!="task-state" or result.get("receiverModified") is not False
            or not isinstance(result.get("objects"),list) or len(result["objects"])!=7
            or not isinstance(result.get("artifacts"),list) or len(result["artifacts"])!=2
            or not isinstance(result.get("realizations"),list) or len(result["realizations"])!=2
            or not isinstance(result.get("outputs"),list) or len(result["outputs"])!=1
            or any(not isinstance(row,dict) or not _token(row.get("id")) for row in (*result["objects"],*result["artifacts"]))):
        fail("D16 actual Theme study did not retain the complete native two-version study and both artwork artifacts")
    byid={row["id"]:row for row in result["objects"]}
    study=byid.get(result["outputs"][0],{})
    public=study.get("payload")
    if (len(byid)!=7 or study.get("type")!="theme:constructed-study" or study.get("authority")!=theme["namespace"]
            or not isinstance(public,dict) or public.get("sourceIndependentAuthorityRetained") is not True
            or public.get("empiricalAcceptance")!="pending" or public.get("status")!="constructed-unaccepted"
            or not isinstance(public.get("realizations"),list) or len(public["realizations"])!=2):
        fail("D16 actual native study is absent, source-altered, or misrepresented as accepted")
    producer=steps[2]["request"]["inputs"]["producer"]
    brief=binding["brief"]
    left_context,right_context=(side["context"] for side in brief["sides"])
    comparisons=public.get("comparisons")
    if (not isinstance(comparisons,list) or len(comparisons)!=1 or not isinstance(comparisons[0],dict)
            or comparisons[0].get("controlledConditions")!=[
                {"path":key,"value":exact_pointer(left_context,key)} for key in brief["controlledPaths"]]
            or comparisons[0].get("changedConditions")!=[
                {"path":key,"before":exact_pointer(left_context,key),"after":exact_pointer(right_context,key)}
                for key in brief["changedPaths"]]):
        fail("D16 retained actual native study must preserve the exact common and intervened conditions")
    lux,observed_roles,details,seen_artifacts,seen_pixels=[],[],[],set(),set()
    for i,version in enumerate(route["versions"]):
        row,publication,artifact=(result["realizations"][i],public["realizations"][i],result["artifacts"][i])
        if (not isinstance(row,dict) or not isinstance(publication,dict)
                or any(publication.get(key)!=value for key,value in row.items())
                or not publication.get("constructionReceipt") or row.get("selection")!=binding["brief"]["sides"][i]):
            fail("D16 retained native study or selected version/source was substituted")
        scene,image=byid.get(row.get("construction"),{}),byid.get(row.get("artwork"),{})
        payload,shown=scene.get("payload"),image.get("payload")
        if (scene.get("type")!="theme:constructed-scene" or scene.get("authority")!=theme["namespace"]
                or not isinstance(payload,dict) or not isinstance(payload.get("native"),dict)
                or not isinstance(payload.get("verification"),dict) or payload["verification"].get("hardValid") is not True
                or not isinstance(payload.get("support"),dict) or payload["support"].get("valid") is not True
                or not isinstance(payload.get("authority"),dict) or payload["authority"].get("accepted") is not True
                or payload.get("constructionReceipt")!=publication["constructionReceipt"]
                or image.get("type")!="owned:K03-study-image" or not isinstance(shown,dict)):
            fail("D16 actual version must expose the retained valid native construction and realized artwork")
        original=payload.get("source")
        provenance=row.get("provenance")
        artwork_receipt=provenance.get("invocation") if isinstance(provenance,dict) else None
        artwork_binding=provenance.get("nativeBinding") if isinstance(provenance,dict) else None
        copied=byid.get(shown.get("construction"),{})
        copied_body=copied.get("payload")
        if (not isinstance(original,dict) or original.get("namespace")!=theme["namespace"]
                or original.get("revision")!=theme["revision"] or original.get("version")!=version
                or row.get("themeSource")!=original or not isinstance(provenance,dict)
                or provenance.get("source")!=producer or shown.get("originalProduction")!=provenance
                or copied.get("type")!="owned:K03-study-construction" or not isinstance(copied_body,dict)
                or copied_body.get("originalProduction")!=provenance or not isinstance(copied_body.get("actual"),dict)
                or not isinstance(artwork_binding,dict) or set(artwork_binding)!={"namespace","revision","mechanism"}
                or any(artwork_binding[key]!=art[key] for key in artwork_binding)
                or not isinstance(artwork_receipt,dict) or artwork_receipt.get("abi")!="asterion.native/1"
                or not _pin(artwork_receipt.get("body")) or any(type(artwork_receipt.get(key)) is not int or artwork_receipt[key]<0
                       for key in ("fuel","hostWork"))
                or provenance.get("sha256")!=artifact.get("sha256") or shown.get("resource")!=artifact["id"]
                or artifact.get("construction")!=shown.get("construction")
                or row.get("renderedArtifact")!={"id":artifact["id"],"sha256":artifact.get("sha256")}):
            fail("D16 independently reproduced study PNG or construction lacks its actual nested Artwork ownership")
        label="d16-version-"+str(i)
        retained,decoded=outcome.outputs.get(label),records.get(label,{})
        image_data=decoded.get("decoded",{})
        frames=image_data.get("frames")
        if (retained is None or retained.media_type!=MIME or retained.resource is not None
                or (retained.namespace,retained.revision)!=(theme["namespace"],theme["revision"])
                or not 0<retained.size<=route["maximumBytes"] or retained.sha256!=artifact.get("sha256")
                or retained.sha256!=decoded.get("sha256") or retained.sha256 in seen_artifacts
                or image_data.get("decoder")!="independent-pillow/1"
                or not isinstance(frames,list) or len(frames)!=1 or not isinstance(frames[0],dict)):
            fail("D16 actual independent PNG reopening must retain two distinct owned study artifacts")
        seen_artifacts.add(retained.sha256)
        frame=frames[0]
        width,height=frame.get("width"),frame.get("height")
        if (type(width) is not int or type(height) is not int or min(width,height)<=0 or width*height>route["maximumPixels"]
                or not isinstance(frame.get("rgba"),bytes) or len(frame["rgba"])!=4*width*height):
            fail("D16 independently reopened study PNG escaped the bounded full-pixel scope")
        budget.charge(work=len(frame["rgba"]))
        pixels=(width,height,sha256(frame["rgba"]).hexdigest())
        if pixels in seen_pixels:
            fail("D16 metadata-only PNG variation cannot substitute for actually distinct decoded study pixels")
        seen_pixels.add(pixels)
        observed_roles.append(_actual_roles(payload.get("bindings"),held["roles"][version],route["maximumComponents"],budget))
        light,witness=_measure(payload["native"],held["coordinates"][version],held["gazeCosine"],held["contactMetres"],budget)
        lux.append(light)
        details.append({"version":version,"actualRetainedPNG":retained.sha256,**witness})
    left,right=observed_roles
    changed=sorted(key for key in left.keys()|right.keys() if left.get(key)!=right.get(key))
    if changed!=sorted(held["changedRoles"]):
        fail("D16 persisted actual study did not change the independently held role scope")
    return {"schema":"asterion.d16-independent-theme-study/1","guide_scene_illuminance_lux":lux,
            "actualTwoCompleteVersions":True,"actualUnchangedPersistedOriginal":True,"actualChangedRoles":True,
            "actualHeldOutGazeContact":True,"actualControlledNativeStudy":True,"actualIndependentlyReopenedStudyPNGs":True,
            "actualVersions":details,"changedRoles":changed,"canonicalPublicationEstablished":False,
            "actualStudySource":{"namespace":before[roles["theme"]]["namespace"],
                "revision":before[roles["theme"]]["revision"],
                "signedManifestChunk":before[roles["theme"]]["signedManifestChunk"],
                "requiredClosureDigest":before[roles["theme"]]["closureDigest"]},
            "artisticAcceptanceEstablished":False}
