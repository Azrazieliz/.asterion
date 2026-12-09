"""K01-native measured surfaces from the shared E03 original-depth solver."""
from copy import deepcopy

from .knowledge_providers import (At, Both, C, Call, G, I, L, Len, Map, Program, Q, R, Require, V,
    fail, finite, ordinary_contract)
from .owned.geometry_poisson_native import poisson_policy
from .owned.production_native import native_invocation, resource_functions, scoped_request
from .owned.resolver_native import const, get


def install_metric_surface(assembly, character, authorized):
    source=character.get("nativeMetricSurface")
    if source is None:
        return
    fault="invalid_character_metric_surface"
    if not isinstance(source,dict) or source.get("schema")!="asterion.character-original-metric-surface/1":
        fail(fault,"Metric surfaces require a signed native original capture enrollment")
    identity=assembly.item.identity
    form=character.get("identity",{}).get("canonicalForm")
    p=poisson_policy(source.get("poissonPolicy"))
    if p.get("maximumClosedHeldoutFirstHitSigma") is None:
        fail(fault,"A Character metric solid needs separately observed first-hit depth")
    def label(x):
        return isinstance(x,str) and 0<len(x)<=p["maximumLabelBytes"]
    if not label(identity) or not label(form):
        fail(fault,"Enroll captures for the exact Character identity and canonical form")
    scopes=source.get("scopes")
    total_budget=source.get("maximumEncodedBytesPerOperation")
    if (not isinstance(scopes,dict) or not 0<len(scopes)<=p["maximumComponents"]
            or type(total_budget) is not int or not 0<total_budget<=2**63-1):
        fail(fault,"Declare bounded metric construction scopes and aggregate original bytes")
    prepared={}
    largest=0
    for key,spec in scopes.items():
        if (not label(key) or not isinstance(spec,dict) or
                not all(label(spec.get(name)) for name in ("component","surfaceRole","frame","registeredPose"))):
            fail(fault,"Select one registered Character form, pose, component and metric frame")
        assets=spec.get("originals")
        if not isinstance(assets,dict) or not 2<=len(assets)<=p["maximumSources"] or not set(assets)<=set(authorized):
            fail(fault,"Bind distinct, authorized fitting and held-out original roots")
        entries=[]
        seen=set()
        for root,row in assets.items():
            required=("namespace","revision","object","sha256","encodedBytes","role")
            optional=("lease","lease_epoch","generation","selector","binding")
            if (not isinstance(row,dict) or any(not isinstance(row.get(k),str) or not row[k]
                    for k in ("namespace","revision","object","sha256"))
                    or row["revision"]=="self" or not row["object"].startswith(row["namespace"]+":")
                    or len(row["sha256"])!=64 or any(c not in "0123456789abcdef" for c in row["sha256"])
                    or row["sha256"] in seen or type(row.get("encodedBytes")) is not int
                    or not 0<row["encodedBytes"]<=total_budget or row.get("role") not in ("fit","heldout")):
                fail(fault,"Each original needs a distinct immutable digest, role and authorized exact resource")
            seen.add(row["sha256"])
            largest=max(largest,row["encodedBytes"])
            entries.append({**{k:row[k] for k in required+optional if row.get(k) is not None},"evidenceRoot":root})
        if sum(r["encodedBytes"] for r in entries)>total_budget or {r["role"] for r in entries}!={"fit","heldout"}:
            fail(fault,"Both independent roles must fit in the complete original resource admission")
        domain=spec.get("domain")
        if (not isinstance(domain,dict) or not isinstance(domain.get("origin"),list) or len(domain["origin"])!=3
                or any(type(x) not in (int,float) for x in domain["origin"])):
            fail(fault,"Use the original registered metric reconstruction domain")
        origin=[finite(x) for x in domain["origin"]]
        size=finite(domain.get("size"))
        cell=finite(spec.get("targetCellSize"))
        edge=finite(spec.get("targetEdgeLength"))
        components=spec.get("connectedComponents")
        genus=spec.get("genusSum")
        if not 0<cell<size or edge<=0 or type(components) is not int or not 0<components<=p["maximumFaces"] or (
                genus is not None and (type(genus) is not int or not 0<=genus<=p["maximumFaces"])):
            fail(fault,"Bound the metric reconstruction resolution and declared topology")
        component=spec["component"]
        frame=spec["frame"]
        scope={"canonicalIdentity":identity,"canonicalForm":form,"registeredPose":spec["registeredPose"],
               "component":component,"frame":frame}
        prepared[key]={"scope":scope,"originals":entries,
            "asset":{"frame":frame,"lengthUnit":"m","joints":[],"materials":[],
                     "components":[{"id":component,"material":None,"weights":[],"joint_indices":[]}],
                     "surfaceConstruction":{"components":[{"component":component,"protectedVertices":[],"featureEdges":[]}]}},
            "request":{"components":[{"component":component,"surfaceRole":spec["surfaceRole"],
                "depthSources":list(range(len(entries))),"domain":{"origin":origin,"size":size},
                "targetCellSize":cell,"targetEdgeLength":edge,"connectedComponents":components,"genusSum":genus}]}}

    decode="character.surface.decode-metric-original"
    assembly.program(decode,{"schema":"asterion.codec/1","format":"json","maximumBytes":largest},
        ordinary_contract("character","decode-metric-original",["bytes"],["value","sourceSha256"]),kernel="media.decode")
    handle=V("handle")
    functions=resource_functions()
    functions["character.metric-original"]={"parameters":["handle","scope"],"body":L([
        ("metadata",G({"op":"native.query","request":scoped_request(handle,operation=const("resourceInfo"),
            id=get(handle,"/object"))},"/info")),
        ("admitted",Require(Both(Q("eq",G(V("metadata"),"/size"),G(handle,"/encodedBytes")),
            Q("eq",G(V("metadata"),"/sha256"),G(handle,"/sha256"))),C(True),"signed-metric-original-size-digest-before-read")),
        ("raw",Call("read_animation_original",handle)),
        ("decoded",G(native_invocation(assembly.namespace,assembly.operation(decode),R(bytes=G(V("raw"),"/bytes"))),"/result")),
        ("original",G(V("decoded"),"/value")),
        ("bound",Require(Both(Q("eq",G(V("decoded"),"/sourceSha256"),G(handle,"/sha256")),
            Q("eq",G(V("raw"),"/resourcePin/sha256"),G(handle,"/sha256")),
            Q("eq",G(V("original"),"/characterScope"),V("scope")),
            Q("eq",G(V("original"),"/frame"),G(V("scope"),"/frame")),
            Q("eq",G(V("original"),"/measurementState"),C("source-asserted-measured")),
            Q("eq",G(V("original"),"/independentPartition/role"),G(handle,"/role"))),
            V("original"),"same-Character-form-pose-frame-and-independent-measurement")),
    ],R(handle=handle,resourcePin=G(V("raw"),"/resourcePin"),sha256=G(V("decoded"),"/sourceSha256"),value=V("bound")))}
    body=L([
        ("registered",At(C(prepared),I("/request/scope"))),
        ("scope",G(V("registered"),"/scope")),
        ("sources",Map(G(V("registered"),"/originals"),Call("character.metric-original",V("item"),V("scope")))),
        ("result",{"op":"geometry.reconstruct-solid","asset":G(V("registered"),"/asset"),"request":G(V("registered"),"/request"),
            "sources":V("sources"),"policy":C(deepcopy(p))}),
        ("surface",Require(Both(Q("eq",G(V("result"),"/state"),C("reconstructed")),
            Q("eq",Len(G(V("result"),"/unconsumedDepthSources")),C(0)),
            Q("gt",G(V("result"),"/components/0/surface/independentOriginalFirstHitDepth/verifiedHits"),C(0)),
            Q("eq",G(V("result"),"/components/0/surface/closedVertexLinkTopology"),C(True))),
            G(V("result"),"/asset/components/0"),"require-actual-independent-metric-mesh-and-closed-topology")),
    ],R(state=C("supported-inferred-metric-surface"),scope=V("scope"),canonicalMutation=C(False),
        empiricalAcceptance=C("pending"),representation=R(frame=G(V("scope"),"/frame"),units=C("m"),
            vertices=G(V("surface"),"/vertices"),triangles=G(V("surface"),"/triangles"),normals=G(V("surface"),"/normals"),
            reconstructionEvidence=G(V("surface"),"/reconstructionEvidence"),appearance=C(None),rig=C(None)),
        diagnostics=G(V("result"),"/components/0")))
    assembly.program("character.surface.infer-metric-solid",Program(body,functions),
        ordinary_contract("character","surface-infer-metric-solid",["request"],
            ["state","scope","representation","diagnostics","canonicalMutation","empiricalAcceptance"]))
