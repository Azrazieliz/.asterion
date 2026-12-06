"""Evidence-grounded perception, ordered taxonomy and Character graph use.

Recognition hypotheses remain inferred. Taxonomy/Character owners retain their
canonical records; missing comparison knowledge cannot eliminate a candidate.
The actual source pixels, masks, support, calibration and query receipts remain
available alongside every identity decision.
"""
from __future__ import annotations

from dataclasses import asdict
import math
import torch

from .contracts import OwnedFault, digest
from .resources import handle_from_record
from .resolver import object_schema
from .structured import DecodePolicy, decode_values


def observation_schema(families, *, instances, maximum_nodes, maximum_relations, maximum_quantities, string_bytes=1024):
    label = {"type": "string", "minLength": 1, "maxLength": string_bytes}
    number = {"type": "number", "maxDigits": 20}
    array = lambda value, limit, minimum=0: {"type": "array", "items": value, "minItems": minimum, "maxItems": limit}
    quantity = object_schema({"id": label, "value": number, "units": label, "frame": label,
                              "uncertainty": {**number, "minimum": 1e-12}})
    node = object_schema({"id": label, "role": label, "type": label, "side": label,
                          "quantities": array(quantity, maximum_quantities), "support_region": {"type": "integer", "minimum": 0, "maximum": instances-1}})
    port = object_schema({"role": label, "node": label})
    relation = object_schema({"id": label, "type": label, "ports": array(port, maximum_nodes, 1),
                              "quantities": array(quantity, maximum_quantities)})
    attributes = []
    image_attributes = []
    for identity, family in sorted(families.items()):
        terms = family.get("terms", family.get("values", {}))
        terms = list(terms) if isinstance(terms, dict) else [t if isinstance(t, str) else t["id"] for t in terms]
        if not terms:
            continue
        target=image_attributes if family.get("scope")=="image" else attributes
        target.append(object_schema({"family": {"const": identity}, "values": array({"enum": sorted(terms)}, len(terms)),
            "visibility": {"enum": ["visible", "occluded", "not-visible", "uncertain"]},
            "applicability": {"enum": ["applicable", "inapplicable", "unknown"]},
            "probability": {**number, "minimum": 0, "maximum": 1}, "evidenceGroup": label}))
    attribute = {"oneOf": attributes} if attributes else {"type": "null"}
    subject = object_schema({"region": {"type": "integer", "minimum": 0, "maximum": instances-1},
        "nodes": array(node, maximum_nodes, 1), "relations": array(relation, maximum_relations),
        "attributes": array(attribute, len(families) if attributes else 0)})
    image_attribute={"oneOf":image_attributes} if image_attributes else {"type":"null"}
    return object_schema({"subjects": array(subject, instances), "scene_relations": array(relation, maximum_relations),
                          "image_attributes":array(image_attribute,len(image_attributes))})


def admitted_handle(context, value, role):
    if isinstance(value, dict) and not value.get("lease"):
        candidates = [handle for handle in context.handles if handle.namespace == value.get("namespace") and handle.revision == value.get("revision")
                      and (handle.object_id == value.get("object", value.get("object_id")) if value.get("object", value.get("object_id")) else handle.representation == "asterion.profile")]
        if len(candidates) == 1:
            return candidates[0]
        raise OwnedFault("unavailable_source", "Canonical association needs its actual uniquely attached Character handle")
    requested = handle_from_record(value, role=role)
    for actual in context.handles:
        if (actual.namespace, actual.revision, actual.object_id, actual.lease, actual.lease_epoch, actual.generation, actual.selector) == (requested.namespace, requested.revision, requested.object_id, requested.lease, requested.lease_epoch, requested.generation, requested.selector):
            return actual
    raise OwnedFault("permission_denied", "Comparison source is outside the actual pinned native context")


def exact_record(context, handle, pointer):
    result = context.query(handle, {"operation": "get", "kind": "objects", "pointer": pointer})
    if not result.get("complete") or len(result.get("records", ())) != 1 or result["records"][0].get("present") is False:
        raise OwnedFault("unavailable_source", "Native comparison record is unavailable or incomplete")
    row = result["records"][0]
    return row["value"] if "value" in row else row["payload"]


def require_calibration(record, name):
    if not isinstance(record, dict) or not record.get("revision") or not record.get("evidence") or record.get("independent") is not True:
        raise OwnedFault("unacquired", "Identification decision lacks independent owned calibration", mechanism=name)
    return record


def calibrated_probability(value, calibration):
    temperature = float(calibration["temperature"])
    offset = float(calibration.get("offset", 0))
    if not 0 < temperature or not all(map(math.isfinite, (temperature, offset))):
        raise OwnedFault("invalid_calibration", "Actual calibration numerical domain differs")
    value = min(1-1e-12, max(1e-12, float(value)))
    logit = (math.log(value / (1-value)) + offset) / temperature
    return 1 / (1 + math.exp(-max(-700, min(700, logit))))


def subject_graph(subject, source, masks, *, assets, families, budget):
    calibration = require_calibration(assets.get("observation_calibration"), "observation")
    threshold = calibration["minimum_supported_probability"]
    if not 0 < threshold < 1:
        raise OwnedFault("invalid_calibration", "Observed support threshold is not independently defined")
    region = subject["region"]
    identity = digest({"source": source, "region": region})
    nodes, edges = {}, {}
    for row in subject["nodes"]:
        if row["id"] in nodes or row["support_region"] != region:
            raise OwnedFault("cross_subject_evidence", "Observed graph role crosses subject masks or repeats identity")
        quantities = {q["id"]: {k: v for k, v in q.items() if k != "id"} for q in row["quantities"]}
        if len(quantities) != len(row["quantities"]):
            raise OwnedFault("conflicting_observation", "Observed quantity identity is repeated")
        nodes[row["id"]] = {**{k: row[k] for k in ("role", "type", "side")}, "quantities": quantities,
                             "source": source, "subject": identity, "region": region, "status": "inferred"}
    for row in subject["relations"]:
        ports = {port["role"]: port["node"] for port in row["ports"]}
        if row["id"] in edges or len(ports) != len(row["ports"]) or not set(ports.values()) <= nodes.keys():
            raise OwnedFault("conflicting_observation", "Observed relation has absent, repeated or cross-subject native roles")
        edges[row["id"]] = {"type": row["type"], "ports": ports, "quantities": {q["id"]: {k:v for k,v in q.items() if k!="id"} for q in row["quantities"]},
                             "source": source, "subject": identity, "status": "inferred"}
    observations = {}
    for row in subject["attributes"]:
        family = row["family"]
        if family not in families or family in observations:
            raise OwnedFault("conflicting_observation", "Canonical family assignment differs or repeats")
        probability = calibrated_probability(row["probability"], calibration)
        status = "inapplicable" if row["applicability"] == "inapplicable" else "not-visible" if row["visibility"] == "not-visible" else "accepted" if row["visibility"] == "visible" and row["applicability"] == "applicable" and probability >= threshold else "deferred-review"
        observations[family] = {**row, "subject": identity, "status": status, "source": source,
            "support": {"mask": masks[region], "probability": probability, "epistemic": "inferred-observation"},
            "calibration": calibration["revision"], "conflicts": [], "resolutionState": "observed-not-canonical",
            "evidenceGroup": digest({"source": source, "region": region, "group": row["evidenceGroup"]})}
        budget.charge(work=1)
    return {"identity": identity, "region": region, "nodes": nodes, "edges": edges, "observations": observations,
            "source": source, "canonical_write": False}


def compare_collection(context, subject, taxonomy, request, assets):
    policy = require_calibration(assets.get("identity_calibration"), "identity")
    if request.get("taxonomy_cursor") is not None:
        raise OwnedFault("unavailable_continuation", "A bare page cursor cannot stand for the preceding candidate evidence; resume the captured product task")
    cursor, candidates, traces, complete = request.get("taxonomy_cursor"), [], [], False
    seen_cursors = set()
    page_limit = request["candidate_page_size"]
    page_budget = request["maximum_candidate_pages"]
    if page_limit <= 0 or page_budget <= 0:
        raise OwnedFault("invalid_budget", "Canonical candidate traversal requires positive limits")
    # Actual source-owned paging and comparison operate through the attached
    # semantic contracts. No Character graph is trained into the receiver.
    for _ in range(page_budget):
        inputs = {**request["taxonomy_page_inputs"], "revision": taxonomy.revision, "limit": page_limit}
        if "cursor" in next(o for o in context.offers if o.contract == request["taxonomy_page_contract"]).input_roles:
            inputs["cursor"] = cursor
        elif cursor is not None:
            raise OwnedFault("incompatible_contract", "Taxonomy page contract omitted its real continuation role")
        page = context.invoke(request["taxonomy_page_contract"], inputs)
        if page["revision"] != taxonomy.revision:
            raise OwnedFault("stale_receipt", "Taxonomy candidate page changed source revision")
        compared = context.invoke(request["taxonomy_compare_contract"], {**request["taxonomy_compare_inputs"],
            "subject": subject["identity"], "observations": subject["observations"], "candidates": page["entries"]})
        for candidate in compared["candidates"]:
            result = {**candidate, "graph": None, "probability": None, "status": "unresolved"}
            linked = candidate.get("character")
            if linked and linked.get("revision"):
                try:
                    character = admitted_handle(context, linked, "character-comparison")
                    native_inputs = {"observed": {"nodes": subject["nodes"], "relations": subject["edges"]},
                        "unmatchedCost": policy["unmatched_cost"], "unmatchedRelationCost": policy["relation_missing_cost"],
                        "relationMismatchCost": policy["relation_conflict_cost"], "maximumSearchWork": request["graph_work_per_candidate"]}
                    profile = context.query(character, {"operation": "get", "kind": "objects", "id": character.object_id, "pointer": ""})
                    if profile.get("complete") is not True or len(profile.get("records", ())) != 1:
                        raise OwnedFault("unavailable_dependency", "Pinned Character profile is not fully available through this clip")
                    mechanism = profile["records"][0]["payload"]["operations"].get("character.graph-match")
                    if mechanism is None:
                        match = context.query(character, {"operation": "characterGraphMatch", **native_inputs})
                    else:
                        offers = [offer for offer in context.offers if (offer.owner, offer.revision, offer.mechanism) ==
                                  (character.namespace, character.revision, mechanism)]
                        if len(offers) != 1:
                            raise OwnedFault("unavailable_dependency", "Actual Character matching closure has no unique admitted native offer")
                        match = context.invoke_offer(offers[0], {**native_inputs, "maximumFrontierStates": request["graph_frontier_states"]})
                    result["graph"] = match
                    if match.get("globalOptimumWithinTolerance") is True:
                        assignments = match["assignments"]
                        matched = sum(pair["state"] == "assigned" for pair in assignments)
                        variables = [1.0, match["bestCost"] / max(1, len(assignments)), matched / max(1, len(assignments))]
                        coefficients = policy["logistic_coefficients"]
                        if len(coefficients) != len(variables) or not all(math.isfinite(x) for x in coefficients):
                            raise OwnedFault("invalid_calibration", "Graph likelihood calibration domain differs")
                        logit = sum(a*b for a,b in zip(coefficients, variables))
                        result["probability"] = 1 / (1 + math.exp(-max(-700, min(700, logit))))
                        result["status"] = "compared-inferred"
                    else:
                        result["status"] = "partial-graph-comparison"
                except OwnedFault as failure:
                    if failure.code not in ("permission_denied", "unavailable_source", "unavailable_dependency"):
                        raise
                    result["status"] = "comparison-knowledge-unavailable"
                    result["missing"] = {"code": failure.code, "details": failure.details}
            else:
                result["status"] = "comparison-knowledge-unavailable"
            candidates.append(result)
        traces.append({"cursor": cursor, "evidence": compared, "entries": [e["identity"] for e in page["entries"]]})
        cursor = page["next_cursor"]
        if cursor is None:
            complete = True
            break
        if cursor in seen_cursors:
            raise OwnedFault("invalid_query", "Taxonomy cursor failed to advance")
        seen_cursors.add(cursor)
    ranked = sorted((c for c in candidates if c["probability"] is not None), key=lambda c: (-c["probability"], c["identity"]))
    unresolved = [c["identity"] for c in candidates if c["probability"] is None]
    decision, status = None, "unresolved"
    if complete and not unresolved and ranked:
        best, runner = ranked[0], ranked[1]["probability"] if len(ranked)>1 else 0.0
        if best["probability"] >= policy["minimum_identity_probability"] and best["probability"] - runner >= policy["minimum_margin"]:
            decision, status = best["identity"], "identified-inferred"
        elif all(c["probability"] <= policy["maximum_unknown_probability"] for c in ranked):
            status = "unknown-under-calibrated-scope"
        else:
            status = "ambiguous"
    return {"subject": subject["identity"], "identity": decision, "status": status, "candidates": candidates,
            "trace": traces, "complete": complete, "continuation": cursor, "taxonomy": asdict(taxonomy),
            "calibration": policy["revision"], "missing_comparison_knowledge": unresolved, "canonical_write": False}


def identify(model, tokenizer, observed, native, *, context, request, assets):
    taxonomy = None
    families = {}
    if request.get("taxonomy"):
        taxonomy = admitted_handle(context, request["taxonomy"], "identification-taxonomy")
        record = exact_record(context, taxonomy, request.get("taxonomy_pointer", "/payload/data/taxonomy"))
        family_rows,term_rows=record["families"],record["terms"]
        families = family_rows if isinstance(family_rows,dict) else {row["id"]:row for row in family_rows}
        terms = term_rows if isinstance(term_rows,dict) else {row["id"]:row for row in term_rows}
        families = {identity:{**family,"terms":{key:term for key,term in terms.items() if term["family"]==identity}}
                    for identity,family in families.items()}
    limits = request.get("observation_limits", assets.get("observation_limits"))
    policy = assets.get("observation_decode_policy")
    if not limits or not policy:
        raise OwnedFault("unacquired", "Owned native evidence extraction lacks its actual grammar/decoding policy")
    schema = observation_schema(families, instances=model.spec.instances, **limits)
    native = model.native_evidence_context(observed, native)
    decoded = decode_values(model.knowledge, tokenizer, native, schema, DecodePolicy(**policy), context.budget)
    if not decoded["complete"] or len(decoded["values"]) != 1:
        raise OwnedFault("ambiguous_evidence" if decoded["values"] else "unresolved_evidence", "Native observation interpretation remains incomplete or ambiguous", decoded=decoded)
    mask_policy = require_calibration(assets.get("mask_calibration"), "subject-mask")
    threshold = mask_policy["probability_threshold"]
    if not 0 < threshold < 1:
        raise OwnedFault("invalid_calibration", "Subject mask threshold must be calibrated")
    masks = (observed["mask_logits"][0].sigmoid() >= threshold).cpu().numpy()
    source = request["source_evidence"]
    subjects, decisions = [], []
    used = set()
    for subject in decoded["values"][0]["value"]["subjects"]:
        if subject["region"] in used or not masks[subject["region"]].any():
            raise OwnedFault("unsupported_observation", "Subject mask is duplicated or has no actual source support")
        used.add(subject["region"])
        graph = subject_graph(subject, source, masks, assets=assets, families=families, budget=context.budget)
        subjects.append(graph)
        decisions.append(compare_collection(context, graph, taxonomy, request, assets) if taxonomy is not None else
            {"subject": graph["identity"], "identity": None, "status": "no-canonical-taxonomy-selected", "canonical_write": False})
    return {"subjects": subjects, "identifications": decisions, "masks": masks, "observations": observed,
            "scene_relations": decoded["values"][0]["value"]["scene_relations"], "source": source,
            "status": "evidence-grounded-inference", "canonical_write": False}
