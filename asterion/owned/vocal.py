"""Typed vocal performance and actual source/filter realization.

Canonical vocal identity is the supplying Character's mechanism and native
controls. E06 supplies linguistic/music timing and renders those controls on
their declared clock. No speaker embedding is treated as an identity contract.
"""
from __future__ import annotations

import math
from .contracts import OwnedFault


def performance_record(pronunciation, performance, *, sample_rate, sample_count, hop, timeline=None, mode="speech"):
    import numpy as np
    duration = performance["duration"].detach().double().cpu().numpy()[0]
    hz = performance["hz"].detach().double().cpu().numpy()[0]
    if timeline is None:
        cumulative = np.cumsum(duration)
        if not len(cumulative) or not np.isfinite(cumulative).all() or cumulative[-1] <= 0:
            raise OwnedFault("invalid_performance", "Owned vocal timing is nonfinite or empty")
        boundaries = np.floor(cumulative / cumulative[-1] * sample_count).astype(np.int64)
        boundaries[-1] = sample_count
        starts = np.concatenate(([0], boundaries[:-1]))
        if (boundaries <= starts).any():
            raise OwnedFault("clock_incompatibility", "Vocal phone intervals cannot be represented on this sample clock")
        segments = [{"phone_index": i, "start_sample": int(start), "end_sample": int(end),
                     "frequency_hz": float(hz[i]), "register": "unclassified", "effort": 0.5}
                    for i, (start, end) in enumerate(zip(starts, boundaries))]
    else:
        segments = timeline["segments"]
    inventory = pronunciation["inventory"]
    units, pitch, effort, register = [], [], [], []
    for index, segment in enumerate(segments):
        unit = pronunciation["units"][segment["phone_index"]]
        phoneme = inventory[str(unit["phone"])]
        units.append({"symbol": phoneme["symbol"], "phone": unit["phone"], "features": phoneme["features"],
            "language": phoneme["language"], "startSample": segment["start_sample"], "endSample": segment["end_sample"],
            "literalSpan": [unit["start"], unit["end"]], "boundary": unit["boundary"], "stress": unit["stress"]})
        pitch.append({"sample": segment["start_sample"], "valueHz": float(hz[index])})
        effort.append({"sample": segment["start_sample"], "value": segment.get("effort", 0.5)})
        register.append({"sample": segment["start_sample"], "value": segment.get("register", "unclassified")})
    if not units or units[-1]["endSample"] > sample_count:
        raise OwnedFault("invalid_performance", "Typed vocal intervals do not fit their retained clock")
    return {"sampleRate": sample_rate, "sampleCount": sample_count, "units": units, "pitch": pitch,
            "effort": effort, "register": register, "mode": mode, "acousticHopSamples": hop,
            "clock": {"timeUnit": "s", "sampleRate": sample_rate, "origin": {"numerator": 0, "denominator": 1}},
            "pronunciation": pronunciation, "nativeTimeline": timeline, "canonicalIdentity": None}


def _interpolated(frames, index, left, key):
    while left + 1 < len(frames) and frames[left + 1]["sample"] <= index:
        left += 1
    right = min(left + 1, len(frames) - 1)
    a, b = frames[left], frames[right]
    fraction = 0.0 if a["sample"] == b["sample"] else (index - a["sample"]) / (b["sample"] - a["sample"])
    def field(row):
        value = row
        for component in key:
            value = value[component]
        return value
    import numpy as np
    return np.asarray(field(a), dtype=np.float64) * (1 - fraction) + np.asarray(field(b), dtype=np.float64) * fraction, left


def source_filter(state, *, seed, budget, speed_of_sound):
    """Travelling pressure waves with actual variable-area junction scattering.

    Each section has the Character-declared physical length. Fractional delays
    use first-order Thiran all-pass sections and integer circular delay lines;
    frame/sample state and losses are retained for exact continuation review.
    """
    import numpy as np
    rate, count, sections = state["sampleRate"], state["sampleCount"], state["sectionCount"]
    frames, lengths = state["frames"], np.asarray(state["sectionLengths"], dtype=np.float64)
    if type(rate) is not int or type(count) is not int or min(rate, count, sections) <= 0 or lengths.shape != (sections,):
        raise OwnedFault("invalid_vocal_state", "Character source/filter clock/section extent")
    if not math.isfinite(speed_of_sound) or speed_of_sound <= 0 or not np.isfinite(lengths).all() or (lengths <= 0).any():
        raise OwnedFault("invalid_vocal_state", "Character tract needs actual positive lengths and propagation speed")
    if state.get("sectionLengthUnit") != "m" or state.get("areaUnit") not in ("m2", "cm2"):
        raise OwnedFault("semantic_incompatibility", "Character tract units are not explicitly bound")
    if not frames or frames[0]["sample"] != 0 or frames[-1]["sample"] != count - 1:
        raise OwnedFault("invalid_vocal_state", "Character trajectories must cover the complete sample interval")
    previous = -1
    for frame in frames:
        if type(frame["sample"]) is not int or not previous < frame["sample"] < count:
            raise OwnedFault("invalid_vocal_state", "Character frame clock is not strictly ordered")
        previous = frame["sample"]
        areas = np.asarray(frame["areas"], dtype=np.float64)
        loss = np.broadcast_to(np.asarray(frame["loss"], dtype=np.float64), (sections,))
        controls = [frame["frequencyHz"], frame["voiced"], frame["glottal"]["amplitude"], frame["glottal"]["openQuotient"],
                    frame["glottal"]["spectralTilt"], frame["noise"]["amplitude"], frame["lipReflection"], frame["glottalReflection"]]
        if areas.shape != (sections,) or not np.isfinite(areas).all() or (areas <= 0).any() or not np.isfinite(controls).all():
            raise OwnedFault("invalid_vocal_state", "Character has an absent/nonfinite physical trajectory")
        if not 0 < controls[0] < rate / 2 or not 0 <= controls[1] <= 1 or not 0 < controls[3] < 1:
            raise OwnedFault("invalid_vocal_state", "Character source pitch/voicing/open quotient domain")
        if any(abs(x) >= 1 for x in controls[-2:]) or (loss <= 0).any() or (loss > 1).any() or controls[2] < 0 or controls[5] < 0:
            raise OwnedFault("invalid_vocal_state", "Character waveguide passivity/source amplitude constraint")
        if type(frame["noise"]["location"]) is not int or not 0 <= frame["noise"]["location"] < sections:
            raise OwnedFault("invalid_vocal_state", "Character turbulence location is outside the actual tract")
        if frame["glottal"]["pulseShape"] not in ("rosenberg", "harmonic"):
            raise OwnedFault("unavailable_native_operator", "Actual declared glottal source has no bound realization")
        if frame["glottal"]["pulseShape"] == "harmonic" and not frame["glottal"].get("coefficients"):
            raise OwnedFault("unavailable_native_operator", "Harmonic vocal excitation requires actual owned pulse coefficients")
    delays = lengths * rate / speed_of_sound
    if (delays < 1).any():
        raise OwnedFault("clock_incompatibility", "Tract section lengths require an explicitly higher simulation sample rate")
    integer_delays = np.floor(delays).astype(np.int64)
    fractions = delays - integer_delays
    coefficient = (1 - fractions) / (1 + fractions)
    buffers = [[np.zeros(int(delay), dtype=np.float64) for delay in integer_delays] for _ in range(2)]
    positions = np.zeros((2, sections), dtype=np.int64)
    previous_input = np.zeros((2, sections), dtype=np.float64)
    previous_output = np.zeros((2, sections), dtype=np.float64)
    memory = int(2 * integer_delays.sum() * 8 + count * 8 + sections * 128)
    budget.charge(reserve=memory)
    generator = np.random.default_rng(seed)
    output = np.empty((count, 1), dtype=np.float64)
    phase = 0.0
    left = 0
    previous_lip = 0.0
    try:
        for sample in range(count):
            budget.charge(work=sections * 32)
            areas, left = _interpolated(frames, sample, left, ("areas",))
            loss, _ = _interpolated(frames, sample, left, ("loss",))
            frequency, _ = _interpolated(frames, sample, left, ("frequencyHz",))
            voiced, _ = _interpolated(frames, sample, left, ("voiced",))
            amplitude, _ = _interpolated(frames, sample, left, ("glottal", "amplitude"))
            quotient, _ = _interpolated(frames, sample, left, ("glottal", "openQuotient"))
            tilt, _ = _interpolated(frames, sample, left, ("glottal", "spectralTilt"))
            noise_amplitude, _ = _interpolated(frames, sample, left, ("noise", "amplitude"))
            lip, _ = _interpolated(frames, sample, left, ("lipReflection",))
            glottis, _ = _interpolated(frames, sample, left, ("glottalReflection",))
            phase = (phase + float(frequency) / rate) % 1.0
            native = frames[left]
            if native["glottal"]["pulseShape"] == "rosenberg":
                # The actual Character controls the open/return phases. This
                # compact source is an analytic option, not a vocal model.
                opening = float(quotient) * 2 / 3
                pulse = 0.5 * (1 - math.cos(math.pi * phase / opening)) if phase < opening else (
                    math.cos(math.pi * (phase - opening) / (2 * (float(quotient) - opening))) if phase < quotient else 0.0)
            else:
                pulse = sum(float(value) * math.sin(2 * math.pi * (harmonic + 1) * phase) / (harmonic + 1) ** float(tilt)
                            for harmonic, value in enumerate(native["glottal"]["coefficients"])
            travelling = np.empty((2, sections), dtype=np.float64)
            for direction in range(2):
                for section in range(sections):
                    delayed = buffers[direction][section][positions[direction, section]]
                    if fractions[section] > 1e-14:
                        current = coefficient[section] * delayed + previous_input[direction, section] - coefficient[section] * previous_output[direction, section]
                        previous_input[direction, section], previous_output[direction, section] = delayed, current
                    else:
                        current = delayed
                    travelling[direction, section] = current
            right, returning = travelling
            incoming = np.empty_like(travelling)
            incoming[0, 0] = float(amplitude * voiced) * pulse + float(glottis) * returning[0]
            incoming[1, -1] = float(lip) * right[-1]
            for section in range(sections - 1):
                reflection = (areas[section] - areas[section + 1]) / (areas[section] + areas[section + 1])
                incoming[1, section] = reflection * right[section] + (1 - reflection) * returning[section + 1]
                incoming[0, section + 1] = (1 + reflection) * right[section] - reflection * returning[section + 1]
            location = native["noise"]["location"]
            turbulence = float(noise_amplitude) * generator.uniform(-math.sqrt(3), math.sqrt(3))
            incoming[0, location] += turbulence
            incoming[1, location] -= turbulence
            incoming *= loss
            radiation = (1 + float(lip)) * right[-1]
            output[sample, 0] = radiation - previous_lip
            previous_lip = radiation
            if not np.isfinite(incoming).all() or not math.isfinite(float(output[sample, 0])):
                raise OwnedFault("nonfinite_inference", "Actual Character waveguide left its numerical domain")
            for direction in range(2):
                for section in range(sections):
                    buffers[direction][section][positions[direction, section]] = incoming[direction, section]
                    positions[direction, section] = (positions[direction, section] + 1) % integer_delays[section]
        return {"samples": output.astype(np.float32), "sample_rate": rate, "vocalState": state,
                "continuation": {"phase": phase, "buffers": [[row.tolist() for row in direction] for direction in buffers],
                    "positions": positions.tolist(), "allpass_input": previous_input.tolist(), "allpass_output": previous_output.tolist(),
                    "radiation": previous_lip, "random_state": generator.bit_generator.state},
                "identity": state["identity"], "coverage": state["coverage"], "uncertainty": state["uncertainty"]}
    finally:
        budget.release(memory)
