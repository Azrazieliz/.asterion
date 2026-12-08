"""Recoverable E04 high-rate learned phase refinement.

Every original PNG remains byte-identical on the denser clock. Each interval
gets a separate proof from the actual learned left and shifted right, and only
then may actual conditioned interior PNGs enter the authenticated task spool.
No unverified window, synthetic bridge, or repeat eligibility is published.
"""
from __future__ import annotations

from ..knowledge_providers import At, Both, C, Call, Concat, Filter, G, I, L, Len, List, Map, Merge, Program, Q, R, Require, T, V, Z
from .animation_exports import exact_ugoira_clock
from .animation_phase_subframe_native import subframe_functions
from .contracts import OwnedFault
from .production_native import native_invocation, native_result, scoped_request, uuid_functions
from .visual_tiling_native import _request


SCHEMA="asterion.planar-learned-high-rate-state/1"
OUTPUTS=("protocol","status","phase","nativeState","continuation","retainedArtifacts")


def high_rate_program(namespace,plan,operations):
    if not plan.get("mechanism_identity"):
        raise OwnedFault("incomplete_plan","High-rate native materialization needs an actual authenticated signed task entry")
    functions={**uuid_functions(),**subframe_functions(namespace,plan,operations)}
    entries={key:operations[value] for key,value in plan["entries"].items()}
    _,height,width=plan["extent"]
    cap=plan["high_rate_maximum_frames"]
    policy=plan["subframe_capability"]["policy"]
    sub=lambda name,*args:Call("subframe."+name,*args)
    own=lambda name,*args:Call("phaseRate."+name,*args)
    define=lambda name,args,body:functions.update({"phaseRate."+name:{"parameters":args,"body":body}})
    digest=lambda domain,value:{"op":"digest","domain":domain,"value":value}
    loop=lambda limit:{"op":"range","start":C(0),"end":limit}
    invoke=lambda name,fields:G(native_invocation(namespace,entries[name],fields),"/result")
    ctx, request, state, scope, descriptor=map(V,("taskContext","request","state","scope","descriptor"))
    raw=I("/request")
    prior=G(ctx,"/continuation",C(None))
    first=Q("eq",prior,C(None))
    handle=G(request,"/source")
    divide=lambda time,q:{"op":"rational","value":time,"scale":R(numerator=C(1),denominator=q)}
    captured_scope=digest("owned-E04-learned-high-rate-authenticated-task/v1",
        R(entry=G(ctx,"/entry"),task=G(ctx,"/task/id"),request=request,context=G(ctx,"/context"),
            pins=G(ctx,"/pins"),dependencies=G(ctx,"/dependencyFingerprints"),numericPolicy=G(ctx,"/numericPolicy")))
    fmt=G(request,"/outputFormat")
    formats=C(["apng","mov","ugoira"])
    mo=Q("eq",fmt,C("mov"))
    ug=Q("eq",fmt,C("ugoira"))
    clock_bound=T(mo,C(2**32-1),C(65535))
    signed_desc=lambda d:digest("owned-E04-learned-high-rate-signed-source-descriptor/v1",d)
    frozen=G(state,"/frozen")
    receipts=G(state,"/frames")
    count=G(state,"/frameCount")
    index=V("index")
    phase_cell=V("cell")
    current=V("next")
    step_by=G(state,"/subdivisions")
    candidate=V("candidate")
    prior_artifacts=G(ctx,"/nativeState/artifacts",C([]))
    handles=G(ctx,"/artifacts/artifacts")
    n=G(V("opened"),"/descriptor/frameCount")
    support=G(state,"/activeBoundary",C(None))
    define("initialize",["request","scope"],L([
        ("opened",sub("freeze",handle)),
        ("n",Require(Both(Q("gt",G(request,"/subdivisions"),C(1)),
            Q("le",G(request,"/subdivisions"),C(policy["maximumSubframeDenominator"])),
            Q("le",G(request,"/subdivisions"),Z("div",C(cap),n))),
            G(request,"/subdivisions"),"actual-enrolled-output-frames-and-denser-fractional-phase-lattice")),
        ("frames",Z("mul",n,V("n"))),
        ("delay",divide(G(V("opened"),"/descriptor/delay"),V("n"))),
        ("clock",Require(Both(Q("in",fmt,formats),Q("gt",G(V("delay"),"/numerator"),C(0)),
            Q("eq",{"op":"rational","value":V("delay"),"scale":V("frames")},
                {"op":"rational","value":G(V("opened"),"/descriptor/delay"),"scale":n}),
            T(ug,Both(Q("le",V("frames"),C(65533)),exact_ugoira_clock(V("delay"))),
                Both(Q("le",G(V("delay"),"/numerator"),clock_bound),Q("le",G(V("delay"),"/denominator"),clock_bound)))),
            V("delay"),"exact-denser-frame-delay-needs-native-conventional-clock-support")),
    ],R(schema=C(SCHEMA),scope=scope,subdivisions=V("n"),originalFrameCount=n,frameCount=V("frames"),
        delay=V("clock"),frozen=R(pin=G(V("opened"),"/pin"),frames=G(V("opened"),"/frames"),windows=G(V("opened"),"/windows")),
        descriptorDigest=signed_desc(G(V("opened"),"/descriptor")),frames=C([]),activeBoundary=C(None),failure=C(None))))
    define("descriptor",["state","request"],L([
        ("descriptor",sub("read",handle,C("/payload/phaseLearnedSubframe"))),
    ],Require(Q("eq",signed_desc(descriptor),G(state,"/descriptorDigest")),descriptor,
        "live-reopened-native-recipe-must-match-the-exact-signed-high-rate-source")))

    define("produce",["state","request","descriptor","cell","remainder"],T(Q("eq",V("remainder"),C(0)),L([
        ("verified",sub("verify-anchors",handle,descriptor,phase_cell)),
        ("observation",G(V("verified"),"/boundary/observation")),
    ],R(observation=V("observation"),passed=G(V("observation"),"/passed"),kind=C("byte-identical-retained-original-anchor"),
        raster=T(G(V("observation"),"/passed"),G(V("verified"),"/originalAnchor"),C(None)),
        pendingBoundary=G(V("verified"),"/boundary"))),
        L([("fraction",sub("fraction",R(numerator=V("remainder"),denominator=step_by))),
           ("interior",sub("verify-interior",handle,descriptor,phase_cell,V("fraction"),support))],
            R(observation=G(V("interior"),"/observation"),passed=G(V("interior"),"/observation/passed"),
                kind=C("actual-verified-learned-fractional-sample"),phaseFeatureDigest=G(V("interior"),"/phaseFeatureDigest"),
                raster=G(V("interior"),"/raster"),pendingBoundary=support))))

    define("step",["state","request","descriptor"],L([
        ("index",Len(receipts)),
        ("left",Z("div",index,step_by)),
        ("cell",sub("locate",Merge(frozen,R(descriptor=descriptor)),V("left"))),
        ("remainder",Z("rem",index,step_by)),
        ("candidate",own("produce",state,request,descriptor,phase_cell,V("remainder"))),
    ],T(G(candidate,"/passed"),L([
        ("name",Concat(C("learned-high-rate-frame-"),digest("owned-E04-denser-phase-frame-name/v1",R(scope=G(state,"/scope"),index=index)))),
        ("resource",Call("identity",C(namespace),G(descriptor,"/recipe/seed"),R(scope=G(state,"/scope"),name=V("name")))),
        ("construction",Call("identity",C(namespace),G(descriptor,"/recipe/seed"),R(
            scope=R(operation=C(plan["operation"]),revision=G(request,"/revision"),
                input=Merge(request,R(seed=G(descriptor,"/recipe/seed"),instruction=G(descriptor,"/recipe/instruction")))),role=C("construction")))),
        ("artifactName",Concat(C(namespace),C("@"),G(ctx,"/entry/revision"),C("/"),V("resource"))),
        ("retainedPng",invoke("phase_subframe_spool",R(raster=G(candidate,"/raster")))),
        ("same",Require(Q("eq",G(V("retainedPng"),"/sha256"),G(candidate,"/raster/sha256")),C(True),
            "task-spool-retained-the-actual-verified-learned-or-original-png")),
        ("artifact",R(id=V("resource"),taskArtifactName=V("artifactName"),construction=V("construction"),
            filename=Concat(V("name"),C(".png")),bytes=G(V("retainedPng"),"/bytes"),mime=C("image/png"),
            sha256=G(candidate,"/raster/sha256"),nativeRole=C("retained-native-learned-high-rate-frame"))),
        ("reference",R(index=index,leftFrame=V("left"),withinIntervalNumerator=V("remainder"),kind=G(candidate,"/kind"),
            time={"op":"rational","value":G(state,"/delay"),"scale":index},duration=G(state,"/delay"),
            name=V("artifactName"),resource=V("resource"),sha256=G(candidate,"/raster/sha256"),
            observation=G(candidate,"/observation"),sourceLeftSha256=G(phase_cell,"/left/sha256"),sourceRightSha256=G(phase_cell,"/right/sha256"),
            phaseFeatureDigest=G(candidate,"/phaseFeatureDigest",C(None)))),
    ],R(state=Merge(state,R(frames=Concat(receipts,List(V("reference"))),activeBoundary=T(
        Q("eq",Z("add",V("remainder"),C(1)),step_by),C(None),G(candidate,"/pendingBoundary")))),artifact=V("artifact"))),
        R(state=Merge(state,R(failure=R(state=G(candidate,"/observation/state"),index=index,leftFrame=V("left"),
            observation=G(candidate,"/observation"),published=C(False)))),artifact=C(None)))))

    anchor=V("anchor")
    ref_handle=R(namespace=G(handle,"/namespace"),revision=G(handle,"/revision"),object=G(anchor,"/resource"),
        lease=G(handle,"/lease",C(None)),lease_epoch=G(handle,"/lease_epoch",C(None)),generation=G(handle,"/generation",C(None)),
        selector=G(handle,"/selector",C(None)),binding=G(handle,"/binding",C(None)))
    define("live-anchor-grant",["request","anchor"],L([
        ("ref",ref_handle),("info",{"op":"native.query","request":scoped_request(V("ref"),operation=C("resourceInfo"),id=G(anchor,"/resource"))}),
    ],Require(Both(Q("eq",G(V("info"),"/namespace"),G(handle,"/namespace")),
        Q("eq",G(V("info"),"/revision"),G(handle,"/revision")),Q("eq",G(V("info"),"/info/sha256"),G(anchor,"/sha256")),
        Q("eq",G(V("info"),"/info/mime"),C("image/png"))),C(True),"actual-current-library-grant-for-all-retained-original-anchors")))
    frame=V("frame")
    bound=L([("matches",Filter(handles,Both(Q("eq",G(V("item"),"/name"),G(frame,"/name")),
        Q("eq",G(V("item"),"/sha256"),G(frame,"/sha256")))))],
        R(index=G(frame,"/index"),duration=G(frame,"/duration"),retained=At(Require(Q("eq",Len(V("matches")),C(1)),
            V("matches"),"actual-exact-task-retained-learned-high-rate-frame"),C(0))))
    anchored=Q("eq",Z("rem",V("frameIndex"),step_by),C(0))
    final_frame=At(receipts,V("frameIndex"))
    least=Z("div",V("frameIndex"),step_by)
    original_frame=At(G(frozen,"/frames"),least)
    right_original=At(G(frozen,"/frames"),Z("rem",Z("add",least,C(1)),G(state,"/originalFrameCount")))
    fractional={"op":"rational","value":R(numerator=Z("rem",V("frameIndex"),step_by),denominator=step_by)}
    ordered=Both(Q("eq",G(final_frame,"/index"),V("frameIndex")),Q("eq",G(final_frame,"/duration"),G(state,"/delay")),
        Q("eq",G(final_frame,"/sourceLeftSha256"),G(original_frame,"/sha256")),
        Q("eq",G(final_frame,"/sourceRightSha256"),G(right_original,"/sha256")),
        Q("eq",G(final_frame,"/observation/originalLeftSha256"),G(original_frame,"/sha256")),
        Q("eq",G(final_frame,"/observation/originalRightSha256"),G(right_original,"/sha256")),
        T(anchored,Both(Q("eq",G(final_frame,"/kind"),C("byte-identical-retained-original-anchor")),
            Q("eq",G(final_frame,"/sha256"),G(original_frame,"/sha256"))),
            Both(Q("eq",G(final_frame,"/kind"),C("actual-verified-learned-fractional-sample")),
                Q("eq",G(final_frame,"/sha256"),G(final_frame,"/observation/sampleSha256")),
                Q("eq",G(final_frame,"/observation/fraction"),fractional))),
        G(final_frame,"/observation/passed"))
    result=native_result("E04",namespace,plan,payload=R(width=C(width),height=C(height),native2D=C(True),
        frameCount=count,subdivisions=step_by,duration={"op":"rational","value":G(state,"/delay"),"scale":count},
        learnedHighRate=C(True),nativePlaybackRepeats=C(False)),
        construction=R(source=G(frozen,"/pin"),sourceDescriptorDigest=G(state,"/descriptorDigest"),integerAnchorCount=G(state,"/originalFrameCount"),
            subdivisions=step_by,exactDelay=G(state,"/delay"),frameJournal=receipts,phaseAuthority=G(descriptor,"/authority"),
            highRateScope=C("exact-original-keys-plus-independently-gated-actual-learned-phase-samples"),
            conventionalEncoding=G(V("encoded"),"/metadata"),continuousLearnedTrajectoryProved=C(False),empiricalAcceptance=C("pending")),
        encoded=V("encoded"),format_=G(V("encoded"),"/format"),medium="media:animation")
    define("finish",["state","request","descriptor"],L([
        ("sourceGrants",Map(G(frozen,"/frames"),own("live-anchor-grant",request,anchor),"anchor")),
        ("ordered",Require(Both(Q("eq",Len(receipts),count),Q("eq",Len(Filter(loop(count),ordered,"frameIndex")),count)),
            C(True),"every-denser-frame-is-actually-observed-and-original-integer-anchors-remain-byte-identical")),
        ("manifest",R(media=R(schema=C("asterion.native-animation-frames/1"),width=C(width),height=C(height),
            frames=Map(receipts,bound,"frame"),plays=C(1)))),
        ("encoded",T(mo,invoke("export_animation_windows_mov",V("manifest")),
            T(ug,invoke("export_animation_windows_ugoira",V("manifest")),invoke("export_animation_windows",V("manifest"))))),
        ("signedResult",_request(result,Merge(request,R(seed=G(descriptor,"/recipe/seed"),instruction=G(descriptor,"/recipe/instruction"))))),
    ],Merge(V("signedResult"),R(artifacts=Concat(G(V("signedResult"),"/artifacts"),prior_artifacts)))))

    work=L([
        ("request",raw),("scope",captured_scope),
        ("state",T(first,own("initialize",request,scope),Require(Both(Q("eq",G(prior,"/schema"),C(SCHEMA)),
            Q("eq",G(prior,"/scope"),scope),Q("le",Len(G(prior,"/frames")),G(prior,"/frameCount")),
            Q("le",G(prior,"/frameCount"),C(cap)),Q("eq",G(prior,"/subdivisions"),G(request,"/subdivisions")),
            Q("eq",Q("eq",Z("rem",Len(G(prior,"/frames")),G(prior,"/subdivisions")),C(0)),
                Q("eq",G(prior,"/activeBoundary",C(None)),C(None)))),
            prior,"actual-authenticated-denser-phase-frontier"))),
        ("complete",Q("eq",Len(receipts),count)),
        ("descriptor",T(first,C(None),own("descriptor",state,request))),
        ("step",T(first,R(state=state,artifact=C(None)),T(V("complete"),R(state=state,artifact=C(None)),own("step",state,request,descriptor)))),
        ("next",G(V("step"),"/state")),
        ("failure",G(current,"/failure",C(None))),
        ("result",T(V("complete"),own("finish",state,request,descriptor),
            R(state=T(Q("eq",V("failure"),C(None)),C("learned-high-rate-materialization-in-progress"),C("unresolved-learned-high-rate-frame")),
                completedFrames=Len(G(current,"/frames")),totalFrames=count,failure=V("failure"),objects=C([]),outputs=C([]),
                artifacts=T(Q("eq",G(V("step"),"/artifact"),C(None)),prior_artifacts,Concat(prior_artifacts,List(G(V("step"),"/artifact"))))))),
    ],R(protocol=C("asterion.continuation/1"),status=T(Q("ne",V("failure"),C(None)),C("failed"),T(V("complete"),C("completed"),C("yielded"))),
        phase=T(V("complete"),C("complete-one-pass-learned-high-rate-animation"),
            T(first,C("frozen-original-learned-phase-source"),C("retained-one-observed-denser-phase-frame"))),
        nativeState=V("result"),continuation=T(Both(Q("eq",V("failure"),C(None)),Q("eq",V("complete"),C(False))),current,C(None)),
        retainedArtifacts=Map(handles,G(V("item"),"/artifact"))))
    authentic=Both(Q("eq",I("/protocol"),C("asterion.continuation/1")),Q("eq",G(ctx,"/protocol"),C("asterion.task-context/1")),
        Q("eq",G(ctx,"/authenticated"),C(True)),Q("eq",G(ctx,"/entry/namespace"),C(namespace)),
        Q("eq",G(ctx,"/entry/mechanism"),C(plan["mechanism_identity"])),Q("eq",G(ctx,"/entry/operation"),C(plan["operation"])),
        Q("eq",G(ctx,"/entry/revision"),G(raw,"/revision")),Q("eq",G(ctx,"/request"),raw),Q("eq",G(ctx,"/context"),I("/context")),
        *[Q("eq",G(ctx,"/task/"+key),I("/task/"+key)) for key in ("id","stage","idempotenceKey")])
    return Program(L([("taskContext",{"op":"native.query","request":C({"operation":"taskContext"})})],
        Require(authentic,work,"live-host-authenticated-denser-learned-phase-production-task")),functions)
