"""Portable exact source edit compiler exercised by Writing's owned decoder."""
from __future__ import annotations

from .document_revision import revision_limits
from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, map_, concat, merge, require, function, schema_object
from .production_native import length, integer, native_invocation, resource_functions
from .identification_native import all_, filter_, keys


def text_slice(value, start, end):
    return {"op": "text.slice", "value": value, "start": start, "end": end}


def revision_functions(namespace, entries, bounds):
    limits = revision_limits(bounds)
    functions = resource_functions()
    functions["revision.references"] = function(["memory", "plan"], {"op": "unique", "value": concat(
        keys(get(var("memory"), "/entities")), keys(get(var("memory"), "/assertions")), keys(get(var("memory"), "/events")),
        map_(get(var("plan"), "/entities"), "entity", get(var("entity"), "/id")),
        map_(get(var("plan"), "/events"), "event", get(var("event"), "/id")))})
    source, references, protected, edit = var("source"), var("references"), var("protected"), var("edit")
    index_schema = record(type=const("integer"), minimum=const(0), maximum=length(source), maxDigits=const(20))
    functions["revision.schema"] = function(["source", "references"], require({"op":"and", "items":[
        compare("le",length(source),const(limits["maximum_source_scalars"])),
        compare("le",{"op":"text.byte-length","value":source},const(limits["maximum_source_bytes"])),
        compare("le",length(references),const(limits["maximum_references"])),
        all_(references,"reference",compare("le",{"op":"text.byte-length","value":var("reference")},const(limits["maximum_reference_bytes"]))),
    ]},schema_object({
        "edits": record(type=const("array"), maxItems=const(limits["maximum_edits"]), items=schema_object({
            "start": index_schema, "end": index_schema,
            "source": const({"type": "string", "maxLength": limits["maximum_source_bytes"]}),
            "replacement": const({"type": "string", "maxLength": limits["maximum_replacement_bytes"]}),
            "references": record(type=const("array"), maxItems=branch(compare("eq", length(references), const(0)), const(0), const(limits["maximum_references"])),
                items=branch(compare("eq", length(references), const(0)), const({"type": "null"}), record(enum=references))),
        })),
    }),"complete-revision-source-and-reference-extent"))
    functions["revision.guards"] = function(["source","protected"],map_(protected,"guard",bind([
        ("span",require({"op":"and","items":[compare("ge",get(var("guard"),"/start"),const(0)),compare("le",get(var("guard"),"/start"),get(var("guard"),"/end")),
            compare("le",get(var("guard"),"/end"),length(source))]},const(True),"actual-protected-source-span")),
        ("actual",text_slice(source,get(var("guard"),"/start"),get(var("guard"),"/end"))),
    ],require(branch(compare("in",const("source"),keys(var("guard"))),compare("eq",get(var("guard"),"/source"),var("actual")),const(True)),
        merge(var("guard"),record(source=var("actual"))),"pinned-protected-source-text"))))
    valid_span = {"op": "and", "items": [compare("ge", get(edit, "/start"), const(0)), compare("le", get(edit, "/start"), get(edit, "/end")), compare("le", get(edit, "/end"), length(source))]}
    overlaps = {"op": "or", "items": [
        {"op": "and", "items": [compare("lt", get(edit, "/start"), get(var("guard"), "/end")), compare("gt", get(edit, "/end"), get(var("guard"), "/start"))]},
        {"op": "and", "items": [compare("eq", get(edit, "/start"), get(edit, "/end")), compare("lt", get(var("guard"), "/start"), get(edit, "/start")), compare("lt", get(edit, "/start"), get(var("guard"), "/end"))]},
    ]}
    functions["revision.valid"] = function(["source", "proposal", "references", "protected"], get({
        "op": "fold", "value": get(var("proposal"), "/edits"), "itemName": "edit",
        "initial": record(valid=const(True), cursor=const(0), previousStart=const(-1)),
        "body": record(cursor=get(edit, "/end"), previousStart=get(edit, "/start"), valid=branch(
            {"op": "and", "items": [get(var("acc"), "/valid"), valid_span, compare("ge", get(edit, "/start"), get(var("acc"), "/cursor")), compare("ne", get(edit, "/start"), get(var("acc"), "/previousStart"))]},
            {"op": "and", "items": [compare("eq", get(edit, "/source"), text_slice(source, get(edit, "/start"), get(edit, "/end"))),
                compare("le",{"op":"text.byte-length","value":get(edit,"/replacement")},const(limits["maximum_replacement_bytes"])),
                all_(get(edit, "/references"), "reference", compare("in", var("reference"), references)),
                all_(protected, "guard", {"op": "not", "value": overlaps})]}, const(False))),
    }, "/valid"))
    functions["revision.apply"] = function(["source", "proposal", "references", "protected"], bind([
        ("valid", require(call("revision.valid", source, var("proposal"), references, protected), const(True), "actual-source-edit-correspondence")),
        ("state", {"op": "fold", "value": get(var("proposal"), "/edits"), "itemName": "edit",
            "initial": record(cursor=const(0), target=const(0), text=const(""), edits=const([]), correspondence=const([])),
            "body": bind([
                ("old_cursor", get(var("acc"), "/cursor")), ("old_target", get(var("acc"), "/target")),
                ("unchanged", text_slice(source, var("old_cursor"), get(edit, "/start"))),
                ("beginning", integer("add", var("old_target"), length(var("unchanged")))),
                ("end", integer("add", var("beginning"), length(get(edit, "/replacement")))),
                ("target_span", array(var("beginning"), var("end"))),
            ], record(cursor=get(edit, "/end"), target=var("end"), text=concat(get(var("acc"), "/text"), var("unchanged"), get(edit, "/replacement")),
                edits=concat(get(var("acc"), "/edits"), array(merge(edit, record(sourceSpan=array(get(edit, "/start"), get(edit, "/end")), targetSpan=var("target_span"))))),
                correspondence=concat(get(var("acc"), "/correspondence"), branch(compare("eq", length(var("unchanged")), const(0)), const([]),
                    array(record(source=array(var("old_cursor"), get(edit, "/start")), target=array(var("old_target"), var("beginning")), kind=const("unchanged")))),
                    array(record(source=array(get(edit, "/start"), get(edit, "/end")), target=var("target_span"), kind=const("replaced"), references=get(edit, "/references"))))))}),
        ("suffix", text_slice(source, get(var("state"), "/cursor"), length(source))),
        ("text",concat(get(var("state"),"/text"),var("suffix"))),
        ("extent",require(compare("le",{"op":"text.byte-length","value":var("text")},const(limits["maximum_result_bytes"])),const(True),"complete-revised-text-byte-extent")),
    ], record(text=var("text"), originalText=source,
        edits=get(var("state"), "/edits"), correspondence=concat(get(var("state"), "/correspondence"), branch(compare("eq", length(var("suffix")), const(0)), const([]),
            array(record(source=array(get(var("state"), "/cursor"), length(source)), target=array(get(var("state"), "/target"), integer("add", get(var("state"), "/target"), length(var("suffix")))), kind=const("unchanged"))))),
        coordinateSystem=const("unicode-scalar"), protected=protected, nativeReferences=references, semanticAcceptance=const("requires-actual-parse-back"))))
    functions["revision.source"] = function(["inputs"], bind([
        ("handles", get(var("inputs"), "/nativeInputs/source", [])),
        ("direct", get(var("inputs"), "/originalText", None)),
        ("single", require({"op": "and", "items": [compare("le", length(var("handles")), const(1)),
            branch(compare("eq", var("direct"), const(None)), const(True), compare("eq", length(var("handles")), const(0)))]}, const(True), "single-exact-source-document")),
    ], branch(compare("eq", length(var("handles")), const(0)), branch(compare("eq", var("direct"), const(None)), const(None), record(text=var("direct"), source=const(None))), bind([
        ("handle", at(var("handles"), const(0))),
        ("info",get({"op":"native.query","request":scoped_request(var("handle"),operation=const("resourceInfo"),
            id=get(var("handle"),"/object"))},"/info")),
        ("extent",require(compare("le",get(var("info"),"/size"),const(limits["maximum_source_bytes"])),const(True),
            "exact-document-source-grant-before-reading-original-bytes")),
        ("loaded", call("read_resource", var("handle"))),
        ("mime", require(compare("in", get(var("loaded"), "/metadata/mime"), const(["text/plain", "text/markdown"])), const(True), "owned-text-source-codec")),
        ("decoded", get(native_invocation(namespace, entries["source_decode"], record(bytes=get(var("loaded"), "/bytes"))), "/result")),
    ], record(text=get(var("decoded"), "/text"), source=var("loaded"))))))
    functions["revision.realize"] = function(["source", "memory", "plan", "protected", "instruction", "seed", "deterministic"], bind([
        ("references", call("revision.references", var("memory"), var("plan"))),
        ("source_encoded", get(native_invocation(namespace, entries["export"], record(text=source)), "/result")),
        ("scope", require({"op": "and", "items": [compare("le", length(source), const(limits["maximum_source_scalars"])),
            compare("le", {"op":"bytes.length", "bytes":get(var("source_encoded"), "/bytes")}, const(limits["maximum_source_bytes"])),
            compare("le", length(references), const(limits["maximum_references"])),
            all_(references, "reference", compare("le", {"op":"bytes.length", "bytes":get(native_invocation(namespace, entries["export"], record(text=var("reference"))), "/result/bytes")}, const(limits["maximum_reference_bytes"])))]}, const(True), "revision-complete-source-resource-profile")),
        ("protected",call("revision.guards",source,protected)),
        ("decoded", get(native_invocation(namespace, entries["revision"], record(captured_context=record(instruction=var("instruction"), source=source,
            nativeMemory=var("memory"), plan=var("plan"), protected=protected, nativeReferences=references), value_schema=call("revision.schema", source, references))), "/result")),
        ("values", filter_(get(var("decoded"), "/values"), "proposal", call("revision.valid", source, get(var("proposal"), "/value"), references, protected))),
        ("selected", call("choose", merge(var("decoded"), record(values=var("values"))), var("seed"), var("deterministic"))),
        ("revised", call("revision.apply", source, get(var("selected"), "/value"), references, protected)),
    ], merge(var("revised"), record(sourceSha256=get(var("source_encoded"), "/sha256"), tokens=get(var("selected"), "/tokens"), alternatives=map_(filter_(var("values"), "proposal", compare("ne", var("proposal"), var("selected"))), "proposal",
        call("revision.apply", source, get(var("proposal"), "/value"), references, protected))))))
    return functions
