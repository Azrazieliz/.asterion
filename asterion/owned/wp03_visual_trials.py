"""Checkpoint 19 WP03 independently allocated visual acceptance recipes.

These constructors freeze actual native calls and evaluator policies. They do
not construct evidence, run a candidate, install authority or accept a result.
The independently authored plates, semantic roles, version contexts, source
pins, acquired models and evaluator files must be supplied by the later host.
"""
from __future__ import annotations

from copy import deepcopy
import re

from .contracts import OwnedFault
from .experiment_authority import ExperimentCapability
from .native_experiments import recovery_submission
from .visual_observation import selection_rows
from .checkpoint19_worked_fixtures import compile_worked_fixture, numerical_references
from .independent_metrics import compile_instrument


def fail(message, **details):
    raise OwnedFault("incomplete_visual_trial", message, **details)


def name(value):
    if not isinstance(value, str) or not value:
        fail("An actual independently allocated native identity is required")
    return value


def positive(value):
    if type(value) is not int or value <= 0:
        fail("An explicit positive frozen resource ceiling is required")
    return value


def ref(step, pointer=""):
    return {"observedStep": step, "pointer": pointer}


def step(identity, role, method, *, artifacts=(), **request):
    return {"id": identity, "file": role, "request": {"method": method, **deepcopy(request)},
            "artifacts": [{"id": a, "pointer": p} for a, p in artifacts]}


def recipe(steps, immutable):
    return {"schema": "asterion.native-experiment/1", "steps": steps,
            "immutableReceivers": list(immutable)}


def invoke(identity, role, operation, inputs):
    return step(identity, role, "nativeInvoke", operation=operation, inputs=inputs)


def query(identity, role, object_id):
    return step(identity, role, "nativeQuery", operation="get", kind="objects", id=object_id)


def reader(extent, maximum_bytes):
    w, h = extent
    return {"mediaTypes": ["image/png"], "maximumBytes": positive(maximum_bytes),
            "maximumPixels": positive(w) * positive(h), "maximumFrames": 1,
            "sampleFormat": "rgba16-expanded"}


def task_steps(action_object, inputs, limits, *, prefix=(), role="visual"):
    """Run the actual signed producer, then inspect its retained native result."""
    if not isinstance(inputs, dict) or inputs.get("seed") is None:
        fail("Recoverable visual production requires an independently frozen seed")
    stages = positive(limits["maximumStages"])
    attempts = positive(limits["maximumAttempts"])
    if attempts < stages:
        fail("The frozen attempt allocation cannot be smaller than its stage allocation")
    for field in ("runBudget", "resultBudget", "recoveryBudget"):
        if not isinstance(limits[field], dict) or not limits[field]:
            fail("Every native operation needs its own resource ceiling", field=field)
        for value in limits[field].values():
            positive(value)
    steps = [*deepcopy(list(prefix)),
        step("start", role, "derivativeTask", operation="start", hostBinding="start",
             object=name(action_object), action="produce", inputs=inputs),
        {"id": "complete", "kind": "completeDerivativeTask", "file": role,
         "task": ref("start", "/task/id"), "maximumStages": stages,
         "runBinding": "run", "resultBinding": "result",
         "runBudget": deepcopy(limits["runBudget"]), "resultBudget": deepcopy(limits["resultBudget"]),
         "artifacts": [{"id": "produced", "pointer": "/artifacts/0"}]},
        query("output", role, ref("complete", "/outputs/0/object")),
        query("construction", role, ref("complete", "/construction"))]
    result = recipe(steps, [role])
    result["recovery"] = {"schema": "asterion.visual-task-recovery/1", "startStep": "start",
        "completeStep": "complete", "lookupBinding": "lookup", "recoverBinding": "recover",
        "resumeBinding": "resume", "eventsBinding": "events",
        "maximumEventPages": positive(limits["maximumEventPages"]),
        "eventPageSize": positive(limits["eventPageSize"]),
        "maximumAttempts": attempts, "recoveryBudget": deepcopy(limits["recoveryBudget"])}
    return result


def task_capabilities(experiment, plan, task, side, *, original_path=None):
    """Later independent host binds the exact recipe, never a candidate path."""
    policy = experiment["recovery"]
    submission = recovery_submission(experiment, plan, task, side)
    caps = {"start": ExperimentCapability("derivativeTask", "start", {"/submission": submission}, 1),
            "lookup": ExperimentCapability("derivativeTask", "lookupSubmission", {"/submission": submission}, 1),
            "run": ExperimentCapability("derivativeTask", "run", {}, policy["maximumAttempts"]),
            "result": ExperimentCapability("derivativeTask", "result", {}, 1),
            "recover": ExperimentCapability("derivativeTask", "recover", {}, 1),
            "resume": ExperimentCapability("derivativeTask", "resume", {}, 1),
            "events": ExperimentCapability("derivativeTask", "events", {}, policy["maximumEventPages"] * 2)}
    imports = [s for s in experiment["steps"] if s.get("request", {}).get("method") == "nativeImport"]
    if imports:
        if len(imports) != 1 or original_path is None:
            fail("The exact independently allocated original path is required")
        caps["original"] = ExperimentCapability("nativeImport", None, {"/path": str(original_path)}, 1)
    elif original_path is not None:
        fail("An unclipped creative trial cannot receive an unallocated original")
    return caps


def exact_measure(metric, actual, checks, *, export_policy, max_input_bytes, maximum_elements, truth=""):
    """Compile the real independent native assertion algorithm, not a pass flag."""
    descriptor = {"operation": "evaluation.measure/" + metric, "export_policy": deepcopy(export_policy),
                  "max_input_bytes": positive(max_input_bytes),
                  "specification": {"schema": "asterion.independent-measurement/1", "metric": metric,
                      "measure": "assertions", "kind": "exact", "actual": actual, "truth": truth,
                      "maximumElements": positive(maximum_elements), "maximumChecks": len(checks),
                      "maximumLoss": 0, "checks": deepcopy(checks),
                      "observationScope": "Checkpoint 19 " + metric + ": independently measured actual native or conventional evidence"}}
    compile_instrument(descriptor)
    return descriptor


def eq(path, expected):
    return {"actual": path, "literal": expected, "relation": "equal"}


def nonzero(path):
    return {"actual": path, "literal": 1, "relation": "greater-or-equal"}


def result_path(identity, pointer=""):
    return "/native_state/steps/" + identity + "/result" + pointer


def flat_image_trial(action_object, *, instruction, seed, extent, limits, maximum_bytes,
                     regions, knowledge=None, immutable=("visual",), identity="D24"):
    """Actual image-native generation, with no supplied plate or spatial route.

    Knowledge clips, when required, are exact host-admitted native bindings.
    No prompt expansion, example raster or placeholder Knowledge is inserted.
    """
    w, h = extent
    values = deepcopy(knowledge or {})
    allowed = {"characterSources", "characterSelections", "themeSource", "themeSelection",
               "styleKnowledgeSource", "styleSelection"}
    if set(values) - allowed:
        fail("Flat creation may receive only selected Character, Theme and Style roles")
    values.update(instruction=name(instruction), seed=seed, width=w, height=h,
                  nativeInputs={}, nativeConstruction=None, nativeEdit=None,
                  nativeReferenceMode="creative-reference")
    experiment = task_steps(action_object, values, limits)
    if "visual" not in immutable:
        fail("The executable receiver must be independently checked for immutability")
    experiment["immutableReceivers"] = list(immutable)
    truth = {"flatImage": {"extent": list(extent), "regions": deepcopy(regions)}}
    request = {"experiments": {"candidate": experiment},
               "visualImageObservations": {"candidate": {"flat": {
                   "artifact": "produced", "reader": reader(extent, maximum_bytes), "truthKey": "flatImage"}}}}
    return {"fixture": identity, "request": request, "truth": truth}


def d24_ribbon_edit(action_object, *, instruction, seed, original, editable_runs, mark_region,
                    limits, maximum_bytes, edit_runs=None, immutable=("visual",)):
    """D24: genuine exact-original PNG edit, with independently sealed mask.

    The mask contains both the requested ribbon core and the independently
    declared transition band. No mesh, camera, or unrelated input is admitted.
    The original is independently authored outside this code-only phase.
    """
    extent = [1600, 2400]
    if set(original) != {"filename", "size", "sha256"} or not isinstance(original["sha256"], str) or not re.fullmatch(r"[0-9a-f]{64}", original["sha256"]):
        fail("D24 needs the independent original's exact bytes, identity and extent")
    if positive(original["size"]) > positive(maximum_bytes):
        fail("Original exceeds the frozen reader bound")
    independent = deepcopy(editable_runs)
    selection_rows(*extent, independent)
    if any(y == 600 and x <= 400 < x + n for y, x, n in independent):
        fail("D24's protected reference sample may not be inside the declared editable band")
    runs = deepcopy(independent if edit_runs is None else edit_runs)
    # Compare the exact union, not the candidate's eventual output or mask.
    if not isinstance(runs, list) or not runs or any(not isinstance(run, list) or len(run) not in (3, 4)
            or len(run) == 4 and (type(run[3]) is not int or not 1 <= run[3] <= 65535) for run in runs):
        fail("The actual correction must select a valid independent row-run band")
    if [r[:3] for r in runs] != independent:
        fail("D24 actual edit runs differ from the independently declared union")
    if not isinstance(mark_region, dict) or not isinstance(mark_region.get("runs"), list):
        fail("The independently registered left-eye mark is required")
    selection_rows(*extent, mark_region["runs"])
    # The entire mark is protected. Disallow intersection with the edit band.
    i = j = 0
    mark = mark_region["runs"]
    while i < len(independent) and j < len(mark):
        y, x, n = independent[i]
        my, mx, mn = mark[j]
        if y == my and max(x, mx) < min(x + n, mx + mn):
            fail("The independently registered mark intersects the editable ribbon band")
        if (y, x + n) <= (my, mx + mn):
            i += 1
        else:
            j += 1
    original_step = step("original", "visual", "nativeImport", hostBinding="original",
        mime="image/png", filename=name(original["filename"]), expectedBytes=original["size"],
        maximumBytes=maximum_bytes, expectedSha256=original["sha256"], artifacts=[("original", "")])
    values = {"instruction": name(instruction), "seed": seed, "width": 1600, "height": 2400,
              "nativeInputs": {"source": [ref("original")]}, "nativeConstruction": None,
              "nativeReferenceMode": "reconstruction", "nativeEdit": {
                  "schema": "asterion.image-region-correction/1", "regions": [], "maskRuns": runs,
                  "protected": [], "protectedRuns": [], "featherPixels": 0,
                  "localization": "explicit", "feature": None}}
    experiment = task_steps(action_object, values, limits, prefix=[original_step])
    if "visual" not in immutable:
        fail("The executable receiver must be immutable during correction")
    experiment["immutableReceivers"] = list(immutable)
    truth = {"D24Edit": {"extent": extent, "editableRuns": independent,
                         "protectedPoints": {"protected": [400, 600]},
                         "regions": {"left-eye-mark": deepcopy(mark_region)}},
             "worked": {"D24": numerical_references("D24")}}
    request = {"experiments": {"candidate": experiment}, "visualObservations": {"candidate": {
        "ribbon": {"original": "original", "edited": "produced", "reader": reader(extent, maximum_bytes),
                   "truthKey": "D24Edit"}}}}
    return {"fixture": "D24", "request": request, "truth": truth}


def d24_edit_instruments(*, export_policy, max_input_bytes, maximum_elements):
    """Independent D24 still-only instruments; E04 clock/occlusion are separate."""
    actual = "/independentVisual/edits/ribbon"
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes, "maximum_elements": maximum_elements}
    return [
        exact_measure("D24/exact_protected_pixels", actual, [
            eq("/verdict", "true"), eq("/changedProtectedPixels", 0), nonzero("/protectedPixels"),
            eq("/points/protected/coordinate", [400, 600]),
            eq("/points/protected/originalRGBA8", [28, 44, 72, 255]),
            eq("/points/protected/editedRGBA8", [28, 44, 72, 255])], **args),
        exact_measure("D24/local_edit", actual, [
            eq("/extent", [1600, 2400]), eq("/originalExtent", [1600, 2400]),
            eq("/editedMediaType", "image/png"), nonzero("/editablePixels"), nonzero("/changedEditablePixels"),
            eq("/changedProtectedPixels", 0),
            eq("/originalRegions/left-eye-mark/paletteCriterionMet", True),
            eq("/editedRegions/left-eye-mark/paletteCriterionMet", True)], **args),
        exact_measure("D24/native_flat_edit", result_path("output", "/records/0/payload"),
                      [eq("/native2D", True), eq("/width", 1600), eq("/height", 2400)], **args),
        exact_measure("D24/immutable_receiver", "/native_state", [eq("/receiverUnchanged", True)], **args),
    ]


def flat_image_instruments(identity, *, extent, mark_regions, export_policy, max_input_bytes, maximum_elements):
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes, "maximum_elements": maximum_elements}
    checks = [eq("/extent", list(extent)), eq("/extentMatches", True), eq("/mediaType", "image/png")]
    for region in mark_regions:
        region = name(region).replace("~", "~0").replace("/", "~1")
        checks.append(eq("/regions/" + region + "/paletteCriterionMet", True))
    return [
        exact_measure(identity + "/independent_png", "/independentVisual/images/flat", checks, **args),
        exact_measure(identity + "/native_flat_creation", result_path("output", "/records/0/payload"),
                      [eq("/native2D", True), eq("/width", extent[0]), eq("/height", extent[1])], **args),
        exact_measure(identity + "/immutable_receiver", "/native_state", [eq("/receiverUnchanged", True)], **args)]


def theme_construct_step(identity, version, context, seed, search):
    return invoke(identity, "theme", "theme.construct", {
        "version": name(version), "context": deepcopy(context), "seed": seed,
        "maximumBranches": positive(search["maximumBranches"]),
        "maximumSolutions": positive(search["maximumSolutions"]),
        "maximumFrontierStates": positive(search["maximumFrontierStates"])})


def d02_style_trial(*, subject, protected_features, seed, producer, extent, regions, maximum_bytes):
    """Invoke the owned K04 rule passes, then rasterize the actual result in E01.

    The authored unfamiliar subject and separately sealed protected anchors
    are inputs to the trial. The actual rule output, not a reauthored expected
    drawing, is what enters the E01 native drawing operation.
    """
    if not isinstance(subject, dict) or not isinstance(protected_features, list) or not protected_features:
        fail("D02 requires a real unfamiliar subject and protected-feature allocation")
    steps = [
        invoke("style-passes", "style", "style.construct-passes",
               {"native": deepcopy(subject), "protectedFeatures": deepcopy(protected_features), "seed": seed}),
        step("drawing", "visual", "derivativeInvoke", operation=name(producer),
             inputs={"nativeDrawing": ref("style-passes", "/result/native"), "seed": seed,
                     "instruction": "Rasterize the actual unfamiliar native style result",
                     "nativeInputs": {}}, artifacts=[("produced", "/artifacts/0")])]
    return {"fixture": "D02", "request": {"experiments": {"candidate": recipe(steps, ["visual", "style"])},
            "visualImageObservations": {"candidate": {"flat": {
                "artifact": "produced", "reader": reader(extent, maximum_bytes), "truthKey": "D02Image"}}}},
            "truth": {"D02Image": {"extent": list(extent), "regions": deepcopy(regions)},
                      "worked": {"D02": numerical_references("D02")}}}


def d03_theme_trial(*, version, contexts, sides, controlled_paths, changed_paths, seed, search,
                    producer, extent, regions, maximum_bytes):
    """Bind the concrete frontal/occluded/blocked/repair branches and study."""
    required = ("frontal", "occluded", "blocked-light", "repaired")
    if set(contexts) != set(required) or len(sides) != 2 or not controlled_paths or not changed_paths:
        fail("D03 requires actual independent branch contexts and two controlled scene versions")
    steps = [theme_construct_step(branch, version, contexts[branch], seed, search) for branch in required]
    steps.append(step("study", "theme", "derivativeInvoke", operation="theme.study",
        inputs={"title": "D03 controlled scene versions", "sides": deepcopy(sides),
                "controlledPaths": deepcopy(controlled_paths), "changedPaths": deepcopy(changed_paths),
                "seed": seed, "maximumBranches": positive(search["maximumBranches"]),
                "maximumSolutions": positive(search["maximumSolutions"]),
                "maximumFrontierStates": positive(search["maximumFrontierStates"]),
                "instruction": "Render the actual resolved Theme scene constructions", "producer": deepcopy(producer)},
        artifacts=[("version-a", "/artifacts/0"), ("version-b", "/artifacts/1")]))
    if set(regions) != {"version-a", "version-b"}:
        fail("D03 needs separately registered evidence for both actual renders")
    truth = {"worked": {"D03": numerical_references("D03")}}
    policies = {}
    for version_id, rows in regions.items():
        key = "D03-" + version_id
        truth[key] = {"extent": list(extent), "regions": deepcopy(rows)}
        policies[version_id] = {"artifact": version_id, "reader": reader(extent, maximum_bytes), "truthKey": key}
    return {"fixture": "D03", "request": {"experiments": {"candidate": recipe(steps, ["theme", "visual"])},
            "visualImageObservations": {"candidate": policies}}, "truth": truth}


def d06_artwork_trial(action_object, *, knowledge, instruction, seed, extent, regions, limits, maximum_bytes):
    """Exercise all three exact native Knowledge contracts in ordinary E01."""
    required = {"characterSources", "characterSelections", "themeSource", "themeSelection",
                "styleKnowledgeSource", "styleSelection"}
    if set(knowledge) != required or any(not knowledge[key] for key in required):
        fail("D06 must bind all three actual Knowledge producers and their selections")
    if not {"left-eye-mark", "hair-shadow"} <= set(regions):
        fail("D06 requires independent mark and material region witnesses")
    result = flat_image_trial(action_object, instruction=instruction, seed=seed, extent=extent,
                              limits=limits, maximum_bytes=maximum_bytes, regions=regions,
                              knowledge=knowledge, immutable=("visual", "character", "theme", "style"), identity="D06")
    result["truth"]["worked"] = {"D06": numerical_references("D06")}
    return result


def numerical_instruments(identity, *, selectors, tolerances, export_policy,
                          max_input_bytes, maximum_elements, maximum_checks):
    """Bind numerical worked equations to exact actual result paths.

    Temporal D24 references remain with WP04. Every other selected fixture
    must bind every numerical equation, separately from semantic observations.
    """
    return compile_worked_fixture(identity, selectors=selectors, tolerances=tolerances,
        export_policy=export_policy, max_input_bytes=max_input_bytes,
        maximum_elements=maximum_elements, maximum_checks=maximum_checks)["independent_measurements"]
