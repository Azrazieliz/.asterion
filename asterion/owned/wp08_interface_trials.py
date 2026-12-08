"""Frozen Checkpoint 19 D29/G17 native-interface trials.

This source consumes independently allocated, actual signed derivative files,
their semantic identities and conventional media observations. It never
constructs illustrative substitutes, invokes a producer on import, or accepts
a screenshot, role declaration, or self-reported success as human UX proof.
"""
from __future__ import annotations

from copy import deepcopy
from uuid import UUID
from .contracts import OwnedFault
from .checkpoint19_worked_fixtures import SPECIFICATION_SHA256
from .independent_metrics import compile_instrument

PROFILES = tuple(f"K{i:02}" for i in range(1, 8)) + tuple(f"E{i:02}" for i in range(1, 10))
SECTIONS = {
    "K01": ("atlas",),
    "K02": ("purpose", "taxonomy", "laboratory"),
    "K03": ("overview", "systems", "relations", "versions"),
    "K04": ("overview", "grammar", "studies", "variation"),
    "K05": ("overview", "grammar", "studies", "variation"),
    "K06": ("overview", "dynamics", "interactions", "variation"),
    "K07": (),
    **{f"E{i:02}": ("laboratory", "intelligence", "evolution") for i in range(1, 10)},
}

def fail(message, **details):
    raise OwnedFault("invalid_interface_trial", message, **details)

def identity(value, label):
    if not isinstance(value, str) or not value.strip() or len(value) > 4096:
        fail("Independent fixture requires an actual bounded native identity", role=label)
    return value

def pointer(value, label):
    if not isinstance(value, str) or not value.startswith("/") or len(value) > 4096:
        fail("An actual observation requires an exact pointer", role=label)
    return value

def pin(value):
    if not isinstance(value, dict) or set(value) != {"namespace", "revision"}:
        fail("The independent allocation must pin the exact actual file")
    namespace = identity(value["namespace"], "namespace")
    try:
        canonical = str(UUID(namespace))
    except (ValueError, AttributeError):
        fail("The interface trial needs an actual native owner UUID")
    if canonical != namespace:
        fail("The interface trial needs a canonical native owner UUID")
    if len(identity(value["revision"], "revision")) != 64 or any(c not in "0123456789abcdef" for c in value["revision"]):
        fail("The interface trial needs an immutable revision digest")
    return deepcopy(value)

def req(step, profile, pins, method, **fields):
    return {"id": step, "file": profile, "request": {"method": method, **pins[profile], **fields}}

def result(step, path=""):
    return "/native_state/steps/" + step + "/result" + path

def exact(actual, literal):
    return {"actual": actual, "literal": deepcopy(literal), "relation": "equal"}

def from_truth(actual, truth, relation="equal"):
    return {"actual": actual, "truth": truth, "relation": relation}

def assertion_instrument(metric, checks, *, export_policy, max_input_bytes, maximum_elements):
    if not checks:
        fail("An interface invariant needs actual observations")
    descriptor = {"operation": "evaluation.measure/" + metric, "export_policy": deepcopy(export_policy),
                  "max_input_bytes": max_input_bytes, "specification": {
                      "schema": "asterion.independent-measurement/1", "metric": metric,
                      "measure": "assertions", "kind": "exact", "actual": "", "truth": "",
                      "maximumLoss": 0, "maximumElements": maximum_elements,
                      "maximumChecks": len(checks), "checks": deepcopy(checks),
                      "observationScope": "Checkpoint19 D29/G17 actual pinned interface results; no UX or empirical acceptance from structure alone"}}
    compile_instrument(descriptor)
    return descriptor

def freeze_layout_trials(*, files, viewport, export_policy, max_input_bytes, maximum_elements):
    """Allocate every fixed derivative layout and actual native frame capture.

    The host must allocate all sixteen real source files before freezing this
    trial. Each human-facing file has its own output set for later device-
    native signed review; K07 receives no human presentation trial.
    """
    if set(files) != set(PROFILES):
        fail("D29 requires every one of the seven Knowledge and nine Executable profiles")
    pins = {profile: pin(files[profile]) for profile in PROFILES}
    if len({(p["namespace"], p["revision"]) for p in pins.values()}) != len(PROFILES):
        fail("Every derivative needs its own actual signed file")
    if (not isinstance(viewport, (list, tuple)) or len(viewport) != 2 or
            any(type(n) is not int or n <= 0 for n in viewport) or viewport[0]*viewport[1] > 16_777_216):
        fail("Use the independently allocated actual native viewport")
    trials = {}
    for profile in PROFILES:
        steps = [req("header", profile, pins, "derivativeDescribe", headerOnly=True)]
        checks = [exact(result("header", "/profile"), profile),
                  exact(result("header", "/revision"), pins[profile]["revision"]),
                  exact(result("header", "/humanFacing"), profile != "K07")]
        artifacts = []
        if profile == "K07":
            checks.append(exact(result("header", "/state"), "machine-only"))
            # A machine-only file must still expose its actual machine
            # operations. The independent host freezes the required operations.
        else:
            checks.append(exact(result("header", "/namespace"), pins[profile]["namespace"]))
            checks.append(exact(result("header", "/sections"), [
                {"id": section, "title": title, "loaded": False, "cards": []}
                for section, title in _titles(profile)]))
            for index, section in enumerate(SECTIONS[profile]):
                describe = "describe-" + section
                steps.append(req(describe, profile, pins, "derivativeDescribe", section=section))
                checks.extend([exact(result(describe, "/missing"), []),
                               exact(result(describe, f"/sections/{index}/id"), section),
                               exact(result(describe, f"/sections/{index}/loaded"), True)])
                steps.append(req("open-" + section, profile, pins, "viewSection", section=section))
                artifact = profile + "-" + section + "-frame"
                steps.append({"id": "frame-" + section, "file": profile, "kind": "captureFrame",
                              "width": viewport[0], "height": viewport[1],
                              "view": {"section": section}, "artifact": artifact})
                artifacts.append(artifact)
        metric = "D29/fixed-layout/" + profile
        trials[profile] = {
            "experiment": {"schema": "asterion.native-experiment/1", "steps": steps, "immutableReceivers": [profile]},
            "instruments": [assertion_instrument(metric, checks, export_policy=export_policy,
                max_input_bytes=max_input_bytes, maximum_elements=maximum_elements)],
            "reviewArtifactIds": artifacts,
            "protectedTruth": {"interfaceLayout": profile},
        }
    return {"schema": "asterion.wp08-layout-allocation/1", "specificationSha256": SPECIFICATION_SHA256,
            "profiles": trials, "requiresIndependentActualDeviceReview": True, "executed": False}

def _titles(profile):
    mapping = {
        "atlas": "Character", "purpose": "Purpose & rules", "taxonomy": "Taxonomy",
        "laboratory": "Laboratory", "overview": "Overview", "systems": "Systems",
        "relations": "Relations", "versions": "Versions", "grammar": "Grammar",
        "studies": "Studies", "variation": "Variation", "dynamics": "Dynamics",
        "interactions": "Interactions", "intelligence": "Intelligence", "evolution": "Evolution",
    }
    return [(section, mapping[section]) for section in SECTIONS[profile]]

def freeze_character_theme_trial(*, files, equipment, plates, voice, version_systems,
                                 export_policy, max_input_bytes, maximum_elements, maximum_checks):
    """Bind the concrete D29 equipment, plate, voice and version selections.

    IDs, palette values, audio attribution and selected systems come from an
    independent source owner, not the output being evaluated. Actual media
    handles are collected for conventional decoding by the existing runner.
    """
    if set(files) != {"K01", "K03"}:
        fail("D29 contextual fixture requires its exact Character and Theme")
    pins = {key: pin(value) for key, value in files.items()}
    if not isinstance(equipment, list) or len(equipment) != 2:
        fail("The worked trace requires two independently retained equipment assets")
    if not isinstance(plates, list) or len(plates) < 2:
        fail("Choose separate actual Character plates and their own palettes")
    if not isinstance(version_systems, list) or len(version_systems) < 2:
        fail("Choose distinct complete Theme versions and actual system identities")
    steps, checks = [], []
    selected_equipment, selected_plates, selected_versions = [], [], []
    truth = {"plates": [], "voice": deepcopy(voice), "versions": []}
    for i, row in enumerate(equipment):
        if set(row) != {"object", "illustration", "mesh"}:
            fail("Equipment must identify its actual independent 2D and 3D assets")
        objects = [identity(row[key], key) for key in ("object", "illustration", "mesh")]
        if len(set(objects)) != 3:
            fail("An independent equipment asset cannot alias its visual representations")
        selected_equipment.extend(objects)
        step = f"equipment-{i}"
        steps.append(req(step, "K01", pins, "derivativeSelect", object=row["object"]))
        checks.extend([exact(result(step, "/content/id"), row["object"]),
                       exact(result(step, "/content/medium"), "independent-asset"),
                       exact(result(step, "/content/illustration/id"), row["illustration"]),
                       exact(result(step, "/content/mesh/id"), row["mesh"])])
    if len(set(selected_equipment)) != len(selected_equipment):
        fail("The two independent equipment assets must be distinct")
    for i, row in enumerate(plates):
        if set(row) != {"object", "palette", "nativePath"} or not row["palette"]:
            fail("Each selected plate must have an independently held nonempty palette")
        object_id = identity(row["object"], "plate")
        selected_plates.append(object_id)
        step = f"plate-{i}"
        steps.append(req(step, "K01", pins, "derivativeSelect", object=object_id,
                         nativePath=pointer(row["nativePath"], "plate palette")))
        truth["plates"].append(deepcopy(row))
        checks.extend([exact(result(step, "/content/id"), object_id),
                       from_truth(result(step, "/content/palette"), f"/plates/{i}/palette")])
    if len(set(selected_plates)) != len(selected_plates):
        fail("Palette verification must address distinct actual plates")
    if not isinstance(voice, dict) or set(voice) != {"object", "attributionPath", "attribution", "resourcePointer"}:
        fail("The Character voice needs an actual independently attributed audio sample")
    voice_id = identity(voice["object"], "voice")
    voice_path = pointer(voice["attributionPath"], "voice attribution")
    voice_step = req("voice", "K01", pins, "derivativeSelect", object=voice_id)
    voice_step["artifacts"] = [{"id": "character-attributed-voice", "pointer": pointer(voice["resourcePointer"], "voice resource")}]
    steps.extend([voice_step, req("voice-media", "K01", pins, "mediaInfo", object=voice_id)])
    checks.extend([exact(result("voice", "/content/id"), voice_id),
                   from_truth(result("voice", voice_path), "/voice/attribution"),
                   exact(result("voice-media", "/playable"), True)])
    for i, row in enumerate(version_systems):
        if set(row) != {"version", "system", "nativePath", "value"}:
            fail("An independently authored version/system semantic witness is required")
        version = identity(row["version"], "version")
        system = identity(row["system"], "system")
        selected_versions.append(version)
        steps.extend([req(f"version-{i}", "K03", pins, "viewVersion", version=version),
                      req(f"system-{i}", "K03", pins, "derivativeSelect", version=version,
                          object=system, nativePath=pointer(row["nativePath"], "system field"))])
        truth["versions"].append(deepcopy(row))
        checks.extend([exact(result(f"version-{i}", "/state"), "resolved"),
                       exact(result(f"system-{i}", "/content/id"), system),
                       from_truth(result(f"system-{i}", "/content/native" + row["nativePath"]), f"/versions/{i}/value")])
    if len(set(selected_versions)) != len(selected_versions):
        fail("Theme selections must resolve distinct actual complete versions")
    # The complete D29 arithmetic is allocated separately by the host; these
    # exact contextual observations cannot satisfy the remaining device,
    # conversational edit, round-trip and independent review requirements.
    if type(maximum_checks) is not int or maximum_checks < len(checks):
        fail("The complete contextual witness exceeds its independent check budget")
    metric = "D29/contextual-identity-and-version-selection"
    return {"experiment": {"schema": "asterion.native-experiment/1", "steps": steps,
                           "immutableReceivers": ["K01", "K03"]},
            "instruments": [assertion_instrument(metric, checks, export_policy=export_policy,
                    max_input_bytes=max_input_bytes, maximum_elements=maximum_elements)],
            "protectedTruth": truth, "executed": False}

def native_device_review_instrument(*, metric, reviewer_namespace, reviewer_keys, criterion,
                                    export_policy, max_input_bytes, maximum_elements):
    """Require the independent signed actual-native-device review protocol.

    The later acceptance host supplies its frozen policy digest, actual output
    identities, captured native target and signed presentation/judgment.
    Missing protected review remains unknown, never a successful gate.
    """
    descriptor = {"operation": "evaluation.measure/" + metric, "export_policy": deepcopy(export_policy),
                  "max_input_bytes": max_input_bytes, "specification": {
        "schema": "asterion.independent-measurement/1", "metric": metric,
        "measure": "owner-review", "kind": "exact", "actual": "", "truth": "",
        "maximumElements": maximum_elements, "maximumChecks": maximum_elements, "maximumLoss": 0,
        "reviewerNamespace": reviewer_namespace, "reviewerKeys": deepcopy(reviewer_keys),
        "reviewerRole": "independent-native-interface-reviewer", "reviewCriterion": criterion,
        "requireBlinded": False, "requireNativeInspection": True,
        "observationScope": "Actual device-native presentation, corresponding artifact bytes and independent signed owner judgment"}}
    compile_instrument(descriptor)
    return descriptor
