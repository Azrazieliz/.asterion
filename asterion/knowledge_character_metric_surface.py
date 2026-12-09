"""K01-native measured surfaces from the shared E03 original-depth solver."""
from copy import deepcopy

from .knowledge_providers import (At, Both, C, Call, Entries, Filter, G, I, L, Len, List, Map, Merge, Obj, Program, Q, R, Require, T, V,
    fail, finite, ordinary_contract)
from .owned.geometry_poisson_native import poisson_policy
from .owned.production_native import native_invocation, resource_functions, scoped_request
from .owned.resolver_native import const, get


RESULT_SCHEMA="asterion.character-measured-metric-surface/1"


def metric_candidate_digest(scope,representation,diagnostics):
    return {"op":"digest","domain":"K01-retained-measured-metric-surface/v1",
        "value":R(scope=scope,representation=representation,diagnostics=diagnostics)}


def metric_rig_geometry_digest(scope,representation):
    return {"op":"digest","domain":"K01-measured-body-bind-geometry/v1",
        "value":R(frame=G(scope,"/frame"),units=G(representation,"/units"),
            components=List(R(id=G(scope,"/component"),vertices=G(representation,"/vertices"),
                triangles=G(representation,"/triangles"))))}


def metric_originals(candidate, role):
    return Map(Filter(G(candidate,"/diagnostics/sources"),Q("eq",G(V("item"),"/partition"),C(role))),
        R(sourceGroup=G(V("item"),"/sourceGroup"),sha256=G(V("item"),"/sha256"),
            capture=G(V("item"),"/independentCaptureScope")))


def install_retained_metric_surfaces(assembly, retained, prepared, authorized):
    if retained is None:
        return
    if not isinstance(retained,dict) or not retained or not set(retained)<=set(prepared):
        fail("invalid_character_metric_surface","Choose exact retained candidates only from signed registered metric scopes")
    readers={}
    for key,grant in retained.items():
        if not isinstance(grant,dict) or grant.get("schema")!="asterion.character-retained-metric-surface/1":
            fail("invalid_character_metric_surface","Retain an exact signed metric surface candidate")
        location=grant.get("candidate")
        root=grant.get("evidenceRoot")
        digest=grant.get("candidateDigest")
        required=("namespace","revision","object")
        optional=("lease","lease_epoch","generation","selector","binding")
        if (not isinstance(root,str) or root not in authorized
                or not isinstance(digest,str) or len(digest)!=64 or any(c not in "0123456789abcdef" for c in digest)
                or not isinstance(location,dict) or any(not isinstance(location.get(k),str) or not location[k] for k in required)
                or location["revision"]=="self" or not location["object"].startswith(location["namespace"]+":")):
            fail("invalid_character_metric_surface","Retained metric surface requires an authorized immutable candidate and exact content digest")
        readers[key]={"handle":{k:location[k] for k in required+optional if location.get(k) is not None},
            "scope":prepared[key]["scope"],"evidenceRoot":root,"digest":digest}

    candidate=V("candidate")
    query={"op":"native.query","request":scoped_request(V("handle"),operation=const("get"),kind=const("objects"),
        id=get(V("handle"),"/object"),pointer=const("/payload"))}
    port=Program(L([
        ("grant",At(C(readers),I("/request/scope"))),("handle",G(V("grant"),"/handle")),("query",query),
        ("candidate",G(At(Require(Both(G(V("query"),"/complete"),Q("eq",Len(G(V("query"),"/records")),C(1))),
            G(V("query"),"/records"),"exact-authorized-retained-metric-candidate"),C(0)),"/value")),
        ("representation",Require(Both(Q("eq",G(candidate,"/schema"),C(RESULT_SCHEMA)),
            Q("eq",G(candidate,"/state"),C("supported-inferred-metric-surface")),
            Q("eq",G(candidate,"/canonicalMutation"),C(False)),
            Q("eq",G(candidate,"/scope"),G(V("grant"),"/scope")),
            Q("eq",G(candidate,"/candidateDigest"),G(V("grant"),"/digest")),
            Q("eq",metric_candidate_digest(G(candidate,"/scope"),G(candidate,"/representation"),
                G(candidate,"/diagnostics")),G(V("grant"),"/digest"))),
            G(candidate,"/representation"),"original-retained-metric-surface-scope-and-bytes")),
    ],R(state=C("retained-supported-metric-surface"),scope=G(V("grant"),"/scope"),
        representation=V("representation"),receiverTrainingRequired=C(False),canonicalMutation=C(False),
        constructiveEvidence=metric_originals(candidate,"fit"),validationEvidence=metric_originals(candidate,"heldout"),
        rigBindingGeometryDigest=metric_rig_geometry_digest(G(V("grant"),"/scope"),V("representation")),
        source=R(namespace=G(V("handle"),"/namespace"),revision=G(V("handle"),"/revision"),object=G(V("handle"),"/object"),
            candidateDigest=G(V("grant"),"/digest"),evidenceRoot=G(V("grant"),"/evidenceRoot")))))
    assembly.program("character.surface.read-metric-solid",port,
        ordinary_contract("character","surface-read-metric-solid",["request"],
            ["state","scope","representation","source","constructiveEvidence","validationEvidence",
                "rigBindingGeometryDigest","receiverTrainingRequired","canonicalMutation"]))


def install_metric_rig(assembly, scopes, prepared, retained, authorized):
    entries={key:scope["rig"] for key,scope in scopes.items() if scope.get("rig") is not None}
    if not entries:
        return
    from .knowledge_character_body_rig import body_rig_functions, prepare_body_rig
    if not isinstance(retained,dict) or not set(entries)<=set(retained):
        fail("invalid_character_metric_surface","Rig acquisition must bind an exact retained metric candidate")
    read_op=assembly.operation("character.surface.read-metric-solid")
    functions={}
    result=C(None)

    def pins_rebound(expression, aliases):
        if isinstance(expression,list):
            return [pins_rebound(value,aliases) for value in expression]
        if isinstance(expression,dict):
            return {key:aliases.get(value,value) if key=="name" and isinstance(value,str) and expression.get("op")=="call"
                    else pins_rebound(value,aliases) for key,value in expression.items()}
        return expression

    for index,(key,raw) in enumerate(entries.items()):
        enrolled=prepared[key]["scope"]
        rest=enrolled["registeredPose"]
        config=enrolled.get("registeredConfigurationSha256")
        if (len(rest)!=64 or any(c not in "0123456789abcdef" for c in rest)
                or config is None or isinstance(raw,dict) and "measuredAttachmentRegion" in raw):
            fail("invalid_character_metric_surface","Metric rigging needs the actual exact rest pose and full enrolled bare configuration")
        membership={"registeredPoseSha256":rest,"characterForm":enrolled["canonicalForm"],"bareConfigurationSha256":config}
        already_used={row[field] for row in prepared[key]["originals"] for field in ("evidenceRoot","sha256")}
        policy,sources=prepare_body_rig(raw,membership,authorized,already_used)
        original=body_rig_functions(policy,sources)
        aliases={name:f"metric.rig.{index}.{name.rsplit('.',1)[-1]}" for name in original}
        for name,fn in original.items():
            functions[aliases[name]]=pins_rebound(fn,aliases)
        result=T(Q("eq",V("selected"),C(key)),
            L([("candidate",G(native_invocation(assembly.namespace,read_op,
                R(request=R(scope=V("selected")))),"/result")),
               ("poseRequest",R(frame=G(V("candidate"),"/scope/frame"))),
               ("rigBank",Call(aliases["hull.body-rig.all"],V("poseRequest")))],
              {"op":"geometry.bind-character-metric-rig","candidate":V("candidate"),
               "request":R(frame=G(V("poseRequest"),"/frame"),bodyRigBinding=V("rigBank")),"policy":C(policy)}),
            result)
    body=L([("selected",Require(Q("in",I("/request/scope"),C(list(entries))),I("/request/scope"),
        "actual-enrolled-metric-rig-scope"))],result)
    assembly.program("character.surface.bind-metric-rig",Program(body,functions),
        ordinary_contract("character","surface-bind-metric-rig",["request"],
            ["state","nativeRiggedBody","scope","geometrySource","geometryMutated","canonicalMutation"]))


def install_matched_metric_body(assembly, source, prepared, authorized):
    specs=source.get("matched")
    if specs is None:
        return
    if not isinstance(specs,dict) or not specs or not set(specs)<=set(prepared):
        fail("invalid_character_metric_surface","Metric render bindings must match enrolled Character scopes")
    fault="invalid_character_metric_surface"

    def pin(row):
        if not isinstance(row,dict) or row.get("schema")!="asterion.character-retained-metric-result/1":
            fail(fault,"Retain actual independently enrolled metric rig and material results")
        source=row.get("candidate")
        root=row.get("evidenceRoot")
        digest=row.get("candidateDigest")
        required=("namespace","revision","object")
        optional=("lease","lease_epoch","generation","selector","binding")
        if (not isinstance(source,dict) or any(not isinstance(source.get(k),str) or not source[k] for k in required)
                or source["revision"]=="self" or not source["object"].startswith(source["namespace"]+":")
                or not isinstance(root,str) or root not in authorized
                or not isinstance(digest,str) or len(digest)!=64 or any(c not in "0123456789abcdef" for c in digest)):
            fail(fault,"Require exact immutable authorized metric binding results and content digest")
        return {"handle":{k:source[k] for k in required+optional if source.get(k) is not None},
            "evidenceRoot":root,"digest":digest}

    combination={}
    retained={}
    for key,config in specs.items():
        if not isinstance(config,dict) or not {"rig","appearance"}<=config.keys() or set(config)-{"rig","appearance","scene"}:
            fail(fault,"Choose the measured rig and appearance, with an optional prior combined scene")
        rig=pin(config["rig"])
        color=pin(config["appearance"])
        if rig["handle"]==color["handle"] or rig["evidenceRoot"]==color["evidenceRoot"]:
            fail(fault,"A renderer binding needs distinct rig and independently observed appearance results")
        scope=prepared[key]["scope"]
        combination[key]={"rig":rig,"appearance":color,"scope":scope}
        if config.get("scene") is not None:
            retained[key]={**pin(config["scene"]),"scope":scope}

    handle=V("handle")
    query={"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
        id=get(handle,"/object"),pointer=const("/payload"))}
    def read_result(domain):
        return L([
            ("handle",G(V("pin"),"/handle")),("query",query),
            ("value",G(At(Require(Both(G(V("query"),"/complete"),Q("eq",Len(G(V("query"),"/records")),C(1))),
                G(V("query"),"/records"),"exactly-one-admitted-metric-result"),C(0)),"/value")),
        ],Require(Both(Q("eq",G(V("value"),"/scope"),V("scope")),
            Q("eq",{"op":"digest","domain":domain,"value":V("value")},G(V("pin"),"/digest"))),
            V("value"),"exact-authorized-metric-binding-result-and-scope"))
    # Digest domains are literal opcode authority, not supplied by callers.
    domains={"rig":"K01-retained-metric-rig/v1","appearance":"K01-retained-metric-appearance/v1",
        "scene":"K01-retained-metric-rig-diffuse/v1"}
    functions={"metric.match.read."+role:{"parameters":["pin","scope"],"body":read_result(domain)}
        for role,domain in domains.items()}

    body=L([
        ("enrolled",At(C(combination),I("/request/scope"))),
        ("scope",G(V("enrolled"),"/scope")),
        ("rig",Call("metric.match.read.rig",G(V("enrolled"),"/rig"),V("scope"))),
        ("color",Call("metric.match.read.appearance",G(V("enrolled"),"/appearance"),V("scope"))),
        ("candidate",{"op":"geometry.combine-character-metric-body","rig":V("rig"),"appearance":V("color")}),
    ],V("candidate"))
    assembly.program("character.surface.combine-metric-rig-appearance",Program(body,functions),
        ordinary_contract("character","surface-combine-metric-rig-appearance",["request"],
            ["state","scope","nativeRiggedAppearanceBody","bindingGeometryDigest","actualRigCatalogDigest","canonicalMutation"]))

    if not retained:
        return
    candidate=V("candidate")
    reopen=L([
        ("enrolled",At(C(retained),I("/request/scope"))),
        ("handle",G(V("enrolled"),"/handle")),
        ("candidate",Call("metric.match.read.scene",V("enrolled"),G(V("enrolled"),"/scope"))),
        ("body",Require(Both(Q("eq",G(candidate,"/schema"),C("asterion.character-measured-metric-rig-and-diffuse/1")),
            Q("eq",G(candidate,"/state"),C("native-measured-rig-and-diffuse-operate-on-the-same-metric-surface")),
            Q("eq",G(candidate,"/canonicalMutation"),C(False))),
            G(candidate,"/nativeRiggedAppearanceBody"),"actual-reusable-measured-metric-rigged-scene")),
    ],R(state=C("retained-native-rig-and-diffuse-body"),nativeMesh=V("body"),
        bindingGeometryDigest=G(candidate,"/bindingGeometryDigest"),rigCatalogDigest=G(candidate,"/actualRigCatalogDigest"),
        supportedNativeFaces=G(candidate,"/supportedNativeFaces"),unresolvedNativeFaces=G(candidate,"/unresolvedNativeFaces"),
        spatialSceneSource=R(schema=C("asterion.character-metric-matched-spatial-source/1"),handle=V("handle"),
            candidateDigest=G(V("enrolled"),"/digest"),bindingGeometryDigest=G(candidate,"/bindingGeometryDigest"),
            rigCatalogDigest=G(candidate,"/actualRigCatalogDigest")),
        source=R(namespace=G(V("handle"),"/namespace"),revision=G(V("handle"),"/revision"),object=G(V("handle"),"/object"),
            evidenceRoot=G(V("enrolled"),"/evidenceRoot"),candidateDigest=G(V("enrolled"),"/digest")),
        receiverTrainingRequired=C(False),canonicalMutation=C(False)))
    assembly.program("character.surface.read-metric-rig-appearance",Program(reopen,functions),
        ordinary_contract("character","surface-read-matched-rig-appearance",["request"],
            ["state","nativeMesh","bindingGeometryDigest","rigCatalogDigest","supportedNativeFaces",
                "unresolvedNativeFaces","spatialSceneSource","source","receiverTrainingRequired","canonicalMutation"]))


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
    if (not isinstance(scopes,dict) or not scopes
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
            registration=row.get("frameRegistration")
            if registration is not None:
                if (not isinstance(registration,dict)
                        or registration.get("schema")!="asterion.depth-rigid-original-frame-registration/1"
                        or registration.get("depthOriginalSha256")!=row["sha256"]
                        or registration.get("targetFrame")!=spec["frame"] or not label(registration.get("localFrame"))
                        or registration["localFrame"]==spec["frame"] or not isinstance(registration.get("landmarks"),list)
                        or not isinstance(registration.get("worldCaptures"),dict) or not registration["worldCaptures"]):
                    fail(fault,"Bind original-frame registration to its exact authorized independent world landmarks and original depth digest")
                def pinned_hash(value):
                    return isinstance(value,str) and len(value)==64 and all(c in "0123456789abcdef" for c in value)
                captures=registration["worldCaptures"]
                for capture_root,capture in captures.items():
                    if (capture_root not in authorized or not isinstance(capture,dict)
                            or not all(isinstance(capture.get(k),str) and capture[k] for k in ("namespace","revision","object"))
                            or capture["revision"]=="self" or not capture["object"].startswith(capture["namespace"]+":")
                            or not pinned_hash(capture.get("sourceMediaSha256"))
                            or not pinned_hash(capture.get("registeredStateSha256"))):
                        fail(fault,"Pin each independent world landmark capture by its immutable scoped object and original digest")
                if any(not isinstance(mark,dict) or set(mark)!={"pixel","role","evidence","landmark"}
                        or mark["role"] not in ("fit","heldout") or not label(mark["evidence"]) or mark["evidence"] not in captures
                        or not label(mark["landmark"]) for mark in registration["landmarks"]):
                    fail(fault,"Select original landmark IDs; request-authored world coordinates cannot supply calibration evidence")
            entries.append({**{k:row[k] for k in required+optional if row.get(k) is not None},"evidenceRoot":root,
                            **({"frameRegistration":deepcopy(registration)} if registration is not None else {})})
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
        if (not 0<cell<size or edge<=0 or components is not None and
                (type(components) is not int or not 0<components<=p["maximumFaces"]) or
                genus is not None and (type(genus) is not int or not 0<=genus<=p["maximumFaces"])):
            fail(fault,"Bound the metric reconstruction resolution and declared topology")
        component=spec["component"]
        frame=spec["frame"]
        scope={"canonicalIdentity":identity,"canonicalForm":form,"registeredPose":spec["registeredPose"],
               "component":component,"frame":frame}
        configuration=spec.get("registeredConfigurationSha256")
        if configuration is not None:
            if not isinstance(configuration,str) or len(configuration)!=64 or any(ch not in "0123456789abcdef" for ch in configuration):
                fail(fault,"Registered bare configuration must carry its exact signed digest")
            scope["registeredConfigurationSha256"]=configuration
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
    functions["character.metric-landmark-capture"]={"parameters":["world","scope","root"],"body":L([
        ("lookup",{"op":"native.query","request":scoped_request(V("world"),operation=const("get"),kind=const("objects"),
            id=get(V("world"),"/object"),pointer=const("/payload"))}),
        ("one",At(Require(Both(G(V("lookup"),"/complete"),Q("eq",Len(G(V("lookup"),"/records")),C(1))),
            G(V("lookup"),"/records"),"one-original-world-metric-landmark-source"),C(0))),
        ("capture",G(V("one"),"/value")),
    ],Require(Both(Q("eq",G(V("capture"),"/schema"),C("asterion.character-metric-observations/1")),
        Q("eq",G(V("capture"),"/evidenceRoot"),V("root")),
        Q("eq",G(V("capture"),"/sourceMediaSha256"),G(V("world"),"/sourceMediaSha256")),
        Q("eq",G(V("capture"),"/frame"),G(V("scope"),"/frame")),Q("eq",G(V("capture"),"/units"),C("m")),
        Q("eq",G(V("capture"),"/characterForm"),G(V("scope"),"/canonicalForm")),
        Q("eq",G(V("capture"),"/component"),G(V("scope"),"/component")),
        Q("eq",G(V("capture"),"/registeredStateSha256"),G(V("world"),"/registeredStateSha256")),
        Q("in",G(V("capture"),"/epistemic"),C(["measured-metric","triangulated-from-pinned-observations"]))),
        R(capture=V("capture"),witnessRevision=G(V("world"),"/revision"),witnessObject=G(V("world"),"/object")),
        "actual-disjoint-world-calibration-capture-and-original-metric-authority"))}
    functions["character.metric-frame-registration"]={"parameters":["registration","scope"],"body":L([
        ("captures",Obj(Map(Entries(G(V("registration"),"/worldCaptures")),List(At(V("entry"),C(0)),
            Call("character.metric-landmark-capture",At(V("entry"),C(1)),V("scope"),At(V("entry"),C(0)))),"entry"))),
    ],Merge(V("registration"),R(landmarks=Map(G(V("registration"),"/landmarks"),L([
        ("world",At(V("captures"),G(V("selection"),"/evidence"))),
        ("capture",G(V("world"),"/capture")),
        ("original",At(G(V("capture"),"/observations"),G(V("selection"),"/landmark"))),
    ],Require(Both(Q("eq",G(V("original"),"/vertex"),G(V("selection"),"/landmark")),
        Q("eq",G(V("original"),"/visibility"),C("observed")),Q("eq",Len(G(V("original"),"/position")),C(3))),
        R(pixel=G(V("selection"),"/pixel"),role=G(V("selection"),"/role"),evidence=G(V("selection"),"/evidence"),
            worldPointMetres=G(V("original"),"/position"),sourceWork=G(V("capture"),"/sourceWork"),
            sourceMediaSha256=G(V("capture"),"/sourceMediaSha256"),captureLineage=G(V("capture"),"/captureLineage"),
            witnessRevision=G(V("world"),"/witnessRevision"),witnessObject=G(V("world"),"/witnessObject"),
            landmark=G(V("selection"),"/landmark")), "actual-observed-calibration-landmark-not-a-prediction")),"selection"))))}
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
            Q("eq",G(V("original"),"/frame"),G(handle,"/frameRegistration/localFrame",G(V("scope"),"/frame"))),
            Q("eq",G(V("original"),"/measurementState"),C("source-asserted-measured")),
            Q("eq",G(V("original"),"/independentPartition/role"),G(handle,"/role"))),
            V("original"),"same-Character-form-pose-frame-and-independent-measurement")),
    ],R(handle=handle,resourcePin=G(V("raw"),"/resourcePin"),sha256=G(V("decoded"),"/sourceSha256"),value=V("bound"),
        frameRegistration=T(Q("eq",G(handle,"/frameRegistration",C(None)),C(None)),C(None),
            Call("character.metric-frame-registration",G(handle,"/frameRegistration"),V("scope")))))}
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
        ("representation",R(frame=G(V("scope"),"/frame"),units=C("m"),
            vertices=G(V("surface"),"/vertices"),triangles=G(V("surface"),"/triangles"),normals=G(V("surface"),"/normals"),
            topology=R(connectedComponents=G(V("result"),"/components/0/surface/connectedComponents"),
                boundaryLoops=G(V("result"),"/components/0/surface/boundaryLoops"),
                genusSum=G(V("result"),"/components/0/surface/genusSum"),
                scope=C("observed topology of the inferred closed candidate; not a canonical anatomy claim")),
            reconstructionEvidence=G(V("surface"),"/reconstructionEvidence"),appearance=C(None),rig=C(None))),
        ("diagnostics",G(V("result"),"/components/0")),
    ],R(schema=C(RESULT_SCHEMA),state=C("supported-inferred-metric-surface"),scope=V("scope"),canonicalMutation=C(False),
        empiricalAcceptance=C("pending"),representation=V("representation"),diagnostics=V("diagnostics"),
        candidateDigest=metric_candidate_digest(V("scope"),V("representation"),V("diagnostics")),
        rigBindingGeometryDigest=metric_rig_geometry_digest(V("scope"),V("representation"))))
    assembly.program("character.surface.infer-metric-solid",Program(body,functions),
        ordinary_contract("character","surface-infer-metric-solid",["request"],
            ["schema","state","scope","representation","diagnostics","candidateDigest","rigBindingGeometryDigest",
                "canonicalMutation","empiricalAcceptance"]))
    retained=source.get("retained")
    install_retained_metric_surfaces(assembly,retained,prepared,authorized)
    install_metric_rig(assembly,scopes,prepared,retained,authorized)
    install_matched_metric_body(assembly,source,prepared,authorized)
