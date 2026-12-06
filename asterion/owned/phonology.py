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


def score_schema(*, maximum_notes, maximum_text, label_bytes):
    integer = {"type": "integer", "minimum": 0, "maxDigits": 20}
    clock = object_schema({"numerator": integer, "denominator": {**integer, "minimum": 1}})
    number = {"type": "number", "maxDigits": 20}
    note = object_schema({"id": {"type": "string", "minLength": 1, "maxLength": label_bytes}, "start": clock, "duration": clock,
        "frequency_hz": {**number, "minimum": 1}, "text_start": {**integer, "maximum": maximum_text},
        "text_end": {**integer, "maximum": maximum_text}, "effort": {**number, "minimum": 0, "maximum": 1},
        "register": {"type": "string", "minLength": 1, "maxLength": label_bytes},
        "dynamics": {**number, "minimum": 0, "maximum": 1}})
    return object_schema({"kind": {"enum": ["speech", "singing"]}, "notes": {"type": "array", "items": note, "maxItems": maximum_notes}})


def singing_schema(notes, unit_count, maximum_segments):
    if not notes or unit_count <= 0:
        raise OwnedFault("invalid_performance", "Singing alignment requires actual notes and phonological units")
    return object_schema({"segments": {"type": "array", "minItems": 1, "maxItems": maximum_segments,
        "items": object_schema({"phone_index": {"type": "integer", "minimum": 0, "maximum": unit_count - 1, "maxDigits": 20},
            "note_id": {"enum": [note["id"] for note in notes]},
            "weight": {"type": "number", "minimum": 1e-12, "maxDigits": 20}})}})


def _clock(value):
    if isinstance(value, dict):
        value = Fraction(value["numerator"], value["denominator"])
    elif not isinstance(value, Fraction):
        value = Fraction(str(value))
    return value


def singing_timeline(score, mapping, pronunciation, text, *, sample_rate, maximum_samples):
    """Realize the owned alignment under exact note, phone and sample clocks.

    The learned mapper chooses consonant/vowel allocation and melismas. This
    constructor validates that proposal and apportions its actual positive
    weights; it supplies no pronunciation rules or stock melody.
    """
    notes = score["notes"]
    units = pronunciation["units"]
    if score["kind"] != "singing" or not notes:
        raise OwnedFault("invalid_performance", "A sung performance needs an actual nonempty note construction")
    by_id, previous_end = {}, Fraction(0)
    for note in notes:
        start, duration = _clock(note["start"]), _clock(note["duration"])
        if note["id"] in by_id or start < previous_end or duration <= 0:
            raise OwnedFault("invalid_performance", "Sung note identity/order/clock conflict")
        if not 0 <= note["text_start"] < note["text_end"] <= len(text):
            raise OwnedFault("invalid_performance", "Sung note has no valid literal lyric span")
        if not math.isfinite(note["frequency_hz"]) or not 0 < note["frequency_hz"] < sample_rate / 2:
            raise OwnedFault("invalid_performance", "Sung pitch is outside the actual sample domain")
        if (start * sample_rate).denominator != 1 or ((start + duration) * sample_rate).denominator != 1:
            raise OwnedFault("clock_incompatibility", "Note boundaries require an explicit supported sample clock")
        previous_end = start + duration
        by_id[note["id"]] = note
    if previous_end * sample_rate > maximum_samples:
        raise OwnedFault("resource_exhausted", "Sung construction exceeds the admitted complete waveform extent")
    index = {note["id"]: i for i, note in enumerate(notes)}
    previous_note = previous_phone = -1
    covered = set()
    grouped = {note["id"]: [] for note in notes}
    for segment in mapping["segments"]:
        phone_index, note_id = segment["phone_index"], segment["note_id"]
        if type(phone_index) is not int or not 0 <= phone_index < len(units) or note_id not in by_id:
            raise OwnedFault("invalid_performance", "Singing mapper refers to an absent actual phone/note")
        if index[note_id] < previous_note or phone_index < previous_phone:
            raise OwnedFault("invalid_performance", "Singing mapper reverses literal or temporal order")
        unit, note = units[phone_index], by_id[note_id]
        if max(unit["start"], note["text_start"]) >= min(unit["end"], note["text_end"]):
            raise OwnedFault("invalid_performance", "Sung phone is not grounded in its note's literal lyric span")
        weight = _clock(segment["weight"])
        if weight <= 0:
            raise OwnedFault("invalid_performance", "Sung phone timing weight must be positive")
        grouped[note_id].append((phone_index, weight))
        covered.add(phone_index)
        previous_phone, previous_note = phone_index, index[note_id]
    if covered != set(range(len(units))) or any(not values for values in grouped.values()):
        raise OwnedFault("incomplete_performance", "Sung construction omits an actual phone or note")
    result = []
    for note in notes:
        start, duration = _clock(note["start"]), _clock(note["duration"])
        start_sample, end_sample = int(start * sample_rate), int((start + duration) * sample_rate)
        group = grouped[note["id"]]
        total, accrued = sum(weight for _, weight in group), Fraction(0)
        boundary = start_sample
        for phone_index, weight in group:
            accrued += weight
            endpoint = start_sample + ((end_sample - start_sample) * accrued.numerator * total.denominator) // (accrued.denominator * total.numerator)
            if endpoint <= boundary:
                raise OwnedFault("clock_incompatibility", "Actual phone allocation is below one sample; request a supported realization")
            result.append({"phone_index": phone_index, "phone": units[phone_index]["phone"], "note": note["id"],
                "start_sample": boundary, "end_sample": endpoint, "sample_rate": sample_rate,
                "frequency_hz": note["frequency_hz"], "register": note["register"], "effort": note["effort"], "dynamics": note["dynamics"],
                "literal_span": [units[phone_index]["start"], units[phone_index]["end"]]})
            boundary = endpoint
    return {"segments": result, "samples": int(previous_end * sample_rate), "sample_rate": sample_rate,
            "notes": notes, "pronunciation": pronunciation, "mapping": mapping, "mode": "singing", "exact_note_boundaries": True}


def plan_singing(model, tokenizer, text, pronunciation, native, *, assets, request, budget):
    device = next(model.parameters()).device
    policy = request.get("performance_policy", assets.get("performance_policy"))
    if not policy:
        raise OwnedFault("unacquired", "Owned speech/singing planning policy is unavailable")
    policy = policy if isinstance(policy, DecodePolicy) else DecodePolicy(**policy)
    score = request.get("score")
    capture = {"text": text, "instruction": request.get("brief", ""), "pronunciation": pronunciation, "source_score": score}
    tokens = tokenizer.encode(canonical(capture).decode("utf-8"), bos=True, eos=True)
    context = torch.cat((native, model.intent(torch.tensor([tokens], device=device, dtype=torch.long))), 1)
    if score is None:
        decoded = decode_values(model.voice_score, tokenizer, context, score_schema(**assets["voice_score_limits"]), policy, budget)
        if not decoded["complete"] or len(decoded["values"]) != 1:
            raise OwnedFault("ambiguous_performance", "Owned vocal plan needs a supported interpretation", alternatives=decoded)
        score = decoded["values"][0]["value"]
    if score["kind"] == "speech":
        if score["notes"]:
            raise OwnedFault("invalid_performance", "Speech plan contains unbound sung notes")
        return {"mode": "speech", "score": score}
    schema = singing_schema(score["notes"], len(pronunciation["units"]), request["maximum_units"])
    encoded = tokenizer.encode(canonical({"pronunciation": pronunciation, "score": score}).decode("utf-8"), bos=True, eos=True)
    mapping_context = torch.cat((context, model.intent(torch.tensor([encoded], device=device, dtype=torch.long))), 1)
    decoded = decode_values(model.singing_alignment, tokenizer, mapping_context, schema, policy, budget)
    if not decoded["complete"] or len(decoded["values"]) != 1:
        raise OwnedFault("ambiguous_performance", "Sung phoneme/note mapping remains unresolved", alternatives=decoded)
    timeline = singing_timeline(score, decoded["values"][0]["value"], pronunciation, text,
        sample_rate=model.spec.sample_rate, maximum_samples=request["maximum_samples"])
    return {"mode": "singing", "score": score, "timeline": timeline}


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
