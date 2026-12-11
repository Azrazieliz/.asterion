"""D11/G07 owned Sound, actual score, physical nonmusic and decoded playback.

This qualification source executes only through the existing full-product
grant and signed independent evaluator. Nothing here invents a calibrated
acoustic capture, listening verdict, or model competence.
"""
from __future__ import annotations

from copy import deepcopy
from fractions import Fraction
import math
import re

from .contracts import OwnedFault, digest
from .g11_clean_sound import score_clock
from .g11_pcm import pcm24_digest
from .native_evaluation import observed_fingerprint

REQUEST = "d11SoundRoute"
TRUTH = "D11IndependentSound"
OUTPUT = "d11-independent-sound"
MODES = ("music", "acoustic")
MIME = {"wav": "audio/wav", "flac": "audio/flac"}
RATE = 48000
GATES = {name: "G07/D11/" + name for name in ("complete_form", "nonmusic_impulses", "stems", "true_peak")}
WORKED = {"general_composition": "complete_form", "nonmusic_impulse": "nonmusic_impulses",
          "independent_acoustics": "nonmusic_impulses", "aligned_stems": "stems",
          "decoded_audio": "stems", "measured_true_peak": "true_peak"}
DOMAIN = b"ASTERION/D11/independent-sound-pcm24/v1\0"
ROOT = "/conventional/" + OUTPUT


def fail(message):
    raise OwnedFault("invalid_d11_sound", message)


def _token(value):
    return isinstance(value, str) and 0 < len(value) <= 256


def _pin(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def _num(value):
    if type(value) not in (int, float):
        return False
    try:
        return math.isfinite(value)
    except OverflowError:
        return False


def _label(mode, format_, stem=None):
    return "d11-" + mode + "-" + (format_ if stem is None else "stem-" + str(stem))


def _artifact_roster(mode, route, enrolled):
    names = [(format_, None) for format_ in MIME]
    names.extend(("wav", i) for i in range(len(enrolled["stems"][mode])))
    return [{"id": _label(mode, format_, stem), "pointer": "/result/artifacts/" + str(i),
             "kind": "inline-codec", "mediaTypes": [MIME[format_]], "maximumBytes": route["maximumAudioBytes"]}
            for i, (format_, stem) in enumerate(names)]


def _readers(route, enrolled):
    readers = {}
    for mode in MODES:
        for i, entry in enumerate(_artifact_roster(mode, route, enrolled)):
            codec = "flac" if i == 1 else "wav"
            row = {"mediaTypes": entry["mediaTypes"], "maximumFrames": route["maximumFrames"],
                   "maximumChannels": route["maximumChannels"], "maximumBytes": route["maximumAudioBytes"],
                   "pcm24Container": codec}
            if i == 0:
                row["truePeakPhases"] = enrolled["truePeak"]["phases"]
            readers[entry["id"]] = row
    return readers


def _validate(route, enrolled, evidence):
    if (not isinstance(route, dict) or set(route) != {"producer", "maximumFrames", "maximumChannels", "maximumAudioBytes"}
            or not _token(route["producer"]) or any(type(route[k]) is not int or route[k] <= 0
                for k in ("maximumFrames", "maximumChannels", "maximumAudioBytes"))
            or route["maximumChannels"] > 8):
        fail("D11 requires the actual E05 producer and bounded conventional Sound scope")
    if (not isinstance(enrolled, dict) or set(enrolled) !=
            {"evidence", "source", "stems", "motif", "impulseStem", "truePeak", "arrivals"}
            or not _token(evidence) or enrolled["evidence"] != evidence):
        fail("D11 needs its independently frozen audible and score scope")
    source = enrolled["source"]
    if (not isinstance(source, dict) or set(source) != {"namespace", "revision", "mechanism"}
            or not _token(source["namespace"]) or not _pin(source["revision"]) or not _token(source["mechanism"])):
        fail("D11 must name its exact original owning revision and actual mechanism identity")
    stems = enrolled["stems"]
    if (not isinstance(stems, dict) or set(stems) != set(MODES)
            or any(not isinstance(rows, list) or not 1 <= len(rows) <= 64
                   or any(not _token(i) for i in rows) or len(set(rows)) != len(rows) for rows in stems.values())
            or len(stems["music"]) < 2 or enrolled["impulseStem"] not in stems["acoustic"]):
        fail("D11 independently enrolls all musical stems and a distinct actual nonmusic impulse stem")
    motif = enrolled["motif"]
    if (not isinstance(motif, dict) or set(motif) != {"source", "events"}
            or motif["source"] not in stems["music"] or not isinstance(motif["events"], list)
            or len(motif["events"]) != 3 or any(not _token(k) for k in motif["events"])
            or len(set(motif["events"])) != len(motif["events"])):
        fail("D11 must enroll the actual three independent motif incidences on a specific source")
    peak = enrolled["truePeak"]
    if (not isinstance(peak, dict) or set(peak) != {"phases", "ceiling"}
            or not _num(peak["ceiling"]) or not 0 < peak["ceiling"] <= 1
            or not isinstance(peak["phases"], list) or not 2 <= len(peak["phases"]) <= 64
            or any(not isinstance(phase, list) or not 2 <= len(phase) <= 256
                   or any(not _num(x) for x in phase) for phase in peak["phases"])):
        fail("D11 must supply independent calibrated finite true-peak phases and a physical ceiling")
    arrivals = enrolled["arrivals"]
    if (not isinstance(arrivals, dict) or set(arrivals) != {"referenceSha256", "response", "windows"}
            or not _pin(arrivals["referenceSha256"]) or not isinstance(arrivals["response"], dict)
            or arrivals["response"].get("sampleRate") != RATE or arrivals["response"].get("originFrame") != 0
            or type(arrivals["response"].get("frames")) is not int
            or not 0 < arrivals["response"]["frames"] <= route["maximumFrames"]
            or type(arrivals["response"].get("channels")) is not int
            or not 0 < arrivals["response"]["channels"] <= route["maximumChannels"]
            or not isinstance(arrivals["windows"], list) or len(arrivals["windows"]) != 2):
        fail("D11 requires an independently frozen direct/reflected acoustic reference and sample clock")
    frontier = 0
    for row in arrivals["windows"]:
        if (not isinstance(row, dict) or set(row) != {"startFrame", "endFrame"}
                or any(type(value) is not int for value in row.values())
                or not frontier <= row["startFrame"] < row["endFrame"] <= arrivals["response"]["frames"]
                or row["endFrame"] - row["startFrame"] < 4):
            fail("D11 calibrated direct and reflected windows must be separately frozen and disjoint")
        frontier = row["endFrame"]


def _request(route, enrolled, takes):
    if not isinstance(takes, dict) or set(takes) != set(MODES):
        fail("D11 requires a separate ordinary music composition and nonmusic operation")
    steps = []
    for mode in MODES:
        call = takes[mode]
        inputs = call.get("inputs") if isinstance(call, dict) else None
        operation = call.get("operation") if isinstance(call, dict) else None
        if (not isinstance(call, dict) or set(call) != {"method", "operation", "revision", "seed", "inputs"}
                or call["method"] != "nativeInvoke" or not isinstance(operation, str)
                or re.fullmatch(r"produce/[A-Za-z0-9_.-]{1,160}", operation) is None
                or call["revision"] != enrolled["source"]["revision"] or not isinstance(inputs, dict)
                or inputs.get("revision") != call["revision"] or inputs.get("seed") != call["seed"]
                or not isinstance(inputs.get("instruction"), str) or not inputs["instruction"].strip()
                or inputs.get("soundMode") != mode or any(inputs.get(k) is not None
                    for k in ("nativeScore", "producer", "voiceProvider", "referenceRole", "referenceWindow"))
                or any(inputs.get(k) not in (None, {}, []) for k in ("nativeInputs", "voiceLyrics"))):
            fail("D11 ordinary standalone Sound must originate the actual score and nonmusic source, not ingest a supplied solution")
        steps.append({"id": mode, "file": route["producer"], "request": deepcopy(call),
                      "artifacts": _artifact_roster(mode, route, enrolled)})
    return {REQUEST: deepcopy(route), "experiments": {"candidate": {"schema": "asterion.native-experiment/1",
            "immutableReceivers": [route["producer"]], "steps": steps}}, "outputObservations": {"candidate": _readers(route, enrolled)}}


def compile_route(*, route, enrolled, takes, tolerances, arrival_policy, export_policy, max_input_bytes):
    from .checkpoint19_worked_fixtures import compile_worked_fixture
    from .independent_metrics import compile_instrument

    _validate(route, enrolled, enrolled.get("evidence") if isinstance(enrolled, dict) else None)
    request = _request(route, enrolled, takes)
    equations = ("motif_onsets_seconds", "inverted_midi_notes")
    fields = {"maximumLag", "lagScaleFrames", "levelScaleDb", "correlationScale", "minimumMeanSquare", "missingArrivalLoss"}
    if (not isinstance(tolerances, dict) or set(tolerances) != {*equations, "arrivals"}
            or any(not _num(value) or value < 0 for value in tolerances.values())
            or not isinstance(arrival_policy, dict) or set(arrival_policy) != fields
            or not _num(arrival_policy["missingArrivalLoss"]) or arrival_policy["missingArrivalLoss"] <= tolerances["arrivals"]
            or type(arrival_policy["maximumLag"]) is not int or arrival_policy["maximumLag"] <= 0):
        fail("D11 rules require independent bounded quantitative errors, including a real missing-arrival failure")
    direct, reflected = enrolled["arrivals"]["windows"]
    lag = arrival_policy["maximumLag"]
    if (direct["startFrame"] < lag or direct["endFrame"] + lag > reflected["startFrame"] - lag
            or reflected["endFrame"] + lag > route["maximumFrames"]):
        fail("D11 calibrated arrival search has overlapping or unbounded independent windows")
    reference = compile_worked_fixture("D11", equations=equations,
        selectors={key: ROOT + "/" + key for key in equations}, tolerances={key:tolerances[key] for key in equations},
        export_policy=export_policy, max_input_bytes=max_input_bytes, maximum_elements=3, maximum_checks=3)
    descriptors = reference["independent_measurements"]
    for observable, checks in (
            ("complete_form", [{"actual": "/actualNativeScoreAndForm", "relation": "equal", "literal": True}]),
            ("stems", [{"actual": "/allActualStemsAndMastersMatch", "relation": "equal", "literal": True}]),
            ("true_peak", [{"actual": "/measuredTruePeak/" + mode, "relation": "less-or-equal", "truth": "/truePeak/ceiling"}
                           for mode in MODES])):
        name = GATES[observable]
        descriptor = {"operation": "evaluation.measure/" + name, "export_policy": deepcopy(export_policy),
            "max_input_bytes": max_input_bytes,
            "specification": {"schema": "asterion.independent-measurement/1", "metric": name,
                "measure": "assertions", "kind": "exact", "actual": ROOT, "truth": "/" + TRUTH,
                "maximumElements": 4096, "maximumChecks": len(checks), "maximumLoss": 0, "checks": checks,
                "observationScope": "Actual independently reopened D11 score, exact PCM24 and frozen true-peak evidence"}}
        compile_instrument(descriptor)
        descriptors.append(descriptor)
    name = GATES["nonmusic_impulses"]
    acoustic = {"operation": "evaluation.measure/" + name, "export_policy": deepcopy(export_policy),
        "max_input_bytes": max_input_bytes, "specification": {"schema": "asterion.independent-measurement/1",
            "metric": name, "measure": "acoustic-arrivals", "kind": "exact",
            "actual": ROOT + "/acousticArrivalInput", "truth": "/" + TRUTH + "/arrivals", "channel": 0,
            "maximumElements": route["maximumFrames"] * route["maximumChannels"], "maximumChecks": 2,
            "maximumLoss": tolerances["arrivals"], "observationScope":
                "Actual independently decoded driven nonmusic response against calibrated held-out direct and reflected PCM",
            **arrival_policy}}
    compile_instrument(acoustic)
    descriptors.append(acoustic)
    return {"request": request, "truth": {TRUTH: deepcopy(enrolled), **reference["protectedTruth"]},
            "independent_measurements": descriptors}


def seal_task(compiled, *, identity, independent_group, stratum, annex_clauses, instruments, budget):
    from .wp04_instrument_enrollment import seal_trial_request

    if not all(_token(value) for value in (identity, independent_group, stratum)):
        fail("D11 seal needs its independently allocated task, cohort and stratum")
    descriptors = compiled["independent_measurements"]
    metrics = {row["specification"]["metric"] for row in descriptors}
    equations = sorted(metrics - set(GATES.values()))
    assignments = {**GATES, **{name:name for name in equations}}
    if not isinstance(instruments, dict) or set(instruments) != metrics or set(assignments.values()) != metrics:
        fail("D11 exact signed independent evaluator allocation is incomplete")
    bindings = {key: {"identity": name, "owner": instruments[name].owner,
                      "revision": instruments[name].revision, "kind": "exact"} for key, name in assignments.items()}
    request = seal_trial_request(compiled["request"], descriptors, instruments=instruments, bindings=bindings, budget=budget)
    truth = compiled["truth"]
    evidence = truth[TRUTH]["evidence"]
    frozen = {"identity": identity, "evidence": evidence, "independent_group": independent_group,
              "stratum": stratum, "profile": "E05", "gate": "G07", "fixtures": ["D11"],
              "observables": list(GATES), "workedObservations": {"D11": dict(WORKED)}, "workedEquations": equations,
              "annexClauses": list(annex_clauses), "instruments": bindings,
              "requestDigest": observed_fingerprint(request, budget), "truthDigest": observed_fingerprint(truth, budget)}
    freeze_route(request, frozen, truth, budget)
    return frozen, {**{key: frozen[key] for key in ("identity", "evidence", "independent_group", "stratum", "profile")},
                    "request": request, "truth": truth}


def freeze_route(request, frozen, truth, budget):
    from .wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY
    route, enrolled = request.get(REQUEST), truth.get(TRUTH)
    if "D11" not in frozen.get("fixtures", ()):
        if route is not None or enrolled is not None:
            fail("An unrelated trial cannot borrow a D11 independent Sound route")
        return None
    if route is None and enrolled is None and not (
            set(frozen.get("workedObservations", {}).get("D11", ())) & set(WORKED)
            or set(frozen.get("workedEquations", ())) & {"D11/motif_onsets_seconds", "D11/inverted_midi_notes"}):
        return None
    if (frozen.get("gate") != "G07" or frozen.get("profile") != "E05"
            or not isinstance(request.get(TRIAL_ENROLLMENT_KEY), dict)):
        fail("D11 requires actual E05/G07 allocation and independently reopened signed evaluators")
    _validate(route, enrolled, frozen.get("evidence"))
    if any(row.get("owner") == enrolled["source"]["namespace"] for row in frozen["instruments"].values()):
        fail("D11 measurement cannot be owned by its Sound candidate")
    experiments = request.get("experiments", {})
    steps = experiments.get("candidate", {}).get("steps")
    if (not isinstance(steps, list) or len(steps) != len(MODES) or set(experiments) != {"candidate"}
            or any(not isinstance(step, dict) or step.get("id") != mode for step, mode in zip(steps, MODES, strict=True))
            or request.get("processTrials")):
        fail("D11 requires its exact live producer, not an alternate process or comparison")
    budget.charge(work=64 + sum(len(rows) for rows in enrolled["stems"].values()))
    arrivals = enrolled["arrivals"]
    if observed_fingerprint(arrivals["response"], budget) != arrivals["referenceSha256"]:
        fail("D11 independently retained acoustic reference no longer matches its frozen PCM identity")
    expected = _request(route, enrolled, {step["id"]: step.get("request") for step in steps})
    if any(request.get(key) != expected[key] for key in ("experiments", "outputObservations")):
        fail("D11 sealed exact production sequence or independently enrolled output readers were substituted")
    return {"route": route, "enrolled": enrolled, "steps": steps}


def validate_session(session, binding):
    role, source = binding["route"]["producer"], binding["enrolled"]["source"]
    actor = session.files.get(role)
    if (session.primary != role or actor is None
            or (actor.namespace, actor.revision, actor.profile) != (source["namespace"], source["revision"], "E05")):
        fail("D11 live native session substituted the frozen actual E05 producer")


def _logical_motif(score, motif, budget):
    budget.charge(work=len(score["events"]))
    events = {row.get("id"): row for row in score["events"]}
    clock, pitches = [], []
    for identity in motif["events"]:
        budget.charge(work=16)
        row = events.get(identity)
        if not isinstance(row, dict) or row.get("kind") != "note" or row.get("source") != motif["source"]:
            fail("Independently enrolled D11 motif does not name actual notes from the frozen stem")
        t, hz = row.get("start"), row.get("frequency_hz")
        if (not isinstance(t, dict) or type(t.get("numerator")) is not int
                or type(t.get("denominator")) is not int or t["denominator"] <= 0
                or max(t["numerator"].bit_length(), t["denominator"].bit_length()) > 127
                or not _num(hz) or not 0 < hz < RATE / 2):
            fail("D11 native notes escaped the bounded independent clock and pitch domain")
        clock.append(Fraction(t["numerator"], t["denominator"]))
        pitches.append(69 + 12 * math.log2(hz / 440))
    if any(a >= b for a,b in zip(clock, clock[1:])):
        fail("D11 motif precedence is not the actual ordered native onset path")
    return [float(t) for t in clock], pitches


def _signal_digest(signal, frames, channels, gain, budget):
    if (not isinstance(signal, dict) or signal.get("shape") != [1, channels, frames]
            or not isinstance(signal.get("values"), list) or len(signal["values"]) != frames * channels):
        fail("D11 does not retain the exact actual owned sound samples on the frozen clock")
    return pcm24_digest(frames, channels, lambda i, c: signal["values"][c * frames + i] * gain,
                        budget, native=True, domain=DOMAIN, fail=fail)


def _actual_pcm(outcome, records, native_artifact, mode, extension, index, source, route, budget, *, identity=None):
    name = identity or _label(mode, extension, index)
    artifact, row = outcome.outputs.get(name), records.get(name, {})
    decoded = row.get("decoded", {})
    if (not isinstance(native_artifact, dict) or native_artifact.get("mime") != MIME[extension]
            or artifact is None or artifact.identity != name or artifact.resource is not None
            or artifact.media_type != MIME[extension] or artifact.sha256 != native_artifact.get("sha256")
            or (artifact.namespace, artifact.revision) != (source["namespace"], source["revision"])
            or not 0 < artifact.size <= route["maximumAudioBytes"] or row.get("sha256") != artifact.sha256
            or decoded.get("decoder") != "independent-libsndfile/1" or decoded.get("originFrame") != 0
            or decoded.get("sampleRate") != RATE or type(decoded.get("frames")) is not int
            or not 0 < decoded["frames"] <= route["maximumFrames"]
            or type(decoded.get("channels")) is not int or not 0 < decoded["channels"] <= route["maximumChannels"]):
        fail("D11 conventional Sound does not belong to the exact actual producer and common origin")
    value = pcm24_digest(decoded["frames"], decoded["channels"], lambda i,c: float(decoded["audio"][i,c]),
                        budget, native=False, domain=DOMAIN, fail=fail)
    return decoded, value


def observe_trial(outcome, records, binding, budget):
    route, enrolled, state = binding["route"], binding["enrolled"], outcome.native_state
    source, role = enrolled["source"], route["producer"]
    pin = {key:source[key] for key in ("namespace", "revision")}
    before = state.get("receiversBefore")
    closure = before.get(role) if isinstance(before, dict) else None
    if (outcome.profile != "E05" or state.get("files", {}).get(role) != {**pin, "profile":"E05"}
            or not isinstance(closure, dict) or before != state.get("receiversAfter") or set(before) != {role}
            or any(closure.get(key) != value for key,value in pin.items())
            or closure.get("materialized") is not True or closure.get("authority") != "authorized-for-observation"
            or not _pin(closure.get("closureDigest")) or not _pin(closure.get("signedManifestChunk"))):
        fail("D11 actual independently reopened Sound closure was changed or substituted")
    actual, peaks, acoustic = {}, {}, None
    onsets = notes = None
    for step in binding["steps"]:
        mode, call = step["id"], step["request"]
        envelope = state.get("steps", {}).get(mode, {})
        value, proof = envelope.get("result"), envelope.get("observation", {})
        if (not isinstance(value, dict) or any(value.get(key) != factor for key,factor in source.items())
                or proof.get("actualNativeDispatch") is not True or proof.get("nativeRequestMethod") != "nativeInvoke"
                or proof.get("nativeOperation") != call["operation"] or proof.get("sourceNamespace") != pin["namespace"]
                or proof.get("sourceRevision") != pin["revision"] or proof.get("requestDigest") != digest(call)
                or proof.get("resultDigest") != observed_fingerprint(value, budget)):
            fail("D11 actual Sound result differs from the frozen ordinary native producer invocation")
        result = value.get("result")
        names = enrolled["stems"][mode]
        if (not isinstance(result, dict) or result.get("state") != "unaccepted-candidate"
                or not isinstance(result.get("artifacts"), list) or len(result["artifacts"]) != len(names) + 2
                or not isinstance(result.get("objects"), list) or len(result["objects"]) != len(names) + 2
                or not isinstance(result.get("outputs"), list) or len(result["outputs"]) != 1
                or any(not isinstance(row, dict) or not _token(row.get("id")) for row in (*result["artifacts"], *result["objects"]))
                or len({row["id"] for row in result["artifacts"]}) != len(result["artifacts"])):

            fail("D11 actual E05 result omitted or substituted the complete native production and stem set")
        by_id = {row.get("id"):row for row in result["objects"]}
        native, media = by_id.get(result.get("construction"), {}), by_id.get(result["outputs"][0], {})
        body, shown = native.get("payload"), media.get("payload")
        if (len(by_id) != len(result["objects"]) or native.get("type") != "owned:E05-construction"
                or media.get("type") != "media:audio" or not isinstance(body, dict) or not isinstance(shown, dict)
                or body.get("schema") != "asterion.retained-e05-stems/1" or body.get("soundMode") != mode
                or body.get("nativeScore") is not None or body.get("scoreTokens") is None
                or shown.get("score") != body.get("score") or shown.get("nativeScore") is not None
                or shown.get("construction") != result["construction"] or shown.get("sameTimeOrigin") is not True):
            fail("D11 must retain its originally produced score, common origin and ordinary whole output")
        score, stems, listed = body["score"], body.get("stems"), shown.get("stems")
        frames, channels = shown.get("samples"), shown.get("channels")
        if (shown.get("sampleRate") != RATE or type(frames) is not int or not 0 < frames <= route["maximumFrames"]
                or type(channels) is not int or not 0 < channels <= route["maximumChannels"]
                or not isinstance(stems, list) or not isinstance(listed, list) or len(stems) != len(names) or len(listed) != len(names)
                or any(not isinstance(row, dict) for row in (*stems, *listed))):
            fail("D11 actual master and all stems must remain in the independently admitted PCM scope")
        clock = score_clock(score, RATE, frames, mode, budget)
        if ([row.get("id") for row in score["sources"]] != names or [row.get("id") for row in stems] != names
                or [row.get("id") for row in listed] != names):
            fail("D11 no actual owned, editable or exported score stem may be omitted or exchanged")
        master = _signal_digest(body.get("audio"), frames, channels, 1, budget)
        for i, extension in enumerate(MIME):
            artifact = result["artifacts"][i]
            decoded, measured = _actual_pcm(outcome, records, artifact, mode, extension, None, source, route, budget)
            if (artifact.get("construction") != result["construction"]
                    or decoded["frames"] != frames or decoded["channels"] != channels or measured != master
                    or (decoded.get("samplePeak") or 0) <= 0):
                fail("D11 independently decoded master differs from the actual native output")
            if extension == "wav":
                peak = decoded.get("reconstructionPeak")
                if not _num(peak) or peak <= 0:
                    fail("D11 independently calibrated actual true-peak observation is missing")
                peaks[mode] = peak
        mastering = body.get("mastering")
        gain = mastering.get("masterGain") if isinstance(mastering, dict) else None
        if not _num(gain) or not 0 < gain <= 1:
            fail("D11 must retain its actual native master level policy for playable stem comparison")
        for i, name in enumerate(names):
            stem, row, artifact = stems[i], listed[i], result["artifacts"][2+i]
            owned = by_id.get(row.get("object"), {})
            payload = owned.get("payload", {})
            decoded, measured = _actual_pcm(outcome, records, artifact, mode, "wav", i, source, route, budget)
            if (owned.get("type") != "media:audio" or payload.get("sourceRole") != name
                    or payload.get("resource") != artifact.get("id") or artifact.get("construction") != result["construction"]
                    or payload.get("construction") != result["construction"] or payload.get("sampleRate") != RATE
                    or decoded["frames"] > frames
                    or _signal_digest(stem.get("signal"), decoded["frames"], decoded["channels"], gain, budget) != measured):
                fail("D11 independently reopened stem differs from the exact authored same-origin PCM and native gain")
            if mode == "acoustic" and name == enrolled["impulseStem"]:
                native_source = stem.get("nativeSource")
                if (not isinstance(native_source, dict) or not isinstance(native_source.get("physicalConstruction"), dict)
                        or not any(row["source"] == name and row["kind"] not in ("note", "rest") for row in score["events"])
                        or (decoded.get("samplePeak") or 0) <= 0):
                    fail("D11 actual reopened impulse must originate in the selected native nonmusic construction")
                acoustic = {"response": decoded}
        if mode == "music":
            onsets, notes = _logical_motif(score, enrolled["motif"], budget)
        actual[mode] = {"masterPcm24Sha256": master, "actualSameOriginStemCount": len(names), **clock}
    if acoustic is None:
        fail("D11 requires an independently reopened actual nonmusic impulse response")
    return {"schema": "asterion.d11-independent-sound/1", "actualNativeScoreAndForm": True,
            "allActualStemsAndMastersMatch": True, "actualModes": actual, "measuredTruePeak": peaks,
            "motif_onsets_seconds": onsets, "inverted_midi_notes": notes, "acousticArrivalInput": acoustic,
            "perceptualNoveltyOrQualityEstablished": False}
