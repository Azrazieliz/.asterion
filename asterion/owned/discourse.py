"""Owned long-form discourse construction, causal memory and parse-back checks."""
from __future__ import annotations

from copy import deepcopy
from dataclasses import dataclass
from fractions import Fraction
import math
import random
import torch

from .contracts import OwnedFault, canonical, digest
from .resolver import object_schema
from .structured import DecodePolicy, decode_values, validate


@dataclass
class NarrativeMemory:
    entities: dict
    assertions: dict
    events: dict
    revision: str

    @classmethod
    def from_record(cls, record):
        value = deepcopy(record)
        expected = value.pop("revision", None)
        revision = digest(value)
        if expected is not None and revision != expected:
            raise OwnedFault("stale_receipt", "Native narrative memory revision differs")
        if set(value) != {"entities", "assertions", "events"}:
            raise OwnedFault("invalid_memory", "Narrative memory requires actual entity/assertion/event tables")
        for key, assertion in value["assertions"].items():
            if assertion["entity"] not in value["entities"] or assertion.get("status") not in ("accepted", "observed", "inferred", "unknown", "conflict"):
                raise OwnedFault("invalid_memory", "A narrative assertion has invalid native authority/status", assertion=key)
        return cls(value["entities"], value["assertions"], value["events"], revision)

    def record(self):
        value = {"entities": self.entities, "assertions": self.assertions, "events": self.events}
        return {**value, "revision": digest(value)}

    def facts_at(self, time, *, viewpoint=None):
        time = Fraction(str(time))
        selected = {}
        for key, fact in self.assertions.items():
            beginning = Fraction(str(fact.get("start", 0)))
            ending = None if fact.get("end") is None else Fraction(str(fact["end"]))
            if beginning <= time and (ending is None or time < ending) and (viewpoint is None or fact.get("viewpoints") is None or viewpoint in fact["viewpoints"]):
                selected[key] = fact
        return selected

    def apply(self, plan, *, protected, budget):
        """Apply a scoped original narrative plan without rewriting source canon."""
        candidate = NarrativeMemory.from_record(self.record())
        for entity in plan["entities"]:
            identity = entity["id"]
            if identity in candidate.entities and candidate.entities[identity] != entity:
                raise OwnedFault("conflicting_plan", "Narrative plan redefines an existing entity", identity=identity)
            candidate.entities.setdefault(identity, entity)
        events = {event["id"]: event for event in plan["events"]}
        if len(events) != len(plan["events"]) or events.keys() & candidate.events.keys():
            raise OwnedFault("conflicting_plan", "Narrative event identity is duplicated")
        ordered = sorted(plan["events"], key=lambda event: (Fraction(str(event["time"])), event["id"]))
        complete, trace = set(candidate.events), []
        for event in ordered:
            budget.charge(work=1 + len(event["preconditions"]) + len(event["effects"]))
            if any(entity not in candidate.entities for entity in event["participants"]) or event["viewpoint"] not in candidate.entities:
                raise OwnedFault("unavailable_referent", "Narrative event refers to an absent actual entity")
            if any(cause not in complete for cause in event["causes"]):
                raise OwnedFault("conflicting_causality", "Narrative cause is absent, cyclic, or later than its effect", event=event["id"])
            current = candidate.facts_at(event["time"])
            for requirement in event["preconditions"]:
                known = [fact for fact in current.values() if fact["entity"] == requirement["entity"] and fact["property"] == requirement["property"]]
                supported = [fact for fact in known if fact["status"] in ("accepted", "observed", "inferred") and fact["value"] == requirement["value"]]
                contradicted = [fact for fact in known if fact["status"] in ("accepted", "observed") and fact["value"] != requirement["value"]]
                if not supported or contradicted:
                    raise OwnedFault("unresolved_continuity", "Event precondition is not established by native narrative state",
                                     event=event["id"], requirement=requirement, evidence=known)
            changed = []
            for index, effect in enumerate(event["effects"]):
                if effect["entity"] not in candidate.entities:
                    raise OwnedFault("unavailable_referent", "Narrative effect has no actual entity")
                for key, old in list(candidate.assertions.items()):
                    if old["entity"] != effect["entity"] or old["property"] != effect["property"] or old.get("end") is not None:
                        continue
                    if key in protected and old["value"] != effect["value"]:
                        raise OwnedFault("protected_continuity", "Narrative event changes a protected canonical fact", assertion=key)
                    if old["value"] != effect["value"]:
                        # The former state remains authoritative in its prior
                        # interval; subsequent fiction does not erase it.
                        candidate.assertions[key] = {**old, "end": event["time"]}
                        changed.append(key)
                identity = digest({"event": event["id"], "effect": index, "value": effect})
                candidate.assertions[identity] = {**effect, "status": "inferred", "source": event["id"],
                    "start": event["time"], "end": None, "authority": "original-narrative-construction"}
                changed.append(identity)
            candidate.events[event["id"]] = event
            complete.add(event["id"])
            trace.append({"event": event["id"], "causes": event["causes"], "changed": changed,
                          "memory": candidate.record()["revision"]})
        return candidate, trace


def plan_schema(memory, *, maximum_entities, maximum_events, maximum_claims, maximum_text_bytes):
    label = {"type": "string", "minLength": 1, "maxLength": maximum_text_bytes}
    value = {"oneOf": [label, {"type": "number", "maxDigits": 20}, {"type": "boolean"}, {"type": "null"}]}
    assertion = object_schema({"entity": label, "property": label, "value": value})
    bounded = lambda item, count, minimum=0: {"type": "array", "items": item, "minItems": minimum, "maxItems": count}
    entity = object_schema({"id": label, "name": label, "role": label,
                            "source": {"oneOf": [{"type": "null"}, {"enum": sorted(memory.entities)}]} if memory.entities else {"type": "null"}})
    event = object_schema({"id": label, "time": {"type": "number", "minimum": 0, "maxDigits": 20},
        "duration": {"type": "number", "minimum": 0, "maxDigits": 20}, "viewpoint": label,
        "participants": bounded(label, maximum_entities, 1), "causes": bounded(label, maximum_events),
        "preconditions": bounded(assertion, maximum_claims), "effects": bounded(assertion, maximum_claims),
        "purpose": label, "discourse": label})
    # A factual passage, a local linguistic correction or a viewpoint edit
    # need not invent a new world event. Empty additions preserve the actual
    # source graph while still allowing nonempty authored/revised prose.
    return object_schema({"entities": bounded(entity, maximum_entities), "events": bounded(event, maximum_events),
                          "structure": bounded(label, maximum_events)})


def construct_plan(model, tokenizer, native, memory, *, assets, request, budget):
    policy_record = request.get("planning_policy", assets.get("planning_policy"))
    if not policy_record:
        raise OwnedFault("unacquired", "Owned discourse decoding policy is unavailable")
    policy = policy_record if isinstance(policy_record, DecodePolicy) else DecodePolicy(**policy_record)
    bounds = request["discourse_limits"]
    schema = plan_schema(memory, **bounds)
    result = decode_values(model.planner, tokenizer, native, schema, policy, budget)
    if not result["complete"]:
        raise OwnedFault("resumable_pause", "Discourse construction frontier is incomplete", decode=result)
    accepted, rejected = [], []
    for candidate in result["values"]:
        try:
            revised, trace = memory.apply(candidate["value"], protected=request.get("protected_assertions", ()), budget=budget)
            accepted.append((candidate, revised, trace))
        except OwnedFault as failure:
            rejected.append({"value": candidate["value"], "code": failure.code, "details": failure.details})
    if not accepted:
        raise OwnedFault("unaccepted_candidate", "No proposed discourse satisfies actual continuity", rejected=rejected)
    if request.get("deterministic") and len(accepted) > 1:
        raise OwnedFault("ambiguous", "Several coherent discourse structures require an explicit choice", plans=[a[0]["value"] for a in accepted])
    # Selection is between actual distinct model-proposed, structurally coherent
    # solutions. The recorded seed does not select a fixed canned narrative.
    random_source = random.Random(request["seed"])
    maximum = max(candidate[0]["log_probability"] for candidate in accepted)
    weights = [math.exp(candidate[0]["log_probability"] - maximum) for candidate in accepted]
    selected = random_source.choices(accepted, weights=weights, k=1)[0]
    proposal, revised, trace = selected
    tokens = torch.tensor([proposal["tokens"]], dtype=torch.long, device=native.device)
    hidden = model.planner.hidden(tokens, native)
    direct_plan_state = model.planner.state_projection(hidden)
    return {"plan": proposal["value"], "memory": revised.record(), "causal_trace": trace,
            "native_context": torch.cat((native, direct_plan_state), 1), "rejected": rejected,
            "plan_tokens": proposal["tokens"]}


def parse_back(model, tokenizer, text, plan, native, *, policy, budget):
    """Acquired semantic entailment check with honest calibrated uncertainty."""
    if not policy or not policy.get("calibration_revision") or not policy.get("evidence"):
        raise OwnedFault("unacquired", "Semantic parse-back lacks independent calibration evidence")
    if not 0 < policy["acceptance_probability"] < 1:
        raise OwnedFault("invalid_policy", "Semantic parse-back decision domain")
    witnesses = []
    for event in plan["events"]:
        claims = [*event["preconditions"], *event["effects"]]
        for claim in claims:
            # This is local textual evidence and a typed predicted claim, not a
            # prompt sent to another file or a canonical override.
            tokens = tokenizer.encode(canonical({"text": text, "claim": claim, "time": event["time"]}).decode("utf-8"), bos=True, eos=True)
            budget.charge(work=len(tokens) * model.spec.width * model.spec.depth)
            values = model.judge(torch.tensor([tokens], dtype=torch.long, device=native.device), native)[0]
            probabilities = torch.softmax(values.double() / policy["temperature"], -1)
            labels = ("entailed", "contradicted", "unknown")
            selected = int(probabilities.argmax())
            status = labels[selected] if float(probabilities[selected]) >= policy["acceptance_probability"] else "unknown"
            witnesses.append({"claim": claim, "event": event["id"], "status": status,
                "probabilities": dict(zip(labels, probabilities.tolist())), "calibration": policy["calibration_revision"],
                "source": "owned-semantic-inference", "canonical_acceptance": False})
    return witnesses
