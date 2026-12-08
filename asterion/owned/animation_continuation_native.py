"""Standalone learned 2D animation with an authenticated global window clock."""
from __future__ import annotations

import math
from ..knowledge_providers import (At, Both, C, Call, Concat, Filter, G, I, L, Len, List, Map, Merge, Program, Q, R, Require, T, V, Z)
from .contracts import OwnedFault
from .production_native import native_invocation, native_result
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
    required={"context","source_decode","source_codec","edit_localization","flow","flow_source","codec","retain_animation_window","export_animation_windows"}
    if not required<=entries.keys():
        raise OwnedFault("incomplete_plan","Long planar animation needs learned temporal, reference retention and actual conventional codecs")
    ctx, state = V("taskContext"),V("state")
    captured=I("/request")
    prior=G(ctx,"/continuation",C(None))
    first=Q("eq",prior,C(None))
    request=Merge(C(plan["request_defaults"]),captured)
    policy=plan["animation_windows"];factor=plan["codec_factor"]
    frames,height,width=plan["extent"]
    latent=plan["latent_shape"];overlap=policy["overlapFrames"]
    invoke=lambda name,values:G(native_invocation(namespace,entries[name],values),"/result")
    define=lambda name,args,body:functions.update({"planarTask."+name:{"parameters":args,"body":body}})
    call=lambda name,*args:Call("planarTask."+name,*args)
    scope={"op":"digest","domain":"owned-planar-animation-task/v1","value":R(entry=G(ctx,"/entry"),request=request,
        context=G(ctx,"/context"),pins=G(ctx,"/pins"),dependencies=G(ctx,"/dependencyFingerprints"),
        numericPolicy=G(ctx,"/numericPolicy"),policy=C(policy))}
    defer=V("captured")
    define("initialize",["captured"],L([
        ("total",Require(Both(Q("gt",G(defer,"/frameCount"),C(0)),Q("le",G(defer,"/frameCount"),C(policy["maximumFrames"])),
            Q("eq",Len(G(defer,"/motionSources",C([]))),C(0)),Q("eq",G(defer,"/nativeAnimationCorrection",C(None)),C(None)),
            Q("eq",G(defer,"/outputFormat"),C("apng")),Q("in",G(defer,"/playback",C("auto")),C(["auto","once"]))),
            G(defer,"/frameCount"),"standalone-image-native-bounded-animation-and-admitted-APNG-output")),
        ("delay",{"op":"rational","value":G(defer,"/duration"),"scale":R(numerator=C(1),denominator=V("total"))}),
        ("time",Require(Both(Q("gt",G(V("delay"),"/numerator"),C(0)),Q("le",G(V("delay"),"/numerator"),C(65535)),
            Q("le",G(V("delay"),"/denominator"),C(65535))),V("delay"),"exact-admitted-APNG-frame-interval")),
        ("encoded",invoke("context",R(text=G(defer,"/instruction")))),
        ("sources",G(defer,"/nativeInputs/source",C([]))),
        ("artwork",T(Q("eq",Len(V("sources")),C(0)),C(None),L([
            ("handle",At(Require(Q("eq",Len(V("sources")),C(1)),V("sources"),"one-original-planar-animation-source"),C(0))),
            ("resource",Call("read_resource",V("handle"))),
            ("decoded",invoke("source_decode",R(bytes=G(V("resource"),"/bytes")))),
            ("local",G(invoke("edit_localization",R(image=G(V("decoded"),"/pixels"),native=G(V("encoded"),"/context"),
                native_mask=G(V("encoded"),"/mask"))),"/outputs")),
            ("locality",Call("visual.locality",V("local"),G(defer,"/nativeProtection",C(None))))],
            R(pixels=G(V("decoded"),"/pixels"),sha256=G(V("decoded"),"/sourceSha256"),locality=V("locality"),source=V("handle"))))),
    ],R(schema=C("asterion.planar-window-state/1"),total=V("total"),offset=C(0),delay=V("time"),
        encoded=V("encoded"),artwork=V("artwork"),anchor=C(None),nativeTail=C(None),journal=C([]),nativeWindows=C([]),overlaps=C([]))))
    define("step",["state","captured","scope"],L([
        ("first",Q("eq",G(state,"/offset"),C(0))),
        ("origin",T(V("first"),C(0),Z("sub",G(state,"/offset"),C(overlap)))),
        ("condition",Call("construction.context",R(nativeConstruction=G(defer,"/nativeConstruction",C(None)),
            temporalWindow=R(origin=V("origin"),total=G(state,"/total"),window=C(frames),overlap=C(overlap),
                delay=G(state,"/delay"),first=V("first"),source=G(state,"/artwork/sha256",C(None)),
                retainedAnchorDigest={"op":"digest","domain":"owned-planar-temporal-anchor/v1","value":G(state,"/anchor")})),
                G(state,"/encoded/context"),G(state,"/encoded/mask"))),
        ("noise",{"op":"random","seed":G(defer,"/seed"),"stream":"owned-global-planar-sequence-latent","distribution":"normal","shape":C(latent),
            "origin":List(C(0),C(0),Z("div",V("origin"),C(factor)),C(0),C(0)),
            "globalShape":C([*latent[:2],math.ceil((policy["maximumFrames"]+frames)/factor),*latent[3:]])}),
        ("reference",T(V("first"),G(state,"/artwork/pixels",C(None)),G(state,"/anchor"))),
        ("flow",R(state=V("noise"),native=G(V("condition"),"/context"),native_mask=G(V("condition"),"/mask"),time=C({"shape":[1],"values":[0.]}))),
        ("result",T(Q("eq",V("reference"),C(None)),invoke("flow",V("flow")),
            invoke("flow_source",Merge(V("flow"),R(source=G(invoke("source_codec",R(media=V("reference"))),"/outputs/latent")))))),
        ("decoded",G(invoke("codec",R(latent=G(V("result"),"/outputs/state"))),"/outputs/media")),
        ("covered",T(Q("eq",G(state,"/artwork"),C(None)),V("decoded"),Call("visual.preserve",V("decoded"),G(state,"/artwork")))),
        ("retained",invoke("retain_animation_window",R(media=R(proposal=V("covered"),priorTail=G(state,"/nativeTail"),
            offset=G(state,"/offset"),totalFrames=G(state,"/total"))))),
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
        anchor=G(V("retained"),"/anchor"),journal=Concat(G(state,"/journal"),Map(V("outputs"),
            R(index=G(V("item"),"/index"),name=G(V("item"),"/name"),sha256=G(V("item"),"/sha256"),duration=G(state,"/delay")))),
        nativeWindows=Concat(G(state,"/nativeWindows"),List(R(id=V("nativeId"),taskArtifactName=V("nativeJournalName"),
            firstFrame=G(V("native"),"/firstFrame"),frameCount=G(V("native"),"/frameCount"),sha256=G(V("native"),"/sha256")))),
        overlaps=Concat(G(state,"/overlaps"),List(G(V("retained"),"/overlapObservation"))))),
        artifacts=Concat(V("outputs"),List(V("nativeArtifact"))))))
    handles=G(ctx,"/artifacts/artifacts")
    prior_artifacts=G(ctx,"/nativeState/artifacts",C([]))
    bound=L([("matches",Filter(handles,Both(Q("eq",G(V("item"),"/name"),G(V("frame"),"/name")),
        Q("eq",G(V("item"),"/sha256"),G(V("frame"),"/sha256")))))],
        R(index=G(V("frame"),"/index"),duration=G(V("frame"),"/duration"),retained=At(Require(Q("eq",Len(V("matches")),C(1)),
            V("matches"),"actual-exact-task-retained-planar-frame"),C(0))))
    result=native_result("E04",namespace,plan,payload=R(width=C(width),height=C(height),frameCount=G(state,"/total"),
        native2D=C(True),complete=C(True),loop=C(False)),
        construction=R(frameJournal=G(state,"/journal"),nativeWindows=G(state,"/nativeWindows"),overlaps=G(state,"/overlaps"),
            extent=C([width,height]),delay=G(state,"/delay"),
            originalArtwork=G(state,"/artwork/source",C(None)),acquisition=C(plan["acquisition"]),conventionalEncoding=G(V("encoded"),"/metadata"),
            bounds=C(policy),temporalAcceptance=C("pending"),loopClosure=C("not-requested-or-admitted")),
        encoded=V("encoded"),format_="apng",medium="media:animation")
    define("finish",["state","captured"],L([
        ("encoded",invoke("export_animation_windows",R(media=R(schema=C("asterion.native-animation-frames/1"),width=C(width),height=C(height),
            frames=Map(G(state,"/journal"),bound,"frame"),plays=C(1))))),
        ("final",_request(result,defer)),
    ],Merge(V("final"),R(artifacts=Concat(G(V("final"),"/artifacts"),prior_artifacts)))))
    stage=L([("scope",scope),("captured",request),
        ("state",T(first,call("initialize",defer),Require(Both(Q("eq",G(prior,"/schema"),C("asterion.planar-animation-continuation/1")),
            Q("eq",G(prior,"/scope"),V("scope")),Q("eq",G(prior,"/planar/schema"),C("asterion.planar-window-state/1")),
            Q("eq",G(prior,"/planar/offset"),Len(G(prior,"/planar/journal")))),G(prior,"/planar"),"actual-authenticated-planar-animation-lineage"))),
        ("done",Q("eq",G(state,"/offset"),G(state,"/total"))),
        ("step",T(first,R(state=state,artifacts=C([])),T(V("done"),R(state=state,artifacts=C([])),
            call("step",state,defer,V("scope"))))),
        ("result",T(V("done"),call("finish",state,defer),R(state=C("planar-animation-in-progress"),
            completedFrames=G(V("step"),"/state/offset"),totalFrames=G(state,"/total"),
            artifacts=Concat(prior_artifacts,G(V("step"),"/artifacts")),outputs=C([]),objects=C([]))))],
        R(protocol=C("asterion.continuation/1"),status=T(V("done"),C("completed"),C("yielded")),
            phase=T(V("done"),C("assembled-planar-APNG"),T(first,C("retained-source-artwork-and-clock"),C("retained-native-temporal-window"))),
            nativeState=V("result"),continuation=T(V("done"),C(None),R(schema=C("asterion.planar-animation-continuation/1"),
                scope=V("scope"),planar=G(V("step"),"/state"))),retainedArtifacts=Map(handles,G(V("item"),"/artifact"))))
    authentic=Both(Q("eq",I("/protocol"),C("asterion.continuation/1")),Q("eq",G(ctx,"/protocol"),C("asterion.task-context/1")),
        Q("eq",G(ctx,"/authenticated"),C(True)),Q("eq",G(ctx,"/entry/mechanism"),C(plan["mechanism_identity"])),
        Q("eq",G(ctx,"/entry/namespace"),C(namespace)),Q("eq",G(ctx,"/entry/revision"),G(captured,"/revision")),
        Q("eq",G(ctx,"/request"),captured),Q("eq",G(ctx,"/context"),I("/context")),
        *[Q("eq",G(ctx,"/task/"+key),I("/task/"+key)) for key in ("id","stage","idempotenceKey")])
    return Program(L([("taskContext",{"op":"native.query","request":C({"operation":"taskContext"})})],
        Require(authentic,stage,"live-host-authenticated-planar-animation-task")),functions)
