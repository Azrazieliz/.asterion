"""Exact frame/region composition against an authorized earlier native E04 result."""
from __future__ import annotations

from .construction_native import and_
from .production_native import length, scoped_request
from .resolver_native import at, bind, compare, const, function, get, record, require, var


def animation_correction_functions(namespace, plan):
    duration = var("durations")
    edit, handle, prior, proposed = map(var, ("edit", "handle", "prior", "proposed"))
    # An explicit correction can only make the old protected scope narrower.
    # No write to the source object is needed; query uses the exact admitted
    # source namespace/revision/lease and the canonical pointer for this type.
    parsed = bind([
        ("schema", require(compare("eq", get(edit, "/schema"), const("asterion.animation-correction/1")), const(True),
            "typed-native-animation-correction")),
        ("handle", get(edit, "/source")),
        ("scope", require(and_(compare("eq", get(handle, "/namespace"), const(namespace)),
            compare("ne", get(handle, "/revision"), const("self"))), const(True), "exact-producing-namespace-and-revision")),
        ("query", {"op": "native.query", "request": scoped_request(handle, operation=const("get"), kind=const("objects"),
            id=get(handle, "/object"), pointer=const("/payload/animationSourceState"))}),
        ("prior", get(at(require(and_(get(var("query"), "/complete"),
            compare("eq", length(get(var("query"), "/records")), const(1))), get(var("query"), "/records"),
            "complete-pinned-animation-state"), const(0)), "/value")),
        ("extent", require(and_(
            compare("eq", get(prior, "/schema"), const("asterion.native-animation-state/1")),
            compare("eq", get(prior, "/operation"), const(plan["operation"])),
            compare("eq", get(prior, "/motionBound"), compare("ne",var("motion"),const(None))),
            compare("eq", get(prior, "/motionSignature",None), var("motion")),
            compare("eq", get(prior, "/durations"), duration),
            compare("eq", get(prior, "/media/shape"), get(proposed, "/shape")),
            compare("eq", length(get(prior, "/media/values")), length(get(proposed, "/values")))),
            const(True), "compatible-independent-native-presentation-and-exact-clock")),
        ("spliced", {"op": "media.splice-animation", "request": record(proposed=proposed, previous=get(prior,"/media"),
            firstFrame=get(edit,"/firstFrame"), lastFrameExclusive=get(edit,"/lastFrameExclusive"),
            region=get(edit,"/region"), earlierEditable=get(prior,"/editable",None), currentEditable=var("currentEditable"),
            protection=var("protection"), observeOnly=compare("ne",var("motion"),const(None)))}),
    ], record(media=get(var("spliced"),"/media"), scope=record(source=handle, firstFrame=get(edit, "/firstFrame"),
        lastFrameExclusive=get(edit, "/lastFrameExclusive"), retainedOutsideScope=const("exact-native-input-samples"),
        computedProposalScope=const("full-model-window"), motionBound=compare("ne",var("motion"),const(None)),
        boundaryQuality=const("not-empirically-qualified")),
        editable=get(var("spliced"),"/editable")))
    return {"animation.correct": function(["proposed", "durations", "edit", "currentEditable", "protection", "motion"], parsed)}
