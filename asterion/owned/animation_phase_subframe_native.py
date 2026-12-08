"""Rational interior sampling through the sealed E04 learned flow and codec.

The signed source is an emitted standalone learned-phase clip, not an
authored interpolation. Real left/shifted-right/in-between model renders are
checked against independently reopened retained integer PNGs. This operation
can return one sampled raster, but never a continuous semantic or repeat proof.
"""
from __future__ import annotations

from ..knowledge_providers import A, At, Both, C, Call, Filter, G, I, L, Len, Map, Program, Q, R, Require, T, V, Z
from .animation_phase_native import compile_phase_conditioned_window
from .animation_phase_replay_native import CURVE, SCHEMA as REPLAY_SCHEMA, phase_replay_resource_functions
from .contracts import OwnedFault
from .production_native import native_invocation, scoped_request
from .visual_tiling_native import _request


SCHEMA="asterion.planar-learned-subframe-source/1"
OUTPUTS=("schema","state","sourcePin","phaseAuthority","leftFrame","rightFrame","exactTime","raster","observation",
    "learnedContinuousTrajectoryProved","conventionalRepeatAuthorized")
POLICY_KEYS=("maximumSubframeDenominator","maximumRightEndpointRms","maximumRightEndpointAbsolute",
    "maximumInteriorDeviationRms","maximumInteriorDeviationAbsolute")


def subframe_enrollment(raw, actual, phase, window):
    if not isinstance(raw,dict) or set(raw)!={"schema","revision","evidence","policy"} or raw["schema"]!="asterion.planar-learned-subframe-enrollment/1":
        raise OwnedFault("unacquired_planar_subframe", "The model owner must enroll exact independently bounded subframe inspection")
    evidence=raw["evidence"]
    revision=raw["revision"]
    if not isinstance(revision,str) or not revision or revision=="self" or not isinstance(evidence,list) or not evidence or any(
        not isinstance(root,str) or root not in actual for root in evidence) or len(set(evidence))!=len(evidence):
        raise OwnedFault("unacquired_planar_subframe", "Actual evidence locators and exact separately approved policy revision required")
    p=raw["policy"]
    if not isinstance(p,dict) or set(p)!=set(POLICY_KEYS):
        raise OwnedFault("invalid_planar_subframe_policy","Explicit endpoint and interior decoded-pixel bounds required")
    den=p["maximumSubframeDenominator"]
    maximum_period=phase["policy"]["maximumPeriodFrames"]
    maximum_order=phase["policy"]["maximumHarmonics"]
    if type(den) is not int or den<2 or den*maximum_period*maximum_order>=2**63:
        raise OwnedFault("invalid_planar_subframe_clock", "Bounded exact rational phase products must fit the native integer clock")
    for key in POLICY_KEYS[1:]:
        if type(p[key]) not in (int,float) or not 0<=p[key]<=1:
            raise OwnedFault("invalid_planar_subframe_policy","Finite measured premultiplied pixel bounds required",field=key)
    if p["maximumRightEndpointRms"]>p["maximumRightEndpointAbsolute"] or p["maximumInteriorDeviationRms"]>p["maximumInteriorDeviationAbsolute"]:
        raise OwnedFault("invalid_planar_subframe_policy","RMS gates cannot exceed corresponding absolute decoded-pixel gates")
    return {"revision":revision,"evidence":evidence,"policy":dict(p),
        "maximumEncodedFrameBytes":window["maximumEncodedFrameBytes"],"maximumFrames":maximum_period}


def signed_subframe_source(state, request, *, producer_operation, capability, width, height, codec_factor):
    """Retain the opt-in private computational recipe, not fabricated samples."""
    return R(schema=C(SCHEMA),operation=C(capability["operation"]),phaseTask=C(producer_operation),
        rasterReplayOperation=C(capability["rasterReplayOperation"]),enrollmentRevision=C(capability["revision"]),
        frameCount=G(state,"/total"),delay=G(state,"/delay"),extent=C([width,height]),codecFactor=C(codec_factor),
        authority=G(state,"/phaseAuthority"),
        recipe=R(seed=G(request,"/seed"),instruction=G(request,"/instruction"),nativeConstruction=G(request,"/nativeConstruction",C(None))),
        windowIndexDigest={"op":"digest","domain":"owned-E04-learned-subframe-frozen-window-origin-index/v1","value":G(state,"/nativeWindows")},
        exactOriginalsRequired=C(True),productionRepeatAuthorized=C(False))


def fractional_sample_functions(namespace,plan,entries):
    """Lift and noise share the exact integer anchor path when offset is zero."""
    functions={}
    define=lambda name,args,body:functions.update({"planarSubframe."+name:{"parameters":args,"body":body}})
    stride=C(plan["codec_factor"])
    anchor, origin, offset, seed=map(V,("anchor","origin","offset","seed"))
    period=G(anchor,"/periodFrames")
    zero=Q("eq",G(offset,"/numerator"),C(0))
    def invoke(key,**inputs):
        return G(native_invocation(namespace,entries[key],R(**inputs)),"/result")
    define("phase",["anchor","origin","offset"],T(zero,anchor,invoke("phase_fractional_input",
        periodFrames=period,originFrame=origin,strideFrames=stride,harmonics=C(plan["phase_lift"]["harmonics"]),
        sampleCount=C(plan["latent_shape"][2]),offset=offset)))
    define("noise",["seed","anchor","origin","offset"],L([
        ("same",Call("planarShared.noise",seed,anchor)),
    ],T(zero,V("same"),L([
        ("next",Call("planarShared.phase",period,Z("add",origin,stride))),
        ("other",Call("planarShared.noise",seed,V("next"))),
    ],G(invoke("phase_noise",left=V("same"),right=V("other"),offset=offset),"/noise")))))
    return functions


def subframe_program(namespace,plan,operations):
    capability=plan["subframe_capability"]
    policy=capability["policy"]
    frames,height,width=plan["extent"]
    stride=plan["codec_factor"]
    compiled=compile_phase_conditioned_window(namespace,plan,operations,single_frame=True)
    functions={**compiled["functions"],**phase_replay_resource_functions(capability)}
    wire=V("sampleWire")
    functions["subframe.sample"]={"parameters":["sampleWire"],"body":_request(compiled["body"],wire)}
    observer=operations[plan["entries"]["phase_subframe_observer"]]
    handle,reply,pointer=map(V,("handle","reply","pointer"))
    functions["subframe.read"]={"parameters":["handle","pointer"],"body":L([
        ("reply",{"op":"native.query","request":scoped_request(handle,operation=C("get"),kind=C("objects"),
            id=G(handle,"/object"),pointer=pointer,limit=C(1))}),
        ("found",At(Require(Both(G(reply,"/complete"),Q("eq",Len(G(reply,"/records")),C(1)),
            Q("eq",G(reply,"/namespace"),G(handle,"/namespace")),Q("eq",G(reply,"/revision"),G(handle,"/revision"))),
            G(reply,"/records"),"actual-current-owner-grant-for-pinned-subframe-construction"),C(0))),
    ],Require(Both(G(V("found"),"/present"),Q("eq",G(V("found"),"/id"),G(handle,"/object")),
        Q("eq",G(V("found"),"/pointer"),pointer)),G(V("found"),"/value"),"actual-authorized-learned-subframe-descriptor"))}
    read=lambda p:Call("subframe.read",handle,C(p))
    spec,replay,window,recipe=map(V,("descriptor","replay","window","recipe"))
    left,right,origin,local,offset=map(V,("leftIndex","rightIndex","origin","localFrame","offset"))
    total=G(spec,"/frameCount")
    delay=G(spec,"/delay")
    authority=G(spec,"/authority")
    step=lambda sample_offset:Call("subframe.sample",R(periodFrames=total,originFrame=origin,localFrame=local,offset=sample_offset,
        seed=G(recipe,"/seed"),instruction=G(recipe,"/instruction"),nativeConstruction=G(recipe,"/nativeConstruction",C(None))))
    frame_ref=lambda index:Call("phaseRaster.read-key",handle,At(G(replay,"/frames"),index),index)
    sample=V("sample")
    zero=V("replayLeft")
    one=V("replayRight")
    offset_n=G(offset,"/numerator")
    offset_d=G(offset,"/denominator")
    body=L([
        ("handle",I("/source")),
        ("pin",Require(Both(Q("ne",G(handle,"/revision"),C("self")),Q("gt",Len(G(handle,"/namespace")),C(0)),
            Q("gt",Len(G(handle,"/revision")),C(0)),Q("gt",Len(G(handle,"/object")),C(0))),
            R(namespace=G(handle,"/namespace"),revision=G(handle,"/revision"),object=G(handle,"/object")),
            "subframe-source-needs-exact-signed-construction-and-current-live-authority")),
        ("descriptor",read("/payload/phaseLearnedSubframe")),
        ("replay",read("/payload/phaseRasterReplay")),
        ("windows",read("/payload/nativeWindows")),
        ("authorized",Require(Both(Q("eq",G(spec,"/schema"),C(SCHEMA)),Q("eq",G(spec,"/operation"),C(plan["operation"])),
            Q("eq",G(spec,"/phaseTask"),C(capability["taskOperation"])),
            Q("eq",G(spec,"/enrollmentRevision"),C(capability["revision"])),
            Q("eq",G(spec,"/rasterReplayOperation"),G(replay,"/operation")),
            Q("eq",G(replay,"/schema"),C(REPLAY_SCHEMA)),Q("eq",G(replay,"/curve"),C(CURVE)),
            Q("eq",G(replay,"/protected",C(None)),C(None)),Q("eq",G(spec,"/extent"),C([width,height])),
            Q("eq",G(replay,"/width"),C(width)),Q("eq",G(replay,"/height"),C(height)),
            Q("eq",G(spec,"/codecFactor"),C(stride)),Q("eq",G(replay,"/delay"),delay),Q("eq",G(replay,"/frameCount"),total),
            Q("eq",Len(G(replay,"/frames")),total),Q("gt",G(delay,"/numerator"),C(0)),Q("gt",G(delay,"/denominator"),C(0)),
            Q("ge",total,C(3)),Q("le",total,C(capability["maximumFrames"])),Q("eq",Z("rem",total,C(stride)),C(0)),
            Q("eq",G(spec,"/windowIndexDigest"),{"op":"digest","domain":"owned-E04-learned-subframe-frozen-window-origin-index/v1","value":V("windows")}),
            Q("eq",G(spec,"/productionRepeatAuthorized"),C(False)),G(spec,"/exactOriginalsRequired")),C(True),
            "signed-standalone-unprotected-learned-phase-source-with-actual-retained-window-index")),
        ("leftIndex",Require(Both(Q("ge",I("/leftFrame"),C(0)),Q("lt",I("/leftFrame"),total)),I("/leftFrame"),"actual-left-frame-on-retained-clock")),
        ("rightIndex",Z("rem",Z("add",left,C(1)),total)),
        ("fractionAccepted",Require(Both(Q("gt",I("/fraction/numerator"),C(0)),
            Q("gt",I("/fraction/denominator"),I("/fraction/numerator")),
            Q("le",I("/fraction/denominator"),C(policy["maximumSubframeDenominator"]))),C(True),"proper-rational-interior-fraction")),
        ("offset",{"op":"rational","value":I("/fraction")}),
        ("owning",Filter(V("windows"),Both(Q("le",G(V("item"),"/firstFrame"),left),
            Q("lt",left,Z("add",G(V("item"),"/firstFrame"),G(V("item"),"/frameCount")))))),
        ("window",At(Require(Q("eq",Len(V("owning")),C(1)),V("owning"),
            "actual-single-emitting-native-window-for-the-integer-left-frame"),C(0))),
        ("origin",G(window,"/latentClock/originFrame")),
        ("localFrame",Require(Both(Q("eq",G(window,"/latentClock/codecFactor"),C(stride)),
            Q("eq",G(window,"/latentClock/shape"),C(plan["latent_shape"])),Q("eq",Z("rem",origin,C(stride)),C(0)),
            Q("ge",Z("sub",left,origin),C(0)),Q("lt",Z("sub",left,origin),C(frames))),
            Z("sub",left,origin),"exact-signed-emitting-latent-origin-and-local-frame-incidence")),
        ("recipe",G(spec,"/recipe")),
        ("left",frame_ref(left)),("right",frame_ref(right)),
        ("replayLeft",step(C({"numerator":0,"denominator":1}))),
        ("replayRight",step(C({"numerator":1,"denominator":1}))),
        ("sample",step(offset)),
        ("bound",Require(Both(*[Both(Q("eq",G(output,"/schema"),C("asterion.planar-learned-subframe-sample/1")),
            Q("eq",G(output,"/authority"),authority),Q("eq",G(output,"/localFrame"),local),
            Q("eq",G(output,"/conventionalRepeatAuthorized"),C(False))) for output in (zero,one,sample)],
            Q("eq",G(zero,"/offset"),C({"numerator":0,"denominator":1})),Q("eq",G(one,"/offset"),C({"numerator":1,"denominator":1})),
            Q("eq",G(sample,"/offset"),offset),Q("ne",G(sample,"/phaseFeatureDigest"),G(zero,"/phaseFeatureDigest")),
            Q("ne",G(sample,"/phaseFeatureDigest"),G(one,"/phaseFeatureDigest"))),C(True),
            "same-current-sealed-learned-field-at-actual-distinct-phase-and-identical-frozen-recipe")),
        ("measured",G(native_invocation(namespace,observer,R(left=V("left"),right=V("right"),
            replayLeft=G(zero,"/raster"),replayRight=G(one,"/raster"),sample=G(sample,"/raster"),fraction=offset)),"/result")),
        ("time",{"op":"rational","value":delay,"scale":R(numerator=Z("add",Z("mul",left,offset_d),offset_n),denominator=offset_d)}),
    ],R(schema=C("asterion.planar-learned-subframe-result/1"),state=G(V("measured"),"/state"),sourcePin=V("pin"),phaseAuthority=authority,
        leftFrame=left,rightFrame=right,exactTime=V("time"),
        raster=T(G(V("measured"),"/passed"),G(sample,"/raster"),C(None)),observation=V("measured"),
        learnedContinuousTrajectoryProved=C(False),conventionalRepeatAuthorized=C(False)))
    return Program(body,functions)
