"""Actual E08 graph replay across the D20 disposable posting-cache intervention."""
from copy import deepcopy
from pathlib import Path
import re

from .contracts import OwnedFault, digest
from .native_evaluation import observed_fingerprint
from .wp03_visual_trials import eq, reader, ref, step, truth_check


KEY="d20GraphReplay"
OUTPUT="d20-independent-graph-replay"
ORIGINAL="d20-exact-recognition-original"
METRIC="indexed_exhaustive_equivalence"
STAGES=("d20-warm-graph","d20-after-eviction-graph")


def fail(message):
    raise OwnedFault("incomplete_d20_graph_replay", message)


def _identity(handle):
    return handle["namespace"],handle["revision"]


def graph_scope(graph,producer,taxonomy,frontier):
    from .d14_identification_trials import _handle, _owner, _sha
    if (not isinstance(graph,dict) or set(graph)!={"operation","taxonomy","characters","source","seed"}
            or not isinstance(graph["operation"],str) or not re.fullmatch(r"produce/[A-Za-z0-9_.-]{1,160}",graph["operation"])
            or type(graph["seed"]) is not int or not 0<=graph["seed"]<2**64
            or not all(_owner(value["namespace"]) and _sha(value["revision"]) for value in (producer,taxonomy))):
        fail("D20 requires one exact ordinary directly invokable learned E08 producer")
    catalog=_handle(graph["taxonomy"],operation="taxonomy.page",taxonomy=True)
    if _identity(catalog)!=_identity(taxonomy) or producer["namespace"]==taxonomy["namespace"]:
        fail("E08 must consume the exact K07 whose physical posting cache is being intervened on")
    chars=graph["characters"]
    if not isinstance(chars,dict) or set(chars)!=set(frontier):
        fail("D20 must independently pin a real K01 comparison mechanism for each viable candidate")
    chars={who:_handle(chars[who],operation="character.graph-match") for who in frontier}
    owners={value["namespace"] for value in chars.values()}
    if len(owners)!=len(chars) or owners&{producer["namespace"],taxonomy["namespace"]}:
        fail("D20 viable graphs require distinct standalone K01 owner authority")
    source=graph["source"]
    if (not isinstance(source,dict) or set(source)!={"filename","size","sha256","extent","maximumBytes"}
            or not isinstance(source["filename"],str) or not re.fullmatch(r"[A-Za-z0-9_.-]{1,160}\.png",source["filename"])
            or not _sha(source["sha256"]) or type(source["size"]) is not int or type(source["maximumBytes"]) is not int
            or not 0<source["size"]<=source["maximumBytes"]<=32<<20 or not isinstance(source["extent"],list)
            or len(source["extent"])!=2 or any(type(axis) is not int or not 1<=axis<=16384 for axis in source["extent"])
            or source["extent"][0]*source["extent"][1]>16_777_216):
        fail("D20 needs exact independently decodable untouched held-out original image bytes")
    return {"graph":deepcopy(graph),"producer":deepcopy(producer),"taxonomy":deepcopy(taxonomy),
            "frontier":list(frontier),"roles":{f"d20-character-{i}":chars[who] for i,who in enumerate(frontier)}}


def reader_policy(scope):
    source=scope["graph"]["source"]
    return reader(source["extent"],source["maximumBytes"])


def verify_route(request,frozen,truth):
    worked=frozen.get("workedObservations",{}).get("D20",{})
    declares=KEY in request
    if not declares and "unchanged_graph_calls" not in worked and "D20Graph" not in truth:
        return None
    if (frozen["profile"]!="E08" or frozen["gate"]!="G10" or frozen.get("fixtures")!=["D20"]
            or request.get(KEY) is not True or worked.get("unchanged_graph_calls")!=METRIC
            or frozen.get("instruments",{}).get(METRIC,{}).get("identity")!=METRIC
            or frozen["instruments"][METRIC].get("kind")!="exact"):
        fail("D20 real graph work cannot be credited through a generic posting/cache observer")
    scope=truth.get("D20Graph")
    if not isinstance(scope,dict) or set(scope)!={"graph","producer","taxonomy","frontier","roles"}:
        fail("D20 graph acceptance requires its exact independently frozen source roster")
    if scope!=graph_scope(scope["graph"],scope["producer"],scope["taxonomy"],truth["frontier"]):
        fail("D20 actual graph allocation differs from its independent frontier")
    experiments=request.get("experiments",{})
    if set(experiments)!={"candidate"} or request.get("outputObservations")!={"candidate":{ORIGINAL:reader_policy(scope)}}:
        fail("D20 must independently reopen precisely one actual original")
    experiment=experiments["candidate"]
    if experiment.get("immutableReceivers")!=["taxonomy","recognition",*scope["roles"]]:
        fail("D20 graph calls must preserve all independently admitted originals")
    removed={"d20-admit",ORIGINAL,*STAGES}
    steps=experiment.get("steps",[])
    ids=[row["id"] for row in steps]
    points=("warm-compare","delete","reopen-taxonomy","still-deleted","rebuilt-files")
    if (len(ids)!=len(set(ids)) or any(key not in ids for key in points)
            or [ids.index(key) for key in points]!=sorted(ids.index(key) for key in points)
            or steps!=extend([row for row in steps if row["id"] not in removed],scope)):
        fail("D20 graph route must execute on both sides of actual posting eviction and reopen")
    for identity,method,operation in (("delete","projectionCache","evict"),("still-deleted","projectionCache","state")):
        row=steps[ids.index(identity)]
        if row.get("file")!="taxonomy" or row.get("request",{}).get("method")!=method or row["request"].get("operation")!=operation:
            fail("D20 graph route must actually delete and verify the exact physical cache")
    reopen=steps[ids.index("reopen-taxonomy")]
    if reopen.get("kind")!="reopen" or reopen.get("file")!="taxonomy":
        fail("D20 graph route must discard and reopen the same actual posting session")
    return scope


def _call(scope,identity,source):
    g=scope["graph"]
    revision=scope["producer"]["revision"]
    return step(identity,"recognition","nativeInvoke",operation=g["operation"],revision=revision,seed=g["seed"],
        inputs={"instruction":"Identify the visible subjects and scene evidence.", "revision":revision,
                "seed":g["seed"],"deterministic":True,"taxonomy":deepcopy(g["taxonomy"]),
                "characters":[deepcopy(g["characters"][who]) for who in scope["frontier"]],
                "nativeInputs":{"source":[source]}})


def extend(steps,scope):
    source=scope["graph"]["source"]
    prepare=[{"id":"d20-admit","kind":"d20GraphAdmit","file":"recognition","scope":deepcopy(scope)},
             step(ORIGINAL,"recognition","nativeImport",hostBinding="d20-original",mime="image/png",
                  filename=source["filename"],expectedBytes=source["size"],maximumBytes=source["maximumBytes"],
                  expectedSha256=source["sha256"],artifacts=[(ORIGINAL,"")])]
    expanded=[]
    for row in steps:
        expanded.append(row)
        if row["id"] in {"warm-compare","still-deleted"}:
            identity=STAGES[0 if row["id"]=="warm-compare" else 1]
            expanded.append(_call(scope,identity,ref(ORIGINAL)))
    return prepare+expanded


def admit(runner,scope,fixed):
    expected={"recognition":("E08",scope["producer"]),"taxonomy":("K07",scope["taxonomy"]),
              **{name:("K01",handle) for name,handle in scope["roles"].items()}}
    if scope!=graph_scope(scope["graph"],scope["producer"],scope["taxonomy"],scope["frontier"]):
        fail("D20 admits only its canonical preselected portable graph scope")
    if set(expected)!=set(fixed) or set(expected)!=set(runner.files) or runner.primary!="recognition":
        fail("D20 cannot use unallocated recognition, K07 or Character authority")
    seen=[]
    for role,(profile,pin) in expected.items():
        f=runner.files[role]
        options=runner.options[role]
        if (f.profile!=profile or (f.namespace,f.revision)!=_identity(pin) or f.allowed_effects
                or any(options.get(key) for key in ("edit","construct","signingKeyFile","publication"))
                or (role!="recognition" and options.get("dependencies"))
                or any(runner.paths[role].samefile(path) for path in seen)):
            fail("D20 requires distinct immutable actual signed packages")
        seen.append(runner.paths[role])
    native,posting=runner.options["recognition"],runner.options["taxonomy"]
    cache=posting.get("projectionCache")
    deps=native.get("dependencies",[])
    if (not cache or native.get("projectionCache")!=cache or not isinstance(deps,list)
            or len(deps)!=len(expected)-1
            or any(not isinstance(row,dict) or not isinstance(row.get("path"),str) for row in deps)
            or {(Path(row["path"]).resolve(strict=True),row.get("revision")) for row in deps} !=
               {(runner.paths[role],pin["revision"]) for role,(_,pin) in expected.items() if role!="recognition"}):
        fail("E08 and K07 must use the same protected physical posting cache and exact mounted originals")
    return {"authorized":True,"producer":scope["producer"],"taxonomy":scope["taxonomy"]}


def observe(result,records,scope,budget):
    from .d14_identification_trials import _identity as semantic_id
    native=result.native_state
    steps=native["steps"]
    asset=records.get(ORIGINAL,{})
    source=steps[ORIGINAL]["result"]
    original=scope["graph"]["source"]
    admission=steps["d20-admit"]
    if (admission["observation"].get("operation")!="independent_d20_graph_admission"
            or admission["result"]!={"authorized":True,"producer":scope["producer"],"taxonomy":scope["taxonomy"]}
            or native.get("receiverUnchanged") is not True
            or asset.get("sha256")!=original["sha256"] or asset.get("mediaType")!="image/png"
            or source.get("sha256")!=original["sha256"] or source.get("size")!=original["size"]
            or source.get("state")!="observed_input" or _identity(asset)!=_identity(source)):
        fail("D20 graph replays must use the identical independently reopened untouched original and immutable packages")
    decoded=asset.get("decoded",{})
    frames=decoded.get("frames",[])
    if (decoded.get("decoder")!="independent-still-expanded-rgba16/1" or len(frames)!=1
            or [frames[0].get("width"),frames[0].get("height")]!=original["extent"]):
        fail("D20 graph replay original must independently decode at its frozen full extent")
    deleted=steps["delete"]
    empty=steps["still-deleted"]
    if (deleted["observation"].get("operation")!="projectionCache" or empty["observation"].get("operation")!="projectionCache"
            or type(deleted["result"].get("deletedBitmapFiles")) is not int or deleted["result"]["deletedBitmapFiles"]<1
            or deleted["result"].get("canonicalBytesDeleted")!=0 or empty["result"].get("bitmapFiles")!=0):
        fail("D20 actual graph comparison must cross observable physical posting deletion only")
    producer=scope["producer"]
    g=scope["graph"]
    proofs=[]
    for identity in STAGES:
        row=steps[identity]
        observed,envelope=row["observation"],row["result"]
        construction=envelope.get("result",{})
        if (observed.get("actualNativeDispatch") is not True or observed.get("nativeRequestMethod")!="nativeInvoke"
                or observed.get("nativeOperation")!=g["operation"] or observed.get("requestDigest")!=digest(_call(scope,identity,source)["request"])
                or (observed.get("sourceNamespace"),observed.get("sourceRevision"))!=_identity(producer)
                or _identity(envelope)!=_identity(producer) or construction.get("state")!="unaccepted-candidate"
                or not semantic_id(construction.get("construction"),producer["namespace"])
                or not isinstance(envelope.get("receipt"),dict) or envelope["receipt"]!=observed.get("nativeReceipt")
                or type(envelope["receipt"].get("fuel")) is not int or envelope["receipt"]["fuel"]<=0):
            fail("D20 expected an actual fresh signed E08 dispatch, not a replayed producer label")
        bodies=[item.get("payload") for item in construction.get("objects",[])
                if item.get("id")==construction["construction"] and item.get("type")=="owned:E08-construction"]
        if (len(bodies)!=1 or not isinstance(bodies[0],dict) or bodies[0].get("source")!=source
                or bodies[0].get("pixels",{}).get("sourceSha256")!=original["sha256"] or bodies[0].get("taxonomy")!=g["taxonomy"]
                or bodies[0].get("interpretationState")!="grounded-interpretation" or bodies[0].get("canonical_write") is not False):
            fail("D20 recognition did not resolve the actual E08 original and exact K07 scope")
        decisions=bodies[0].get("identifications")
        if not isinstance(decisions,list) or len(decisions)!=1 or decisions[0].get("pageScanComplete") is not True:
            fail("D20 bounded graph replay requires one fully enumerated actual subject")
        decision=decisions[0]
        candidates=decision.get("candidates")
        if not isinstance(candidates,list) or len(candidates)!=len(scope["frontier"]):
            fail("D20 graph replay did not independently realize the expected candidate frontier")
        by_id={row.get("identity"):row for row in candidates}
        dependencies=envelope.get("dependencies")
        if set(by_id)!=set(scope["frontier"]) or not isinstance(dependencies,list):
            fail("D20 actual graph dependencies and canonical frontier are required")
        budget.charge(work=len(dependencies)*16+64)
        rows=[]
        for who in scope["frontier"]:
            handle=g["characters"][who]
            candidate=by_id[who]
            graph=candidate.get("graph")
            linked=candidate.get("character")
            if (not isinstance(linked,dict) or any(linked.get(key)!=handle[key] for key in ("namespace","revision","object"))
                    or not isinstance(graph,dict) or not isinstance(graph.get("assignments"),list) or not graph["assignments"]
                    or type(graph.get("bestCost")) not in (int,float)):
                fail("D20 graph work must reach the exact K01 correspondence, not return an unresolved placeholder")
            calls=[row for row in dependencies if isinstance(row,dict) and row.get("caller")==producer["namespace"]
                   and row.get("consumerRevision")==producer["revision"] and row.get("leaseOperation")=="invoke"
                   and all(row.get(key)==handle[key] for key in ("namespace","revision","lease","lease_epoch","generation"))
                   and isinstance(row.get("operation"),str) and (row["operation"]=="character.graph-match"
                   or row["operation"].startswith("character.graph-match/"))]
            if len(calls)!=1:
                fail("D20 needs the actual unique authorized graph invocation for each surviving K01")
            rows.append({"identity":who,"graphDigest":observed_fingerprint(graph,budget),
                         "operation":calls[0]["operation"],"authorizedDerivative":list(_identity(calls[0])),
                         "probability":candidate.get("probability")})
        proofs.append({"subject":decision.get("subject"),"rows":rows})
    if not isinstance(proofs[0]["subject"],str) or proofs[0]!=proofs[1]:
        fail("D20 actual graph comparisons changed following physical posting eviction")
    return {"sameGraphCallsAndResults":True,"originalSha256":asset["sha256"],"frontier":[row["identity"] for row in proofs[0]["rows"]]}


def checks():
    root="/conventional/"+OUTPUT
    return [eq(root+"/sameGraphCallsAndResults",True),truth_check(root+"/originalSha256","/D20Graph/graph/source/sha256"),
            truth_check(root+"/frontier","/frontier")]
