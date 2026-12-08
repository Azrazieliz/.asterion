"""Complete-product allocation of actual WP08 interface observations.

This module is a source-side trial compiler, not a device simulator. The
independent host must supply actual signed objects, native action sequences,
expected effects, reader policies, and enrolled evaluators. Missing coverage
remains a missing obligation; neither a layout declaration nor a screenshot
can be substituted for an actual operation or a signed device review.
"""
from __future__ import annotations

from copy import deepcopy
from .wp08_interface_trials import (PROFILES, fail, identity, pointer, pin, req,
    result, exact, from_truth, assertion_instrument, observed, _concrete)
from .native_experiments import INSPECTION, EXECUTION, OWNER_EFFECTS, HOST_FIELDS
from .experiment_authority import HOST_METHODS
from .checkpoint19_worked_fixtures import REQUIRED_OBSERVATIONS, numerical_references
from .conformance import GATE_OBSERVABLES

# Fixed content roles, with optional slots populated by the worked fixture
# wherever their content is applicable. Role witnesses inspect the actual
# semantic body and never only the role declaration.
ROLES = {
    "K01": "character.model character.identity character.canonical character.clinical character.details character.clothing character.weapons character.equipment".split(),
    "K02": "methodology.purpose methodology.rules methodology.controls methodology.taxonomy methodology.laboratory methodology.experiments".split(),
    "K03": "theme.identity theme.representations theme.systems theme.relations theme.versions theme.variation".split(),
    "K04": "style.identity style.illustrations style.grammar style.studies style.variation".split(),
    "K05": "artist.identity artist.examples artist.grammar artist.demonstrations artist.studies artist.variation".split(),
    "K06": "motion.identity motion.loops motion.dynamics motion.interactions motion.variation".split(),
    "K07": [],
    **{p: "executable.production executable.results executable.mechanisms executable.evolution".split()
       for p in PROFILES if p.startswith("E")},
}
# Each obligation needs a real request and independently held result
# assertions. A producer may admit ordinary or durable invocation; neither
# route is counted by the name of a UI widget.
INVOKE = {"nativeInvoke", "derivativeInvoke", "viewOperation", "derivativeAction", "derivativeTask"}
CONTEXT = {"conversationResolve", "contextCommand"}
MEDIA = {"mediaSelect", "mediaSeek", "mediaInfo", "audio"}
CORRECTION = INVOKE | {"nativeRetainedAnimationCorrection", "nativeRetainedSpatialAnimationCorrection",
    "nativeRetainedSurfaceCorrection", "nativeRecognitionCorrection"}
COMMON = {"selection": {"viewSelect", "derivativeSelect"}, "context": CONTEXT,
          "retained-change": CORRECTION | {"conversationCommit"}, "comparison": {"viewStudy", "mediaCompare", "compare"} | INVOKE}
ACTIONS = {
    "K01": {"orbit": {"viewOrbit"}, "isolate": {"viewIsolate"}, "voice": MEDIA, "edit": {"conversationCommit"}},
    "K02": {"taxonomy-navigation": {"viewSelect", "nativeQuery", "viewGraph"}, "construct": INVOKE, "evaluate": INVOKE},
    "K03": {"version": {"viewVersion"}, "system": {"viewSelect", "derivativeSelect"}},
    "K04": {"visual-study": INVOKE | {"viewStudy", "viewImage"}, "variation": INVOKE | {"viewStudy"}},
    "K05": {"play": MEDIA, "score": {"viewScore", "viewSelect"}, "stem": {"mediaStem", "viewStudy"}},
    "K06": {"play": MEDIA | {"toggle", "tick"}, "motion-phase": {"viewSelect", "viewStudy", "mediaSeek", "tick"}},
    "K07": {"lookup": {"nativeQuery", "query", "nativeInvoke"}, "authoritative-update": {"nativeInvoke", "conversationCommit"}},
    "E01": {"produce": INVOKE, "visual-correction": CORRECTION},
    "E02": {"produce": INVOKE, "optical-correction": CORRECTION},
    "E03": {"produce": INVOKE, "orbit": {"viewOrbit"}, "isolate": {"viewIsolate"}, "native-surface-edit": CORRECTION},
    "E04": {"produce": INVOKE, "timeline": MEDIA | {"tick"}, "temporal-correction": CORRECTION},
    "E05": {"produce": INVOKE, "sound-playback": MEDIA, "score": {"viewScore"}, "stem": {"mediaStem"}},
    "E06": {"produce": INVOKE, "voice-playback": MEDIA, "voice-correction": CORRECTION},
    "E07": {"produce": INVOKE, "editorial": {"viewEditorial", "nativeText"}, "text-revision": CORRECTION},
    "E08": {"identify": INVOKE, "evidence": {"viewRecognitionEvidence"}, "protected-correction": CORRECTION},
    "E09": {"construct": {"nativeCreator", "nativeOriginalCharacter", "nativeCollection"} | INVOKE,
            "research": {"nativeResearch"}, "verify-candidate": {"nativeCreator", "nativeConstructedView", "nativeVerify"}},
}
EFFECTS = {"retained-change", "edit", "authoritative-update", "construct", "produce", "visual-correction",
           "optical-correction", "native-surface-edit", "temporal-correction", "voice-correction",
           "text-revision", "protected-correction", "identify"}

def _step_id(value):
    value = identity(value, "interface step")
    if "/" in value or "~" in value:
        fail("An interface step identity must be an unescaped pointer token")
    return value

def _semantic(path):
    path = pointer(path, "actual semantic result")
    # Require body/selection/receipt-bearing data. Do not accept booleans
    # declaring success, generic status, or a request echoed by the producer.
    if path.split("/")[1] in {"status", "available", "ok", "success", "method",
                              "operation", "request", "profile", "revision", "namespace"}:
        fail("An interface action needs substantive actual effect evidence", path=path)
    return path

def freeze_annex_profile(*, profile, file, roles, actions, export_policy, max_input_bytes,
                         maximum_elements, immutable_receivers=True):
    """Freeze actual role selections and action/effect trials for one derivative.

    Actions contain an ordered native request sequence, semantic assertions,
    and, for state-changing obligations, a distinct before/after assertion
    against independently allocated values. Real host grants still apply.
    """
    if profile not in PROFILES or set(roles) != set(ROLES[profile]):
        fail("Missing actual fixed content-role witness", profile=profile)
    pins = {profile: pin(file)}
    required = ACTIONS[profile] | (COMMON if profile != "K07" else {})
    if not isinstance(actions, dict) or set(actions) != set(required):
        fail("Incomplete native interface action allocation", profile=profile)
    steps = [req("header", profile, pins, "derivativeDescribe", headerOnly=True)]
    names = {"header"}
    requests = {}
    action_checks, role_checks, effect_checks = [], [], []
    truth = {"actions": {}, "roles": {}}
    allowed = INSPECTION | EXECUTION | OWNER_EFFECTS | HOST_METHODS.keys() | {
        "nativeConstructedView", "nativeCreator", "nativeOriginalCharacter", "nativeCollection", "nativeResearch"}
    for index, (action, methods) in enumerate(required.items()):
        row = actions[action]
        if not isinstance(row, dict) or set(row) != {"steps", "observations", "changes"}:
            fail("Each action needs actual requests, observations and explicit effects", action=action)
        scope = {}
        for step in row["steps"]:
            if not isinstance(step, dict) or set(step) != {"id", "request"}:
                fail("Action sequence needs a frozen native request")
            name = _step_id(step["id"])
            call = step["request"]
            if (name in names or not isinstance(call, dict) or call.get("method") not in allowed
                    or set(call) & (HOST_FIELDS | {"namespace", "revision"})):
                fail("Invalid or unpinned native interface action", action=action)
            if call["method"] in HOST_METHODS:
                if not isinstance(call.get("hostBinding"), str) or not call["hostBinding"]:
                    fail("Native host action requires an independently allocated exact capability", action=action)
            names.add(name)
            scope[name] = call["method"]
            requests[name] = deepcopy(call)
            steps.append({"id": name, "file": profile, "request": {**pins[profile], **deepcopy(call)}})
        if not set(scope.values()) & methods:
            fail("Actual action mechanism is missing", action=action)
        key = str(index)
        truth["actions"][key] = {"observations": [], "changes": []}
        if not isinstance(row["observations"], list) or not row["observations"]:
            fail("Every interface action must observe actual native result content", action=action)
        verified = set()
        for pos, observation in enumerate(row["observations"]):
            if (not isinstance(observation, dict) or set(observation) != {"step", "path", "value"}
                    or observation["step"] not in scope):
                fail("Action evidence must reference this actual native sequence")
            path = _semantic(observation["path"])
            value = _concrete(observation["value"], "independent action truth")
            truth["actions"][key]["observations"].append(value)
            action_checks.append(from_truth(result(observation["step"], path), f"/actions/{key}/observations/{pos}"))
            verified.add(scope[observation["step"]])
        if not verified & methods:
            fail("Evidence does not observe the actual required action", action=action)
        changes = row["changes"]
        if not isinstance(changes, list) or action in EFFECTS and not changes:
            fail("Actual effect requires separately observed before and after values", action=action)
        positions = {name: i for i, name in enumerate(scope)}
        for pos, change in enumerate(changes):
            if (not isinstance(change, dict) or set(change) != {"before", "after", "path", "beforeValue", "afterValue"}
                    or change["before"] not in positions or change["after"] not in positions
                    or positions[change["before"]] >= positions[change["after"]]
                    or change["beforeValue"] == change["afterValue"]):
                fail("Actual effect cannot be an unchanged or out-of-order observation")
            path = _semantic(change["path"])
            truth["actions"][key]["changes"].append({"before": deepcopy(change["beforeValue"]), "after": deepcopy(change["afterValue"])})
            for side in ("before", "after"):
                effect_checks.append(from_truth(result(change[side], path), f"/actions/{key}/changes/{pos}/{side}"))
    for index, (role, row) in enumerate(roles.items()):
        if not isinstance(row, dict) or not {"object", "path", "value"} <= set(row) <= {"object", "path", "value", "version"}:
            fail("Role witness needs an actual object and independent semantic value", role=role)
        obj = row["object"]
        if isinstance(obj, dict):
            if set(obj) != {"observedStep", "pointer"} or obj["observedStep"] not in requests:
                fail("Generated role must select an actual preceding result")
            pointer(obj["pointer"], "actual returned identity")
        else:
            identity(obj, role)
        path = _semantic(row["path"])
        if not path.startswith(("/content/native/", "/content/palette", "/content/relations", "/content/voiceSamples",
                               "/content/illustration", "/content/mesh", "/context/", "/featureRecord/", "/correspondence/")):
            fail("Role assertion must inspect actual selected content", role=role)
        step = "annex-role-" + str(index)
        if step in names:
            fail("Repeated interface step")
        steps.append(req(step, profile, pins, "derivativeSelect", object=deepcopy(obj),
                         **({"version": identity(row["version"], "actual Theme version")} if "version" in row else {})))
        truth["roles"][role] = _concrete(row["value"], "actual role semantics")
        role_checks.extend([exact(result(step, "/content/role"), role),
                            from_truth(result(step, path), "/roles/" + role)])
        if isinstance(obj, str):
            role_checks.append(exact(result(step, "/content/id"), obj))
    if profile == "K07":
        role_checks = [exact(result("header", "/humanFacing"), False), exact(result("header", "/state"), "machine-only")]
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes, "maximum_elements": maximum_elements}
    metrics = {"all_annex_roles": role_checks, "all_annex_actions": action_checks, "actual_effects": effect_checks}
    instruments = [assertion_instrument("G17/" + profile + "/" + name, checks, **args)
                   for name, checks in metrics.items()]
    return {"experiment": {"schema": "asterion.native-experiment/1", "steps": steps,
            "immutableReceivers": [profile] if immutable_receivers else []},
            "protectedTruth": truth, "instruments": instruments, "executed": False}

def bind_g17_trial(*, trial, profile, task_identity, evidence, independent_group, stratum,
                   observables, worked_observations, annex_clauses, instruments, budget):
    """Create the actual CompleteProductPlan task and sealed task-reader row.

    Each supplied instrument pin is independently enrolled later. The metric
    must select a descriptor produced by this trial, not an arbitrary label.
    No grant or acceptance is created by binding this allocation.
    """
    from .native_evaluation import observed_fingerprint
    if profile not in PROFILES:
        fail("Unknown G17 derivative")
    if not isinstance(observables, dict) or not observables or not set(observables) <= GATE_OBSERVABLES["G17"]:
        fail("Invalid G17 observable allocation")
    descriptors = {d["specification"]["metric"]: d["specification"] for d in trial["instruments"]}
    equations = {"D29/" + name for name in numerical_references("D29")}
    selected_equations = equations & descriptors.keys()
    if set(instruments) != set(observables.values()) | selected_equations:
        fail("Every exact instrument must be independently pinned")
    bindings = {}
    for key, metric in {**observables, **{equation: equation for equation in selected_equations}}.items():
        if metric not in descriptors:
            fail("Observable lacks its actual independent descriptor", observable=key)
        binding = instruments[metric]
        if not isinstance(binding, dict) or set(binding) != {"identity", "owner", "revision", "kind"} or binding["identity"] != metric:
            fail("Missing exact named instrument enrollment", observable=key)
        owner = pin({"namespace": binding["owner"], "revision": binding["revision"]})
        if binding["kind"] != descriptors[metric]["kind"]:
            fail("Instrument kind differs from frozen measurement")
        if key in {"target_devices", "owner_ux_review"}:
            if descriptors[metric].get("measure") != "owner-review" or descriptors[metric].get("requireNativeInspection") is not True:
                fail("Device/UX acceptance requires independent native signed review")
        if key in {"conventional_exports", "independent_edit_playback"} and not trial.get("outputObservations"):
            fail("Conventional evidence requires actual independent decoded artifacts")
        bindings[key] = {"identity": metric, "owner": owner["namespace"], "revision": owner["revision"], "kind": binding["kind"]}
    if not isinstance(worked_observations, dict) or not set(worked_observations) <= set(REQUIRED_OBSERVATIONS["D29"]) or not set(worked_observations.values()) <= set(observables):
        fail("D29 worked behavior is missing its measured gate observable")
    if not isinstance(annex_clauses, list) or not annex_clauses or len(set(annex_clauses)) != len(annex_clauses):
        fail("Provide exact controlling Annex clause allocation")
    for clause in annex_clauses:
        identity(clause, "normative Annex clause")
    request = {"experiments": {"candidate": deepcopy(trial["experiment"])},
               "outputObservations": {"candidate": deepcopy(trial.get("outputObservations", {}))}}
    truth = deepcopy(trial["protectedTruth"])
    row = {"identity": identity(task_identity, "task"), "profile": profile, "evidence": identity(evidence, "independent evidence"),
           "independent_group": identity(independent_group, "independent group"), "stratum": identity(stratum, "stratum")}
    task = {**row, "gate": "G17", "observables": sorted(observables), "instruments": bindings, "fixtures": ["D29"],
            "workedEquations": sorted(selected_equations), "workedObservations": {"D29": deepcopy(worked_observations)} if worked_observations else {},
            "annexClauses": deepcopy(annex_clauses), "requestDigest": observed_fingerprint(request, budget),
            "truthDigest": observed_fingerprint(truth, budget)}
    return {"planTask": task, "taskReaderRow": {**row, "request": request, "truth": truth}, "executed": False}

def require_g17_coverage(allocations, *, annex_clauses):
    """Reject incomplete G17 allocation before the full release plan is frozen."""
    tasks = [a["planTask"] for a in allocations]
    if set(t["profile"] for t in tasks) != set(PROFILES) or len({t["identity"] for t in tasks}) != len(tasks):
        fail("G17 must allocate all sixteen actual derivatives without repeated tasks")
    actual_annex = {clause for t in tasks for clause in t["annexClauses"]}
    if actual_annex != set(annex_clauses):
        fail("G17 omits exact controlling Annex clauses")
    required = {"fixed_layouts", "all_annex_roles", "all_annex_actions", "actual_effects"}
    for profile in PROFILES:
        covered = {o for t in tasks if t["profile"] == profile for o in t["observables"]}
        needed = required | ({"machine_only_k07"} if profile == "K07" else {"target_devices", "owner_ux_review", "contextual_changes"})
        if profile in {"K01", "K03", "K04", "K05", "K06"} or profile.startswith("E"):
            needed |= {"conventional_exports", "independent_edit_playback"}
        if not needed <= covered:
            fail("G17 derivative lacks required actual observation dimensions", profile=profile, missing=sorted(needed-covered))
    if {o for t in tasks for o in t["observables"]} != GATE_OBSERVABLES["G17"]:
        fail("G17 gate coverage is incomplete")
    if {k for t in tasks for k in t.get("workedObservations", {}).get("D29", {})} != set(REQUIRED_OBSERVATIONS["D29"]):
        fail("D29 behavioral trace allocation is incomplete")
    if {k for t in tasks for k in t["workedEquations"]} != {"D29/" + n for n in numerical_references("D29")}:
        fail("D29 actual arithmetic allocation is incomplete")
    return {"tasks": tasks, "taskReaderRows": [a["taskReaderRow"] for a in allocations], "executed": False}
