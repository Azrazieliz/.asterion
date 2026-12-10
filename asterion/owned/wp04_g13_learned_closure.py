"""Independent readback of the actual learned branches of ordinary E03/E04."""
from hashlib import sha256
from pathlib import Path
from uuid import UUID

from .collection import _project
from .contracts import OwnedFault
from .package import native_dispatch_body
from .independent_package import Allocation, IndependentPackageReader, Limits, chunk_ref, expect


def fail(message):
    raise OwnedFault("incomplete_worked_fixture", "G13 WP04 learned production: " + message)


def _identity(raw):
    return ":".join(str(UUID(bytes=raw[i:i+16])) for i in (0,16))


def _digest(value):
    return isinstance(value,str) and len(value)==64 and all(c in "0123456789abcdef" for c in value)


def _read_record(reader,table,identity,budget,allocation,kind,*,maximum=None,kernel=None):
    with reader.semantic_record(table,identity,with_payload_digest=True) as selected:
        if selected is None or expect(selected[0].field("type"),"text")!=kind:
            fail("an exact signed mechanism or operative program is absent")
        payload=selected[0].field("payload")
        if table=="mechanisms":
            entry=expect(payload.field("entry"),"text")
            abi=expect(payload.field("abi"),"text")
            if entry!="run" or abi!="asterion.native/1" or expect(payload.field("effects"),"array"):
                fail("an effectful or incompatible dispatcher cannot supply the learned proof")
            program_id=expect(payload.field("program"),"text")
            exact_dispatch=native_dispatch_body(program_id,max_input_bytes=maximum,kernel=kernel)
            budget.charge(work=len(exact_dispatch))
            body,wire_kind,size=chunk_ref(payload.field("body"))
            with reader.chunk(body) as raw:
                budget.charge(work=len(raw.data))
                if raw.kind!=6 or wire_kind!=6 or size!=len(raw.data) or raw.data!=exact_dispatch or sha256(raw.data).hexdigest()!=expect(payload.field("bodySha256"),"text"):
                    fail("actual operative dispatcher bytes differ from the signed body")
            fields=("program","origin") if kind=="owned:program-closure" else (
                "program","origin","parameters","parameterAcquisition","acquisitionState","evidence","nativeModelRevision")
            return {key:_project(payload.field(key),budget,allocation) for key in fields},selected[1]
        return _project(payload,budget,allocation),selected[1]


def _outputs_use_owned_parameters(graph,budget,allocation):
    if (not isinstance(graph,dict) or graph.get("origin")!="asterion-developed"
            or any(not isinstance(graph.get(key),dict) for key in ("inputs","outputs","parameters"))
            or not isinstance(graph.get("nodes"),list) or not graph["nodes"] or "logits" not in graph["outputs"]):
        fail("owned decoder has no actual forward graph producing logits")
    params=graph["parameters"]
    inputs=graph["inputs"]
    allocation.reserve(640*(len(graph["nodes"])+len(params)+len(inputs)+1)+16*sum(len(node["inputs"]) for node in graph["nodes"]))
    frontier={}
    for node in graph["nodes"]:
        budget.charge(work=len(node["inputs"])+4)
        identity=node["id"]
        upstream=node["inputs"]
        if (identity in frontier or identity in inputs or identity in params
                or any(v not in frontier and v not in inputs and v not in params for v in upstream)):
            fail("actual native learned graph has duplicate or unbound operand incidence")
        frontier[identity]=upstream
    visited=set()
    todo=[graph["outputs"]["logits"]]
    while todo:
        key=todo.pop()
        if key in visited:
            continue
        visited.add(key)
        todo.extend(frontier.get(key,()))
        budget.charge(work=1+len(frontier.get(key,())))
    if not visited.intersection(params) or not {"tokens","native"}<=visited:
        fail("learned output does not actually depend on portable weights, text tokens and native context")
    return {name:params[name] for name in sorted(visited.intersection(params))}


def observe_owned_learned(session,role,operation,bindings,source,limits):
    """Read the actual signed package independently, not a result's model report."""
    budget=session.budget
    if (not isinstance(bindings,dict) or not isinstance(limits,dict)
            or set(limits)!={"producer",*bindings} or any(type(n) is not int or not 0<n<=2**31 for n in limits.values())):
        fail("normal producer and every learned dispatcher need exact declared input bounds")
    opts=session.files[role].options
    with Path(session.paths[role]).open("rb") as stream, Allocation(budget) as allocation, IndependentPackageReader(
            stream,budget,limits=Limits(read_bytes=session.grant.read_bytes,closure_bytes=session.grant.read_bytes),
            trusted_keys=opts["trustedKeys"],revoked_keys=opts.get("revokedKeys",()),minimum_epoch=opts.get("minimumEpochs",{}),
            revision=session.revisions[role]) as reader:
        report=reader.report()
        if (report["authority"]!="authorized-for-observation" or any(report[k]!=source[k] for k in ("namespace","revision","signedManifestChunk"))
                or report["profile"]!=session.files[role].profile):
            fail("actual package is not the authorized exact receiver revision")
        export=reader.selected.info["exports"].get(operation)
        if export is None or _identity(export[0])!=source["mechanism"]:
            fail("ordinary production operation is not exported by the exact sibling mechanism")
        parent,_=_read_record(reader,"mechanisms",source["mechanism"],budget,allocation,"owned:program-closure",maximum=limits["producer"],kernel="native.program")
        production,program_hash=_read_record(reader,"objects",parent["program"],budget,allocation,"owned:native-program")
        if parent["origin"]!="asterion-developed":
            fail("ordinary source operation is not an Asterion-owned program")
        referenced=set()
        todo=[production]
        while todo:
            value=todo.pop()
            budget.charge(work=1)
            if isinstance(value,dict):
                if value.get("op")=="native.invoke" and isinstance(value.get("request"),dict):
                    target=value["request"].get("fields",{}).get("operation",{})
                    if isinstance(target,dict) and target.get("op")=="const" and isinstance(target.get("value"),str):
                        referenced.add(target["value"])
                todo.extend(value.values())
            elif isinstance(value,list):
                todo.extend(value)
        if not set(bindings.values())<=referenced:
            fail("the actual ordinary signed producer has no connected learned operation for a required role")
        trained={}
        verified={}
        for name,identity in sorted(bindings.items()):
            child,_=_read_record(reader,"mechanisms",identity,budget,allocation,"owned:learned-closure",maximum=limits[name],kernel="sequence.decode")
            program,child_hash=_read_record(reader,"objects",child["program"],budget,allocation,"owned:sequence-program")
            if (child["origin"]!="asterion-developed" or program.get("origin")!="asterion-developed"
                    or child["acquisitionState"] not in ("trained_candidate","accepted")
                    or not _digest(child["nativeModelRevision"]) or not child["evidence"]):
                fail("operative sequence graph does not have trained and evidenced native ownership")
            reachable=_outputs_use_owned_parameters(program.get("forward"),budget,allocation)
            roster={}
            for parameter,edge in reachable.items():
                if not isinstance(edge,dict):
                    fail("actual learned graph has no operative parameter reference")
                name_in_model=edge.get("owned_name")
                declared=child["parameters"].get(name_in_model)
                proof=child["parameterAcquisition"].get(name_in_model,{})
                if (declared!={k:v for k,v in edge.items() if k!="owned_name"}
                        or type(proof.get("updates")) is not int or proof["updates"]<=0
                        or not proof.get("objectives") or not proof.get("evidence")):
                    fail("reachable learned weight lacks exact acquired provenance or differs from its owned descriptor")
                shape=edge.get("shape")
                count=1
                if not isinstance(shape,list) or not shape:
                    fail("actual parameter shape is invalid")
                for size in shape:
                    if type(size) is not int or size<=0:
                        fail("actual parameter has invalid dimension")
                    count*=size
                chunks=edge.get("chunks")
                if (edge.get("dtype")!="<f4" or edge.get("bytes")!=count*4 or not _digest(edge.get("sha256"))
                        or not isinstance(chunks,list) or not chunks):
                    fail("actual reachable parameter does not expose a bounded full byte extent")
                key=(edge["sha256"],tuple((chunk["chunk"],chunk["kind"],chunk["bytes"]) for chunk in chunks))
                if key not in verified:
                    h=sha256()
                    total=0
                    for digest,wire_kind,size in key[1]:
                        with reader.chunk(digest) as raw:
                            budget.charge(work=len(raw.data))
                            if wire_kind!=6 or raw.kind!=6 or size!=len(raw.data) or size<=0 or total+size>count*4:
                                fail("a real required native weight chunk is absent or unauthentic")
                            h.update(raw.data)
                            total+=size
                    if h.hexdigest()!=edge["sha256"] or total!=count*4:
                        fail("actual concatenated learned weight bytes differ from the graph descriptor")
                    verified[key]=total
                roster[name_in_model]={"sha256":edge["sha256"],"bytes":verified[key],"evidence":sorted(proof["evidence"]),
                    "actualNativeChunks":[{"chunk":digest,"kind":kind,"bytes":size} for digest,kind,size in key[1]]}
            trained[name]={"mechanism":identity,"programSha256":child_hash,"modelRevision":child["nativeModelRevision"],
                           "parameters":roster,"evidence":sorted(child["evidence"])}
        reader.unchanged_source()
        return {"actualProductionGraphSha256":program_hash,"actualLearnedPrograms":trained,
                "actualParameterBytes":sum(verified.values())}
