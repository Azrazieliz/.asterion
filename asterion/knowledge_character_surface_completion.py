"""Install an independently sourced, explicitly inferred K01 patch operation."""
from .knowledge_providers import (At, Both, C, Call, G, I, L, Len, Map, Merge, Program, Q, R, Require, T, V,
    fail, finite, ordinary_contract)
from .owned.production_native import scoped_request
from .owned.resolver_native import const, get


def completion_program(policy, witnesses):
    functions = {}
    define = lambda name, args, body: functions.update({"completion."+name: {"parameters":args,"body":body}})
    root, request, vertex, source, row = map(V, ("root","request","vertex","source","row"))
    define("load",["root"],L([
        ("handle",At(C(witnesses),root)),
        ("found",{"op":"native.query","request":scoped_request(V("handle"),operation=const("get"),kind=const("objects"),
            id=get(V("handle"),"/object"),pointer=const("/payload"))}),
    ],G(At(Require(Both(G(V("found"),"/complete"),Q("eq",Len(G(V("found"),"/records")),C(1))),
        G(V("found"),"/records"),"exact-authorized-K01-metric-witness-record"),C(0)),"/value")))
    define("validate",["vertex","source","request"],L([
        ("sourceScope",Require(Both(Q("eq",G(source,"/schema"),C("asterion.character-metric-observations/1")),
            Q("eq",G(source,"/evidenceRoot"),G(vertex,"/evidence")),Q("eq",G(source,"/frame"),G(request,"/frame")),
            Q("eq",G(source,"/units"),C("m")),Q("eq",G(source,"/units"),G(request,"/units")),
            Q("in",G(source,"/epistemic"),C(["measured-metric","triangulated-from-pinned-observations"])),
            Q("gt",Len(G(source,"/sourceWork")),C(0)),Q("gt",Len(G(source,"/captureLineage")),C(0)),
            Q("gt",Len(G(source,"/acquisitionRevision")),C(0))),
            C(True),"actual-scoped-metric-witness-frame-and-capture-lineage")),
        ("row",At(G(source,"/observations"),G(vertex,"/id"))),
        ("same",Require(Both(Q("eq",G(row,"/vertex"),G(vertex,"/id")),Q("eq",G(row,"/visibility"),C("observed")),
            Q("eq",Len(G(row,"/position")),C(3)),T(Q("eq",G(vertex,"/position",C(None)),C(None)),C(True),
                Q("eq",G(vertex,"/position"),G(row,"/position")))),C(True),"caller-position-is-not-the-actual-authorized-metric-observation")),
    ],Merge(vertex,R(position=G(row,"/position"),sourceWork=G(source,"/sourceWork"),captureLineage=G(source,"/captureLineage"),
        observationRevision=G(source,"/acquisitionRevision"),observationState=G(source,"/epistemic")))))
    define("bind",["vertex","request"],T(Q("eq",G(vertex,"/visibility"),C("occluded")),vertex,
        Call("completion.validate",vertex,Call("completion.load",G(vertex,"/evidence")),request)))
    measured = V("measured")
    return Program(L([
        ("request",I("/request")),
        ("limit",Require(Q("le",Len(G(request,"/vertices")),C(policy["maximumVertices"])),C(True),
            "bounded-actual-K01-witness-request")),
        ("bound",Merge(request,R(vertices=Map(G(request,"/vertices"),Call("completion.bind",V("item"),request))))),
        ("measured",{"op":"geometry.complete-character-surface","request":V("bound"),"policy":C(policy)}),
    ],R(state=G(measured,"/state"),canonicalMutation=G(measured,"/canonicalMutation"),
        representation=G(measured,"/representation"),diagnostics=measured,
        sourceAuthority=C("exact-signed-metric-observation-records; fit and check capture lineages disjoint"))),functions)


def install_surface_completion(assembly, character, authorized):
    source = character.get("nativeSurfaceCompletion")
    if source is None:
        return
    if not isinstance(source, dict) or source.get("schema")!="asterion.character-hidden-surface-policy/1":
        fail("invalid_character_surface_completion", "An occluded patch needs an actual native acquisition policy")
    evidence = source.get("evidence")
    if (not isinstance(evidence, list) or not evidence or any(not isinstance(root,str) or not root for root in evidence)
            or not set(evidence)<=set(authorized)):
        fail("unscoped_character_surface_completion", "Hidden surfaces need exact authorized acquisition and check roots")
    offered=source.get("witnesses")
    if not isinstance(offered,dict) or set(offered)!=set(evidence):
        fail("unscoped_character_metric_witness", "Every enrolled metric source root needs an exact authorized record handle")
    witnesses={}
    for root,handle in offered.items():
        required=("namespace","revision","object")
        optional=("lease","lease_epoch","generation","selector","binding")
        if (not isinstance(handle,dict) or any(not isinstance(handle.get(key),str) or not handle[key] for key in required)
                or handle["revision"]=="self" or not handle["object"].startswith(handle["namespace"]+":")):
            fail("unscoped_character_metric_witness", "The metric evidence selector must identify an exact signed object and revision")
        witnesses[root]={key:handle[key] for key in required+optional if handle.get(key) is not None}
    policy={"evidence":evidence}
    for key in ("maximumVertices","maximumFaces","maximumIterations","minimumBoundaryAnchors","maximumValidationPairs"):
        if type(source.get(key)) is not int or source[key]<=0 or key=="minimumBoundaryAnchors" and source[key]<3:
            fail("invalid_character_surface_completion", "A patch needs bounded incidence, iterations and actual boundary support")
        policy[key]=source[key]
    for key in ("maximumEquationErrorMetres","maximumHeldoutErrorMetres","minimumChartEdge"):
        policy[key]=finite(source[key])
        if policy[key]<=0:
            fail("invalid_character_surface_completion", "An actual geometry fit needs positive calibrated tolerances")
    assembly.program("character.surface.complete",completion_program(policy,witnesses),
        ordinary_contract("character","surface-complete",["request"],["state","canonicalMutation","representation","diagnostics","sourceAuthority"]))
