"""Native 2D animation with an authenticated global window clock."""
from __future__ import annotations

import math
from ..knowledge_providers import (At, Both, C, Call, Concat, Filter, Fold, G, I, L, Len, List, Map, Merge, Program, Q, R, Range, Require, T, V, Z)
from .artwork_motion_native import artwork_plan
from .contracts import OwnedFault
from .production_native import native_invocation, native_result, scoped_request
from .visual_tiling_native import _request


def animation_window_policy(value, extent, factor):
    sizes = ("maximumFrames","overlapFrames","maximumEncodedFrameBytes")
    errors = ("maximumOverlapRms","maximumOverlapAbsolute")
    if not isinstance(value,dict) or set(value)!=set(sizes+errors) or any(type(value[k]) is not int or value[k]<=0 for k in sizes):
        raise OwnedFault("invalid_resource_profile","Long planar animation needs actual window, overlap and output limits")
    if (value["maximumFrames"]<extent[0] or value["maximumFrames"]>=2**32-1
            or not 0<value["overlapFrames"]<extent[0] or any(n%factor for n in (extent[0],value["overlapFrames"]))):
        raise OwnedFault("invalid_resource_profile","The temporal overlap must coincide with the owned codec's latent clock")
    if any(type(value[k]) not in (int,float) or not math.isfinite(value[k]) or not 0<=value[k]<=2 for k in errors):
        raise OwnedFault("invalid_resource_profile","Actual frame overlap error needs calibrated signed-unit bounds")
    return dict(value)


def window_program(namespace, plan, entries, functions):
    required={"context","source_decode","source_codec","edit_localization","flow","flow_source","codec","retain_animation_window","export_animation_windows","export_animation_windows_mov","artwork_cycle_stage","animation_latent_decode"}
    if not required<=entries.keys():
        raise OwnedFault("incomplete_plan","Long planar animation needs learned temporal, reference retention and actual conventional codecs")
    ctx, state = V("taskContext"),V("state")
    captured=I("/request")
    prior=G(ctx,"/continuation",C(None))
    first=Q("eq",prior,C(None))
    request=Merge(C(plan["request_defaults"]),captured)
    policy=plan["animation_windows"];factor=plan["codec_factor"]
    frames,height,width=plan["extent"]
    channels=plan["artwork_profile"]["channels"]
    area=width*height
    latent=plan["latent_shape"];overlap=policy["overlapFrames"]
    invoke=lambda name,values:G(native_invocation(namespace,entries[name],values),"/result")
    define=lambda name,args,body:functions.update({"planarTask."+name:{"parameters":args,"body":body}})
    call=lambda name,*args:Call("planarTask."+name,*args)
    scope={"op":"digest","domain":"owned-planar-animation-task/v1","value":R(entry=G(ctx,"/entry"),request=request,
        context=G(ctx,"/context"),pins=G(ctx,"/pins"),dependencies=G(ctx,"/dependencyFingerprints"),
        numericPolicy=G(ctx,"/numericPolicy"),policy=C(policy))}
    defer=V("captured")
    mov=Q("eq",G(defer,"/outputFormat"),C("mov"))
    clock_max=T(mov,C(2**32-1),C(65535))
    shape=C([height,width])
    maximum_latent_bytes=math.prod(latent)*32+512
    native_region=G(V("edit"),"/region")
    define("prior-sequence",["edit","total","delay","artwork"],L([
        ("history",Call("animation.source-state",V("edit"))),
        ("motion",Call("animation.source-motion",V("edit"))),
        ("basis",Require(Both(Q("eq",G(V("history"),"/schema"),C("asterion.native-planar-animation-source/1")),
            Q("eq",G(V("history"),"/operation"),C(plan["operation"])),G(V("history"),"/motionBound"),
            Q("eq",G(V("history"),"/frameCount"),V("total")),Q("eq",G(V("history"),"/delay"),V("delay")),
            Q("eq",G(V("history"),"/extent"),shape),
            Q("eq",G(V("history"),"/sourceSha256"),G(V("artwork"),"/sourceSha256")),
            Q("eq",Len(G(V("history"),"/editable")),C(area)),Q("eq",Len(G(V("history"),"/basisEditable")),C(area)),
            Q("eq",G(native_region,"/shape"),shape),Q("eq",Len(G(native_region,"/values")),C(area)),
            Q("gt",Len(G(V("edit"),"/kinematicTargets",C([]))),C(0)),
            Q("ge",G(V("edit"),"/firstFrame"),C(0)),Q("le",G(V("edit"),"/lastFrameExclusive"),V("total")),
            Q("lt",G(V("edit"),"/firstFrame"),G(V("edit"),"/lastFrameExclusive")),
            Q("eq",Z("rem",G(V("edit"),"/firstFrame"),C(1)),C(0)),
            Q("eq",Z("rem",G(V("edit"),"/lastFrameExclusive"),C(1)),C(0)),
            Q("ne",V("motion"),C(None)),G(V("motion"),"/solved/converged"),
            Q("eq",Len(G(V("motion"),"/solved/frames")),Z("add",V("total"),C(1)))),
            V("history"),"signed-long-planar-parent-with-exact-canvas-clock-source-and-nonempty-edit")),
        ("windows",G(V("basis"),"/nativeWindows")),
        ("end",Fold(V("windows"),C(0),Require(Both(Q("eq",G(V("window"),"/firstFrame"),V("acc")),
            Q("gt",G(V("window"),"/frameCount"),C(0)),Q("le",G(V("window"),"/frameCount"),C(frames)),
            Q("ne",G(V("window"),"/id",C(None)),C(None)),Q("ne",G(V("window"),"/sampleDigest",C(None)),C(None)),
            Q("ne",G(V("window"),"/latentClock/byteRange",C(None)),C(None))),
            Z("add",V("acc"),G(V("window"),"/frameCount")),"complete-contiguous-native-parent-window-chain"),"window")),
        ("coverage",Require(Q("eq",V("end"),V("total")),C(True),"complete-signed-parent-window-coverage")),
    ],R(source=G(V("edit"),"/source"),oldBoundary=Call("animation.motion-boundary",V("motion"),G(V("basis"),"/sourceSha256")),
        oldSolved=R(converged=C(True),frames=Map(G(V("motion"),"/solved/frames"),
            R(points=G(V("item"),"/points"),velocity=G(V("item"),"/velocity")))),
        physical=Q("ne",G(V("motion"),"/solved/nativeMechanicalCycle",C(None)),C(None)),
        physicalLoads=G(V("motion"),"/solved/physicalCorrection/loads",C(None)),artwork=G(V("motion"),"/artwork"),kinematicControls=G(V("basis"),"/kinematicControls"),basisEditable=G(V("basis"),"/basisEditable"),
        editable=Map(Range(C(0),C(area)),Both(At(G(V("basis"),"/editable"),V("item")),
            At(G(V("artwork"),"/locality/editable"),V("item")))),windows=V("windows"))))

    parent=V("predecessor")
    window=V("window")
    pinned=G(parent,"/source")
    resource=G(window,"/id")
    request_at=lambda operation,**fields: {"op":"native.query","request":scoped_request(pinned,operation=C(operation),id=resource,**fields)}
    define("retained-window-latent",["predecessor","window","origin"],L([
        ("info",G(request_at("resourceInfo"),"/info")),
        ("byteRange",G(window,"/latentClock/byteRange")),
        ("start",At(V("byteRange"),C(0))),("end",At(V("byteRange"),C(1))),
        ("extent",Require(Both(Q("eq",G(V("info"),"/sha256"),G(window,"/sha256")),
            Q("eq",G(V("info"),"/mime"),C("application/json")),
            Q("eq",Len(V("byteRange")),C(2)),Q("ge",V("start"),C(0)),Q("lt",V("start"),V("end")),
            Q("le",V("end"),G(V("info"),"/size")),
            Q("le",Z("sub",V("end"),V("start")),C(maximum_latent_bytes)),
            Q("eq",G(window,"/latentClock/originFrame"),V("origin")),Q("eq",G(window,"/latentClock/codecFactor"),C(factor)),
            Q("eq",G(window,"/latentClock/shape"),C(latent))),
            Z("sub",V("end"),V("start")),"actual-pinned-native-latent-range-and-codec-clock")),
        ("chunks",Z("div",Z("add",V("extent"),C((1<<16)-1)),C(1<<16))),
        ("bytes",Fold(Range(C(0),V("chunks")),C({"nativeBytes":[]}),L([
            ("low",Z("add",V("start"),Z("mul",V("chunk"),C(1<<16)))),
            ("limit",Z("add",V("low"),C(1<<16))),
            ("high",T(Q("lt",V("limit"),V("end")),V("limit"),V("end"))),
            ("page",request_at("readResource",start=V("low"),end=V("high"))),
            ("checked",Require(Both(Q("eq",G(V("page"),"/resource"),resource),Q("eq",G(V("page"),"/sha256"),G(window,"/sha256")),
                Q("eq",G(V("page"),"/revision"),G(pinned,"/revision")),Q("eq",G(V("page"),"/namespace"),G(pinned,"/namespace")),
                Q("eq",G(V("page"),"/start"),V("low")),Q("eq",G(V("page"),"/end"),V("high")),
                Q("eq",{"op":"bytes.length","bytes":G(V("page"),"/bytes")},Z("sub",V("high"),V("low")))),
                G(V("page"),"/bytes"),"verified-exact-native-latent-page")),
        ],{"op":"bytes.concat","args":[V("acc"),V("checked")]}),"chunk")),
        ("latent",G(invoke("animation_latent_decode",R(bytes=V("bytes"))),"/value"))
    ],Require(Both(Q("eq",G(V("latent"),"/schema"),C("asterion.animation-window-latent/1")),
        Q("eq",G(V("latent"),"/originFrame"),V("origin")),Q("eq",G(V("latent"),"/codecFactor"),C(factor)),
        Q("eq",G(V("latent"),"/shape"),C(latent)),Q("eq",Len(G(V("latent"),"/values")),C(math.prod(latent)))),
        R(shape=C(latent),values=G(V("latent"),"/values")),"decoded-production-latent-belongs-to-the-signed-window")))
    define("initialize",["captured"],L([
        ("total",Require(Both(Q("gt",G(defer,"/frameCount"),C(0)),Q("le",G(defer,"/frameCount"),C(policy["maximumFrames"])),
            Q("in",G(defer,"/outputFormat"),C(["apng","mov"])),Q("in",G(defer,"/playback",C("auto")),C(["auto","once","repeat"])),
            T(Q("eq",G(defer,"/playback",C("auto")),C("repeat")),Both(Q("eq",mov,C(False)),
                Q("gt",Len(G(defer,"/motionSources",C([]))),C(0))),C(True))),
            G(defer,"/frameCount"),"bounded-planar-export-and-explicit-repeat-requires-APNG-with-Motion-evidence")),
        ("delay",{"op":"rational","value":G(defer,"/duration"),"scale":R(numerator=C(1),denominator=V("total"))}),
        ("time",Require(Both(Q("gt",G(V("delay"),"/numerator"),C(0)),Q("le",G(V("delay"),"/numerator"),clock_max),
            Q("le",G(V("delay"),"/denominator"),clock_max)),V("delay"),"exact-admitted-animation-frame-interval")),
        ("encoded",invoke("context",R(text=G(defer,"/instruction")))),
        ("sources",G(defer,"/nativeInputs/source",C([]))),
        ("artwork",T(Q("eq",Len(V("sources")),C(0)),C(None),L([
            ("handle",At(Require(Q("eq",Len(V("sources")),C(1)),V("sources"),"one-original-planar-animation-source"),C(0))),
            ("resource",Call("read_resource",V("handle"))),
            ("decoded",invoke("source_decode",R(bytes=G(V("resource"),"/bytes")))),
            ("local",G(invoke("edit_localization",R(image=G(V("decoded"),"/pixels"),native=G(V("encoded"),"/context"),
                native_mask=G(V("encoded"),"/mask"))),"/outputs")),
            ("locality",Call("visual.locality",V("local"),G(defer,"/nativeProtection",C(None))))],
            R(pixels=G(V("decoded"),"/pixels"),sha256=G(V("decoded"),"/sourceSha256"),locality=V("locality"),source=V("handle"),
                handle=V("handle"), sourceSha256=G(V("decoded"),"/sourceSha256"))))),
        ("edit",G(defer,"/nativeAnimationCorrection",C(None))),
        ("predecessor",T(Q("eq",V("edit"),C(None)),C(None),
            call("prior-sequence",V("edit"),V("total"),V("time"),
                Require(Both(Q("ne",V("artwork"),C(None)),Q("gt",Len(G(defer,"/motionSources",C([]))),C(0))),
                    V("artwork"),"long-correction-requires-original-artwork-and-live-pinned-Motion")))),
        ("basisEditable",T(Q("eq",parent,C(None)),G(V("artwork"),"/locality/editable",C(None)),G(parent,"/basisEditable"))),
        ("pendingMotion",T(Q("eq",Len(G(defer,"/motionSources",C([]))),C(0)),C(None),L([
            ("source_state",Require(Q("ne",V("artwork"),C(None)),V("artwork"),"actual-source-artwork-for-long-Motion-consumption")),
            ("original_encoded",V("encoded")),
            ("motionRequest",T(Q("eq",parent,C(None)),defer,Merge(defer,R(nativeArtwork=G(parent,"/artwork"))))),
        ],artwork_plan(namespace,plan,entries,V("motionRequest"),G(parent,"/kinematicControls",C([])))))),
        ("physical",G(V("pendingMotion"),"/physical",C(False))),
        ("targetScope",T(Q("eq",parent,C(None)),C(True),
            Require(Both(Q("eq",V("physical"),G(parent,"/physical")),
                T(V("physical"),Q("eq",Q("eq",Len(G(parent,"/kinematicControls")),C(0)),
                    Q("eq",G(parent,"/physicalLoads"),C(None))),C(True))),C(True),
                "same-native-physical-path-and-complete-signed-prior-actuator-loads"))),
        ("targets",T(Q("eq",parent,C(None)),C([]),
            Call("artwork.correction-targets",G(V("pendingMotion"),"/artwork"),G(V("pendingMotion"),"/sampled"),
                G(V("pendingMotion"),"/controls"),V("edit"),G(parent,"/kinematicControls")))),
        ("loads",T(Both(V("physical"),Q("ne",parent,C(None))),
            Call("artwork.prepare-physical-correction-loads",G(V("pendingMotion"),"/artwork"),G(V("pendingMotion"),"/sampled"),
                V("targets"),V("edit"),G(parent,"/oldSolved"),G(parent,"/physicalLoads")),C(None))),
        ("physicalPlan",T(V("physical"),Call("artwork.dynamic-plan-with-loads",G(V("pendingMotion"),"/artwork"),
            G(V("pendingMotion"),"/sampled"),G(V("pendingMotion"),"/receiver"),V("loads")),C(None))),
    ],R(schema=C("asterion.planar-window-state/5"),total=V("total"),offset=C(0),delay=V("time"),
        encoded=V("encoded"),artwork=V("artwork"),motion=C(None),basisEditable=V("basisEditable"),
        predecessor=parent,edit=V("edit"),targets=V("targets"),
        pendingMotion=V("pendingMotion"),physicalPlan=V("physicalPlan"),shooting=C(None),
        solveFrames=C([]),mechanicalFailure=C(None),
        initialCompletion=C(None),initialInspection=C(None),
        anchor=C(None),nativeTail=C(None),journal=C([]),nativeWindows=C([]),overlaps=C([]),corrections=C([]))))
    def commit_planar_solve(solved):
        pending=G(state,"/pendingMotion")
        return T(G(solved,"/converged"),L([
            ("nextMotion",Call("artwork.finish-setup",pending,solved,G(defer,"/nativeConstruction",C(None)),G(state,"/encoded"))),
            ("boundary",T(Q("eq",G(state,"/predecessor"),C(None)),C(True),
                Call("animation.check-kinematic",Call("animation.motion-boundary",V("nextMotion"),G(state,"/artwork/sourceSha256")),
                    G(state,"/predecessor/oldBoundary"),G(state,"/edit")))),
            ("parent",G(state,"/predecessor")),
            ("retainedParent",T(Q("eq",V("parent"),C(None)),C(None),R(source=G(V("parent"),"/source"),
                oldSolved=G(V("parent"),"/oldSolved"),editable=G(V("parent"),"/editable"),windows=G(V("parent"),"/windows")))),
        ],Merge(state,R(pendingMotion=C(None),physicalPlan=C(None),shooting=C(None),solveFrames=C([]),targets=C([]),
            motion=V("nextMotion"),predecessor=V("retainedParent")))),
            Merge(state,R(mechanicalFailure=R(state=C("unclosed-planar-trajectory"),result=solved))))
    define("prepare-next-physical-stage",["state","captured"],L([
        ("setup",G(state,"/physicalPlan")),("pending",G(state,"/pendingMotion")),
        ("trial",invoke("artwork_cycle_stage",Merge(G(V("setup"),"/cycleInput"),R(frontier=G(state,"/shooting")))))],
        T(Q("eq",G(V("trial"),"/state"),C("completed")),L([
            ("actual",Call("artwork.dynamic-realize",G(V("pending"),"/artwork"),G(V("pending"),"/sampled"),
                G(V("setup"),"/constraints"),G(V("trial"),"/solution"))),
            ("solved",T(Both(G(V("actual"),"/converged"),Q("ne",G(V("setup"),"/loads"),C(None))),
                Call("artwork.verify-physical-correction",G(V("pending"),"/artwork"),G(state,"/targets"),
                    V("actual"),G(V("setup"),"/loads")),V("actual")))],commit_planar_solve(V("solved"))),
            Merge(state,R(shooting=G(V("trial"),"/frontier"))))))
    define("prepare-next-motion-frame",["state","captured"],L([
        ("pending",G(state,"/pendingMotion")),
        ("frontier",G(state,"/solveFrames")),
        ("index",Len(V("frontier"))),
        ("clocks",G(V("pending"),"/sampled/times"))],
        T(Q("eq",V("index"),Len(V("clocks"))),L([
            ("solved",Call("artwork.finish-frames",G(V("pending"),"/sampled"),V("frontier"),G(state,"/targets")))],
            commit_planar_solve(V("solved"))),
            L([("frame",Call("artwork.frame-with-targets",G(V("pending"),"/artwork"),G(V("pending"),"/sampled/fields"),V("index"),G(state,"/targets")))],
                Merge(state,R(solveFrames=Concat(V("frontier"),List(V("frame"))),
                    mechanicalFailure=T(G(V("frame"),"/converged"),C(None),
                        R(state=C("unresolved-planar-motion-frame"),index=V("index"),result=V("frame")))))))))
    motion=G(state,"/motion")
    has_motion=Q("ne",motion,C(None))
    first_completion=R(shape=C([1,channels,1,height,width]),values=Map(Range(C(0),C(channels*area)),
        At(G(V("covered"),"/values"),Z("add",Z("mul",Z("div",V("item"),C(area)),C(frames*area)),Z("rem",V("item"),C(area))))))
    define("step",["state","captured","scope"],L([
        ("first",Q("eq",G(state,"/offset"),C(0))),
        ("origin",T(V("first"),C(0),Z("sub",G(state,"/offset"),C(overlap)))),
        ("predecessor",G(state,"/predecessor")),
        ("correcting",Q("ne",parent,C(None))),
        ("parentWindow",T(V("correcting"),L([
            ("matching",Filter(G(parent,"/windows"),Q("eq",G(V("item"),"/firstFrame"),G(state,"/offset"))))],
            At(Require(Q("eq",Len(V("matching")),C(1)),V("matching"),"exact-native-parent-window-at-frontier"),C(0))),C(None))),
        ("latent",T(V("correcting"),call("retained-window-latent",parent,V("parentWindow"),V("origin")),L([
            ("condition",Call("construction.context",R(nativeConstruction=G(defer,"/nativeConstruction",C(None)),
                temporalWindow=R(origin=V("origin"),total=G(state,"/total"),window=C(frames),overlap=C(overlap),
                    delay=G(state,"/delay"),first=V("first"),source=G(state,"/artwork/sha256",C(None)),
                    motionConstruction=G(state,"/motion/nativeState",C(None)),
                    retainedAnchorDigest={"op":"digest","domain":"owned-planar-temporal-anchor/v1","value":G(state,"/anchor")})),
                    T(has_motion,G(motion,"/context"),G(state,"/encoded/context")),
                    T(has_motion,G(motion,"/mask"),G(state,"/encoded/mask")))),
            ("noise",{"op":"random","seed":G(defer,"/seed"),"stream":"owned-global-planar-sequence-latent","distribution":"normal","shape":C(latent),
                "origin":List(C(0),C(0),Z("div",V("origin"),C(factor)),C(0),C(0)),
                "globalShape":C([*latent[:2],math.ceil((policy["maximumFrames"]+frames)/factor),*latent[3:]])}),
            ("reference",T(V("first"),G(state,"/artwork/pixels",C(None)),G(state,"/anchor"))),
            ("flow",R(state=V("noise"),native=G(V("condition"),"/context"),native_mask=G(V("condition"),"/mask"),time=C({"shape":[1],"values":[0.]}))),
            ("generated",T(Q("eq",V("reference"),C(None)),invoke("flow",V("flow")),
                invoke("flow_source",Merge(V("flow"),R(source=G(invoke("source_codec",R(media=V("reference"))),"/outputs/latent")))))),
        ],G(V("generated"),"/outputs/state")))),
        ("renderSource",T(Q("eq",G(state,"/artwork"),C(None)),C(None),Merge(G(state,"/artwork"),
            R(locality=Merge(G(state,"/artwork/locality"),R(editable=G(state,"/basisEditable"))))))),
        ("decoded",G(invoke("codec",R(latent=V("latent"))),"/outputs/media")),
        ("covered",T(Q("eq",V("renderSource"),C(None)),V("decoded"),Call("visual.preserve",V("decoded"),V("renderSource")))),
        ("editIntersectsProposal",T(V("correcting"),Both(Q("lt",V("origin"),G(state,"/edit/lastFrameExclusive")),
            Q("gt",Z("add",V("origin"),C(frames)),G(state,"/edit/firstFrame"))),C(True))),
        ("olderRaster",T(V("correcting"),Call("artwork.render-window",G(motion,"/artwork"),G(motion,"/sampled"),
            G(parent,"/oldSolved"),V("renderSource"),V("covered"),V("origin")),C(None))),
        ("rendered",T(has_motion,T(V("editIntersectsProposal"),Call("artwork.render-window",G(motion,"/artwork"),G(motion,"/sampled"),
            G(motion,"/solved"),V("renderSource"),V("covered"),V("origin")),V("olderRaster")),C(None))),
        ("correction",T(V("correcting"),R(priorProposal=G(V("olderRaster"),"/media"),
            firstFrame=G(state,"/edit/firstFrame"),lastFrameExclusive=G(state,"/edit/lastFrameExclusive"),
            region=G(state,"/edit/region"),editable=G(parent,"/editable"),
            windowFirstFrame=G(V("parentWindow"),"/firstFrame"),windowFrameCount=G(V("parentWindow"),"/frameCount"),
            priorSampleDigest=G(V("parentWindow"),"/sampleDigest")),C(None))),
        ("retained",invoke("retain_animation_window",R(media=R(proposal=T(has_motion,G(V("rendered"),"/media"),V("covered")),priorTail=G(state,"/nativeTail"),
            offset=G(state,"/offset"),totalFrames=G(state,"/total"),latent=V("latent"),correction=V("correction"))))),
        ("construction",Call("identity",C(namespace),G(defer,"/seed"),R(role=C("construction"),
            scope=R(operation=C(plan["operation"]),revision=G(defer,"/revision"),input=defer)))),
        ("outputs",Map(G(V("retained"),"/retained"),L([
            ("name",Concat(C("planar-frame-"),{"op":"digest","domain":"owned-planar-frame-journal-key/v1",
                "value":R(scope=V("scope"),index=G(V("item"),"/index"))})),
            ("artifact",Call("identity",C(namespace),G(defer,"/seed"),R(scope=V("scope"),name=V("name")))),
            ("journalName",Concat(C(namespace),C("@"),G(ctx,"/entry/revision"),C("/"),V("artifact")))],
            R(index=G(V("item"),"/index"),name=V("journalName"),id=V("artifact"),bytes=G(V("item"),"/bytes"),construction=V("construction"),
                mime=G(V("item"),"/mime"),sha256=G(V("item"),"/sha256"),filename=Concat(V("name"),C(".png")),taskArtifactName=V("journalName"))))),
        ("native",G(V("retained"),"/nativeWindow")),
        ("nativeName",Concat(C("planar-native-window-"),{"op":"digest","domain":"owned-planar-native-window-key/v1",
            "value":R(scope=V("scope"),first=G(V("native"),"/firstFrame"))})),
        ("nativeId",Call("identity",C(namespace),G(defer,"/seed"),R(scope=V("scope"),name=V("nativeName")))),
        ("nativeJournalName",Concat(C(namespace),C("@"),G(ctx,"/entry/revision"),C("/"),V("nativeId"))),
        ("nativeArtifact",R(id=V("nativeId"),construction=V("construction"),filename=Concat(V("nativeName"),C(".json")),
            taskArtifactName=V("nativeJournalName"),bytes=G(V("native"),"/bytes"),mime=G(V("native"),"/mime"),sha256=G(V("native"),"/sha256"))),
    ],R(state=Merge(state,R(offset=G(V("retained"),"/nextIndex"),nativeTail=G(V("retained"),"/nativeTail"),
        initialCompletion=T(Both(has_motion,V("first")),first_completion,G(state,"/initialCompletion")),
        initialInspection=T(Both(has_motion,V("first")),G(V("rendered"),"/inspection"),G(state,"/initialInspection")),
        anchor=G(V("retained"),"/anchor"),journal=Concat(G(state,"/journal"),Map(V("outputs"),
            R(index=G(V("item"),"/index"),name=G(V("item"),"/name"),sha256=G(V("item"),"/sha256"),duration=G(state,"/delay")))),
        nativeWindows=Concat(G(state,"/nativeWindows"),List(R(id=V("nativeId"),taskArtifactName=V("nativeJournalName"),
            firstFrame=G(V("native"),"/firstFrame"),frameCount=G(V("native"),"/frameCount"),sha256=G(V("native"),"/sha256"),
            sampleDigest=G(V("native"),"/sampleDigest"),latentClock=G(V("native"),"/latentClock")))),
        overlaps=Concat(G(state,"/overlaps"),List(G(V("retained"),"/overlapObservation"))),
        corrections=T(V("correcting"),Concat(G(state,"/corrections"),List(G(V("retained"),"/correctionObservation"))),G(state,"/corrections")))),
        artifacts=Concat(V("outputs"),List(V("nativeArtifact"))))))
    handles=G(ctx,"/artifacts/artifacts")
    prior_artifacts=G(ctx,"/nativeState/artifacts",C([]))
    bound=L([("matches",Filter(handles,Both(Q("eq",G(V("item"),"/name"),G(V("frame"),"/name")),
        Q("eq",G(V("item"),"/sha256"),G(V("frame"),"/sha256")))))],
        R(index=G(V("frame"),"/index"),duration=G(V("frame"),"/duration"),retained=At(Require(Q("eq",Len(V("matches")),C(1)),
            V("matches"),"actual-exact-task-retained-planar-frame"),C(0))))
    result=native_result("E04",namespace,plan,payload=R(width=C(width),height=C(height),frameCount=G(state,"/total"),
        native2D=C(True),complete=C(True),loop=G(V("loop"),"/repeat")),
        construction=R(frameJournal=G(state,"/journal"),nativeWindows=G(state,"/nativeWindows"),overlaps=G(state,"/overlaps"),
            extent=C([width,height]),delay=G(state,"/delay"),
            originalArtwork=G(state,"/artwork/source",C(None)),motionConstruction=motion,motionVerification=V("verified"),
            nativeRasterInspection=V("inspection"),acquisition=C(plan["acquisition"]),conventionalEncoding=G(V("encoded"),"/metadata"),
            animationSourceState=R(schema=C("asterion.native-planar-animation-source/1"),operation=C(plan["operation"]),motionBound=has_motion,
                frameCount=G(state,"/total"),delay=G(state,"/delay"),extent=shape,sourceSha256=G(state,"/artwork/sourceSha256",C(None)),
                basisEditable=G(state,"/basisEditable"),editable=T(Q("eq",G(state,"/predecessor"),C(None)),
                    G(state,"/basisEditable"),G(state,"/predecessor/editable")),
                nativeWindows=G(state,"/nativeWindows"),kinematicControls=G(motion,"/kinematicControls",C([])),
                correction=T(Q("eq",G(state,"/predecessor"),C(None)),C(None),R(source=G(state,"/predecessor/source"),
                    firstFrame=G(state,"/edit/firstFrame"),lastFrameExclusive=G(state,"/edit/lastFrameExclusive"),
                    regionDigest={"op":"digest","domain":"owned-planar-correction-region/v1","value":G(state,"/edit/region")},
                    observations=G(state,"/corrections"),nativeLatentsReused=C(True)))),
            bounds=C(policy),temporalAcceptance=C("pending"),playback=V("loop")),
        encoded=V("encoded"),format_=G(V("encoded"),"/format"),medium="media:animation")
    define("finish",["state","captured"],L([
        ("correctionCoverage",T(Q("eq",G(state,"/predecessor"),C(None)),C(True),
            Require(Q("eq",Len(G(state,"/corrections")),Len(G(state,"/nativeWindows"))),C(True),
                "every-published-native-window-is-checked-against-its-signed-parent"))),
        ("inspection",T(has_motion,R(start=G(state,"/initialInspection"),
            end=Call("artwork.render-terminal",G(motion,"/artwork"),G(motion,"/sampled"),G(motion,"/solved"),
                Merge(G(state,"/artwork"),R(locality=Merge(G(state,"/artwork/locality"),R(editable=G(state,"/basisEditable"))))),
                G(state,"/initialCompletion")),endpointIsPlaybackFrame=C(False)),C(None))),
        ("verified",T(has_motion,Call("motion.verify.artwork",motion,
            R(inspection=V("inspection"),frameJournal=G(state,"/journal")),
            R(namespace=C(namespace),revision=G(defer,"/revision"),operation=C(plan["operation"]))),C(None))),
        ("motionChecks",Require(T(has_motion,Both(G(V("verified"),"/complete"),G(V("verified"),"/coherent")),C(True)),
            C(True),"every-selected-Motion-verifies-the-actual-assembled-planar-trajectory")),
        ("closing",T(has_motion,L([
            ("states",G(motion,"/solved/frames")),
            ("initial",At(V("states"),C(0))),
            ("terminal",At(V("states"),Z("sub",Len(V("states")),C(1))))],
            Both(Q("eq",G(V("initial"),"/points"),G(V("terminal"),"/points")),
                 Q("eq",G(V("initial"),"/velocity"),G(V("terminal"),"/velocity")),
                 Q("eq",G(V("inspection"),"/start/inferredPixels"),C(0)),
                 Q("eq",G(V("inspection"),"/end/inferredPixels"),C(0)),
                 Q("eq",G(V("inspection"),"/start/protectedConflicts"),C(0)),
                 Q("eq",G(V("inspection"),"/end/protectedConflicts"),C(0)),
                 Q("eq",Map(G(V("inspection"),"/start/pixels"),G(V("item"),"/values")),
                     Map(G(V("inspection"),"/end/pixels"),G(V("item"),"/values"))))),C(False))),
        ("loop",Call("animation.loop",T(mov,C("once"),G(defer,"/playback",C("auto"))),V("closing"))),
        ("frameManifest",R(media=R(schema=C("asterion.native-animation-frames/1"),width=C(width),height=C(height),
            frames=Map(G(state,"/journal"),bound,"frame"),plays=T(G(V("loop"),"/repeat"),C(0),C(1))))),
        ("encoded",T(mov,invoke("export_animation_windows_mov",V("frameManifest")),invoke("export_animation_windows",V("frameManifest")))),
        ("final",_request(result,defer)),
    ],Merge(V("final"),R(artifacts=Concat(G(V("final"),"/artifacts"),prior_artifacts)))))
    next_state=G(V("step"),"/state")
    stage=L([("scope",scope),("captured",request),
        ("state",T(first,call("initialize",defer),Require(Both(Q("eq",G(prior,"/schema"),C("asterion.planar-animation-continuation/1")),
            Q("eq",G(prior,"/scope"),V("scope")),Q("eq",G(prior,"/planar/schema"),C("asterion.planar-window-state/5")),
            Q("eq",G(prior,"/planar/offset"),Len(G(prior,"/planar/journal"))),
            T(Q("eq",G(prior,"/planar/pendingMotion"),C(None)),Q("eq",Len(G(prior,"/planar/solveFrames")),C(0)),
                Both(Q("eq",G(prior,"/planar/offset"),C(0)),
                    Q("le",Len(G(prior,"/planar/solveFrames")),Len(G(prior,"/planar/pendingMotion/sampled/times")))))),
            G(prior,"/planar"),"actual-authenticated-planar-animation-lineage"))),
        ("done",Q("eq",G(state,"/offset"),G(state,"/total"))),
        ("preflight",Q("ne",G(state,"/pendingMotion"),C(None))),
        ("physical",Q("ne",G(state,"/physicalPlan"),C(None))),
        ("step",T(first,R(state=state,artifacts=C([])),T(V("done"),R(state=state,artifacts=C([])),
            T(V("preflight"),R(state=T(V("physical"),call("prepare-next-physical-stage",state,defer),
                call("prepare-next-motion-frame",state,defer)),artifacts=C([])),
                call("step",state,defer,V("scope")))))),
        ("failure",G(next_state,"/mechanicalFailure")),
        ("result",T(V("done"),call("finish",state,defer),R(
            state=T(Q("eq",V("failure"),C(None)),C("planar-animation-in-progress"),C("planar-motion-unresolved")),
            mechanicalFailure=V("failure"),completedFrames=G(next_state,"/offset"),totalFrames=G(state,"/total"),
            completedMotionFrames=T(Q("eq",G(next_state,"/pendingMotion"),C(None)),Len(G(next_state,"/motion/solved/frames",C([]))),
                Len(G(next_state,"/shooting/replay/frames",G(next_state,"/solveFrames")))),
            completedShootingIterations=Len(G(next_state,"/shooting/trace",G(next_state,"/motion/solved/nativeMechanicalCycle/trace",C([])))),
            artifacts=Concat(prior_artifacts,G(V("step"),"/artifacts")),outputs=C([]),objects=C([]))))],
        R(protocol=C("asterion.continuation/1"),status=T(Q("ne",V("failure"),C(None)),C("failed"),T(V("done"),C("completed"),C("yielded"))),
            phase=T(V("done"),T(mov,C("assembled-planar-MOV"),C("assembled-planar-APNG")),T(first,C("retained-source-artwork-and-clock"),
                T(V("preflight"),T(Q("eq",G(next_state,"/pendingMotion"),C(None)),C("retained-planar-Motion-trajectory"),
                    T(V("physical"),T(Q("eq",G(next_state,"/shooting/replay",C(None)),C(None)),C("retained-native-planar-shooting-iterate"),
                        C("retained-native-planar-verified-interval")),C("retained-native-planar-motion-frame"))),
                    C("retained-native-temporal-window")))),
            nativeState=V("result"),continuation=T(Both(Q("eq",V("failure"),C(None)),Q("eq",V("done"),C(False))),
                R(schema=C("asterion.planar-animation-continuation/1"),scope=V("scope"),planar=next_state),C(None)),
            retainedArtifacts=Map(handles,G(V("item"),"/artifact"))))
    authentic=Both(Q("eq",I("/protocol"),C("asterion.continuation/1")),Q("eq",G(ctx,"/protocol"),C("asterion.task-context/1")),
        Q("eq",G(ctx,"/authenticated"),C(True)),Q("eq",G(ctx,"/entry/mechanism"),C(plan["mechanism_identity"])),
        Q("eq",G(ctx,"/entry/namespace"),C(namespace)),Q("eq",G(ctx,"/entry/revision"),G(captured,"/revision")),
        Q("eq",G(ctx,"/request"),captured),Q("eq",G(ctx,"/context"),I("/context")),
        *[Q("eq",G(ctx,"/task/"+key),I("/task/"+key)) for key in ("id","stage","idempotenceKey")])
    return Program(L([("taskContext",{"op":"native.query","request":C({"operation":"taskContext"})})],
        Require(authentic,stage,"live-host-authenticated-planar-animation-task")),functions)
