"""Owned learned text→phonology and waveform→alignment for E06.

Inventories and aligned training evidence are materialized by authorized
acquisition. This frontend neither imports a pretrained speech system nor
requires a person to enter phoneme tokens when producing Voice.
"""
from __future__ import annotations

from dataclasses import asdict
from fractions import Fraction
import math
import torch

from .contracts import OwnedFault, canonical
from .resolver import object_schema
from .structured import DecodePolicy, decode_values


def inventory_record(values, vocabulary):
    result = {}
    for row in values:
        identity = row["id"]
        if type(identity) is not int or not 1 <= identity < vocabulary or identity in result:
            raise OwnedFault("invalid_inventory", "Owned phoneme identity is outside actual vocabulary")
        if not row.get("symbol") or not row.get("language") or not row.get("features"):
            raise OwnedFault("invalid_inventory", "Owned phonological symbol requires its actual articulatory contract")
        result[identity] = dict(row)
    if not result:
        raise OwnedFault("unacquired", "Owned phonology inventory is unavailable")
    return result


def frontend_schema(inventory, text, maximum_units):
    position = {"type": "integer", "minimum": 0, "maximum": len(text), "maxDigits": 20}
    unit = object_schema({"phone": {"enum": sorted(inventory)}, "start": position, "end": position,
        "stress": {"type": "number", "minimum": 0, "maximum": 1, "maxDigits": 12},
        "boundary": {"enum": ["none", "syllable", "word", "phrase", "sentence"]}})
    return object_schema({"units": {"type": "array", "items": unit, "minItems": 1, "maxItems": maximum_units},
                          "language": {"enum": sorted({row["language"] for row in inventory.values()})}})


def text_performance(model, tokenizer, text, native, *, assets, request, budget):
    if not isinstance(text, str) or not text:
        raise OwnedFault("invalid_input", "Voice requires actual text or an authorized source waveform transcript")
    inventory = inventory_record(assets.get("phone_inventory", ()), model.spec.vocabulary)
    policy_record = request.get("phonology_policy", assets.get("phonology_policy"))
    if not policy_record:
        raise OwnedFault("unacquired", "Owned pronunciation decoding policy is unavailable")
    policy = policy_record if isinstance(policy_record, DecodePolicy) else DecodePolicy(**policy_record)
    schema = frontend_schema(inventory, text, request["maximum_units"])
    encoded = tokenizer.encode(canonical({"text": text, "locale": request.get("locale", "und"),
        "pronunciation_overrides": request.get("pronunciation_overrides", {}), "singing": bool(request.get("singing"))}).decode("utf-8"), bos=True, eos=True)
    device = next(model.parameters()).device
    if device.type != "cpu":
        raise OwnedFault("unsupported_numeric_policy", "Grounded phonology uses strict native CPU decoding")
    encoded_tensor = torch.tensor([encoded], dtype=torch.long, device=device)
    encoded_native = model.intent(encoded_tensor)
    context = torch.cat((native, encoded_native), 1)
    result = decode_values(model.frontend, tokenizer, context, schema, policy, budget)
    if not result["complete"]:
        raise OwnedFault("resumable_pause", "Owned pronunciation frontier is incomplete", decode=result)
    valid, rejected = [], []
    for candidate in result["values"]:
        value = candidate["value"]
        previous = 0
        covered = set()
        consistent = True
        for unit in value["units"]:
            if not previous <= unit["start"] <= unit["end"] <= len(text):
                consistent = False
                break
            previous = unit["start"]
            covered.update(range(unit["start"], unit["end"]))
        missing = [i for i, character in enumerate(text) if not character.isspace() and i not in covered]
        if consistent and not missing:
            valid.append(value)
        else:
            rejected.append({"value": value, "uncovered_text": missing, "monotonic": consistent})
    if len(valid) != 1:
        raise OwnedFault("ambiguous_pronunciation" if valid else "incomplete_pronunciation",
            "Owned phonology needs a supported pronunciation choice", alternatives=valid, rejected=rejected)
    pronunciation = valid[0]
    phones = torch.tensor([[unit["phone"] for unit in pronunciation["units"]]], dtype=torch.long, device=device)
    pronunciation["inventory"] = {str(identity): inventory[identity] for identity in set(phones[0].tolist())}
    return phones, pronunciation, context


def forced_alignment(logits, phones, *, sample_count, sample_rate, budget, blank=0):
    """Exact CTC Viterbi path over the owned acoustic aligner's actual logits."""
    scores = logits.detach().double().log_softmax(-1).cpu()
    if scores.ndim != 2 or not torch.isfinite(scores).all() or sample_count <= 0 or sample_rate <= 0:
        raise OwnedFault("invalid_alignment", "Owned alignment logits/sample clock are invalid")
    symbols = [blank]
    for phone in phones:
        if phone == blank or type(phone) is not int or not 0 <= phone < scores.shape[1]:
            raise OwnedFault("invalid_alignment", "Phoneme lies outside owned acoustic alphabet")
        symbols.extend((phone, blank))
    time, states = scores.shape[0], len(symbols)
    if time < len(phones):
        raise OwnedFault("inapplicable_alignment", "Waveform has fewer acoustic steps than phonemes")
    budget.charge(work=time * states, reserve=time * states * 8)
    try:
        previous = [-math.inf] * states
        previous[0] = float(scores[0, blank])
        if states > 1:
            previous[1] = float(scores[0, symbols[1]])
        paths = [[-1] * states]
        for index in range(1, time):
            current, pointers = [-math.inf] * states, [-1] * states
            for state, symbol in enumerate(symbols):
                incoming = [state]
                if state:
                    incoming.append(state - 1)
                if state >= 2 and symbol != blank and symbol != symbols[state - 2]:
                    incoming.append(state - 2)
                predecessor = max(incoming, key=lambda x: (previous[x], -x))
                current[state] = previous[predecessor] + float(scores[index, symbol])
                pointers[state] = predecessor
            previous = current
            paths.append(pointers)
        final = max((states - 1, states - 2) if states > 1 else (0,), key=lambda x: (previous[x], -x))
        if not math.isfinite(previous[final]):
            raise OwnedFault("inapplicable_alignment", "No valid acoustic path covers the requested transcript")
        objective = previous[final]
        path = [final]
        for index in range(time - 1, 0, -1):
            final = paths[index][final]
            path.append(final)
        path.reverse()
        units = []
        for index, phone in enumerate(phones):
            locations = [i for i, state in enumerate(path) if state == 2 * index + 1]
            if not locations:
                raise OwnedFault("inapplicable_alignment", "An owned phoneme has no acoustic support")
            start = locations[0] * sample_count // time
            end = (locations[-1] + 1) * sample_count // time
            units.append({"phone": phone, "start_sample": start, "end_sample": end,
                          "start": Fraction(start, sample_rate), "end": Fraction(end, sample_rate)})
        return {"units": units, "sample_rate": sample_rate, "samples": sample_count,
                "log_path_probability": objective, "status": "inferred_requires_independent_alignment_evidence"}
    finally:
        budget.release(time * states * 8)
