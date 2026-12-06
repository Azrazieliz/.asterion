"""Exact owned narrative graph revision and causal replay.

Language models propose these typed changes. This compiler applies only the
declared original narrative authority, replays the complete affected causal
state, and retains exact before/after records. An observed or accepted external
assertion is never rewritten by a prose proposal.
"""
from __future__ import annotations

from copy import deepcopy
from fractions import Fraction
import math

from .contracts import OwnedFault, canonical, digest
from .resolver import object_schema


LOCAL_AUTHORITY = "original-narrative-construction"
SUPPORTED = frozenset(("accepted", "observed", "inferred"))


def time_value(value):
    if isinstance(value, dict) and set(value) == {"numerator", "denominator"}:
        if type(value["numerator"]) is not int or type(value["denominator"]) is not int or value["denominator"] <= 0:
            raise OwnedFault("invalid_time", "Native narrative clock requires an exact reduced rational")
        result = Fraction(value["numerator"], value["denominator"])
    elif type(value) is int or type(value) is float and math.isfinite(value):
        result = Fraction(str(value))
    else:
        raise OwnedFault("invalid_time", "Native narrative clock is not finite numeric state")
    return result


def local_record(table, value):
    return value.get("authority") == LOCAL_AUTHORITY and (table != "assertions" or value.get("status") == "inferred")


def event_schema(bounds):
    label = {"type": "string", "minLength": 1, "maxLength": bounds["maximum_text_bytes"]}
    scalar = {"oneOf": [label, {"type": "number", "maxDigits": 20}, {"type": "boolean"}, {"type": "null"}]}
    assertion = object_schema({"entity": label, "property": label, "value": scalar})
    bounded = lambda item, count, minimum=0: {"type": "array", "items": item, "minItems": minimum, "maxItems": count}
    return object_schema({"id": label, "time": {"type": "number", "minimum": 0, "maxDigits": 20},
        "duration": {"type": "number", "minimum": 0, "maxDigits": 20}, "viewpoint": label,
        "participants": bounded(label, bounds["maximum_entities"], 1), "causes": bounded(label, bounds["maximum_events"]),
        "preconditions": bounded(assertion, bounds["maximum_claims"]),
        "effects": bounded(object_schema({"id": label, "entity": label, "property": label, "value": scalar}), bounds["maximum_claims"]),
        "purpose": label, "discourse": label})


def mutation_schema(memory, bounds):
    """The decoder sees actual immutable old records, not guessed versions."""
    label = {"type": "string", "minLength": 1, "maxLength": bounds["maximum_text_bytes"]}
    scalar = {"oneOf": [label, {"type": "number", "maxDigits": 20}, {"type": "boolean"}, {"type": "null"}]}
    variants = []
    replacements = {
        "entities": object_schema({"id": label, "name": label, "role": label,
            "source": {"oneOf": [{"type": "null"}, {"enum": sorted(memory["entities"])}]} if memory["entities"] else {"type": "null"}}),
        "events": event_schema(bounds),
        "assertions": object_schema({"entity": label, "property": label, "value": scalar,
            "start": {"type": "number", "minimum": 0, "maxDigits": 20},
            "end": {"oneOf": [{"type": "null"}, {"type": "number", "minimum": 0, "maxDigits": 20}]}}),
    }
    for table in ("entities", "assertions", "events"):
        for identity, before in sorted(memory[table].items()):
            if not local_record(table, before) or table == "assertions" and before.get("source") in memory["events"]:
                continue
            replacement = deepcopy(replacements[table])
            if table != "assertions":
                replacement["properties"]["id"] = {"const": identity}
            variants.append(object_schema({"table": {"const": table}, "id": {"const": identity},
                "before": {"const": before}, "after": {"oneOf": [{"type": "null"}, replacement]}}))
    return {"type": "array", "items": {"oneOf": variants} if variants else {"type": "null"},
            "maxItems": bounds["maximum_entities"] + bounds["maximum_events"] + bounds["maximum_claims"] if variants else 0}


def temporal_schema(bounds):
    label = {"type": "string", "minLength": 1, "maxLength": bounds["maximum_text_bytes"]}
    point = object_schema({"event": label, "point": {"enum": ["start", "end"]}})
    return {"type": "array", "maxItems": bounds["maximum_claims"], "items": object_schema({
        "id": label, "left": point, "right": point,
        "upper": {"type": "number", "maxDigits": 20}, "source": label})}


def temporal_closure(events, constraints, budget):
    """Verify native difference constraints with exact Bellman--Ford closure.

    All authored event endpoints remain pinned. Constraint edges and fixed
    endpoint edges share the same graph, so a purported ordering cannot move an
    existing event behind the author's back. A negative cycle is a conflict.
    """
    points = {"origin": Fraction(0)}
    for identity, event in events.items():
        beginning, duration = time_value(event["time"]), time_value(event["duration"])
        if beginning < 0 or duration < 0:
            raise OwnedFault("invalid_time", "Narrative event has a negative clock or extent", event=identity)
        points[(identity, "start")], points[(identity, "end")] = beginning, beginning + duration
    edges = []
    for point, value in points.items():
        if point != "origin":
            edges.extend((("origin", point, value, {"fixed": point}), (point, "origin", -value, {"fixed": point})))
    for constraint in constraints:
        left, right = tuple(constraint["left"][key] for key in ("event", "point")), tuple(constraint["right"][key] for key in ("event", "point"))
        if left not in points or right not in points:
            raise OwnedFault("unavailable_referent", "Temporal relation names an absent native event endpoint", constraint=constraint)
        edges.append((right, left, time_value(constraint["upper"]), constraint))
    distances, predecessor = dict.fromkeys(points, Fraction(0)), {}
    changed = None
    for iteration in range(len(points)):
        changed = None
        for source, target, upper, witness in edges:
            budget.charge(work=1)
            candidate = distances[source] + upper
            if candidate < distances[target]:
                distances[target], predecessor[target], changed = candidate, (source, witness), target
        if changed is None:
            break
    if changed is not None:
        node = changed
        for _ in points:
            node = predecessor[node][0]
        cycle, first = [], node
        while True:
            source, witness = predecessor[node]
            cycle.append({"from": source, "to": node, "constraint": witness})
            node = source
            if node == first:
                break
        raise OwnedFault("temporal_conflict", "Native temporal closure has an exact negative cycle", cycle=cycle)
    return {"algorithm": "exact-rational-bellman-ford", "constraints": deepcopy(constraints),
            "points": [{"event": key[0], "point": key[1], "time": {"numerator": value.numerator, "denominator": value.denominator}}
                       for key, value in points.items() if key != "origin"], "feasible": True}


def _facts(assertions, instant):
    return {key: fact for key, fact in assertions.items() if time_value(fact.get("start", 0)) <= instant
            and (fact.get("end") is None or instant < time_value(fact["end"]))}


def revise_graph(memory, plan, *, protected, budget):
    """Produce a private native candidate and complete dependency impact trace."""
    old = {table: deepcopy(memory[table]) for table in ("entities", "assertions", "events")}
    candidate, changes, changed_ids = deepcopy(old), [], set()
    protected = set(protected)
    if not protected <= old["assertions"].keys():
        raise OwnedFault("unavailable_referent", "Protected native assertion is absent")
    touched = set()
    for mutation in plan.get("changes", ()):
        table, identity = mutation["table"], mutation["id"]
        key = table, identity
        if table not in candidate or key in touched or identity not in candidate[table]:
            raise OwnedFault("conflicting_plan", "Narrative mutation repeats or lacks its native target", target=key)
        touched.add(key)
        before, after = candidate[table][identity], mutation["after"]
        if canonical(before) != canonical(mutation["before"]):
            raise OwnedFault("stale_receipt", "Narrative mutation does not match the complete old record", target=key)
        if not local_record(table, before) or identity in protected:
            raise OwnedFault("authority_mismatch", "A local prose plan cannot revise independent canonical evidence", target=key)
        if table == "assertions" and before.get("source") in old["events"]:
            raise OwnedFault("derived_assertion", "Revise the actual event that owns this derived assertion", target=key)
        if after is None:
            del candidate[table][identity]
        else:
            if table != "assertions" and after["id"] != identity:
                raise OwnedFault("authority_mismatch", "Narrative revision cannot relabel independent identity", target=key)
            candidate[table][identity] = {**deepcopy(after), "authority": LOCAL_AUTHORITY}
            if table == "assertions":
                candidate[table][identity]["status"] = "inferred"
        changed_ids.add(identity)
        changes.append({"table": table, "id": identity, "before": deepcopy(before), "after": deepcopy(candidate[table].get(identity))})
    for table, rows in (("entities", plan["entities"]), ("events", plan["events"])):
        seen = set()
        for row in rows:
            budget.charge(work=1)
            identity = row["id"]
            if identity in seen or identity in candidate[table]:
                raise OwnedFault("conflicting_plan", "New native narrative identity already exists", table=table, identity=identity)
            seen.add(identity)
            candidate[table][identity] = {**deepcopy(row), "authority": LOCAL_AUTHORITY}
            changed_ids.add(identity)
            changes.append({"table": table, "id": identity, "before": None, "after": deepcopy(candidate[table][identity])})
    events, entities = candidate["events"], candidate["entities"]
    all_event_ids = set(old["events"]) | set(events)
    effect_owners = {}
    for event_id, event in events.items():
        if not local_record("events", event):
            continue
        for effect in event["effects"]:
            identity = effect.get("id")
            if not isinstance(identity, str) or not identity or identity in effect_owners:
                raise OwnedFault("conflicting_plan", "Every constructed effect needs its own stable native identity", event=event_id, assertion=identity)
            effect_owners[identity] = event_id
            old_fact = candidate["assertions"].get(identity)
            if old_fact is not None and (old_fact.get("source") != event_id or not local_record("assertions", old_fact)):
                raise OwnedFault("authority_mismatch", "An event effect would overwrite another assertion authority", assertion=identity)
    base = {}
    for key, fact in candidate["assertions"].items():
        budget.charge(work=1)
        if fact["entity"] not in entities or fact.get("status") not in (*SUPPORTED, "unknown", "conflict"):
            raise OwnedFault("unavailable_referent", "Native fact lost its actual subject/status", assertion=key)
        if fact.get("source") in all_event_ids and fact.get("authority") == LOCAL_AUTHORITY:
            if key in protected:
                base[key] = deepcopy(fact)
            continue
        value = deepcopy(fact)
        if value.get("endSource") in all_event_ids:
            if "priorEnd" not in value:
                raise OwnedFault("unavailable_provenance", "Replaying this interval requires its actual pre-effect end", assertion=key)
            value["end"] = value.pop("priorEnd")
            value.pop("endSource")
        if value.get("end") is not None and time_value(value["end"]) < time_value(value.get("start", 0)):
            raise OwnedFault("temporal_conflict", "Native fact has an inverted lifetime", assertion=key)
        base[key] = value
    assertions, trace = base, []
    pending = {key for key, event in events.items() if local_record("events", event)}
    # Independent canonical events keep their own already-admitted assertions.
    # Their presence can support a causal edge; replay cannot relabel them as
    # locally invented fiction or synthesize replacement canonical assertions.
    complete = set(events) - pending
    while pending:
        ready = [key for key in sorted(pending) if set(events[key]["causes"]) <= complete]
        if not ready:
            raise OwnedFault("conflicting_causality", "Native causes are unavailable or cyclic", pending=sorted(pending))
        identity = min(ready, key=lambda key: (time_value(events[key]["time"]), key))
        event, instant = events[identity], time_value(events[identity]["time"])
        if any(time_value(events[cause]["time"]) > instant for cause in event["causes"]):
            raise OwnedFault("conflicting_causality", "An actual causal support lies after its consequence", event=identity)
        if not set(event["participants"]) <= entities.keys() or event["viewpoint"] not in entities:
            raise OwnedFault("unavailable_referent", "Narrative event lost a participant or viewpoint", event=identity)
        current = _facts(assertions, instant)
        supports = []
        for requirement in event["preconditions"]:
            budget.charge(work=len(current) + 1)
            known = {key: fact for key, fact in current.items() if fact["entity"] == requirement["entity"] and fact["property"] == requirement["property"]}
            supporting = [key for key, fact in known.items() if fact["status"] in SUPPORTED and canonical(fact["value"]) == canonical(requirement["value"])]
            conflicting = [key for key, fact in known.items() if fact["status"] in ("accepted", "observed") and canonical(fact["value"]) != canonical(requirement["value"])]
            if not supporting or conflicting:
                raise OwnedFault("unresolved_continuity", "Graph revision threatens an actual event precondition", event=identity,
                    requirement=requirement, support=supporting, contradictions=conflicting)
            supports.append({"requirement": requirement, "assertions": supporting})
        effects = {}
        for index, effect in enumerate(event["effects"]):
            budget.charge(work=len(assertions) + 1)
            if effect["entity"] not in entities:
                raise OwnedFault("unavailable_referent", "Narrative effect has no actual subject", event=identity)
            slot = effect["entity"], effect["property"]
            if slot in effects and canonical(effects[slot]) != canonical(effect["value"]):
                raise OwnedFault("conflicting_effect", "One event assigns incompatible simultaneous values", event=identity, slot=slot)
            effects[slot] = effect["value"]
            for key, fact in list(assertions.items()):
                if (fact["entity"], fact["property"]) != slot or canonical(fact["value"]) == canonical(effect["value"]):
                    continue
                if time_value(fact.get("start", 0)) > instant or fact.get("end") is not None and time_value(fact["end"]) <= instant:
                    continue
                if key in protected or fact.get("authority") != LOCAL_AUTHORITY or fact.get("status") in ("accepted", "observed"):
                    raise OwnedFault("protected_continuity", "A fictional event contradicts protected or independent canonical state", event=identity, assertion=key)
                if time_value(fact.get("start", 0)) == instant and fact.get("source") in complete:
                    raise OwnedFault("conflicting_effect", "Distinct events assert incompatible state at the same native instant", event=identity, assertion=key)
                assertions[key] = {**fact, "priorEnd": fact.get("end"), "end": event["time"], "endSource": identity}
            key = effect["id"]
            emitted = {**deepcopy(effect), "status": "inferred", "source": identity, "start": event["time"], "end": None, "authority": LOCAL_AUTHORITY}
            assertions[key] = emitted
        complete.add(identity)
        pending.remove(identity)
        trace.append({"event": identity, "causes": list(event["causes"]), "supports": supports, "effects": deepcopy(event["effects"])})
    candidate["assertions"] = assertions
    temporal = temporal_closure(events, plan.get("temporal", ()), budget)
    for key in protected:
        if key not in assertions or canonical(assertions[key]) != canonical(old["assertions"][key]):
            raise OwnedFault("protected_continuity", "Causal replay altered a protected source assertion", assertion=key)
    impact = set(changed_ids)
    for _ in range(len(events) + len(assertions) + len(entities) + 1):
        additional = {key for key, event in events.items() if set(event["causes"]) & impact or set(event["participants"]) & impact
                      or any(set(row["assertions"]) & impact for item in trace if item["event"] == key for row in item["supports"])}
        additional.update(key for key, fact in assertions.items() if fact.get("source") in impact)
        if additional <= impact:
            break
        impact |= additional
    return {"memory": candidate, "trace": trace, "changes": changes, "impact": sorted(impact), "temporal": temporal,
            "sourceRevision": digest(old), "candidateRevision": digest(candidate), "canonicalWrite": False,
            "effectClock": "event-start", "authority": LOCAL_AUTHORITY}
