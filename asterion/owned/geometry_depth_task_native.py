"""Recoverable ordinary E03 production from exact selected depth originals."""
from ..knowledge_providers import (At, Both, C, Call, Concat, Either, Filter, G, I, L, Len, List, Map, Merge,
    Program, Q, R, Range, Require, T, V, Z)
from .geometry_poisson_native import poisson_functions, poisson_policy
from .geometry_surface_native import surface_policy
from .production_native import native_invocation, native_result, resource_functions, uuid_functions, value_functions
from .visual_tiling_native import _request

RESUME="asterion.measured-depth-scene-continuation/1"
FRONTIER="asterion.measured-depth-scene-frontier/1"


def measured_depth_task_program(namespace,plan,operations):
    entries={name:operations[operation] for name,operation in plan["entries"].items()}
    p=poisson_policy(plan["solid_reconstruction"])
    surface=surface_policy(plan["surface_preparation"])
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**poisson_functions(namespace,plan,entries)}
    context=V("taskContext")
    prior=G(context,"/continuation",C(None))
    first=Q("eq",prior,C(None))
    captured=I("/request")
    request=Merge(C(plan["request_defaults"]),captured)
    identity={"op":"digest","domain":"owned-E03-measured-scene-task/v1",
        "value":R(entry=G(context,"/entry"),request=request,context=G(context,"/context"),
            pins=G(context,"/pins"),dependencies=G(context,"/dependencyFingerprints"),numeric=G(context,"/numericPolicy"),
            solidPolicy=C(p),surfacePolicy=C(surface))}
    def declare(name,parameters,body):
        functions["depthTask."+name]={"parameters":parameters,"body":body}
    def call(name,*args):
        return Call("depthTask."+name,*args)
    def invoke(name,value):
        return G(native_invocation(namespace,entries[name],value),"/result")
    def roster(value):
        return Map(value,R(handle=G(V("item"),"/handle"),sha256=G(V("item"),"/sha256"),
            color=Q("ne",G(V("item"),"/value/registeredLinearRgb",C(None)),C(None))))
    policy=C(p)
    handles=G(V("request"),"/nativeInputs/depth",C([]))
    state=V("state")
    p0=V("planned")
    row=V("row")
    root=G(state,"/plan")
    frontier=G(state,"/roster")
    original_input=V("originals")
    source_rows=G(row,"/depthSources")
    declare("initialize",["request"],L([
        ("inputScope",Require(Both(Q("gt",Len(handles),C(1)),Q("le",Len(handles),C(p["maximumSources"])),
            Q("eq",Len(G(V("request"),"/nativeInputs/source",C([]))),C(0)),
            Q("eq",Len(G(V("request"),"/nativeInputs/geometry",C([]))),C(0))),
            C(True),"measured-scene-task-needs-only-its-signed-original-depth-sources")),
        ("originals",Call("solid.depth-sources",handles)),
        ("planned",{"op":"geometry.plan-depth-surface","sources":original_input,"policy":policy}),
    ],R(schema=C(FRONTIER),plan=p0,roster=roster(original_input),completed=C([]),provisional=C(None))))
    declare("record",["state","request"],L([
        ("index",Len(G(state,"/completed"))),
        ("row",At(G(root,"/solidReconstruction/components"),V("index"))),
        ("originals",Call("solid.depth-sources",Map(source_rows,At(handles,V("item"))))),
        ("pinned",Require(Q("eq",roster(original_input),Map(source_rows,At(frontier,V("item")))),
            original_input,"depth-task-source-revision-and-hash-changed-between-stages")),
        ("localIndex",Range(C(0),Len(source_rows))),
        ("primary",G(row,"/topologySource",C(None))),
        ("localRow",Merge(row,R(depthSources=V("localIndex")),T(Q("eq",V("primary"),C(None)),C({}),
            R(topologySource=At(Require(Q("in",V("primary"),source_rows),
                Filter(V("localIndex"),Q("eq",At(source_rows,V("item")),V("primary"))),
                "depth-task-primary-topology-original-is-missing"),C(0)))))),
        ("new",{"op":"geometry.reconstruct-solid",
            "asset":R(frame=G(root,"/scope/frame"),lengthUnit=C("m"),joints=C([]),materials=C([
                {"id":"unmeasured-diagnostic-surface","base_color":[.5,.5,.5,1.],"metallic":0.,"roughness":1.}]),
                components=List(R(id=G(row,"/component"),material=C(0),weights=C([]),joint_indices=C([]))),
                surfaceConstruction=R(components=List(R(component=G(row,"/component"),protectedVertices=C([]),featureEdges=C([]))))),
            "request":R(components=List(V("localRow"))),"sources":V("pinned"),"policy":policy}),
    ],T(Q("eq",G(V("new"),"/state"),C("reconstructed")),
        Merge(state,R(completed=Concat(G(state,"/completed"),List(V("new"))))),
        Merge(state,R(provisional=Require(Q("eq",G(V("new"),"/state"),C("provisional-hidden-completion")),
            V("new"),"unresolved-measured-reconstruction-cannot-be-published"))))))
    final_result=native_result("E03",namespace,plan,
        payload=Merge(V("asset"),R(nativeStateRetained=C(True),reconstructionStatus=C("depth-reconstructed"),independentGeometryVerification=C("pending"))),
        construction=R(asset=V("asset"),surfaceSourceAsset=G(V("reconstruction"),"/asset"),
            surfaceProducer=C(plan["operation"]),surfacePreparation=V("prepared"),surfaceRequirements=V("requirements"),
            solidReconstruction=V("reconstruction"),openDepthEvidence=G(V("reconstruction"),"/openDepthEvidence"),
            closedDepthEvidence=G(V("reconstruction"),"/closedDepthEvidence"),exportVerification=V("verified"),
            capturedAppearance=G(V("asset"),"/extras/asterionCapturedAppearance",C(None)),
            automaticDepthSourcePlan=G(root,"/sourcePlan"),nativeConstruction=G(root,"/scope"),
            depthSources=frontier,rigRequirements=C({"components":[],"jointAnchors":[],"poses":[]}),
            learnedProposalUsed=C(False),directOriginalDepthConstruction=C(True),
            recoverabilityEvidence=R(taskBound=C(True),scope=V("taskScope"),resumableRegionCount=Len(G(state,"/completed"))),
            empiricalAcceptance=C("pending")),
        encoded=V("encoded"),format_="glb",medium="media:mesh",acquisition_state=C("original_depth_reconstructed_candidate"))
    declare("finish",["state","request","taskScope"],L([
        ("reconstruction",{"op":"geometry.assemble-depth-task","plan":root,
            "pieces":G(state,"/completed"),"policy":policy}),
        ("requirements",G(V("reconstruction"),"/asset/surfaceConstruction")),
        ("prepared",{"op":"geometry.prepare-surface","asset":G(V("reconstruction"),"/asset"),
            "requirements":V("requirements"),"policy":C(surface)}),
        ("mesh",Require(Q("eq",G(V("prepared"),"/state"),C("prepared")),G(V("prepared"),"/asset"),
            "completed-signed-depth-task-must-produce-editable-geometry")),
        ("captureOriginals",T(Q("gt",Len(Filter(frontier,G(V("item"),"/color"))),C(0)),L([
            ("originals",Call("solid.depth-sources",handles)),
            ("pinned",Require(Q("eq",roster(original_input),frontier),original_input,
                "depth-task-color-must-read-same-pinned-capture-roster")),
        ],V("pinned")),C(None))),
        ("asset",T(Q("ne",V("captureOriginals"),C(None)),G({"op":"geometry.recover-depth-color","asset":V("mesh"),
            "reconstruction":V("reconstruction"),"sources":V("captureOriginals"),"policy":policy},"/asset"),V("mesh"))),
        ("encoded",invoke("export",R(media=V("asset")))),
        ("decoded",invoke("export_decode",R(bytes=G(V("encoded"),"/bytes")))),
        ("verified",Require(Q("eq",G(V("decoded"),"/sourceSha256"),G(V("encoded"),"/sha256")),{
            "op":"geometry.verify-export","asset":V("asset"),"decoded":V("decoded"),"requirements":V("requirements"),
            "policy":C(surface),"openDepthEvidence":G(V("reconstruction"),"/openDepthEvidence"),
            "closedDepthEvidence":G(V("reconstruction"),"/closedDepthEvidence"),
            "directionalAppearanceWitness":T(Both(Either(C(p.get("directionalGloss") is not None or p.get("originalUvTexture") is not None),
                Q("gt",Len(Filter(G(V("asset"),"/extras/asterionCapturedAppearance",C([])),
                    Q("gt",Len(G(V("item"),"/environmentViews",C([]))),C(0)))),C(0))),
                Q("ne",V("captureOriginals"),C(None))),
                R(sources=V("captureOriginals"),policy=policy,receipts=Map(G(V("reconstruction"),"/components"),
                    R(component=G(V("item"),"/component"),sources=G(V("item"),"/sources")))),C(None))},
            "ordinary-E03-task-export-must-reopen-its-exact-produced-bytes")),
    ],_request(final_result,V("request"))))
    provisional_result=native_result("E03",namespace,plan,payload=R(nativeStateRetained=C(True),
        reconstructionStatus=C("provisional-hidden-completion"),exportAvailable=C(False),
        hiddenCompletionStudies=G(state,"/provisional/hiddenCompletionStudies")),
        construction=R(solidReconstruction=G(state,"/provisional"),depthSources=frontier,
            empiricalAcceptance=C("pending")),acquisition_state=C("provisional-hidden-completion"))
    declare("withhold",["state","request"],_request(provisional_result,V("request")))
    stage=L([
        ("scope",identity),
        ("request",request),
        ("state",T(first,call("initialize",V("request")),Require(Both(
            Q("eq",G(prior,"/schema"),C(RESUME)),Q("eq",G(prior,"/scope"),V("scope")),
            Q("eq",G(prior,"/surface/schema"),C(FRONTIER))),
            G(prior,"/surface"),"authenticated-measured-scene-task-and-exact-dependency-scope"))),
        ("total",Len(G(root,"/solidReconstruction/components"))),
        ("complete",Both(Q("eq",first,C(False)),Either(Q("eq",Len(G(state,"/completed")),V("total")),
            Q("ne",G(state,"/provisional"),C(None))))),
        ("next",T(Either(first,V("complete")),state,call("record",state,V("request")))),
        ("native",T(V("complete"),T(Q("eq",G(state,"/provisional"),C(None)),
            call("finish",state,V("request"),V("scope")),call("withhold",state,V("request"))),
            R(state=C("measured-depth-scene-in-progress"),objects=C([]),outputs=C([]),artifacts=C([]),
                completedRegions=Len(G(V("next"),"/completed")),totalRegions=V("total")))),
    ],R(protocol=C("asterion.continuation/1"),status=T(V("complete"),C("completed"),C("yielded")),
        phase=T(V("complete"),C("measured-depth-scene-reopened"),T(first,C("retained-original-depth-plan"),C("retained-measured-region"))),
        nativeState=V("native"),
        continuation=T(V("complete"),C(None),R(schema=C(RESUME),scope=V("scope"),surface=V("next"))),
        retainedArtifacts=C([])))
    authentic=Both(Q("eq",I("/protocol"),C("asterion.continuation/1")),Q("eq",G(context,"/protocol"),C("asterion.task-context/1")),
        Q("eq",G(context,"/authenticated"),C(True)),Q("eq",G(context,"/entry/mechanism"),C(plan["mechanism_identity"])),
        Q("eq",G(context,"/entry/namespace"),C(namespace)),Q("eq",G(context,"/entry/revision"),G(captured,"/revision")),
        Q("eq",G(context,"/request"),captured),Q("eq",G(context,"/context"),I("/context")),
        *[Q("eq",G(context,"/task/"+field),I("/task/"+field)) for field in ("id","stage","idempotenceKey")])
    return Program(L([("taskContext",{"op":"native.query","request":C({"operation":"taskContext"})})],
        Require(authentic,stage,"live-host-authenticated-measured-scene-task")),functions)
