"""Typed E04 anchor event gate shared by finite and journaled production."""
from .construction_native import and_, or_
from .production_native import length, native_invocation
from .resolver_native import bind, branch, call, compare, const, function, get, record, require, var


def event_functions(namespace, entry):
    requested, prior = var("requested"), var("prior")
    requirements, animated, solved = var("requirements"), var("animated"), var("solved")
    certificate = get(native_invocation(namespace, entry, record(
        requirements=requirements, timeline=get(animated, "/timeline"),
        geometry=get(solved, "/collisionGeometry"), certified=get(solved, "/frames"), view=var("view"), viewport=var("viewport"))), "/result")
    return {
        "spatial.events.requirements": function(["requested", "prior"],
            branch(compare("eq", prior, const(None)), requested, bind([
                ("old", get(prior, "/spatialEvents/requirements", None)),
                ("preserved", require(or_(compare("eq", requested, const(None)),
                    compare("eq", requested, var("old"))), const(True),
                    "spatial-correction-cannot-replace-retained-event-obligations")),
            ], var("old")))),
        "spatial.events.observe": function(["requirements", "animated", "solved", "view", "viewport"],
            branch(compare("eq", requirements, const(None)), const(None), bind([
                ("nonempty", require(and_(compare("gt", length(requirements), const(0)),
                    compare("eq", get(animated, "/timeline/coordinateProofBinding/complete"), const(True))),
                    const(True), "typed-spatial-events-need-actual-complete-renderer-trajectory")),
                ("observed", certificate),
            ], record(schema=const("asterion.spatial-event-observation/1"),
                requirements=requirements, observation=var("observed"),
                bindingDigest={"op":"digest", "domain":"owned-E04-spatial-typed-events/v1", "value":record(
                    coordinatePath=get(animated, "/timeline/coordinatePath"), clocks=get(animated, "/timeline/times"),
                    geometry=get(solved, "/collisionGeometry"), requirements=requirements, view=var("view"), viewport=var("viewport"), observed=var("observed"))})))),
        "spatial.events.complete": function(["events"], branch(compare("eq", var("events"), const(None)), const(True),
            get(var("events"), "/observation/complete"))),
    }
