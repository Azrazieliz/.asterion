"""Owned native raw-source preparation used by initial corpus acquisition.

These are real programs over existing codec/tokenizer/native-query exports.
They retain original source pins, exact selections and padding validity. No
generated observation or missing label becomes an independent target.
"""
from __future__ import annotations

from copy import deepcopy
from .contracts import OwnedFault
from .resolver_native import const, var, record, get, at, bind, call, compare, branch, map_, array, merge, require, native_role
from .production_native import length, integer, native_invocation, resource_functions, scoped_request
from .construction_native import and_, range_
from .observation_native import window_functions, product
from .image_window_native import image_window_functions
from .audio_window_native import audio_window_functions
from .video_window_native import video_window_functions


def preparation_contract(name):
    return {"id": name + "/1", "version": 1, "owner_revision": "self",
        "inputs": {name: native_role("asterion:acquisition-source-" + name, "native:record")
                   for name in ("resource", "selection", "revision")},
        "outputs": {name: native_role("asterion:actual-acquisition-" + name, "native:record")
                    for name in ("fields", "source", "sourceRevision", "canonicalWrite", "empiricalTruthNotInvented")},
        "effects": [], "preconditions": [], "postconditions": [], "numeric_policy": "strict-reference-v1",
        "fidelity": {}, "reference_checks": ["actual-original-source", "exact-selection", "explicit-padding-validity"],
        "applicability": "authorized-native-acquisition-source"}


def tokenizer_from_context(context, *, maximum_tokens):
    if context.get("origin") != "asterion-developed" or not context.get("tokenizer") or type(maximum_tokens) is not int or maximum_tokens <= 1:
        raise OwnedFault("unavailable_preparation", "Native acquisition text needs its actual owned tokenizer and extent")
    return {"version": 1, "origin": "asterion-developed", "numerical_policy": "strict-reference-v1",
        "encode_only": True, "token_capacity": maximum_tokens,
        "context_encode": {"input": "text", "textOnly": True}, "tokenizer": deepcopy(context["tokenizer"])}


def source_program(namespace, plan, operations, *, tokenizer_operation=None, token_capacity=None, tokenizer=None):
    modality = plan["modality"]
    inputs = {"op": "input", "path": ""}
    handle, selection = get(inputs, "/resource"), get(inputs, "/selection")
    functions = resource_functions()
    prefix = [("read", call("read_resource_bounded", handle, const(plan["maximum_source_bytes"]))),
        ("bounded", require(compare("le", get(var("read"), "/metadata/size"), const(plan["maximum_source_bytes"])), const(True), "actual-acquisition-source-extent")),
        ("decoded", get(native_invocation(namespace, operations[plan["entries"]["decode"]], record(bytes=get(var("read"), "/bytes"),
            **({"track": get(selection, "/track", None)} if modality in ("audio", "video") else {}),
            **({"schedule": get(selection, "/schedule", None)} if modality == "video" else {}))), "/result"))]
    if modality == "image":
        functions.update(image_window_functions(plan))
        # Do not call read_resource or materialize the full decoded raster.
        prefix = [("read", call("image.describe", handle)), ("decoded", var("read"))]
    elif modality == "audio":
        functions.update(audio_window_functions(plan))
        prefix = [("read", call("audio.describe", handle, get(selection, "/track", None))), ("decoded", var("read"))]
    elif modality == "video":
        functions.update(video_window_functions(plan))
        prefix = [("read", call("video.describe", handle, get(selection, "/track", None), get(selection, "/schedule", None))), ("decoded", var("read"))]
    source = record(resource=handle, sha256=get(var("read"), "/metadata/sha256"), bytes=get(var("read"), "/metadata/size"),
        mime=get(var("read"), "/metadata/mime"), modality=const(modality), selection=selection,
        interpretation=const("actual-decoded-source"), claimsCanonicalTruth=const(False))
    if modality in ("image", "audio", "video"):
        extent = plan["source_extent"]
        functions.update(window_functions(extent))
        field = {"image": "pixels", "audio": "audio", "video": "frames"}[modality]
        prefix.extend([("source", get(var("decoded"), "/" + field)),
            ("count", call("observation.window-count", var("source"))),
            ("ordinal", get(selection, "/window", 0)),
            ("window", require(and_(compare("ge", var("ordinal"), const(0)), compare("lt", var("ordinal"), var("count"))),
                call(modality + ".window", handle, var("decoded"), var("ordinal")), "actual-acquisition-window"))])
        inside = []
        for axis, size in enumerate(extent):
            coordinate = integer("rem", integer("div", var("index"), product([const(n) for n in extent[axis + 1:]])), const(size))
            inside.append(compare("lt", coordinate, at(get(var("window"), "/selection/validExtent"), const(axis))))
        validity = record(shape=const([1, *extent]), dtype=const("f32"), values=map_(range_(product([const(n) for n in extent])), "index", branch(and_(*inside), const(1.0), const(0.0))))
        fields = record(media=get(var("window"), "/tensor"), valid=validity)
        if modality == "audio":
            fields = merge(fields, record(sampleLengths=record(shape=const([1]), dtype=const("int64"), values=array(at(get(var("window"), "/selection/validExtent"), const(1)))),
                sampleRate=record(shape=const([1]), dtype=const("int64"), values=array(get(var("decoded"), "/sampleRate")))))
        if modality in ("image", "audio", "video"):
            source = merge(source, record(decodedSourceSha256=get(var("window"), "/sourceSha256"),
                nativeMetadata=get(var("window"), "/native")))
        source = merge(source, record(window=get(var("window"), "/selection"), windows=var("count"), paddingIsObserved=const(False),
            clock=record(positions=get(var("decoded"), "/positions", None), durations=get(var("decoded"), "/durations", None), sampleRate=get(var("decoded"), "/sampleRate", None))))
    elif modality == "text":
        if tokenizer_operation is None or token_capacity is None or tokenizer is None:
            raise OwnedFault("unavailable_preparation", "Text acquisition must bind the actual owned byte tokenizer")
        prefix.extend([("text", get(var("decoded"), "/text")), ("start", get(selection, "/start", 0)), ("end", get(selection, "/end", None)),
            ("end", branch(compare("eq", var("end"), const(None)), length(var("text")), var("end"))),
            ("selected", require(and_(compare("ge", var("start"), const(0)), compare("gt", var("end"), var("start")), compare("le", var("end"), length(var("text")))),
                {"op": "text.slice", "value": var("text"), "start": var("start"), "end": var("end")}, "actual-literal-acquisition-selection")),
            ("encoded", get(native_invocation(namespace, tokenizer_operation, record(text=var("selected"))), "/result"))])
        tokens = get(var("encoded"), "/tokens/values")
        count = get(var("encoded"), "/tokenCount")
        fields = record(tokens=record(shape=const([1, token_capacity - 1]), dtype=const("int64"),
                values=map_(range_(const(token_capacity - 1)), "index", at(tokens, var("index")))),
            targets=record(shape=const([1, token_capacity - 1]), dtype=const("int64"), values=map_(range_(const(token_capacity - 1)), "index",
                branch(compare("lt", integer("add", var("index"), const(1)), count), at(tokens, integer("add", var("index"), const(1))), const(-100)))))
        source = merge(source, record(start=var("start"), end=var("end"), units=const("Unicode scalar positions"),
            tokens=count, tokenizer=const(tokenizer), literalDigest={"op": "digest", "domain": "native-acquisition-literal", "value": var("selected")}))
    elif modality == "geometry":
        # Exact decoded geometry remains native: point/face/rig fields can be
        # selected directly or projected by an owned fitted construction graph.
        fields = record(native=var("decoded"))
    else:
        raise OwnedFault("unavailable_preparation", "Actual native source modality has no preparation mechanism")
    body = bind(prefix, record(fields=fields, source=source, sourceRevision=get(inputs, "/revision"),
        canonicalWrite=const(False), empiricalTruthNotInvented=const(True)))
    return {"schema": "asterion.program/1", "numericPolicy": "strict-reference-v1", "functions": functions, "body": body}


def native_record_program():
    """Select an actual signed native record, retaining its original authority."""
    inputs = {"op": "input", "path": ""}
    handle = get(inputs, "/resource")
    body = bind([("read", {"op": "native.query", "request": scoped_request(handle, operation=const("get"), id=get(handle, "/object"))}),
        ("record", require(compare("eq", length(get(var("read"), "/records")), const(1)), at(get(var("read"), "/records"), const(0)), "actual-native-training-observation"))],
        record(fields=record(native=var("record")), source=record(resource=handle, interpretation=const("retained-native-record"), claimsCanonicalTruth=const(False)),
            sourceRevision=get(inputs, "/revision"), canonicalWrite=const(False), empiricalTruthNotInvented=const(True)))
    return {"schema": "asterion.program/1", "numericPolicy": "strict-reference-v1", "functions": {}, "body": body}
