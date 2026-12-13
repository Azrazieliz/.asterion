"""File-owned open predicates used by actual Writing parse-back and repair.

The relational kernel provides inference. The existing acquired parser still
reads the completed literal text, and its independent calibration, ambiguity
checks, span coverage and correction loop remain authoritative.
"""
from __future__ import annotations

from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, map_, merge, function, schema_object
from .production_native import length
from .identification_native import keys, bounded_array
from .construction_native import flat


def relation_claim_schemas(label, scalar):
    signatures = get(var("memory"), "/relationMemory/signatures", {})
    predicate = var("relation_predicate")
    types = at(signatures, predicate)
    kind = var("relation_type")
    # The grammar permits only file-declared types and predicate names. The
    # kernel verifies exact role order and ground terms after decoding.
    term = record(oneOf=flat(map_({"op":"unique","value":types}, "relation_type", array(
        schema_object({"type": record(const=kind), "entity": label}),
        schema_object({"type": record(const=kind), "literal": scalar}),
        schema_object({"type": record(const=kind), "claim": const({"type": "string", "minLength": 64, "maxLength": 64})})))))
    arguments = branch(compare("eq", length(types), const(0)),
        const({"type": "array", "minItems": 0, "maxItems": 0, "items": {"type": "null"}}),
        record(type=const("array"), items=term, minItems=length(types), maxItems=length(types)))
    atom = schema_object({"predicate": record(const=predicate), "arguments": arguments,
                          "negative": const({"type": "boolean"}), "scope": label})
    return map_(keys(signatures), "relation_predicate", schema_object({"kind": const({"const": "relation"}), "atom": atom}))


def relation_functions():
    checks = {"op": "semantic.reason", "state": get(var("memory"), "/relationMemory"),
              "request": record(queries=array(get(var("claim"), "/atom")))}
    return {"semantic.relation": function(["claim", "memory", "clause"], bind([
        ("relational", checks),
        ("answer", at(get(var("relational"), "/answers"), const(0))),
        ("tier", branch(compare("eq",get(var("clause"),"/commitment"),const("quoted")),const("attributed"),const("established"))),
        ("evidence",at(var("answer"),var("tier"))),
        ("accepted", {"op": "and", "items": [get(var("relational"), "/complete"),
            compare("eq", get(var("evidence"), "/value"), const("supported"))]}),
    ], record(status=branch(var("accepted"), const("supported"), const("unsupported-relational-claim")),
              support=get(var("evidence"), "/supports"), relational=var("answer"),evidenceTier=var("tier"),
              worldFactEstablished=const(False),
              sourceMemoryRevision=get(var("relational"), "/memory/revision"), canonicalAcceptance=const(False))))}


def connect_claim_checker(functions):
    previous = functions["semantic.claim"]["body"]
    functions["semantic.claim"]["body"] = branch(
        compare("eq", get(var("claim"), "/kind"), const("relation")),
        merge(branch(compare("in", get(var("clause"), "/commitment"), const(["asserted","quoted"])),
                     call("semantic.relation", var("claim"), var("memory"),var("clause")),
                     const({"status": "nonasserted", "support": []})),
              record(claim=var("claim"))), previous)


def connect_memory(functions):
    # This executes before planning. The actual revision-bound closure, with
    # provenance and unresolved contradictions, enters the acquired context.
    previous = functions["discourse.memory"]["body"]
    functions["discourse.memory"]["body"] = bind([
        ("relational_source_memory", previous),
        ("relational_sources", get(var("relational_source_memory"), "/relationSources", [])),
        ("relational_source_memory", branch(compare("gt", length(var("relational_sources")), const(0)), bind([
            ("relational_composition", {"op":"semantic.compose", "state":var("relational_sources"), "request":const({})}),
        ], merge(var("relational_source_memory"),record(relationMemory=get(var("relational_composition"),"/memory"),
            relationalSourcePins=get(var("relational_composition"),"/sourcePins")))),var("relational_source_memory"))),
    ], branch(compare("eq", get(var("relational_source_memory"), "/relationMemory", None), const(None)),
        var("relational_source_memory"), bind([
            ("relational_reasoning", {"op": "semantic.reason", "state": get(var("relational_source_memory"), "/relationMemory"), "request": const({})}),
        ], merge(var("relational_source_memory"), record(relationMemory=get(var("relational_reasoning"), "/memory"),
            relationalReasoning=var("relational_reasoning"))))))
