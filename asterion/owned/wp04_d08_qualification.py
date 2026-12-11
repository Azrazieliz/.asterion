"""Normal D08 exact K01 conversational geometry and independent history qualification."""
from copy import deepcopy
from dataclasses import replace
import time

from .checkpoint19_worked_fixtures import compile_worked_fixture
from .checkpoint19_wp04_scenarios import bind_worked_request
from .conformance import NativeIndependentInstrument
from .contracts import OwnedFault
from .independent_metrics import compile_instrument
from .native_evaluation import observed_fingerprint

SCHEMA="asterion.wp04.d08-canonical-qualification/1"
OUTPUT="wp04-worked-observation"
ROOT="/conventional/"+OUTPUT
WORKED={"canonical_edit":"orientation","mesh_chart":"held_out_geometry","independent_clinical_path":"independent_plates",
        "clothed_occlusion":"correspondence","mirror_rejection":"orientation","atomic_publication":"provenance",
        "retained_history":"provenance"}
METRICS={key:"G02/D08/"+key for key in dict.fromkeys(WORKED.values())}
EQUATIONS=("D08/clinical_anchor_pixels","D08/corrected_chart_and_barycentric")
ROLES=("feature","attachment","mesh","clinical","clothed","profile")
_KIND={role:"relations" if role=="attachment" else "objects" for role in ROLES}
_ORDER={role:i for i,role in enumerate(ROLES)}


def _fail(detail):
    raise OwnedFault("incomplete_worked_fixture","D08 canonical Character: "+detail)


def _sha(value):
    return isinstance(value,str) and len(value)==64 and all(char in "0123456789abcdef" for char in value)


def _ref(step,pointer):
    return {"observedStep":step,"pointer":pointer}


def _query_stage(prefix,role):
    index=_ORDER[role]
    return prefix+":"+str(index) if index<len(ROLES)-1 else prefix


def validate_d08_binding(binding):
    if (not isinstance(binding,dict) or set(binding)!={"sources","guard"} or not isinstance(binding["sources"],dict)
            or set(binding["sources"])!=set(ROLES) or len(set(binding["sources"].values()))!=len(ROLES)
            or any(not isinstance(identity,str) or len(identity)!=73 for identity in binding["sources"].values())):
        _fail("need exact six independently enrolled original semantic records")
    guard=binding["guard"]
    if (not isinstance(guard,dict) or set(guard)!={"id","pointer","expected","replacement"}
            or guard["id"]!=binding["sources"]["profile"] or guard["expected"]!=.20 or guard["replacement"]!=.32
            or not isinstance(guard["pointer"],str) or not guard["pointer"].startswith("/payload/data/character/")):
        _fail("the intended canonical chart edit must bind .20 → .32 on this exact Character")


def _assert(actual,relation,*,truth=None,literal=None):
    return {"actual":actual,"relation":relation,**({"truth":truth} if truth is not None else {"literal":literal})}


def _metric(observable,checks,policy,max_input_bytes):
    identity=METRICS[observable]
    descriptor={"operation":"evaluation.measure/"+identity,"export_policy":deepcopy(policy),"max_input_bytes":max_input_bytes,
        "specification":{"schema":"asterion.independent-measurement/1","metric":identity,"measure":"assertions","kind":"exact",
            "actual":ROOT,"truth":"/wp04D08Enrollment","maximumElements":4096,"maximumChecks":len(checks),"maximumLoss":0,
            "checks":checks,"observationScope":"D08 exact original K01 and actual all-or-none three-media canonical revision"}}
    compile_instrument(descriptor)
    return descriptor


def build_d08_request(*,sources,scope,owner_command,locale,guard,mirror,media,equation_tolerances,
                       export_policy,max_input_bytes):
    binding={"sources":sources,"guard":guard}
    validate_d08_binding(binding)
    if (not isinstance(scope,dict) or set(scope)!={"namespace","revision","signedManifestChunk","closureDigest"}
            or not isinstance(scope["namespace"],str) or not all(_sha(scope[key]) for key in ("revision","signedManifestChunk","closureDigest"))
            or any(not identity.startswith(scope["namespace"]+":") for identity in sources.values())
            or not isinstance(owner_command,str) or not owner_command.strip() or not isinstance(locale,str) or not locale.strip()):
        _fail("the actual native resolver and independent original scope must be frozen")
    if not isinstance(mirror,dict) or set(mirror)!={"patch","error","sidePointer"} or mirror["error"] in {
            "E_RESOURCE_EXHAUSTED","E_CANCELLED","E_PERMISSION","E_UNAVAILABLE","E_CONFLICT","E_AUTHORITY"}:
        _fail("the adverse wrong-side fixture must exercise actual native shape validation, not generic access or compare failure")
    bad=mirror["patch"]
    if (not isinstance(bad,dict) or bad.get("namespace")!=scope["namespace"] or bad.get("expected_revision")!=scope["revision"]
            or not isinstance(bad.get("targets"),list) or len(bad["targets"])!=2):
        _fail("adverse fixture must be the same actual chart edit plus a single wrong-side change")
    changes={(change["id"],change["pointer"]):change for change in bad["targets"]}
    edit=changes.get((guard["id"],guard["pointer"]),{})
    side=changes.get((guard["id"],mirror["sidePointer"]),{})
    if (any(edit.get(key)!=guard[key] for key in guard) or side.get("expected")!="left" or side.get("replacement")!="right"
            or any(change.get("kind")!="objects" or change.get("authority")!=scope["namespace"] for change in bad["targets"])):
        _fail("only the wrong anatomical side may distinguish this negative restoration fixture")
    def query(role,revision=None):
        return {"request":{"method":"nativeQuery","operation":"get","kind":_KIND[role],"id":sources[role],"limit":1,
                           **({"revision":revision} if revision is not None else {})}}
    before=_query_stage("before","feature")
    stage=lambda method,**fields:[{"request":{"method":method,**fields}}]
    bad=deepcopy(bad)
    bad["expected_revision"]=_ref("before","/revision")
    stages={"before":[query(role) for role in ROLES],"after":[query(role,_ref("commit","/revision")) for role in ROLES],
            "mirror":[{"request":{"method":"nativeStagePatch","patch":bad},"expectedError":mirror["error"]}],
            "resolve":stage("conversationResolve",utterance=owner_command,context={"locale":locale},
                selection={"object":_ref(before,"/records/0/id"),"namespace":_ref(before,"/namespace"),"revision":_ref(before,"/revision")}),
            "stage":stage("nativeStagePatch",patch=_ref("resolve","/patch")),
            "commit":stage("nativeCommitPatch",patchId=_ref("stage","/patchId"),publicationGrant=True),
            "history":stage("history",limit=4)}
    request=bind_worked_request("D08",stages=stages,exports={},readers={},d08_enrollment=binding)
    request["wp04Qualification"]=SCHEMA
    checks={
        "held_out_geometry":[_assert("/actualCrossMediaEdit/actualAttachmentWeights/1","greater-or-equal",literal=.54),
                             _assert("/actualCrossMediaEdit/actualAttachmentWeights/1","less-or-equal",literal=.56)],
        "independent_plates":[_assert("/actualCrossMediaEdit/actualClinicalAnchorPixels/1","greater-or-equal",literal=117.4),
                              _assert("/actualCrossMediaEdit/actualClinicalAnchorPixels/1","less-or-equal",literal=121.)],
        "correspondence":[_assert("/actualCrossMediaEdit/actualClothedMediaUnchanged","equal",literal=True),
                          _assert("/actualCrossMediaEdit/actualOcclusionFeature","equal",truth="/sources/feature")],
        "orientation":[_assert("/actualAdverseRejection","equal",truth="/mirrorRejection"),
                       _assert("/actualCrossMediaEdit/actualSideAfter","equal",literal="left"),
                       _assert("/actualResolvedEditField","equal",truth="/guard/pointer")],
        "provenance":[_assert("/originalClosureRetainedBeforePublication","equal",literal=True),
                      _assert("/actualHistoricalQueryUnchanged","equal",literal=True),
                      _assert("/actualSignedRevisions/before","equal",truth="/scope"),
                      _assert("/actualSignedRevisions/after/revision","different",truth="/scope/revision")]}
    measures=[_metric(key,rows,export_policy,max_input_bytes) for key,rows in checks.items()]
    equations=compile_worked_fixture("D08",selectors={"corrected_chart_and_barycentric":ROOT+"/corrected_chart_and_barycentric",
        "clinical_anchor_pixels":ROOT+"/clinical_anchor_pixels"},tolerances=equation_tolerances,export_policy=export_policy,
        max_input_bytes=max_input_bytes,maximum_elements=64,maximum_checks=2)
    return {"schema":SCHEMA,"request":request,"truth":{"wp04CharacterMedia":deepcopy(media),
            "wp04D08Enrollment":{**deepcopy(binding),"scope":deepcopy(scope),"mirrorRejection":mirror["error"],
                                 "sidePointer":mirror["sidePointer"]},**equations["protectedTruth"]},
            "independent_measurements":[*measures,*equations["independent_measurements"]]}


def admit_d08_host(files,paths,fixed):
    """Make normal mutation available only on the private same-revision copy."""
    import os
    target,original=files.get("character"),files.get("original")
    if (target is None or original is None or "original" not in fixed or "character" in fixed
            or target.profile!="K01" or original.profile!="K01" or target.namespace!=original.namespace
            or target.revision!=original.revision or original.allowed_effects or original.writable_root is not None
            or original.options.get("edit") or target.allowed_effects!=frozenset({"nativeStagePatch","nativeCommitPatch"})
            or target.writable_root is None or os.path.samefile(paths["character"],paths["original"])):
        _fail("ordinary D08 native canonical edit must use a distinct writable copy of the exact read-only original")


def guard_d08_resolved(steps,guard,namespace,revision,budget):
    from .wp04_d29_equipment_edit import admit_resolved_patch
    resolved=steps["resolve"]["result"]
    observed=steps[_query_stage("before","feature")]["result"]["records"][0]
    if (resolved.get("state")!="awaiting-authorization" or resolved.get("revision")!=revision
            or not isinstance(resolved.get("resolution"),str) or not resolved["resolution"]
            or resolved.get("record",{}).get("context",{}).get("selection",{}).get("object")!=observed.get("id")):
        _fail("ordinary signed K01 resolver must ground the actual requested edit in the selected original feature")
    admit_resolved_patch({"method":"conversationCommit","resolution":resolved["resolution"],"patch":resolved.get("patch")},
                         [guard],namespace,revision,budget)
    return {"actualResolvedScopedField":guard["pointer"],"actualResolvedTarget":guard["id"],"resolution":resolved["resolution"]}


def _query_record(native,stage,role,identity,revision):
    trial=native["steps"][_query_stage(stage,role)]
    result=trial["result"]
    records=result.get("records")
    if (trial["observation"].get("operation")!="nativeQuery" or result.get("complete") is not True
            or result.get("revision")!=revision or not isinstance(records,list) or len(records)!=1 or records[0].get("id")!=identity):
        _fail("one of the actual signed Character semantic observations reopened an unrelated scope")
    return records[0]


def read_d08_publication(path,file,revisions,sources,budget,read_bytes,deadline):
    """Trust-verify both independently selectable revisions of the same copy."""
    from .collection import _project
    from .independent_package import Allocation, IndependentPackageReader, Limits
    from .ownership import MemoryOwner

    if (not isinstance(sources,dict) or set(sources)!=set(ROLES) or len(set(sources.values()))!=len(ROLES)
            or not isinstance(revisions,tuple) or len(revisions)!=2 or revisions[0]==revisions[1]):
        _fail("signed history requires the actual two immutable K01 revisions and exact semantic objects")
    remaining=read_bytes
    observed={}
    with MemoryOwner(budget) as retained:
        for index,rev in enumerate(revisions):
            if time.monotonic()>=deadline or remaining<=0:
                raise OwnedFault("resource_exhausted","D08 independent historical read exceeded the original aggregate grant")
            with path.open("rb") as stream, IndependentPackageReader(stream,budget,revision=rev,
                    trusted_keys=file.options["trustedKeys"],revoked_keys=file.options.get("revokedKeys",()),
                    minimum_epoch=file.options.get("minimumEpochs",{}),
                    limits=Limits(read_bytes=remaining,closure_bytes=remaining)) as reader:
                report=reader.report()
                if (report["authority"]!="authorized-for-observation" or report["profile"]!="K01"
                        or report["namespace"]!=file.namespace or report["revision"]!=rev):
                    _fail("independent version reader lost actual Character authority")
                closure=reader.closure(include_replay=True)
                if closure["complete"] is not True:
                    _fail("both historical standalone canonical closures must remain materialized")
                edition=observed["before" if index==0 else "after"]={
                    "pin":{key:report[key] for key in ("namespace","revision","signedManifestChunk")}
                         |{"closureDigest":closure["closureDigest"]},
                    "parents":[parent.hex() for parent in reader.selected.info["parents"]],"actualRecordDigests":{}}
                for role in ROLES:
                    if time.monotonic()>=deadline:
                        raise OwnedFault("resource_exhausted","D08 independent signed transform replay exceeded its wall grant")
                    with reader.semantic_record(_KIND[role],sources[role]) as record, Allocation(budget) as allocation:
                        if record is None:
                            _fail("replayed edition is missing an actual required original/reconciled object")
                        # Native query is proven against the signed semantic
                        # payload, not a second copy of the producer reply.
                        value=_project(record.field("payload"),budget,allocation)
                        edition["actualRecordDigests"][role]=observed_fingerprint(value,budget)
                remaining-=reader.read_bytes
                reader.unchanged_source()
                retained.claim(observed)
    return observed


def observe_d08_enrollment(native,media_truth,enrolled,budget):
    from .checkpoint19_wp04_scenarios import _d08_observe_media

    validate_d08_binding({"sources":enrolled["sources"],"guard":enrolled["guard"]})
    scope=enrolled["scope"]
    steps=native["steps"]
    old=steps["prior-closure"]["result"]
    bad=steps["mirror"]
    staged=steps["stage"]["result"]
    before_commit=steps["staged-closure"]["result"]
    before_stage=steps["after-mirror-closure"]["result"]
    edit=steps["d08-authorized-resolver"]["result"]
    new=steps["published-closure"]["result"]
    commit=steps["commit"]
    dismissed=bad["result"].get("actualError")
    if (any(old.get(key)!=scope[key] for key in scope)
            or native["receiversBefore"]!=native["receiversAfter"]
            or any(native["receiversBefore"]["original"].get(key)!=scope[key]
                   for key in ("namespace","revision","signedManifestChunk"))
            or any(steps["d08-private-authority"]["result"].get(key)!=scope[key]
                   for key in ("namespace","revision","signedManifestChunk"))
            or dismissed!=enrolled["mirrorRejection"] or bad["observation"].get("actualNativeDispatch") is not True
            or not any(tag in bad["result"].get("message","").casefold() for tag in
                       ("mirror","marking-side","occluded-study","dependent-native-reconstruction"))
            or old!=before_commit or old!=before_stage
            or staged.get("status")!="staged" or staged.get("published") is not False
            or not isinstance(staged.get("patchId"),str) or staged["patchId"]!=commit["result"].get("patchId")
            or commit["observation"].get("previousRevision")!=old["revision"]
            or commit["observation"].get("publishedRevision")!=new["revision"]
            or steps["reopened"]["result"].get("revision")!=new["revision"] or new["revision"]==old["revision"]):
        _fail("real staging, wrong-side rejection or atomic native publication did not preserve the authentic prior head")
    query={}
    history=steps["d08-signed-history"]["result"]
    for stage,actual in (("before",old),("after",new)):
        edition=history[stage]
        if any(edition["pin"].get(key)!=actual[key] for key in scope):
            _fail("the independent signed reader and actual reopened native head do not match")
        observed=[]
        for role in ROLES:
            row=_query_record(native,stage,role,enrolled["sources"][role],actual["revision"])
            if observed_fingerprint(row["payload"],budget)!=edition["actualRecordDigests"].get(role):
                _fail("real post-publication or historical signed record differs from actual native media/query output")
            observed.append(row)
        query[stage]={"records":observed}
    if (history["after"]["parents"]!=[old["revision"]]
            or steps["d08-signed-history"]["observation"].get("operation")!="independent_signed_character_history"
            or not any(row.get("revision")==new["revision"] and row.get("parents")==[old["revision"]]
                       for row in steps["history"]["result"]["revisions"])
            or query["before"]["records"][_ORDER["mesh"]]!=query["after"]["records"][_ORDER["mesh"]]):
        _fail("new signed canonical edit did not retain the old operative Character and unchanged owned body")
    media=_d08_observe_media(query["before"],query["after"],media_truth,budget)
    coordinate=media["actualChartCoordinates"][1]
    return {"canonicalRevisionBefore":old["revision"],"canonicalRevisionAfter":new["revision"],
            "originalClosureRetainedBeforePublication":True,"actualHistoricalQueryUnchanged":True,
            "actualCrossMediaEdit":media,"actualAdverseRejection":dismissed,"actualResolvedEditField":edit["actualResolvedScopedField"],
            "actualSignedRevisions":{key:value["pin"] for key,value in history.items()},
            "corrected_chart_and_barycentric":[coordinate,media["actualAttachmentWeights"][1]],
            "clinical_anchor_pixels":media["actualClinicalAnchorPixels"][1:]}


def observe_d08_conditioned_clinical_artwork(construction, k01_reply, scope, budget):
    """Read actual E01 construction and independently reopened K01 result.
    
    This compact check qualifies source linkage only. A case must still
    dispatch the real producer, reopen its independent PNG/native path, and
    compare anatomy separately with held-out clinical observations.
    """
    required={"artworkNamespace","artworkRevision","decoderMechanism","characterNamespace",
              "characterRevision","characterMechanism","semanticDigest"}
    if (not isinstance(scope,dict) or set(scope)!=required
            or not all(isinstance(scope[k],str) and scope[k] for k in required)
            or not all(_sha(scope[k]) for k in ("artworkRevision","characterRevision","semanticDigest"))
            or scope["artworkNamespace"]==scope["characterNamespace"] or not isinstance(construction,dict)
            or not isinstance(k01_reply,dict)):
        _fail("clinical source linkage needs distinct admitted artwork and Character pins")
    if any(k01_reply.get(key)!=scope[pin] for key,pin in
            (("namespace","characterNamespace"),("revision","characterRevision"),("mechanism","characterMechanism"))):
        _fail("the independent clinical morphology reader escaped the exact original K01 pins")
    result=k01_reply.get("result")
    if (not isinstance(result,dict) or result.get("state")!="retained-original-bound-correspondence"
            or result.get("nativeGeometry") is not None or result.get("receiverTrainingRequired") is not False
            or result.get("canonicalMutation") is not False or not isinstance(result.get("source"),dict)
            or result["source"].get("digest")!=scope["semanticDigest"]
            or not isinstance(result.get("matches"),list) or len(result["matches"])!=1):
        _fail("the original K01 reader did not return one actual compact clinical morphology")
    morphology=result["matches"][0]
    evidence=construction.get("clinicalMorphologyEvidence")
    binding=construction.get("clinicalDecoderBinding")
    encoded=construction.get("sourceNativeConstruction")
    if (not isinstance(morphology,dict) or morphology.get("schema")!="asterion.native-clinical-morphology-conditioning/1"
            or morphology.get("units")!="m" or morphology.get("semanticDigest")!=scope["semanticDigest"]
            or morphology.get("independentSourcePixelsIncluded") is not False
            or morphology.get("exactLandmarkPointAsserted") is not False or not isinstance(evidence,dict)
            or evidence.get("actualMorphology")!=morphology or evidence.get("independentlyOriginatedArtworkVerified") is not False
            or not isinstance(binding,dict) or any(binding.get(key)!=scope[pin] for key,pin in
                (("namespace","artworkNamespace"),("revision","artworkRevision"),("mechanism","decoderMechanism")))
            or not all(_sha(binding.get(k)) for k in ("encodedInputDigest","decoderReceiptDigest","proposalsDigest"))
            or binding.get("independentArtworkAcceptance")!="pending" or not isinstance(encoded,dict)
            or encoded.get("projection")!="owned-typed-fields/1" or not isinstance(encoded.get("nativeConstruction"),dict)
            or not isinstance(encoded.get("fields"),list)):
        _fail("actual E01 learned-decoder binding or original clinical morphology does not match the read-only witness")
    landmarks=morphology.get("landmarks")
    if (not isinstance(landmarks,list) or not 2<=len(landmarks)<=8 or not isinstance(morphology.get("frame"),str)
            or any(not isinstance(landmark,dict) or not isinstance(landmark.get("feature"),str)
                or not isinstance(landmark.get("triangleMetres"),list) or len(landmark["triangleMetres"])!=3
                or not isinstance(landmark.get("barycentricEnclosure"),list) or len(landmark["barycentricEnclosure"])!=3
                for landmark in landmarks)):
        _fail("incomplete exact clinical triangle or uncertainty topology")
    conditioned={"units":"m","frame":morphology["frame"],"landmarks":[
        {"feature":landmark["feature"],"triangleMetres":{"units":"m","coordinates":landmark["triangleMetres"]},
         "barycentricEnclosure":{"units":"1","bounds":landmark["barycentricEnclosure"]}} for landmark in landmarks]}
    if encoded["nativeConstruction"].get("clinicalMorphology")!=conditioned or evidence.get("conditioning")!=conditioned:
        _fail("the acquired drawing retained different clinical inputs than the independent K01 result")
    indexed={}
    for row in encoded["fields"]:
        budget.charge(work=1)
        if isinstance(row,dict) and isinstance(row.get("path"),list) and row["path"][:1]==["clinicalMorphology"]:
            if any(type(part) not in (str,int) for part in row["path"]):
                _fail("malformed typed clinical projection path")
            key=tuple(row["path"])
            if key in indexed:
                _fail("duplicate native clinical conditioning field")
            indexed[key]=row
    for i,landmark in enumerate(conditioned["landmarks"]):
        budget.charge(work=24)
        for field,key,width,unit in (("triangleMetres","coordinates",3,"m"),("barycentricEnclosure","bounds",2,"1")):
            for j,axis in enumerate(landmark[field][key]):
                if not isinstance(axis,list) or len(axis)!=width:
                    _fail("clinical triangle or uncertainty vector has a different shape")
                for k,expected in enumerate(axis):
                    row=indexed.get(("clinicalMorphology","landmarks",i,field,key,j,k),{})
                    if row.get("kind") not in {"number","integer"} or row.get("value")!=expected or row.get("unit")!=unit or row.get("frame")!=conditioned["frame"]:
                        _fail("actual compact morphology value did not reach the native construction field projection")
    return {"selectedMorphologyDigest":scope["semanticDigest"],"actualDecoderBinding":deepcopy(binding),
            "typedMorphologyLandmarks":len(conditioned["landmarks"]),"independentArtisticAcceptance":"pending"}


def seal_d08_task(compiled,*,identity,evidence,independent_group,stratum,annex_clauses,instruments,budget):
    metrics=set(METRICS.values())|set(EQUATIONS)
    if (compiled.get("schema")!=SCHEMA or not evidence or
            not all(isinstance(value,str) and value for value in (identity,independent_group,stratum))
            or set(instruments)!=metrics):
        _fail("all scoped exact signed native measurements and independent original records must be enrolled")
    def binding(identity):
        instance=instruments[identity]
        if not isinstance(instance,NativeIndependentInstrument) or instance.metric!=identity:
            _fail("the independently signed native measurement must actually reopen")
        return {"identity":identity,"owner":instance.owner,"revision":instance.revision,"kind":"exact"}
    from .wp04_instrument_enrollment import seal_verified_wp04_request
    task=dict(identity=identity,evidence=evidence,independent_group=independent_group,stratum=stratum,profile="K01",
              request=seal_verified_wp04_request(compiled,instruments,budget),truth=compiled["truth"])
    row={key:task[key] for key in ("identity","evidence","independent_group","stratum","profile")}
    row.update(gate="G02",fixtures=["D08"],observables=list(METRICS),workedObservations={"D08":dict(WORKED)},
               workedEquations=list(EQUATIONS),annexClauses=list(annex_clauses),
               instruments={key:binding(instrument) for key,instrument in (METRICS|{eq:eq for eq in EQUATIONS}).items()},
               requestDigest=observed_fingerprint(task["request"],budget),truthDigest=observed_fingerprint(task["truth"],budget))
    return row,task


def d08_measurement_input(task,frozen,observed):
    if (frozen["profile"]!="K01" or frozen["gate"]!="G02" or frozen.get("fixtures")!=["D08"]
            or frozen.get("workedObservations")!={"D08":WORKED} or frozen.get("workedEquations")!=list(EQUATIONS)
            or set(frozen.get("observables",()))!=set(METRICS)
            or any(frozen["instruments"].get(key,{}).get("identity")!=metric or frozen["instruments"][key]["kind"]!="exact"
                   for key,metric in (METRICS|{eq:eq for eq in EQUATIONS}).items())):
        _fail("a compact D08 signed authority instrument cannot imply unobserved G02 strata")
    report=observed.conventional.get(OUTPUT)
    if not isinstance(report,dict) or not report.get("actualSignedRevisions") or not report.get("actualCrossMediaEdit"):
        _fail("the independently signed evidence of an actual native Character edit is absent")
    scoped={**task,"request":{"qualification":SCHEMA,"fullRequestDigest":frozen["requestDigest"],
                             "fullTruthDigest":frozen["truthDigest"]},
            "truth":{key:task["truth"][key] for key in ("worked","wp04D08Enrollment")}}
    compact=replace(observed,native_state={key:observed.native_state[key] for key in ("files","experiment")},
                    conventional={OUTPUT:report})
    return scoped,compact
