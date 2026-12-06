"""Native analytic audio construction, signal processing and exact clocks.

These operations act on actual owned/generated or authorized source signals.
They do not stand in for the acquired E05/E06 generative mechanisms.
"""
from __future__ import annotations

from collections import deque
from fractions import Fraction
import math
import numpy as np

from .contracts import OwnedFault


def exact_time(value):
    if isinstance(value, dict):
        return Fraction(value["numerator"], value["denominator"])
    return Fraction(str(value)) if isinstance(value, float) else Fraction(value)


def waveform(value):
    value = np.asarray(value, dtype=np.float64)
    if value.ndim == 1:
        value = value[:, None]
    if value.ndim != 2 or not value.shape[0] or not value.shape[1] or not np.isfinite(value).all():
        raise OwnedFault("invalid_audio", "Native signal must have actual finite frames and channels")
    return value


def resample(samples, source_rate, target_rate, budget, *, support=32):
    samples = waveform(samples)
    if type(source_rate) is not int or type(target_rate) is not int or min(source_rate, target_rate, support) <= 0:
        raise OwnedFault("invalid_clock", "Native audio sample clocks/support must be positive integers")
    if source_rate == target_rate:
        return samples.astype(np.float32)
    count = (len(samples) * target_rate + source_rate - 1) // source_rate
    cutoff = min(1.0, target_rate / source_rate)
    radius = math.ceil(support / cutoff)
    budget.charge(work=count * (2 * radius + 1) * samples.shape[1], reserve=count * samples.shape[1] * 8)
    try:
        output = np.empty((count, samples.shape[1]), dtype=np.float64)
        for start in range(0, count, 4096):
            budget.charge()
            stop = min(count, start + 4096)
            positions = np.arange(start, stop, dtype=np.float64) * source_rate / target_rate
            indices = np.floor(positions).astype(np.int64)[:, None] + np.arange(-radius, radius + 1)[None]
            distance = positions[:, None] - indices
            window = np.where(np.abs(distance) < radius, 0.5 + 0.5 * np.cos(np.pi * distance / radius), 0)
            taps = cutoff * np.sinc(distance * cutoff) * window
            taps /= taps.sum(1, keepdims=True)
            valid = (indices >= 0) & (indices < len(samples))
            source = samples[np.clip(indices, 0, len(samples) - 1)] * valid[..., None]
            output[start:stop] = np.einsum("nt,ntc->nc", taps, source)
        return output.astype(np.float32)
    finally:
        budget.release(count * samples.shape[1] * 8)


def convolve(samples, impulse, budget, *, block=8192):
    """Partitioned overlap-add convolution, retaining the actual response tail."""
    samples = waveform(samples)
    impulse = waveform(impulse)
    if impulse.shape[1] not in (1, samples.shape[1]) or block <= 0:
        raise OwnedFault("semantic_incompatibility", "Acoustic impulse channel mapping differs")
    size = 1 << (block + len(impulse) - 2).bit_length()
    channels = samples.shape[1]
    count = len(samples) + len(impulse) - 1
    storage = count * channels * 8 + size * channels * 32
    budget.charge(work=math.ceil(len(samples) / block) * size * size.bit_length() * channels, reserve=storage)
    try:
        kernel = np.fft.rfft(impulse, n=size, axis=0)
        result = np.zeros((count, channels), dtype=np.float64)
        for start in range(0, len(samples), block):
            budget.charge()
            segment = samples[start:start + block]
            transformed = np.fft.rfft(segment, n=size, axis=0)
            value = np.fft.irfft(transformed * kernel, n=size, axis=0)
            extent = min(len(segment) + len(impulse) - 1, count - start)
            result[start:start + extent] += value[:extent]
        return result.astype(np.float32)
    finally:
        budget.release(storage)


def filter_biquad(samples, sample_rate, kind, frequency, *, quality, gain_db=0.0, state=None):
    samples = waveform(samples)
    if not 0 < frequency < sample_rate / 2 or quality <= 0 or not math.isfinite(gain_db):
        raise OwnedFault("invalid_audio_control", "Native filter lies outside sample-clock domain")
    omega = 2 * math.pi * frequency / sample_rate
    alpha, cosine = math.sin(omega) / (2 * quality), math.cos(omega)
    gain = 10 ** (gain_db / 40)
    if kind == "lowpass":
        b, a = [(1 - cosine) / 2, 1 - cosine, (1 - cosine) / 2], [1 + alpha, -2 * cosine, 1 - alpha]
    elif kind == "highpass":
        b, a = [(1 + cosine) / 2, -(1 + cosine), (1 + cosine) / 2], [1 + alpha, -2 * cosine, 1 - alpha]
    elif kind == "bandpass":
        b, a = [alpha, 0, -alpha], [1 + alpha, -2 * cosine, 1 - alpha]
    elif kind == "notch":
        b, a = [1, -2 * cosine, 1], [1 + alpha, -2 * cosine, 1 - alpha]
    elif kind == "peak":
        b, a = [1 + alpha * gain, -2 * cosine, 1 - alpha * gain], [1 + alpha / gain, -2 * cosine, 1 - alpha / gain]
    else:
        raise OwnedFault("unsupported_audio_control", "Native filter type has no admitted transfer function")
    b, a = np.asarray(b) / a[0], np.asarray(a) / a[0]
    memory = np.zeros((2, samples.shape[1])) if state is None else np.asarray(state, dtype=np.float64).copy()
    if memory.shape != (2, samples.shape[1]):
        raise OwnedFault("invalid_audio_control", "Filter continuation state differs")
    output = np.empty_like(samples)
    for index, value in enumerate(samples):
        result = b[0] * value + memory[0]
        memory[0] = b[1] * value - a[1] * result + memory[1]
        memory[1] = b[2] * value - a[2] * result
        output[index] = result
    return output.astype(np.float32), memory


def gain_curve(points, count, sample_rate):
    if not points:
        raise OwnedFault("invalid_audio_control", "Gain envelope requires an actual declared control")
    positions = [exact_time(p["time"]) * sample_rate for p in points]
    if any(p.denominator != 1 for p in positions) or any(b <= a for a, b in zip(positions, positions[1:])):
        raise OwnedFault("invalid_clock", "Gain controls must use increasing exact sample positions")
    values = np.asarray([float(p["gain"]) for p in points])
    if not np.isfinite(values).all():
        raise OwnedFault("invalid_audio_control", "Gain control is nonfinite")
    return np.interp(np.arange(count), [int(p) for p in positions], values)


def filter_coefficients(samples,coefficients,*,budget,retention,state=None):
    """Execute the actual stable normalized transfer function, retaining z state."""
    samples=waveform(samples)
    b,a=np.asarray(coefficients["b"],dtype=np.float64),np.asarray(coefficients["a"],dtype=np.float64)
    if b.shape!=(3,) or a.shape!=(3,) or not np.isfinite(b).all() or not np.isfinite(a).all() or a[0]==0:
        raise OwnedFault("invalid_audio_control","Actual finite biquad numerator/denominator required")
    b,a=b/a[0],a/a[0]
    if abs(a[2])>=1 or 1+a[1]+a[2]<=0 or 1-a[1]+a[2]<=0:
        raise OwnedFault("invalid_audio_control","Actual biquad coefficients do not satisfy strict stability")
    memory=np.zeros((2,samples.shape[1])) if state is None else np.asarray(state,dtype=np.float64).copy()
    if memory.shape!=(2,samples.shape[1]) or not np.isfinite(memory).all():
        raise OwnedFault("invalid_audio_control","Actual biquad continuation has the wrong channel state")
    amount=samples.nbytes+memory.nbytes
    budget.charge(work=samples.size*5,reserve=amount)
    transferred=False
    try:
        output=np.empty_like(samples)
        for index,value in enumerate(samples):
            if index%4096==0:budget.charge()
            result=b[0]*value+memory[0]
            memory[0]=b[1]*value-a[1]*result+memory[1]
            memory[1]=b[2]*value-a[2]*result
            output[index]=result
        if not np.isfinite(output).all():
            raise OwnedFault("nonfinite_audio","Actual stable filter trajectory is nonfinite")
        retention.claim((output,memory),credit=amount);transferred=True
        return output,memory
    finally:
        if not transferred:budget.release(amount)


def mix_stems(stems, arrangement, sample_rate, total_samples, budget):
    """Exact shared-clock render with original stems and automation preserved."""
    if total_samples <= 0:
        raise OwnedFault("invalid_clock", "Mix requires a positive declared extent")
    budget.charge(reserve=total_samples * 2 * 8)
    try:
        output = np.zeros((total_samples, 2), dtype=np.float64)
        for item in arrangement:
            if item["stem"] not in stems:
                raise OwnedFault("unavailable_source", "Mix references an absent actual stem", stem=item["stem"])
            source = waveform(stems[item["stem"]])
            if source.shape[1] not in (1, 2):
                raise OwnedFault("semantic_incompatibility", "Multichannel stem requires an explicit channel matrix")
            start = exact_time(item["start"]) * sample_rate
            if start.denominator != 1 or start < 0:
                raise OwnedFault("invalid_clock", "Mix event is not aligned to the native sample clock")
            start = int(start)
            stop = start + len(source)
            if stop > total_samples:
                raise OwnedFault("invalid_clock", "A stem extends beyond the declared retained mix")
            pan = float(item["pan"])
            if not -1 <= pan <= 1:
                raise OwnedFault("invalid_audio_control", "Native stereo pan exceeds its declared range")
            gains = gain_curve(item["gain"], len(source), sample_rate)
            angle = (pan + 1) * math.pi / 4
            channels = np.array([math.cos(angle), math.sin(angle)])
            if source.shape[1] == 2:
                channels *= math.sqrt(2)
            budget.charge(work=len(source) * 4)
            output[start:stop] += source * gains[:, None] * channels[None]
        return output.astype(np.float32)
    finally:
        budget.release(total_samples * 2 * 8)


def true_peak(samples, sample_rate, budget, *, oversampling=4):
    if oversampling < 2:
        raise OwnedFault("invalid_audio_policy", "True-peak estimate requires declared oversampling")
    interpolated = resample(samples, sample_rate, sample_rate * oversampling, budget)
    return float(np.max(np.abs(interpolated))), {"method": "windowed-sinc", "oversampling": oversampling,
        "support": 32, "boundary": "zero", "independent_standard_validation": "pending"}


def limit_true_peak(samples, sample_rate, budget, *, ceiling, lookahead_seconds, release_seconds, oversampling=4):
    samples = waveform(samples)
    if not 0 < ceiling <= 1 or lookahead_seconds < 0 or release_seconds <= 0:
        raise OwnedFault("invalid_audio_policy", "Limiter controls violate their native range")
    high = resample(samples, sample_rate, sample_rate * oversampling, budget).astype(np.float64)
    lookahead = math.ceil(lookahead_seconds * sample_rate * oversampling)
    release = math.exp(-1 / (release_seconds * sample_rate * oversampling))
    magnitudes = np.max(np.abs(high), axis=1)
    future = np.empty(len(high))
    queue = deque()
    for index in range(len(high) - 1, -1, -1):
        while queue and queue[0] > index + lookahead:
            queue.popleft()
        while queue and magnitudes[queue[-1]] <= magnitudes[index]:
            queue.pop()
        queue.append(index)
        future[index] = magnitudes[queue[0]]
    gain = 1.0
    gains = np.empty(len(high))
    for index, peak in enumerate(future):
        desired = min(1.0, ceiling / max(peak, 1e-30))
        gain = min(desired, release * gain + (1 - release))
        gains[index] = gain
    processed = resample(high * gains[:, None], sample_rate * oversampling, sample_rate, budget)[:len(samples)]
    actual, method = true_peak(processed, sample_rate, budget, oversampling=oversampling)
    if actual > ceiling:
        # A global native gain corrects reconstruction overshoot. The measured
        # operator is linear, so this preserves the declared signal relationship.
        processed *= ceiling / actual
    return {"samples": processed, "gain": gains, "peak": min(actual, ceiling), "measurement": method,
            "source_preserved": samples.astype(np.float32)}


def score_timeline(score, *, sample_rate, maximum_samples):
    """Compile music/nonmusic events from owned reasoning into an exact clock."""
    tempo = exact_time(score["tempo"])
    if tempo <= 0:
        raise OwnedFault("invalid_structure", "Native musical tempo is nonpositive")
    duration = exact_time(score["duration"])
    samples = duration * sample_rate
    if samples.denominator != 1 or not 0 < samples <= maximum_samples:
        raise OwnedFault("invalid_clock", "Sound duration is outside declared exact sample extent")
    identities, events = set(), []
    for event in score["events"]:
        if event["id"] in identities:
            raise OwnedFault("conflicting_structure", "Sound event identity is duplicated")
        identities.add(event["id"])
        start, extent = exact_time(event["start"]), exact_time(event["duration"])
        if event.get("clock", "seconds") == "beats":
            start, extent = start * 60 / tempo, extent * 60 / tempo
        if start < 0 or extent <= 0 or start + extent > duration:
            raise OwnedFault("invalid_structure", "Sound event interval is outside the actual timeline")
        pitch = event.get("pitch_hz")
        if pitch is not None and not 0 < pitch < sample_rate / 2:
            raise OwnedFault("invalid_structure", "Sound pitch exceeds the native sample-clock domain")
        if not 0 <= event["intensity"] <= 1:
            raise OwnedFault("invalid_structure", "Sound event intensity outside native range")
        events.append({**event, "start_time": start, "duration_time": extent,
                       "start_sample": round(start * sample_rate), "end_sample": round((start + extent) * sample_rate)})
    by_id = {event["id"]: event for event in events}
    for event in events:
        for cause in event.get("causes", []):
            if cause not in by_id or by_id[cause]["start_time"] > event["start_time"]:
                raise OwnedFault("invalid_structure", "Sound causal dependency is absent or points backward")
    return {"events": events, "tempo": tempo, "duration": duration, "sample_rate": sample_rate, "samples": int(samples),
            "sections": score.get("sections", []), "arrangement": score.get("arrangement", [])}
