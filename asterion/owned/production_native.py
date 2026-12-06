"""Compile derivative-owned production control into actual portable terms.

Each plan binds acquired topology entries, native constraints and conventional
codecs. The generic interpreter supplies no domain model. Produced artifacts
contain actual encoder bytes and retained native construction state.
"""
from __future__ import annotations

from .contracts import OwnedFault
from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, map_, concat, merge, require, function


def integer(operator, *args):
    return {"op": "integer", "operator": operator, "args": list(args)}


def uuid_functions():
    hexadecimal = const(list("0123456789abcdef"))
    byte = var("byte")
    adjusted = branch(compare("eq", var("index"), const(6)), integer("or", integer("and", byte, const(15)), const(64)),
        branch(compare("eq", var("index"), const(8)), integer("or", integer("and", byte, const(63)), const(128)), byte))
    return {
        "hex_uuid_byte": function(["byte", "index"], bind([("byte", adjusted)], concat(
            branch(compare("in", var("index"), const([4, 6, 8, 10])), const("-"), const("")),
            at(hexadecimal, integer("div", byte, const(16))), at(hexadecimal, integer("rem", byte, const(16)))))),
        "identity": function(["namespace", "seed", "purpose"], bind([
            ("bytes", {"op": "digest", "domain": "owned-production-identity", "bytes": True,
                       "value": record(namespace=var("namespace"), seed=var("seed"), purpose=var("purpose"))}),
            ("uuid", {"op": "fold", "value": {"op": "range", "start": const(0), "end": const(16)},
                "initial": const(""), "itemName": "index", "body": concat(var("acc"), call("hex_uuid_byte", at(var("bytes"), var("index")), var("index")))}),
        ], concat(var("namespace"), const(":"), var("uuid")))),
    }


def native_invocation(namespace, operation, inputs):
    return {"op": "native.invoke", "request": record(namespace=const(namespace), revision=const("self"),
                                                       operation=const(operation), inputs=inputs)}


def resource_functions():
    handle = var("handle")
    def request(operation, **fields):
        return {"op": "native.query", "request": record(namespace=get(handle, "/namespace"), revision=get(handle, "/revision"),
            operation=const(operation), id=get(handle, "/object"), **fields)}
    return {"read_resource": function(["handle"], bind([
        ("info", get(request("resourceInfo"), "/info")),
        ("size", get(var("info"), "/size")),
        ("count", integer("div", integer("add", var("size"), const((1 << 20) - 1)), const(1 << 20))),
        ("bytes", {"op": "fold", "value": {"op": "range", "start": const(0), "end": var("count")},
            "itemName": "index", "initial": const([]), "body": bind([
                ("start", integer("mul", var("index"), const(1 << 20))),
                ("end", branch(compare("lt", integer("add", var("start"), const(1 << 20)), var("size")),
                               integer("add", var("start"), const(1 << 20)), var("size"))),
            ], concat(var("acc"), get(request("readResource", start=var("start"), end=var("end")), "/bytes")))}),
    ], record(bytes=var("bytes"), metadata=var("info"), handle=handle)))}


def visual_program(profile, namespace, plan, operations):
    if profile not in ("E01", "E02", "E04"):
        raise OwnedFault("incompatible_plan", "Visual flow program target")
    functions = {**uuid_functions(), **resource_functions()}
    required = ("context", "flow", "flow_source", "codec", "source_codec", "source_decode", "export")
    if any(key not in plan["entries"] or plan["entries"][key] not in operations for key in required):
        raise OwnedFault("incomplete_plan", "Visual production lacks an actual owned inference/codec entry")
    entries = {name: operations[operation] for name, operation in plan["entries"].items()}
    context_shape = plan["context_shape"]
    latent_shape = plan["latent_shape"]
    if profile == "E04" and len(latent_shape) != 5 or profile != "E04" and len(latent_shape) != 4:
        raise OwnedFault("incompatible_plan", "Owned native visual extent")
    inputs = {"op": "input", "path": ""}
    initial = {"op": "random", "seed": var("seed"), "stream": "owned-visual-flow-initial",
               "shape": const(latent_shape), "distribution": "normal"}
    sources = get(inputs, "/nativeInputs/source", [])
    values = [
        ("seed", get(inputs, "/seed")),
        ("source", sources),
        ("encoded", get(native_invocation(namespace, entries["context"], record(text=get(inputs, "/instruction"))), "/result")),
        ("context", get(var("encoded"), "/context")),
        ("mask", get(var("encoded"), "/mask")),
        ("initial", initial),
        ("source_state", branch(compare("gt", {"op": "length", "value": var("source")}, const(0)), bind([
            ("selected", require(compare("eq", {"op": "length", "value": var("source")}, const(1)), at(var("source"), const(0)), "select-exact-native-image")),
            ("resource", call("read_resource", var("selected"))),
            ("decoded", get(native_invocation(namespace, entries["source_decode"], record(bytes=get(var("resource"), "/bytes"))), "/result")),
            ("source_latent", get(native_invocation(namespace, entries["source_codec"], record(media=get(var("decoded"), "/pixels"))), "/result/outputs/latent")),
        ], record(latent=var("source_latent"), handle=var("selected"), sourceSha256=get(var("decoded"), "/sourceSha256"))), const(None))),
        ("flow_inputs", record(state=var("initial"), native=var("context"), native_mask=var("mask"),
                               time=const({"shape": [1], "values": [0]}))),
        ("latent", branch(compare("eq", var("source_state"), const(None)),
            get(native_invocation(namespace, entries["flow"], var("flow_inputs")), "/result/outputs/state"),
            get(native_invocation(namespace, entries["flow_source"], merge(var("flow_inputs"), record(source=get(var("source_state"), "/latent")))), "/result/outputs/state"))),
        ("media", get(native_invocation(namespace, entries["codec"], record(latent=var("latent"))), "/result/outputs/media")),
    ]
    if profile == "E04":
        values.append(("durations", map_({"op": "range", "start": const(0), "end": const(plan["extent"][0])}, "frame",
            {"op": "rational", "value": get(inputs, "/duration"), "scale": const({"numerator": 1, "denominator": plan["extent"][0]})})))
        export_inputs = record(media=var("media"), durations=var("durations"))
    else:
        export_inputs = record(media=var("media"))
    values.extend([
        ("encoded_output", get(native_invocation(namespace, entries["export"], export_inputs), "/result")),
        ("artifact_id", call("identity", const(namespace), var("seed"), const(plan["operation"] + "/artifact"))),
        ("object_id", call("identity", const(namespace), var("seed"), const(plan["operation"] + "/output"))),
        ("construction_id", call("identity", const(namespace), var("seed"), const(plan["operation"] + "/construction"))),
    ])
    metadata = record(profile=const(profile), revision=get(inputs, "/revision"), seed=var("seed"), latent=var("latent"),
        instruction=get(inputs, "/instruction"), source=var("source_state"), context=var("context"), contextMask=var("mask"),
        numericPolicy=const("strict-reference-v1"), ownedOperations=const(entries), empiricalAcceptance=const("pending"))
    if profile == "E04":
        metadata = merge(metadata, record(durations=var("durations"), frames=const(plan["extent"][0])))
    extension = "apng" if profile == "E04" else "png"
    filename = const(plan.get("filename", "Asterion-output." + extension))
    output = record(id=var("object_id"), kind=const("Object"), type=const("media:animation" if profile == "E04" else "media:image"),
        payload=record(title=get(inputs, "/instruction"), role=const("executable.results"), resource=var("artifact_id"),
            construction=var("construction_id"), mime=get(var("encoded_output"), "/mime"),
            exports=array(record(format=const(extension), resource=var("artifact_id"), filename=filename)),
            width=const(plan["extent"][-1]), height=const(plan["extent"][-2]),
            source=var("source_state"), native2D=const(True), acquisitionState=const("trained_candidate")))
    body = bind(values, record(
        artifacts=array(record(id=var("artifact_id"), bytes=get(var("encoded_output"), "/bytes"), mime=get(var("encoded_output"), "/mime"),
                               sha256=get(var("encoded_output"), "/sha256"), filename=filename, construction=var("construction_id"))),
        objects=array(output, record(id=var("construction_id"), kind=const("Object"), type=const("owned:visual-construction"), payload=metadata)),
        outputs=array(var("object_id")), construction=var("construction_id"), state=const("unaccepted-candidate")))
    return {"schema": "asterion.program/1", "numericPolicy": "strict-reference-v1", "functions": functions, "body": body}


def compile_production(profile, namespace, plan, operations):
    if plan.get("kind") == "native-visual-flow":
        return visual_program(profile, namespace, plan, operations)
    if plan.get("kind") == "owned-program":
        # Domain providers may supply acquired/composed typed programs directly;
        # the complete AST and dependencies are retained in the owned closure.
        program = plan["program"]
        if program.get("schema") != "asterion.program/1" or program.get("numericPolicy") != "strict-reference-v1":
            raise OwnedFault("incompatible_plan", "Derivative provider program is not an admitted portable term body")
        return program
    raise OwnedFault("incomplete_plan", "Derivative production compiler is unavailable", profile=profile, kind=plan.get("kind"))
