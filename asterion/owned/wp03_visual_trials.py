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
    # The tiled generator can consume a native Style drawing as conditioning,
    # but must not claim to be the separate direct vector realization route.
    for slot in ("themeSelection", "styleSelection"):
        if values.get(slot) and values[slot].get("directRealization", "conditioning") != "conditioning":
            fail("Image-native generation requires conditioning-mode Knowledge; direct drawing has its own action")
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
             "D24Selection": {"maskRuns": deepcopy(runs), "protectedRuns": [], "featherPixels": 0},
             "worked": {"D24": numerical_references("D24")}}
    request = {"experiments": {"candidate": experiment}, "visualObservations": {"candidate": {
        "ribbon": {"original": "original", "edited": "produced", "reader": reader(extent, maximum_bytes),
                   "truthKey": "D24Edit"}}}}
    return {"fixture": "D24", "request": request, "truth": truth}


def d24_edit_instruments(*, export_policy, max_input_bytes, maximum_elements, preserve_alpha=False):
    """Independent D24 still-only instruments; E04 clock/occlusion are separate."""
    actual = "/independentVisual/edits/ribbon"
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes, "maximum_elements": maximum_elements}
    if type(preserve_alpha) is not bool:
        fail("The independent alpha-preservation requirement must be Boolean")
    alpha = [eq("/alphaEqual", True)] if preserve_alpha else []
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
            eq("/editedRegions/left-eye-mark/paletteCriterionMet", True), *alpha], **args),
        exact_measure("D24/actual_masks", result_path("construction", "/records/0/payload/editSelection"), [
            {"actual": "/maskRuns", "truth": "/maskRuns", "relation": "equal"},
            {"actual": "/protectedRuns", "truth": "/protectedRuns", "relation": "equal"},
            {"actual": "/featherPixels", "truth": "/featherPixels", "relation": "equal"}],
            truth="/D24Selection", **args),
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


def d02_style_trial(*, subject, protected_features, seed, producer, extent, regions, maximum_bytes, independent_geometry=None):
    """Invoke the owned K04 rule passes, then rasterize the actual result in E01.

    The authored unfamiliar subject and separately sealed protected anchors
    are inputs to the trial. The actual rule output, not a reauthored expected
    drawing, is what enters the E01 native drawing operation.
    """
    if not isinstance(subject, dict) or not isinstance(protected_features, list) or not protected_features:
        fail("D02 requires a real unfamiliar subject and protected-feature allocation")
    if not name(producer).startswith("produce/vector-paint/"):
        fail("D02 must use E01's direct owned vector and paint compositor")
    steps = [
        invoke("style-passes", "style", "style.construct-passes",
               {"native": deepcopy(subject), "protectedFeatures": deepcopy(protected_features), "seed": seed}),
        step("drawing", "visual", "derivativeInvoke", operation=name(producer),
             inputs={"nativeIllustration": ref("style-passes", "/result/native"), "seed": seed,
                     "instruction": "Rasterize the actual unfamiliar native style result"},
             artifacts=[("produced", "/artifacts/0")]),
        query("output", "visual", ref("drawing", "/outputs/0/object")),
        query("construction", "visual", ref("drawing", "/construction"))]
    return {"fixture": "D02", "request": {"experiments": {"candidate": recipe(steps, ["visual", "style"])},
            "visualImageObservations": {"candidate": {"flat": {
                "artifact": "produced", "reader": reader(extent, maximum_bytes), "truthKey": "D02Image"}}}},
            "truth": {"D02Image": {"extent": list(extent), "regions": deepcopy(regions)},
                      "worked": {"D02": numerical_references("D02")},
                      "D02Geometry": deepcopy(independent_geometry or {})}}


def d03_theme_trial(*, version, contexts, sides, controlled_paths, changed_paths, seed, search,
                    producer, extent, regions, maximum_bytes, independent_roles=None):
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
    truth = {"worked": {"D03": numerical_references("D03")},
             "D03Roles": deepcopy(independent_roles or {}), "D03Visibility": [1, 0], "D03LightOcclusion": [1, 0], "D03Contact": [0, 0]}
    policies = {}
    for version_id, rows in regions.items():
        key = "D03-" + version_id
        truth[key] = {"extent": list(extent), "regions": deepcopy(rows)}
        policies[version_id] = {"artifact": version_id, "reader": reader(extent, maximum_bytes), "truthKey": key}
    return {"fixture": "D03", "request": {"experiments": {"candidate": recipe(steps, ["theme", "visual"])},
            "visualImageObservations": {"candidate": policies}}, "truth": truth}


def d06_artwork_trial(action_object, *, knowledge, instruction, seed, extent, regions, limits, maximum_bytes, independent_pins=None):
    """Exercise all three exact native Knowledge contracts in ordinary E01."""
    required = {"characterSources", "characterSelections", "themeSource", "themeSelection",
                "styleKnowledgeSource", "styleSelection"}
    if set(knowledge) != required or any(not knowledge[key] for key in required):
        fail("D06 must bind all three actual Knowledge producers and their selections")
    if not {"left-eye-mark", "hair-shadow"} <= set(regions):
        fail("D06 requires independent mark and material region witnesses")
    # D06 is the real analytic compositing route. Its Theme construction
    # supplies the subject and the Style operation returns native drawing.
    values = deepcopy(knowledge)
    if values["themeSelection"].get("directRealization", "conditioning") != "conditioning" or values["styleSelection"].get("directRealization") != "drawing":
        fail("D06 must construct Theme state and directly realize its actual styled native drawing")
    if values["styleSelection"].get("subject") is not None:
        fail("D06 Style must consume the actual constructed Theme subject")
    values.update(instruction=name(instruction), seed=seed, nativeInputs={},
                  nativeConstruction=None, nativeDrawing=None,
                  protectedFeatures=deepcopy(values["styleSelection"].get("protectedFeatures", [])))
    experiment = task_steps(action_object, values, limits)
    experiment["immutableReceivers"] = ["visual", "character", "theme", "style"]
    return {"fixture": "D06",
            "request": {"experiments": {"candidate": experiment},
                        "visualImageObservations": {"candidate": {"flat": {
                            "artifact": "produced", "reader": reader(extent, maximum_bytes),
                            "truthKey": "D06Image"}}}},
            "truth": {"D06Image": {"extent": list(extent), "regions": deepcopy(regions)},
                      "worked": {"D06": numerical_references("D06")},
                      "D06Pins": deepcopy(independent_pins or {}), "D06Contact": [0], "D06Occlusion": [1, 0]}}


def numerical_instruments(identity, *, selectors, tolerances, export_policy,
                          max_input_bytes, maximum_elements, maximum_checks):
    """Bind numerical worked equations to exact actual result paths.

    Temporal D24 references remain with WP04. Every other selected fixture
    must bind every numerical equation, separately from semantic observations.
    """
    return compile_worked_fixture(identity, selectors=selectors, tolerances=tolerances,
        export_policy=export_policy, max_input_bytes=max_input_bytes,
        maximum_elements=maximum_elements, maximum_checks=maximum_checks)["independent_measurements"]


def d27_theme_edits(*, namespace, initial_revision, version_a, version_b,
                    local_patch, shared_patch, failing_patch, failure_code,
                    initial_a_context, initial_b_context, local_b_context, seed, search):
    """Actual local, shared, rejected and historical Theme publication sequence.

    All patches are independently authored against the real signed file.
    Their expected revisions are replaced ONLY by previously observed
    publications in the same disposable fixture. An independently allocated
    second copy of the initial revision exercises the 3.5-to-[2,3] conflict.
    """
    for value in (namespace, initial_revision, version_a, version_b):
        name(value)
    if version_a == version_b:
        fail("D27 requires two complete distinct internal versions")
    def patch(value, revision):
        required = {"namespace", "expected_revision", "targets", "preconditions", "protected",
                    "reconciliation", "effects", "retention", "interpreted_intent"}
        if not isinstance(value, dict) or set(value) != required or value["namespace"] != namespace or not value["targets"]:
            fail("D27 needs exact independently allocated native patch records")
        return {**deepcopy(value), "expected_revision": revision}
    if not isinstance(failure_code, str) or not failure_code or failure_code in {"cancelled", "resource_exhausted", "E_CANCELLED"}:
        fail("D27 conflict must have its exact typed semantic rejection")
    def resolve(identity, role, version):
        return invoke(identity, role, "theme.resolve", {"version": version})
    def stage_patch(identity, role, value):
        return step(identity, role, "nativeStagePatch", patch=value)
    def commit(identity, role, staged):
        return step(identity, role, "nativeCommitPatch", hostBinding="publish", patchId=ref(staged, "/patchId"))
    def construct(identity, version, context):
        return theme_construct_step(identity, version, context, seed, search)
    steps = [resolve("initial-a", "theme", version_a), resolve("initial-b", "theme", version_b),
             construct("initial-scene-a", version_a, initial_a_context),
             construct("initial-scene-b", version_b, initial_b_context),
             stage_patch("stage-local", "theme", patch(local_patch, initial_revision)),
             commit("publish-local", "theme", "stage-local"),
             {"id": "reopen-local", "kind": "reopen", "file": "theme"},
             resolve("local-a", "theme", version_a), resolve("local-b", "theme", version_b),
             construct("local-scene-b", version_b, local_b_context),
             stage_patch("stage-shared", "theme", patch(shared_patch, ref("publish-local", "/revision"))),
             commit("publish-shared", "theme", "stage-shared"),
             {"id": "reopen-shared", "kind": "reopen", "file": "theme"},
             resolve("shared-a", "theme", version_a), resolve("shared-b", "theme", version_b),
             step("history", "theme", "history"),
             resolve("failure-initial-a", "theme-failure", version_a),
             resolve("failure-initial-b", "theme-failure", version_b)]
    rejected = stage_patch("reject-shared", "theme-failure", patch(failing_patch, initial_revision))
    rejected["expectedError"] = failure_code
    steps.extend([rejected, resolve("failure-final-a", "theme-failure", version_a),
                  resolve("failure-final-b", "theme-failure", version_b),
                  {"id": "reopen-old", "kind": "reopen", "file": "historical"},
                  resolve("historic-a", "historical", version_a), resolve("historic-b", "historical", version_b)])
    return {"fixture": "D27", "request": {"experiments": {"candidate": recipe(steps, ["theme-failure", "historical"])}},
            "truth": {"worked": {"D27": numerical_references("D27")}}}


def theme_publication_capability():
    """For the independently granted disposable Theme fixture only."""
    return {"publish": ExperimentCapability("nativeCommitPatch", None, {"/publicationGrant": True}, 2)}


def d24_creation(action_object, *, knowledge, instruction, seed, limits, maximum_bytes, regions):
    """Clip exact K01/K03/K04 operators, but leave new paint to the E01 model."""
    required = {"characterSources", "characterSelections", "themeSource", "themeSelection",
                "styleKnowledgeSource", "styleSelection"}
    if set(knowledge) != required or any(not knowledge[key] for key in required):
        fail("D24 creation requires actual Character, Theme and Style cooperation")
    if "left-eye-mark" not in regions:
        fail("D24 creation must retain the independently registered identity mark")
    return flat_image_trial(action_object, instruction=instruction, seed=seed, extent=[1600, 2400],
        limits=limits, maximum_bytes=maximum_bytes, regions=regions, knowledge=knowledge,
        immutable=("visual", "character", "theme", "style"), identity="D24")


def d24_worked_instruments(*, export_policy, max_input_bytes, maximum_elements, maximum_checks):
    """The still-image equations only; the E04 owner supplies temporal equations."""
    return compile_worked_fixture("D24", equations=("plate_extent_pixels", "protected_pixel_rgba"),
        selectors={"plate_extent_pixels": "/independentVisual/edits/ribbon/extent",
                   "protected_pixel_rgba": "/independentVisual/edits/ribbon/points/protected/editedRGBA8"},
        tolerances={"plate_extent_pixels": 0, "protected_pixel_rgba": 0},
        export_policy=export_policy, max_input_bytes=max_input_bytes,
        maximum_elements=maximum_elements, maximum_checks=maximum_checks)["independent_measurements"]


def component(operation, *pointers):
    return {"operation": operation, "pointers": list(pointers)}


def relative_equal(left, right):
    return {"actual": left, "otherActual": right, "relation": "equal"}


def relative_different(left, right):
    return {"actual": left, "otherActual": right, "relation": "different"}


def d27_instruments(*, ratio_path, interval_path, focal_path, stable_paths, focal_rule,
                    export_policy, max_input_bytes, maximum_elements, maximum_checks):
    """Compare actual resolved versions across guarded publications and reopen.

    Paths are relative to the signed theme.resolve result, with independently
    frozen semantic rule and stable sibling record selectors. The source pin
    is deliberately excluded from sibling content equality.
    """
    for path in (ratio_path, interval_path, focal_path, *stable_paths):
        if not isinstance(path, str) or not path.startswith(("/rules/", "/origins/", "/content/", "/objects/", "/systems/", "/relations/")):
            fail("D27 independent selectors must address actual resolved semantic content")
    if not stable_paths or ratio_path in stable_paths:
        fail("D27 needs exact independently frozen unaffected sibling selectors")
    p = lambda identity, field="": "/" + identity + "/result/result" + field
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes, "maximum_elements": maximum_elements}
    unchanged = [relative_equal(p("initial-a", path), p("local-a", path)) for path in stable_paths]
    focal = [eq(p(identity, focal_path), focal_rule) for identity in
             ("initial-a", "initial-b", "local-a", "local-b", "shared-a", "shared-b", "failure-final-a", "failure-final-b")]
    result = [
        exact_measure("D27/local_theme_rules", "/native_state/steps", [
            eq(p("initial-b", ratio_path), 3.5), eq(p("local-b", ratio_path), 3),
            eq(p("initial-a", ratio_path), 2.5), eq(p("local-a", ratio_path), 2.5), *unchanged], **args),
        exact_measure("D27/shared_theme_rules", "/native_state/steps", [
            eq(p("shared-a", interval_path), [2,3]), eq(p("shared-b", interval_path), [2,3]), *focal], **args),
        exact_measure("D27/atomic_propagation", "/native_state/steps", [
            eq("/publish-shared/result/status", "committed"), eq("/publish-shared/result/published", True),
            relative_different("/publish-local/result/revision", "/publish-shared/result/revision"),
            eq(p("shared-a", ratio_path), 2.5), eq(p("shared-b", ratio_path), 3), *focal], **args),
        exact_measure("D27/rollback", "/native_state/steps", [
            relative_equal(p("failure-initial-a"), p("failure-final-a")),
            relative_equal(p("failure-initial-b"), p("failure-final-b"))], **args),
        exact_measure("D27/historical_versions", "/native_state/steps", [
            relative_equal(p("initial-a"), p("historic-a")), relative_equal(p("initial-b"), p("historic-b"))], **args)]
    worked = compile_worked_fixture("D27",
        selectors={"initial_local_light_ratios": [component("values", result_path("initial-a", "/result"+ratio_path)),
                                                  component("values", result_path("initial-b", "/result"+ratio_path))],
                   "locally_updated_light_ratios": [component("values", result_path("local-a", "/result"+ratio_path)),
                                                    component("values", result_path("local-b", "/result"+ratio_path))],
                   "shared_ratio_interval": result_path("shared-b", "/result"+interval_path)},
        tolerances={"initial_local_light_ratios": 0, "locally_updated_light_ratios": 0, "shared_ratio_interval": 0},
        export_policy=export_policy, max_input_bytes=max_input_bytes, maximum_elements=maximum_elements,
        maximum_checks=maximum_checks)["independent_measurements"]
    return result + worked


def freeze_visual_task(trial, *, identity, profile, gate, evidence, independent_group, stratum,
                       instrument_pins, worked_observations, worked_equations, annex_clauses, budget):
    """Join the WP03 scenario to the real global CompleteProductPlan.

    No pin is minted here. Each independently owned actual evaluator must
    already be allocated by the later host. The global plan still demands
    coverage of ALL D/G/Annex obligations and all sixteen derivatives.
    """
    from .conformance import GATE_OBSERVABLES
    from .checkpoint19_worked_fixtures import REQUIRED_OBSERVATIONS
    from .native_evaluation import observed_fingerprint
    fixture = trial["fixture"]
    if gate not in GATE_OBSERVABLES or profile not in {"K03", "K04", "E01", "E02"} or fixture not in REQUIRED_OBSERVATIONS:
        fail("This allocation must belong to WP03 and the controlling trace registry")
    equations = list(worked_equations)
    allowed = {fixture + "/" + key for key in numerical_references(fixture)}
    if len(set(equations)) != len(equations) or not set(equations) <= allowed:
        fail("Worked equation selection is not part of this controlling trace")
    observables = sorted(set(instrument_pins) - set(equations))
    if (not observables or not set(observables) <= GATE_OBSERVABLES[gate] or
            not set(worked_observations) <= set(REQUIRED_OBSERVATIONS[fixture]) or
            not set(worked_observations.values()) <= set(observables)):
        fail("Independent observable pins must match the exact controlling gate and trace roles")
    for key, pin in instrument_pins.items():
        if (not isinstance(pin, dict) or set(pin) != {"identity", "owner", "revision", "kind"}
                or not isinstance(pin["revision"], str) or not re.fullmatch(r"[0-9a-f]{64}", pin["revision"])
                or pin["kind"] not in {"exact", "empirical"} or not pin["identity"] or not pin["owner"]):
            fail("Each independent instrument requires its actual immutable signed owner pin")
        if key in equations and (pin["identity"] != key or pin["kind"] != "exact"):
            fail("Each exact worked equation needs its own real named independent instrument")
    if not set(equations) <= set(instrument_pins):
        fail("Every selected worked equation needs its actual evaluator")
    if any(pin["kind"] == "empirical" for pin in instrument_pins.values()) and "baseline" not in trial["request"]["experiments"]:
        fail("Empirical gates must retain a real independently allocated paired baseline")
    task = {"identity": name(identity), "profile": profile, "gate": gate,
            "evidence": name(evidence), "independent_group": name(independent_group), "stratum": name(stratum),
            "fixtures": [fixture], "observables": observables, "workedEquations": equations,
            "workedObservations": {fixture: deepcopy(worked_observations)} if worked_observations else {},
            "annexClauses": list(annex_clauses), "instruments": deepcopy(instrument_pins),
            "requestDigest": observed_fingerprint(trial["request"], budget),
            "truthDigest": observed_fingerprint(trial["truth"], budget)}
    return {"frozenTask": task, "executionTask": {
        **{key: task[key] for key in ("identity", "profile", "evidence", "independent_group", "stratum")},
        "request": deepcopy(trial["request"]), "truth": deepcopy(trial["truth"])}}


# Independently frozen selectors address the actual file's variable semantic
# identities, not fixed illustrative schemas or generated expected records.
# The same descriptors are compiled into the independent owner's signed file.
def actual_selector(path, *, steps=None):
    if not isinstance(path, str) or not path.startswith("/native_state/steps/"):
        fail("A visual semantic witness must address an actual native execution result")
    parts = path.split("/")
    if len(parts) < 6 or parts[4] != "result" or steps is not None and parts[3] not in steps:
        fail("A visual witness cannot substitute request, expected state, or an unrelated operation")
    if any(part in {"request", "expected", "success", "accepted", "hardValid"} for part in parts[5:]):
        fail("A producer-supplied success flag cannot stand for independent visual observation")
    return path


def truth_check(actual, expected, relation="equal"):
    if not isinstance(expected, str) or not expected.startswith("/"):
        fail("Independent expected observation must be separately sealed")
    return {"actual": actual, "truth": expected, "relation": relation}


def numeric_witness(metric, *, components, truth, tolerance, export_policy,
                    max_input_bytes, maximum_elements, maximum_checks):
    descriptor = {"operation": "evaluation.measure/" + metric,
        "export_policy": deepcopy(export_policy), "max_input_bytes": positive(max_input_bytes),
        "specification": {"schema": "asterion.independent-measurement/1", "metric": metric,
            "measure": "numeric", "kind": "exact", "actual": "", "actualComponents": deepcopy(components),
            "truth": truth, "maximumLoss": tolerance, "scale": 1, "aggregation": "maximum",
            "maximumElements": positive(maximum_elements), "maximumChecks": positive(maximum_checks),
            "observationScope": "Independently recomputed actual geometry/physical operands; no unobserved claims"}}
    compile_instrument(descriptor)
    return descriptor


def d02_instruments(*, anchors, temple, curves, bands, extent, regions,
                    selectors, tolerances, export_policy, max_input_bytes, maximum_elements, maximum_checks):
    """D02 actual cage motion, preserved anchors, curve gating and material law.

    The selectors identify records of the actual owned Style operation. The
    independent truth holds fixed anchors, the permitted temple interval, the
    independently admitted curve identities and expected separate material
    bands. Its raster is measured only from E01's independently decoded PNG.
    """
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes,
            "maximum_elements": maximum_elements}
    if set(anchors) != {"chin", "left-eye", "right-eye"} or set(bands) != {"rough", "eye"}:
        fail("D02 requires each protected anchor and both material-specific responses")
    style = lambda path: actual_selector(path, steps={"style-passes"})
    checks = [truth_check(style(anchors[key]), "/D02Geometry/anchors/" + key) for key in sorted(anchors)]
    image_checks = [eq("/extent", list(extent)), eq("/extentMatches", True), eq("/mediaType", "image/png")]
    if not regions:
        fail("D02 requires independent registered raster observations")
    for region in regions:
        escaped = name(region).replace("~", "~0").replace("/", "~1")
        image_checks.append(eq("/regions/" + escaped + "/paletteCriterionMet", True))
    return [
        exact_measure("D02/cage_edit", "", [
            truth_check(style(temple), "/D02Geometry/templeInterval/0", "greater-or-equal"),
            truth_check(style(temple), "/D02Geometry/templeInterval/1", "less-or-equal")], **args),
        exact_measure("D02/protected_anchors", "", checks, **args),
        exact_measure("D02/curve_gating", "", [
            truth_check(style(curves), "/D02Geometry/curveIdentities", "exact-set")], **args),
        exact_measure("D02/material_bands", "", [
            truth_check(style(bands["rough"]), "/D02Geometry/roughBand"),
            truth_check(style(bands["eye"]), "/D02Geometry/eyeBand")], **args),
        exact_measure("D02/actual_raster", "/independentVisual/images/flat", image_checks, **args),
        exact_measure("D02/immutable_receiver", "/native_state", [eq("/receiverUnchanged", True)], **args),
        *numerical_instruments("D02", selectors=selectors, tolerances=tolerances,
            maximum_checks=maximum_checks, **args)]


def d03_instruments(*, role_paths, contact_components, visibility_components, light_components,
                    extent, regions, selectors, tolerances, export_policy, max_input_bytes,
                    maximum_elements, maximum_checks):
    """D03 independent exact branch operands and actual rendered versions."""
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes,
            "maximum_elements": maximum_elements}
    n_args = {**args, "maximum_checks": maximum_checks}
    if not role_paths or len(contact_components) != 2 or len(visibility_components) != 2 or len(light_components) != 2:
        fail("D03 needs actual role, corrected-contact, occluder and lighting operands")
    if any(c.get("operation") != "distance" for c in contact_components) or any(
            c.get("operation") != "segment-triangle" for c in visibility_components + light_components):
        fail("D03 uses independent geometric distances and ray/triangle intersections")
    for c in contact_components + visibility_components + light_components:
        for path in c["pointers"]:
            actual_selector(path, steps={"frontal", "occluded", "blocked-light", "repaired"})
    role_checks = [truth_check(actual_selector(path, steps={"frontal", "repaired"}),
                               "/D03Roles/" + key.replace("~", "~0").replace("/", "~1"))
                   for key, path in sorted(role_paths.items())]
    render_checks = []
    if set(regions) != {"version-a", "version-b"}:
        fail("D03 independently observes both complete version renders")
    for identity, keys in regions.items():
        root = "/images/" + identity
        render_checks.extend([eq(root + "/extent", list(extent)), eq(root + "/mediaType", "image/png")])
        if not keys:
            fail("Each D03 rendered version needs registered independent regions")
        render_checks.extend(eq(root + "/regions/" + name(key).replace("~", "~0").replace("/", "~1") +
                                "/paletteCriterionMet", True) for key in keys)
    return [
        exact_measure("D03/role_binding", "", role_checks, **args),
        numeric_witness("D03/contact_ik", components=contact_components, truth="/D03Contact", tolerance=.003, **n_args),
        numeric_witness("D03/visibility_ray", components=visibility_components, truth="/D03Visibility", tolerance=0, **n_args),
        numeric_witness("D03/lighting_occluder_branch", components=light_components, truth="/D03LightOcclusion", tolerance=0, **n_args),
        exact_measure("D03/complete_versions", "/native_state", [eq("/receiverUnchanged", True)], **args),
        exact_measure("D03/actual_render", "/independentVisual", render_checks, **args),
        *numerical_instruments("D03", selectors=selectors, tolerances=tolerances,
            maximum_checks=maximum_checks, **args)]


def d06_instruments(*, contact_components, occlusion_components, extent, selectors,
                    tolerances, export_policy, max_input_bytes, maximum_elements, maximum_checks):
    """D06 native cooperation identity, geometry repair and conventional mark."""
    args = {"export_policy": export_policy, "max_input_bytes": max_input_bytes,
            "maximum_elements": maximum_elements}
    n_args = {**args, "maximum_checks": maximum_checks}
    if len(contact_components) != 1 or contact_components[0].get("operation") != "distance" or len(occlusion_components) != 2 or any(
            c.get("operation") != "segment-triangle" for c in occlusion_components):
        fail("D06 requires independent contact distance and before/after occluder intersections")
    for c in contact_components + occlusion_components:
        for path in c["pointers"]:
            actual_selector(path, steps={"construction", "output"})
    root = result_path("construction", "/records/0/payload/knowledgeCooperation")
    checks = []
    for path, role, contract in (("/characters/0/invocation", "character", "asterion.character.correspondence/1"),
            ("/theme/invocation", "theme", "asterion.theme.construct/1"),
            ("/style/invocation", "style", "asterion.style.apply/1")):
        checks.extend([eq(path + "/contract", contract),
            truth_check(path + "/source/namespace", "/D06Pins/" + role + "/namespace"),
            truth_check(path + "/source/revision", "/D06Pins/" + role + "/revision")])
    checks.extend([eq("/receiverTrainingRequired", False), eq("/canonicalMutation", False)])
    return [
        exact_measure("D06/three_native_knowledge_calls", root, checks, **args),
        numeric_witness("D06/contact_repair", components=contact_components, truth="/D06Contact", tolerance=.003, **n_args),
        numeric_witness("D06/occlusion_repair", components=occlusion_components, truth="/D06Occlusion", tolerance=0, **n_args),
        exact_measure("D06/mark_raster", "/independentVisual/images/flat", [
            eq("/regions/left-eye-mark/paletteCriterionMet", True), eq("/regions/hair-shadow/paletteCriterionMet", True)], **args),
        exact_measure("D06/independent_png", "/independentVisual/images/flat", [
            eq("/extent", list(extent)), eq("/extentMatches", True), eq("/mediaType", "image/png")], **args),
        *numerical_instruments("D06", selectors=selectors, tolerances=tolerances,
            maximum_checks=maximum_checks, **args)]
