"""Signed shared original-depth camera registration for K01 and native E03."""
from ..knowledge_providers import (At, Both, C, Call, Entries, G, L, Len, List, Map, Merge, Obj, Q, R, Require, T, V)
from .contracts import OwnedFault
from .production_native import scoped_request
from .resolver_native import const, get


def validate_frame_registration(registration, digest, target_frame, authorized, label):
    def reject(message):
        raise OwnedFault("unscoped_local_depth_frame_registration",message)
    def pinned_hash(value):
        return isinstance(value,str) and len(value)==64 and all(c in "0123456789abcdef" for c in value)
    if (not isinstance(registration,dict) or not pinned_hash(digest)
            or registration.get("schema")!="asterion.depth-rigid-original-frame-registration/1"
            or registration.get("depthOriginalSha256")!=digest or registration.get("targetFrame")!=target_frame
            or not label(registration.get("localFrame")) or registration["localFrame"]==target_frame
            or not isinstance(registration.get("landmarks"),list) or not isinstance(registration.get("worldCaptures"),dict)
            or not registration["worldCaptures"]):
        reject("Bind each local source to its exact original digest, target frame and enrolled world landmarks")
    captures=registration["worldCaptures"]
    for capture_root,capture in captures.items():
        if (capture_root not in authorized or not label(capture_root) or not isinstance(capture,dict)
                or not all(isinstance(capture.get(k),str) and capture[k] for k in ("namespace","revision","object"))
                or capture["revision"]=="self" or not capture["object"].startswith(capture["namespace"]+":")
                or not pinned_hash(capture.get("sourceMediaSha256")) or not pinned_hash(capture.get("registeredStateSha256"))):
            reject("Pin each independent world landmark capture by an authorized immutable object and original")
    seen=set()
    partitions={"fit":set(),"heldout":set()}
    count={"fit":0,"heldout":0}
    for mark in registration["landmarks"]:
        if (not isinstance(mark,dict) or set(mark)!={"pixel","role","evidence","landmark"}
                or mark["role"] not in ("fit","heldout") or not label(mark["evidence"]) or mark["evidence"] not in captures
                or not label(mark["landmark"]) or not isinstance(mark["pixel"],list) or len(mark["pixel"])!=2
                or any(type(x) is not int or x<0 for x in mark["pixel"]) or tuple(mark["pixel"]) in seen):
            reject("Choose unique original pixels and captured landmark IDs, not caller-supplied world positions")
        seen.add(tuple(mark["pixel"]))
        count[mark["role"]]+=1
        partitions[mark["role"]].add(captures[mark["evidence"]]["sourceMediaSha256"])
    maximum=registration.get("maximumCalibrationLandmarks")
    if (type(maximum) is not int or maximum<len(seen) or count["fit"]<3 or count["heldout"]<1
            or partitions["fit"]&partitions["heldout"]):
        reject("Bind at least three fit landmarks and a separate heldout original inside the signed camera calibration grant")
    alignment=registration.get("alignmentPolicy")
    if isinstance(alignment,dict) and "robustOriginalConsensus" in alignment:
        from math import comb,isfinite
        consensus=alignment["robustOriginalConsensus"]
        fields={"schema","minimumInliers","maximumRejectedFitAnchors","minimumConsensusMargin",
            "maximumHypotheses","maximumConsensusResidualMetres","maximumEquivalentActionMetres"}
        def within(key,lo,hi):
            value=consensus[key]
            return type(value) is int and lo<=value<=hi
        def positive(value):
            if type(value) is not int and type(value) is not float:
                return False
            try:
                return isfinite(value) and value>0
            except OverflowError:
                return False
        if (alignment.get("schema")!="asterion.character-proper-rigid-differential-registration/1"
                or not isinstance(consensus,dict) or set(consensus)!=fields
                or consensus["schema"]!="asterion.measured-proper-rigid-registration-consensus/1"
                or not 4<=count["fit"]<=64 or count["heldout"]<3
                or not within("minimumInliers",4,count["fit"])
                or not within("maximumRejectedFitAnchors",1,32)
                or not within("minimumConsensusMargin",1,32)
                or not within("maximumHypotheses",comb(count["fit"],3),41_664)
                or not all(positive(value) for value in (alignment.get("maximumFitErrorMetres"),
                    consensus["maximumConsensusResidualMetres"],consensus["maximumEquivalentActionMetres"]))
                or not consensus["maximumEquivalentActionMetres"]<=consensus["maximumConsensusResidualMetres"]<=alignment["maximumFitErrorMetres"]):
            reject("Robust original camera registration needs a complete bounded fit consensus and at least three disjoint checking landmarks")
    if {mark["evidence"] for mark in registration["landmarks"]}!=set(captures):
        reject("No unused independent capture may be enrolled in the landmark lookup")


def metric_frame_functions():
    functions={}
    functions["metric.frame-landmark-capture"]={"parameters":["world","scope","root"],"body":L([
        ("lookup",{"op":"native.query","request":scoped_request(V("world"),operation=const("get"),kind=const("objects"),
            id=get(V("world"),"/object"),pointer=const("/payload"))}),
        ("one",At(Require(Both(G(V("lookup"),"/complete"),Q("eq",Len(G(V("lookup"),"/records")),C(1))),
            G(V("lookup"),"/records"),"one-original-world-metric-landmark-source"),C(0))),
        ("capture",G(V("one"),"/value")),
    ],Require(Both(T(Q("eq",G(V("scope"),"/registeredSubject",C(None)),C(None)),
            Both(Q("eq",G(V("capture"),"/schema"),C("asterion.character-metric-observations/1")),
                Q("eq",G(V("capture"),"/characterForm"),G(V("scope"),"/canonicalForm"))),
            Both(Q("eq",G(V("capture"),"/schema"),C("asterion.registered-metric-landmark-observations/1")),
                Q("eq",G(V("capture"),"/registeredSubject"),G(V("scope"),"/registeredSubject")))),
        Q("eq",G(V("capture"),"/evidenceRoot"),V("root")),
        Q("eq",G(V("capture"),"/sourceMediaSha256"),G(V("world"),"/sourceMediaSha256")),
        Q("eq",G(V("capture"),"/frame"),G(V("scope"),"/frame")),Q("eq",G(V("capture"),"/units"),C("m")),
        Q("eq",G(V("capture"),"/component"),G(V("scope"),"/component")),
        Q("eq",G(V("capture"),"/registeredStateSha256"),G(V("world"),"/registeredStateSha256")),
        Q("in",G(V("capture"),"/epistemic"),C(["measured-metric","triangulated-from-pinned-observations"]))),
        R(capture=V("capture"),witnessRevision=G(V("world"),"/revision"),witnessObject=G(V("world"),"/object")),
        "actual-disjoint-world-calibration-capture-and-original-metric-authority"))}
    functions["metric.frame-register"]={"parameters":["registration","scope"],"body":L([
        ("captures",Obj(Map(Entries(G(V("registration"),"/worldCaptures")),List(At(V("entry"),C(0)),
            Call("metric.frame-landmark-capture",At(V("entry"),C(1)),V("scope"),At(V("entry"),C(0)))),"entry"))),
    ],Merge(V("registration"),R(landmarks=Map(G(V("registration"),"/landmarks"),L([
        ("world",At(V("captures"),G(V("selection"),"/evidence"))),
        ("capture",G(V("world"),"/capture")),
        ("original",At(G(V("capture"),"/observations"),G(V("selection"),"/landmark"))),
    ],Require(Both(Q("eq",G(V("original"),"/vertex"),G(V("selection"),"/landmark")),
        Q("eq",G(V("original"),"/visibility"),C("observed")),Q("eq",Len(G(V("original"),"/position")),C(3))),
        R(pixel=G(V("selection"),"/pixel"),role=G(V("selection"),"/role"),evidence=G(V("selection"),"/evidence"),
            worldPointMetres=G(V("original"),"/position"),sourceWork=G(V("capture"),"/sourceWork"),
            sourceMediaSha256=G(V("capture"),"/sourceMediaSha256"),captureLineage=G(V("capture"),"/captureLineage"),
            witnessRevision=G(V("world"),"/witnessRevision"),witnessObject=G(V("world"),"/witnessObject"),
            landmark=G(V("selection"),"/landmark")), "actual-observed-calibration-landmark-not-a-prediction")),"selection"))))}
    return functions
