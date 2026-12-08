"""Owned planar mechanical realization of actual retargeted Motion laws.

Generalized coordinates are image coordinates with explicitly supplied metric
and force units. The path needs no spatial mesh, rig or inferred camera. It
uses the same bounded XPBD/implicit-force and periodic shooting/boundary
substrate as other native mechanics, with actual 2D contact expressions.
"""
from __future__ import annotations

from ..knowledge_providers import C, V, G, A, Z, Q, R, L, T, At, List, Call, Map, Filter, Fold, Len, Merge, Concat, Both, Either, Require, Range
from ..knowledge_motion import _rational
from .production_native import native_invocation
from .resolver import object_schema


def dynamics_schema(limits):
    number = {"type": "number", "maxDigits": 20}
    positive = {**number, "minimum": 1e-12}
    nonnegative = {**number, "minimum": 0}
    integer = {"type": "integer", "minimum": 0, "maxDigits": 20}
    label = {"type": "string", "minLength": 1, "maxLength": limits["label_bytes"]}
    arr = lambda row, maximum, minimum=0: {"type": "array", "items": row, "minItems": minimum, "maxItems": maximum}
    point = object_schema({"region": label, "point": integer})
    evidence = arr(label, limits["evidence"], 1)
    return object_schema({"inverseMass": arr(positive, limits["total_points"] * 2, 2),
        "initialVelocity": arr(number, limits["total_points"] * 2, 2), "damping": nonnegative,
        "stateScale": arr(positive, limits["total_points"] * 4, 4), "forceScale": arr(positive, limits["total_points"] * 2, 2),
        "elasticEdges": arr(object_schema({"left": point, "right": point, "compliance": nonnegative,
            "residualScale": positive, "continuousTolerance": nonnegative, "evidence": evidence}), limits["contacts"]),
        "evidence": evidence})


def functions(namespace, operation, policy):
    from .artwork_motion_native import _all, _flat
    result = {}
    define = lambda name, parameters, body: result.update({"artwork." + name: {"parameters": parameters, "body": body}})
    call = lambda name, *args: Call("artwork." + name, *args)
    constant = lambda value: R(op=C("constant"), value=value)
    operator = lambda name, *args: R(op=C(name), args=List(*args))
    coordinate = lambda index: R(op=C("coordinate"), index=index)
    fields = G(V("sampled"), "/fields")
    receiver = R(kind=C("supplied-native-state"), digest={"op": "digest", "domain": "motion-receiver-state/v1", "value": V("receiver")})
    q_digest = {"op": "digest", "domain": "motion-receiver-q/v1", "value": G(V("receiver"), "/qBinding")}
    channels = G(V("field"), "/coordinateBinding/indices")
    native_force_fields = Filter(fields, Q("in", G(V("item"), "/effect"), C(["force", "soft-trajectory", "hard-contact"])))
    selected_units = lambda role: Map(channels, At(G(V("receiver"), "/qBinding/" + role), V("item")))
    checked = Map(native_force_fields, Require(Both(
        Q("eq", G(V("field"), "/coordinateBinding/scope"), C("receiver-native")), Q("eq", G(V("field"), "/receiver"), receiver),
        Q("eq", G(V("field"), "/coordinateBinding/sourceBinding/qBindingDigest"), q_digest),
        Q("eq", G(V("field"), "/coordinateBinding/sourceBinding/coordinateUnits"), selected_units("coordinateUnits")),
        Q("eq", G(V("field"), "/coordinateBinding/sourceBinding/velocityUnits"), selected_units("velocityUnits")),
        Q("eq", G(V("field"), "/coordinateBinding/sourceBinding/forceUnits"), selected_units("forceUnits"))),
        V("field"), "actual-coupled-planar-force-coordinate-and-authority-scope"), "field")
    force_rows = _flat(Map(V("checked"), Map(Range(C(0), Len(G(V("field"), "/forceExpressions"))),
        R(index=At(channels, V("axis")), expression=At(G(V("field"), "/forceExpressions"), V("axis"))), "axis"), "field"))
    forces = Map(Range(C(0), V("extent")), R(op=C("add"), args=Concat(List(constant(C(0.0))),
        Map(Filter(V("forceRows"), Q("eq", G(V("item"), "/index"), V("index"))), G(V("item"), "/expression")))), "index")
    static_constraint = R(id=G(V("row"), "/id"), kind=T(Q("eq", G(V("row"), "/kind"), C("halfspace")), C("nonnegative"), C("equal")),
        compliance=C(0.0), residualScale=C(policy["contactTolerance"]), continuousTolerance=C(policy["contactTolerance"]), unit=C("px"),
        expression=operator("sub", R(op=C("add"), args=Map(Range(C(0), V("extent")),
            operator("mul", constant(At(G(V("row"), "/coefficients"), V("index"))), coordinate(V("index"))), "index")), constant(G(V("row"), "/right"))),
        source=G(V("row"), "/source"))
    define("point-index", ["artwork", "point"], L([("region", call("region", V("artwork"), G(V("point"), "/region")))],
        Require(Both(Q("ge", G(V("point"), "/point"), C(0)), Q("lt", G(V("point"), "/point"), Len(G(V("region"), "/points")))),
            Z("add", G(V("region"), "/pointOffset"), G(V("point"), "/point")), "actual-elastic-artwork-point")))
    edge = L([("a", call("point-index", V("artwork"), G(V("edge"), "/left"))),
        ("b", call("point-index", V("artwork"), G(V("edge"), "/right"))),
        ("length", Call("style.norm", Call("style.sub", At(V("points"), V("a")), At(V("points"), V("b"))))),
        ("differences", Map(C([0, 1]), operator("sub", coordinate(Z("add", Z("mul", V("a"), C(2)), V("axis"))),
            coordinate(Z("add", Z("mul", V("b"), C(2)), V("axis")))), "axis"))],
        Require(Q("gt", V("length"), C(0.0)), R(id=Concat(C("artwork-elastic:"), {"op": "digest", "domain": "owned-artwork-elastic/v1", "value": V("edge")}),
            kind=C("equal"), compliance=G(V("edge"), "/compliance"), residualScale=G(V("edge"), "/residualScale"),
            continuousTolerance=G(V("edge"), "/continuousTolerance"), unit=C("px"), source=V("edge"),
            expression=operator("sub", operator("sqrt", R(op=C("add"), args=Map(V("differences"), operator("mul", V("item"), V("item"))))),
                constant(V("length")))), "actual-nondegenerate-planar-rest-length"))

    # Displacements remain continuous source laws. They are added in one
    # coordinate equation, never integrated as ordered successive warps.
    field = V("field")
    regional = Q("eq", G(field, "/nativeDriver/retarget/valueKind"), C("regional-offset"))
    targets = T(regional, Map(G(field, "/transfer/targetLocators"), G(V("item"), "/index")),
        T(Q("gt", Len(G(field, "/mapping/targetPoints")), C(0)), G(field, "/mapping/targetPoints"), Range(C(0), Len(G(V("region"), "/points")))))
    phase = At(G(field, "/phaseExpressions"), T(regional, Z("add", Z("mul", V("targetIndex"), C(2)), V("axis")), V("axis")))
    displacement_rows = _flat(Map(Filter(fields, Q("eq", G(V("item"), "/effect"), C("displacement"))), L([
        ("region", call("region", V("artwork"), G(field, "/mapping/region"))), ("targets", targets)],
        _flat(Map(Range(C(0), Len(V("targets"))), L([("point", At(V("targets"), V("targetIndex"))),
            ("weight", call("weight", G(field, "/nativeDriver"), G(At(G(V("region"), "/points"), V("point")), "/coordinate")))],
            Map(C([0, 1]), R(index=Z("add", Z("mul", Z("add", G(V("region"), "/pointOffset"), V("point")), C(2)), V("axis")),
                expression=operator("mul", constant(V("weight")), G(phase, "/value")), combination=G(field, "/nativeDriver/composition", C("exclusive")),
                source=R(pin=G(field, "/source"), driver=G(field, "/id"))), "axis")), "targetIndex"))), "field"))
    displaced = Map({"op": "unique", "value": Map(V("displacements"), G(V("item"), "/index"))},
        L([("members", Filter(V("displacements"), Q("eq", G(V("item"), "/index"), V("index"))))],
            Require(Either(Q("le", Len(V("members")), C(1)), _all(V("members"), Q("eq", G(V("item"), "/combination"), C("additive")))),
                R(id=Concat(C("artwork-displacement:"), {"op": "digest", "domain": "owned-artwork-displacement/v1", "value": V("index")}),
                    kind=C("equal"), compliance=C(0.0), residualScale=C(policy["contactTolerance"]), continuousTolerance=C(policy["contactTolerance"]), unit=C("px"),
                    expression=operator("sub", coordinate(V("index")), R(op=C("add"), args=Concat(List(constant(At(V("rest"), V("index")))),
                        Map(V("members"), G(V("item"), "/expression"))))), source=Map(V("members"), G(V("item"), "/source"))),
                "actual-additive-continuous-planar-displacement-authority")), "index")
    steps = Map(Range(C(1), Len(G(V("sampled"), "/times"))), L([
        ("start", At(G(V("sampled"), "/times"), Z("sub", V("step"), C(1)))), ("end", At(G(V("sampled"), "/times"), V("step")))],
        R(time=_rational(V("start"), floating=True), dt=_rational(V("end"), offset=_rational(V("start"), scale=C(-1)), floating=True),
            damping=G(V("dynamics"), "/damping"), forces=Map(Range(C(0), V("extent")), C(0.0)), forceExpressions=V("forces"), potentialExpression=C(None),
            inverseMass=R(diagonal=G(V("dynamics"), "/inverseMass")), massMatrix=C(None), coordinateUnits=G(V("receiver"), "/qBinding/coordinateUnits"),
            stateScale=G(V("dynamics"), "/stateScale"), forceScale=G(V("dynamics"), "/forceScale"), constraints=V("constraints"),
            controlReceipts=G(V("sampled"), "/calls"), trajectory=R(interpolation=C("cubic-hermite")), collisionGeometry=C(None),
            clock=R(start=V("start"), end=V("end"), units=C("s")))), "step")
    fixed = _flat(Map(G(V("artwork"), "/regions"), _flat(Map(G(V("region"), "/anchors"), _flat(Map(C([0, 1]), L([
        ("index", Z("add", Z("mul", Z("add", G(V("region"), "/pointOffset"), V("point")), C(2)), V("axis")))],
        List(R(index=V("index"), value=At(V("rest"), V("index"))), R(index=Z("add", V("extent"), V("index")), value=C(0.0)))), "axis")), "point")), "region"))
    initial = R(coordinates=V("rest"), velocity=G(V("dynamics"), "/initialVelocity"), multipliers=C([]))
    states = Concat(List(G(V("cycle"), "/initial")), Map(G(V("cycle"), "/frames"), G(V("item"), "/state")))
    define("dynamic-plan", ["artwork", "sampled", "receiver"], L([
        ("dynamics", Require(Q("ne", G(V("artwork"), "/dynamics", C(None)), C(None)), G(V("artwork"), "/dynamics"),
            "actual-planar-metric-and-material-evidence-for-state-dependent-forces")),
        ("points", call("rest", V("artwork"))), ("rest", _flat(V("points"))), ("extent", Len(V("rest"))),
        ("extentCheck", Require(Both(Q("eq", Len(G(V("dynamics"), "/initialVelocity")), V("extent")),
            Q("eq", Len(G(V("dynamics"), "/inverseMass")), V("extent")), Q("eq", Len(G(V("dynamics"), "/forceScale")), V("extent")),
            Q("eq", Len(G(V("dynamics"), "/stateScale")), Z("mul", V("extent"), C(2))), Q("gt", Len(G(V("dynamics"), "/evidence")), C(0)),
            Q("ge", G(V("dynamics"), "/damping"), C(0.0)),
            _all(Concat(G(V("dynamics"), "/inverseMass"), G(V("dynamics"), "/forceScale"), G(V("dynamics"), "/stateScale")),
                Q("gt", V("item"), C(0.0))),
            _all(Filter(fixed, Q("ge", G(V("item"), "/index"), V("extent"))),
                Q("eq", At(G(V("dynamics"), "/initialVelocity"), Z("sub", G(V("item"), "/index"), V("extent"))), C(0.0)))),
            C(True), "actual-planar-generalized-mechanical-state-extent")),
        ("checked", checked), ("forceRows", force_rows), ("forces", forces), ("displacements", displacement_rows),
        ("constraints", Concat(Map(call("constraints", V("artwork"), C([])), static_constraint, "row"),
            _flat(Map(V("checked"), G(V("item"), "/constraints"))), Map(G(V("dynamics"), "/elasticEdges"), edge, "edge"), displaced)),
    ],R(cycleInput=R(initial=initial,stateScale=G(V("dynamics"),"/stateScale"),fixed=fixed,steps=steps),
        constraints=V("constraints"))))
    define("dynamic-solve", ["artwork", "sampled", "receiver"], L([
        ("prepared",call("dynamic-plan",V("artwork"),V("sampled"),V("receiver"))),
        ("cycle",G(native_invocation(namespace,operation,G(V("prepared"),"/cycleInput")),"/result"))],
        call("dynamic-realize",V("artwork"),V("sampled"),G(V("prepared"),"/constraints"),V("cycle"))))
    define("dynamic-realize",["artwork","sampled","constraints","cycle"],L([("states",states)],
        R(frames=Map(V("states"), Merge(V("state"), R(constraints=V("constraints"),points=Map(Range(C(0), G(V("artwork"), "/pointCount")),
            Map(C([0, 1]), At(G(V("state"), "/coordinates"), Z("add", Z("mul", V("point"), C(2)), V("axis"))), "axis"), "point"),
            converged=G(V("cycle"), "/converged"))), "state"),
            converged=Both(G(V("cycle"), "/converged"), Q("eq", Len(V("states")), Len(G(V("sampled"), "/times")))),
            nativeMechanicalCycle=V("cycle"),observationFrames=G(V("cycle"),"/frames"), sourceClock=G(V("sampled"), "/times"), continuousContacts=G(V("cycle"), "/continuousVerification"),
            trajectory=C("actual-native-generalized-planar-cubic-hermite"), physicalModelValidity=C("requires-independent-material-and-force-evidence"),
            endpointIsObservation=C(True), empiricalAcceptance=C("required"))))
    return result
