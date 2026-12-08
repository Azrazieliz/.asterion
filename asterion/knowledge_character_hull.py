"""Exact signed calibrated silhouettes feeding native K01 visual hull inference."""
from .knowledge_providers import (At, Both, C, Call, G, I, L, Len, Map, Merge, Program, Q, R, Require, V,
    fail, finite, ordinary_contract)
from .owned.production_native import scoped_request
from .owned.resolver_native import const, get


def hull_program(policy, witnesses):
    request = I("/request")
    item = V("source")
    functions={}
    bound=L([
        ("handle",At(C(witnesses),G(item,"/evidence"))),
        ("result",{"op":"native.query","request":scoped_request(V("handle"),operation=const("get"),kind=const("objects"),
            id=get(V("handle"),"/object"),pointer=const("/payload"))}),
        ("only",Require(Both(G(V("result"),"/complete"),Q("eq",Len(G(V("result"),"/records")),C(1))),
            At(G(V("result"),"/records"),C(0)),"exact-signed-calibrated-Character-silhouette")),
        ("view",G(V("only"),"/value")),
    ],Require(Both(Q("eq",G(V("view"),"/evidenceRoot"),G(item,"/evidence")),
        Q("eq",G(V("view"),"/frame"),G(V("request"),"/frame")),Q("eq",G(V("view"),"/component"),G(V("request"),"/component")),
        Q("in",G(item,"/partition"),C(["fit","heldout"]))),
        Merge(V("view"),R(partition=G(item,"/partition"))),"scope-mismatched-Character-silhouette-witness"))
    functions["hull.bind"]={"parameters":["source","request"],"body":bound}
    return Program(L([
        ("request",request),
        ("sources",Require(Both(Q("ge",Len(G(V("request"),"/witnesses")),C(3)),
            Q("le",Len(G(V("request"),"/witnesses")),C(policy["maximumViews"])),
            Q("eq",Len({"op":"unique","value":Map(G(V("request"),"/witnesses"),G(V("item"),"/evidence"))}),
                Len(G(V("request"),"/witnesses")))),
            G(V("request"),"/witnesses"),"distinct-pinned-Character-fit-and-heldout-views")),
        ("views",Map(V("sources"),Call("hull.bind",V("item"),V("request")))),
        ("hull",{"op":"geometry.infer-character-hull","request":Merge(V("request"),R(views=V("views"))),"policy":C(policy)}),
    ],R(state=G(V("hull"),"/state"),representation=G(V("hull"),"/representation"),
        diagnostics=V("hull"),canonicalMutation=C(False))),functions)


def install_silhouette_hull(assembly, character, authorized):
    source=character.get("nativeSilhouetteHull")
    if source is None:
        return
    if not isinstance(source,dict) or source.get("schema")!="asterion.character-silhouette-hull-policy/1":
        fail("invalid_character_hull","A visual hull needs its actual owned silhouette policy")
    handles=source.get("witnesses")
    if not isinstance(handles,dict) or len(handles)<3 or not set(handles)<=set(authorized):
        fail("unscoped_character_hull","Fit and check registration need separate exact authorized source evidence")
    witnesses={}
    for root,selector in handles.items():
        required=("namespace","revision","object")
        optional=("lease","lease_epoch","generation","selector","binding")
        if (not isinstance(selector,dict) or any(not isinstance(selector.get(key),str) or not selector[key] for key in required)
                or selector["revision"]=="self" or not selector["object"].startswith(selector["namespace"]+":")):
            fail("unscoped_character_hull","A mask appearing similar is not a trusted camera and silhouette witness")
        witnesses[root]={key:selector[key] for key in required+optional if selector.get(key) is not None}
    policy={}
    for key in ("maximumViews","maximumEvidencePixels","maximumRunsPerView","maximumCells","maximumVertices","maximumFaces"):
        if type(source.get(key)) is not int or source[key]<=0 or key=="maximumViews" and source[key]<3:
            fail("invalid_character_hull","Actual metric hull needs bounded projection and topology work")
        policy[key]=source[key]
    for key in ("minimumDepth","projectionMarginPixels","minimumRaySeparationSine","minimumHeldoutCoverage","maximumHeldoutOverfill"):
        policy[key]=finite(source.get(key))
        if policy[key]<=0 or key in ("minimumRaySeparationSine","minimumHeldoutCoverage","maximumHeldoutOverfill") and policy[key]>1:
            fail("invalid_character_hull","Actual view comparison needs calibrated positive bounds")
    assembly.program("character.surface.infer-silhouette-hull",hull_program(policy,witnesses),
        ordinary_contract("character","surface-infer-silhouette-hull",["request"],["state","representation","diagnostics","canonicalMutation"]))
