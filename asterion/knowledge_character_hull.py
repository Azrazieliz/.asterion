"""Exact signed calibrated silhouettes feeding native K01 visual hull inference."""
from .knowledge_providers import (At, Both, C, Call, G, I, L, Len, Map, Merge, Program, Q, R, Require, T, V, Z,
    fail, finite, ordinary_contract)
from .owned.production_native import scoped_request
from .owned.resolver_native import const, get


def hull_program(policy, witnesses, *, population=False):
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
    functions["hull.solve"]={"parameters":["request"],"body":L([
        ("sources",Require(Both(Q("ge",Len(G(V("request"),"/witnesses")),C(3)),
            Q("le",Len(G(V("request"),"/witnesses")),C(policy["maximumViews"])),
            Q("eq",Len({"op":"unique","value":Map(G(V("request"),"/witnesses"),G(V("item"),"/evidence"))}),
                Len(G(V("request"),"/witnesses")))),
            G(V("request"),"/witnesses"),"distinct-pinned-Character-fit-and-heldout-views")),
        ("views",Map(V("sources"),Call("hull.bind",V("item"),V("request")))),
        ("appearancePolicy",Require(T(Q("eq",G(V("request"),"/inferAppearance",C(False)),C(True)),
            C("appearance" in policy),C(True)),C(True),"actual-enrolled-K01-depth-diffuse-policy")),
        ("semanticsPolicy",Require(T(Q("eq",G(V("request"),"/semanticLayer",C(None)),C(None)),C(True),
            Q("in",G(V("request"),"/semanticLayer"),C(list(policy.get("appearance",{}).get("semanticRegions",{}).get("layers",{}))))),
            C(True),"actual-enrolled-K01-semantic-feature-layer")),
    ],{"op":"geometry.infer-character-hull","request":Merge(V("request"),R(views=V("views"))),"policy":C(policy)})}
    if not population:
        field,face,requested=map(V,("field","face","requested"))
        functions["hull.sample-diffuse"]={"parameters":["field","requested"],"body":L([
            ("face",Require(Both(Q("ge",requested,C(0)),Q("lt",requested,Len(G(field,"/faceMaterials"))),
                Q("eq",Z("rem",requested,C(1)),C(0))),requested,"actual-K01-hull-face-index")),
            ("material",At(G(field,"/faceMaterials"),face)),
        ],T(Q("eq",V("material"),C(None)),R(face=face,state=C("appearance-unresolved"),rgb=C(None)),
            R(face=face,state=C("inferred-heldout-supported-face-diffuse"),colorSpace=G(field,"/colorSpace"),
                rgb=G(At(G(field,"/materials"),V("material")),"/linearRgb"))))}
        functions["hull.sample-semantic"]={"parameters":["field","requested"],"body":L([
            ("face",Require(Both(Q("ge",requested,C(0)),Q("lt",requested,Len(G(field,"/faceAssignments"))),
                Q("eq",Z("rem",requested,C(1)),C(0))),requested,"actual-K01-semantic-hull-face-index")),
            ("assignment",At(G(field,"/faceAssignments"),face)),
        ],T(Q("eq",V("assignment"),C(None)),R(face=face,state=C("semantic-observation-unresolved"),
            feature=C(None),diagnostics=At(G(field,"/faceObservations"),face)),
            Merge(V("assignment"),R(state=C("inferred-heldout-supported-feature"),layer=G(field,"/layer")))))}
        return Program(L([("hull",Call("hull.solve",request)),
            ("field",G(V("hull"),"/representation/appearance",C(None))),
            ("requested",G(request,"/appearanceFaces",C([]))),
            ("samples",T(Q("eq",V("field"),C(None)),C([]),
                Require(Q("le",Len(V("requested")),C(policy["maximumFaces"])),
                    Map(V("requested"),Call("hull.sample-diffuse",V("field"),V("item"))),
                    "bounded-K01-hull-diffuse-query"))),
            ("semantic",G(V("hull"),"/representation/semanticRegions",C(None))),
            ("semanticFaces",G(request,"/semanticFaces",C([]))),
            ("semanticSamples",T(Q("eq",V("semantic"),C(None)),C([]),
                Require(Q("le",Len(V("semanticFaces")),C(policy["maximumFaces"])),
                    Map(V("semanticFaces"),Call("hull.sample-semantic",V("semantic"),V("item"))),
                    "bounded-K01-hull-owned-semantic-query"))),
        ],R(state=G(V("hull"),"/state"),representation=G(V("hull"),"/representation"),
            diagnostics=Merge(V("hull"),R(appearanceSamples=V("samples"),semanticSamples=V("semanticSamples"))),
            canonicalMutation=C(False))),functions)
    components=G(request,"/components")
    grid=G(request,"/grid")
    extent=Z("mul",Z("mul",Z("mul",At(grid,C(0)),At(grid,C(1))),At(grid,C(2))),Len(components))
    one=R(component=G(V("item"),"/component"),result=Call("hull.solve",
        Merge(V("frame"),R(component=G(V("item"),"/component"),witnesses=G(V("item"),"/witnesses")))))
    return Program(L([
        ("frame",R(frame=G(request,"/frame"),origin=G(request,"/origin"),grid=grid,cellMetres=G(request,"/cellMetres"),
            inferAppearance=G(request,"/inferAppearance",C(False)))),
        ("requested",Require(Both(Q("ge",Len(components),C(2)),Q("le",Len(components),C(policy["maximumComponents"])),
            Q("eq",Len({"op":"unique","value":Map(components,G(V("item"),"/component"))}),Len(components)),
            Q("eq",Len(grid),C(3)),Q("le",extent,C(policy["maximumCombinedCells"]))),components,
            "distinct-enrolled-Character-component-requests-and-aggregate-grid-admission")),
        ("results",Map(V("requested"),one)),
        ("comparison",{"op":"geometry.compare-character-hulls","request":Merge(V("frame"),R(components=V("results")))}),
    ],R(state=G(V("comparison"),"/state"),components=V("results"),comparison=V("comparison"),canonicalMutation=C(False))),functions)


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
    if "minimumFreeSpaceSeparationMetres" in source:
        margin=finite(source["minimumFreeSpaceSeparationMetres"])
        if margin<=0:
            fail("invalid_character_hull","Front-depth witnesses require calibrated positive free-space separation")
        policy["minimumFreeSpaceSeparationMetres"]=margin
    if source.get("appearance") is not None:
        appearance=source["appearance"]
        if not isinstance(appearance,dict) or appearance.get("schema")!="asterion.character-depth-diffuse-policy/1":
            fail("invalid_character_hull","Depth-registered Character appearance requires a scoped native policy")
        limits={"maximumSamples":3,"minimumPixelsPerFacePerView":3,"minimumFitViews":2,"minimumHeldoutViews":1}
        color={}
        for key,minimum in limits.items():
            value=appearance.get(key)
            if type(value) is not int or value<minimum:
                fail("invalid_character_hull","Depth-diffuse inference requires a finite sample allowance and independent support")
            color[key]=value
        if (color["maximumSamples"]>policy["maximumEvidencePixels"] or
            color["minimumPixelsPerFacePerView"]>color["maximumSamples"] or
            color["minimumFitViews"]+color["minimumHeldoutViews"]>policy["maximumViews"]):
            fail("invalid_character_hull","Depth-diffuse requirements exceed admitted visible capture scope")
        for key in ("maximumRegistrationErrorMetres","maximumDepthIntervalMetres","maximumFitChannelError",
                    "maximumHeldoutChannelError","maximumCalibratedChannelUncertainty"):
            color[key]=finite(appearance.get(key))
            if color[key]<=0 or key.endswith(("ChannelError","Uncertainty")) and color[key]>1:
                fail("invalid_character_hull","Depth-diffuse inference needs finite calibrated depth and RGB tolerances")
        if color["maximumCalibratedChannelUncertainty"]>min(color["maximumFitChannelError"],color["maximumHeldoutChannelError"]):
            fail("invalid_character_hull","Diffuse certification cannot exceed the admitted channel calibration uncertainty")
        if appearance.get("semanticRegions") is not None:
            semantic=appearance["semanticRegions"]
            if not isinstance(semantic,dict) or semantic.get("schema")!="asterion.character-depth-semantic-region-policy/1":
                fail("invalid_character_hull","Semantic inference requires an exact owner-enrolled visible feature layer")
            form=character.get("identity",{}).get("canonicalForm")
            if not isinstance(form,str) or not 0<len(form)<=256:
                fail("invalid_character_hull","Semantic evidence is scoped to the exact native Character form")
            features=character.get("features",{})
            known={}
            for identity,row in features.items():
                for label in (identity,row.get("canonicalLabel")):
                    if isinstance(label,str) and 0<len(label)<=256:
                        known.setdefault(label,set()).add(identity)
            layers=semantic.get("layers")
            if not isinstance(layers,dict) or not layers:
                fail("invalid_character_hull","Semantic inference must select existing Character feature layers explicitly")
            result={"characterForm":form,"layers":{}}
            for layer,scope in layers.items():
                if not isinstance(layer,str) or not 0<len(layer)<=256 or not isinstance(scope,dict) or scope.get("scope")!="exclusive-visible-surface":
                    fail("invalid_character_hull","Choose exact mutually exclusive feature scope for each observed surface layer")
                chosen=scope.get("features")
                if not isinstance(chosen,list) or not chosen or any(not isinstance(value,str) or len(known.get(value,()))!=1 for value in chosen):
                    fail("invalid_character_hull","Semantic regions may not introduce unknown or ambiguous Character features")
                allowed={next(iter(known[value])) for value in chosen}
                if len(allowed)!=len(chosen):
                    fail("invalid_character_hull","Distinct semantic features must not be repeated through alternate names")
                result["layers"][layer]={"features":{label:next(iter(ids)) for label,ids in known.items()
                    if len(ids)==1 and next(iter(ids)) in allowed}}
            for key,minimum in {"minimumPixelsPerFacePerView":3,"minimumFitViews":2,"minimumHeldoutViews":1}.items():
                value=semantic.get(key)
                if type(value) is not int or value<minimum:
                    fail("invalid_character_hull","Retain actual multi-corner and work-disjoint semantic evidence")
                result[key]=value
            if (result["minimumPixelsPerFacePerView"]>color["maximumSamples"] or
                result["minimumFitViews"]+result["minimumHeldoutViews"]>policy["maximumViews"]):
                fail("invalid_character_hull","Semantic support requirements exceed enrolled capture scope")
            confidence=finite(semantic.get("minimumRegisteredConfidence"))
            if not 0<confidence<=1:
                fail("invalid_character_hull","The registered semantic observation threshold must be within its confidence domain")
            result["minimumRegisteredConfidence"]=confidence
            color["semanticRegions"]=result
        policy["appearance"]=color
    maximum=source.get("maximumComponents",1)
    if type(maximum) is not int or maximum<=0:
        fail("invalid_character_hull","The simultaneous envelope count needs an owned positive bound")
    policy["maximumComponents"]=maximum
    if maximum>1:
        combined=source.get("maximumCombinedCells")
        if type(combined) is not int or combined<=0 or combined>policy["maximumCells"]*maximum:
            fail("invalid_character_hull","Simultaneous Character reconstruction needs an aggregate cell bound")
        policy["maximumCombinedCells"]=combined
        assembly.program("character.surface.infer-silhouette-components",hull_program(policy,witnesses,population=True),
            ordinary_contract("character","surface-infer-silhouette-components",["request"],["state","components","comparison","canonicalMutation"]))
    assembly.program("character.surface.infer-silhouette-hull",hull_program(policy,witnesses),
        ordinary_contract("character","surface-infer-silhouette-hull",["request"],["state","representation","diagnostics","canonicalMutation"]))
