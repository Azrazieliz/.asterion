"""Exact frame/region composition against an authorized earlier native E04 result."""
from __future__ import annotations

from ..knowledge_providers import At, Both, C, Call, Either, Filter, G, L, Len, Map, Q, R, Range, Require, T, V, Z
from .construction_native import and_
from .production_native import length, scoped_request
from .resolver_native import at, bind, compare, const, function, get, record, require, var


def animation_correction_functions(namespace, plan):
    duration = var("durations")
    edit, handle, prior, proposed = map(var, ("edit", "handle", "prior", "proposed"))
    # Geometry/source laws are immutable in this mode. Exact outside-scope
    # positions and first derivatives also preserve the Hermite intervals
    # adjoining the edit, not just their visible pixel samples.
    current, old = V("boundary"), V("old")
    regions = G(current,"/pointRegions")
    frames = G(current,"/frames")
    old_frames = G(old,"/frames")
    targets = G(edit,"/kinematicTargets",C([]))
    def point_state(frame):
        return R(point=At(G(frame,"/points"),V("point")),velocity=Map(C([0,1]),
            At(G(frame,"/velocity"),Z("add",Z("mul",V("point"),C(2)),V("axis"))),"axis"))
    unaffected = L([
        ("currentFrame",At(frames,V("sample"))),("previousFrame",At(old_frames,V("sample"))),
        ("inside",Both(Q("gt",V("sample"),G(edit,"/firstFrame")),Q("lt",V("sample"),G(edit,"/lastFrameExclusive")))),
        ("changed",Filter(Range(C(0),Len(regions)),Q("ne",point_state(V("currentFrame")),point_state(V("previousFrame"))),"point"))],
        Both(Q("eq",G(V("currentFrame"),"/constraintDigest"),G(V("previousFrame"),"/constraintDigest")),
            Q("eq",Len(Filter(V("changed"),Either(Q("eq",V("inside"),C(False)),
                Q("eq",Q("in",At(regions,V("point")),V("selected")),C(False))),"point")),C(0))))
    boundary_check = L([
        ("selected",Map(targets,G(V("item"),"/region"))),
        ("shape",Require(Both(Q("ne",current,C(None)),Q("ne",old,C(None)),
            Q("eq",G(current,"/authority"),G(old,"/authority")),Q("eq",regions,G(old,"/pointRegions")),
            Q("eq",Len(frames),Len(old_frames))),C(True),"same-pinned-artwork-correspondences-Motion-laws-and-clock")),
        ("checks",Map(Range(C(0),Len(frames)),unaffected,"sample"))],
        Require(Both(Q("eq",Len(Filter(V("checks"),Q("eq",V("item"),C(False)))),C(0)),Q("ne",frames,old_frames)),
            C(True),"actual-nonempty-planar-kinematic-change-preserves-outside-path-and-cut-derivatives"))
    # An explicit correction can only make the old protected scope narrower.
    # No write to the source object is needed; query uses the exact admitted
    # source namespace/revision/lease and the canonical pointer for this type.
    read = bind([
        ("schema", require(compare("eq", get(edit, "/schema"), const("asterion.animation-correction/1")), const(True),
            "typed-native-animation-correction")),
        ("handle", get(edit, "/source")),
        ("scope", require(and_(compare("eq", get(handle, "/namespace"), const(namespace)),
            compare("ne", get(handle, "/revision"), const("self"))), const(True), "exact-producing-namespace-and-revision")),
        ("query", {"op": "native.query", "request": scoped_request(handle, operation=const("get"), kind=const("objects"),
            id=get(handle, "/object"), pointer=const("/payload/animationSourceState"))}),
    ],get(at(require(and_(get(var("query"), "/complete"),
        compare("eq", length(get(var("query"), "/records")), const(1))), get(var("query"), "/records"),
        "complete-pinned-animation-state"), const(0)), "/value"))
    parsed = bind([
        ("handle",get(edit,"/source")),
        ("extent", require(and_(
            compare("eq", get(prior, "/schema"), const("asterion.native-animation-state/1")),
            compare("eq", get(prior, "/operation"), const(plan["operation"])),
            compare("eq", get(prior, "/motionBound"), compare("ne",var("motion"),const(None))),
            compare("eq", get(prior, "/durations"), duration),
            compare("eq", get(prior, "/media/shape"), get(proposed, "/shape")),
            compare("eq", length(get(prior, "/media/values")), length(get(proposed, "/values")))),
            const(True), "compatible-independent-native-presentation-and-exact-clock")),
        ("targets",targets),
        ("kinematic",compare("gt",length(var("targets")),const(0))),
        ("authoritative",T(var("kinematic"),Call("animation.check-kinematic",current,G(prior,"/motionBoundary",C(None)),edit),
            require(compare("eq",get(prior,"/motionSignature",None),var("motion")),const(True),
                "appearance-only-correction-preserves-the-actual-Motion-trajectory"))),
        ("spliced", {"op": "media.splice-animation", "request": record(proposed=proposed, previous=get(prior,"/media"),
            firstFrame=get(edit,"/firstFrame"), lastFrameExclusive=get(edit,"/lastFrameExclusive"),
            region=get(edit,"/region"), earlierEditable=get(prior,"/editable",None), currentEditable=var("currentEditable"),
            protection=var("protection"), observeOnly=compare("ne",var("motion"),const(None)))}),
    ], record(media=get(var("spliced"),"/media"), scope=record(source=handle, firstFrame=get(edit, "/firstFrame"),
        lastFrameExclusive=get(edit, "/lastFrameExclusive"), retainedOutsideScope=const("exact-native-input-samples"),
        computedProposalScope=const("full-model-window"), kinematicTargets=var("targets"), motionBound=compare("ne",var("motion"),const(None)),
        boundaryQuality=const("not-empirically-qualified")),
        editable=get(var("spliced"),"/editable")))
    return {"animation.correct": function(["proposed", "durations", "edit", "currentEditable", "protection", "motion", "boundary", "prior"], parsed),
        "animation.source-state": function(["edit"],read),
        "animation.check-kinematic": function(["boundary","old","edit"],boundary_check)}
