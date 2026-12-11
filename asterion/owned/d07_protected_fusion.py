"""Protected D07 measurement of real K02 intervention and realization results.

The allocation supplies record paths, not values for any native result. The
same ordinary K02 production supplies the full and ablated native states;
the independent observer recomputes the worked quantities from their operands.
"""
from copy import deepcopy
import math

from .contracts import OwnedFault
from .initial_seed import pin
from .native_evaluation import observed_fingerprint
from .native_experiments import exact_pointer
from .wp03_visual_trials import eq, exact_measure, reader, recipe, ref, step
from .wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY

KEY = "d07ExactFusion"
OUTPUT = "d07-independent-fusion"
LEAVES = ("feline", "crystalline", "mechanical")
TOPOLOGIES = ("serial-prism-flexures", "suspended-rhombic-lattice", "nested-curved-prism-tracks")
METRICS = {
    "three_carrier_topologies": "macro",
    "all_subsets_same_seed": "all_subsets_same_seed",
    "joint_constraint_response": "meso",
    "whole_population": "whole_population",
    "native_realization": "micro",
}
# The blind review deliberately goes through the general exact owner-review
# observer. That observer binds the encoded and independently decoded PNGs.
WORKED = {**METRICS, "blinded_integration": "higher_order_integration"}
MECHANICS = (
    {"hingeAngles", "force", "alignedStiffness", "offAxisStiffness", "travelLimit"},
    {"rhombusAngles", "projectionCoefficients", "couplingRatio"},
    {"radius", "trackTravel"},
)

def fail(message, **details):
    raise OwnedFault("incomplete_d07_source_trace", message, **details)


def _ptr(value, *, root=False):
    if (not isinstance(value, str) or len(value) > 512 or
            (value == "" and not root) or (value and not value.startswith("/")) or
            any(part in {"", "request", "truth", "expected", "integrationEvidence", "eligibility",
                         "receipt", "summary", "active"} for part in value.split("/")[1:])):
        fail("D07 needs a direct native record selector, not an input, expected result, or producer verdict")
    return value


def _text(value):
    return isinstance(value, str) and 0 < len(value) <= 512


def _get(value, pointer):
    return exact_pointer(value, pointer)


def _numbers(value, extent):
    if (not isinstance(value, list) or len(value) != extent
            or any(type(x) not in (int, float) or not math.isfinite(x) for x in value)):
        fail("D07 physical operands must be finite actual native numbers")
    return value


def _num(value):
    return _numbers([value], 1)[0]


def _near(actual, required, tolerance):
    return math.isclose(actual, required, rel_tol=0.0, abs_tol=tolerance)


def _digest(value, budget):
    return observed_fingerprint(value, budget)


def _mechanics(branch, native, alloc, tolerance):
    fields = {name: _get(native, path) for name, path in alloc["mechanics"].items()}
    if branch == 0:
        angles = _numbers(fields["hingeAngles"], 4)
        force, a, b, limit = map(_num, (fields["force"], fields["alignedStiffness"],
                                      fields["offAxisStiffness"], fields["travelLimit"]))
        if min(a, b, limit) <= 0:
            fail("D07 stiffness or travel limit is not physical")
        pass_travel, fail_travel = force / a, force / b
        if (not all(_near(x, y, tolerance) for x, y in zip(
                    [*angles, force, a, b, limit], [.10, .12, .15, .13, 6., 120., 65., .06]))
                or not pass_travel <= limit < fail_travel):
            fail("D07 actual anisotropic stage must admit aligned travel and reject off-axis travel")
        return sum(angles), [pass_travel, fail_travel]
    if branch == 1:
        a, b = _numbers(fields["rhombusAngles"], 2)
        c, d = _numbers(fields["projectionCoefficients"], 2)
        ratio = _num(fields["couplingRatio"])
        if not all(_near(x, y, tolerance) for x, y in zip([a, b, c, d, ratio, b], [.4, -.3, .8, -.7, -.75, ratio * a])):
            fail("D07 actual lattice must retain the paired support equation")
        return a*c+b*d, None
    radius, travel = _num(fields["radius"]), _num(fields["trackTravel"])
    if not (_near(radius, .12, tolerance) and _near(travel, .06, tolerance) and radius > 0):
        fail("D07 actual carriage must retain the solved rolling contact radius and travel")
    return travel / radius, None


def _definition(scope):
    fields = {"laboratory", "leaves", "cases", "extent", "maximumBytes", "glb",
              "tolerance", "evaluator", "review", "reviewTruth"}
    if not isinstance(scope, dict) or set(scope) != fields:
        fail("D07 requires its exact separately allocated laboratory, actual carriers, readers and review")
    lab, leaves, cases = (scope[k] for k in ("laboratory", "leaves", "cases"))
    if (not isinstance(lab, dict) or set(lab) != {"inputs", "pin"}
            or not isinstance(lab["inputs"], dict) or not isinstance(leaves, dict)
            or set(leaves) != set(LEAVES) or any(not _text(value) for value in leaves.values())
            or len(set(leaves.values())) != 3 or not isinstance(cases, list) or len(cases) != 3):
        fail("D07 must freeze the three exact concept leaves and three ordinary authored carrier allocations")
    inputs = lab["inputs"]
    if (inputs.get("count") != 3 or not pin(inputs.get("seed")) or
            not isinstance(inputs.get("selections"), list) or
            inputs["selections"] != [{"kind": "fixed", "value": leaves[key]} for key in LEAVES]):
        fail("D07 fixed ordered leaves and requested population of three are mandatory")
    def exact_pin(value):
        if (not isinstance(value, dict) or set(value) != {"namespace", "revision"}
                or not _text(value["namespace"]) or not pin(value["revision"])):
            fail("D07 source roles must have immutable pre-feedback namespace/revision pins")
        return value
    source_pins = {"laboratory": exact_pin(lab["pin"])}
    steps = [step("construct", "laboratory", "nativeInvoke", operation="methodology.produce", inputs=inputs)]
    reader_policies, png_roles = {}, []
    for i, case in enumerate(cases):
        if (not isinstance(case, dict) or set(case) != {"topology", "descriptor", "mechanics", "phases", "support", "visual", "geometry"}
                or case["topology"] != TOPOLOGIES[i] or not isinstance(case["mechanics"], dict)
                or set(case["mechanics"]) != MECHANICS[i] or not isinstance(case["descriptor"], dict)
                or set(case["descriptor"]) != {"carrier", "incidence", "loopCount", "contactClass", "coupling", "silhouette", "palette"}
                or not isinstance(case["support"], dict)
                or set(case["support"]) != {"contactOrder", "principalAxes", "loadPaths"}):
            fail("Every D07 topology needs native structural, contact, phase, material-bearing and silhouette selectors")
        path_list = [*case["descriptor"].values(), *case["mechanics"].values(), case["phases"], *case["support"].values()]
        if len(set(_ptr(path) for path in path_list)) != len(path_list):
            fail("A single native record cannot impersonate multiple D07 operands")
        for kind, profile, suffix in (("visual", "E01", "png"), ("geometry", "E03", "glb")):
            binding = case[kind]
            if (not isinstance(binding, dict)
                    or set(binding) != {"pin", "operation", "inputs", "constructionRole", "artifact", "checks"}
                    or not _text(binding["operation"]) or binding["operation"].startswith("evaluation.")
                    or not isinstance(binding["inputs"], dict) or not _text(binding["constructionRole"])
                    or binding["constructionRole"] in binding["inputs"] or "seed" in binding["inputs"]
                    or not isinstance(binding["checks"], dict)
                    or set(binding["checks"]) != {"physical", "identity", "depiction"}):
                fail("D07 ordinary realization requires independent evaluable fields and a real construction role")
            exact_pin(binding["pin"])
            if source_pins.setdefault(kind, binding["pin"]) != binding["pin"]:
                fail("One fixed ordinary specialist file must independently realize each carrier within its medium")
            check_paths = [_ptr(x) for x in binding["checks"].values()]
            if len(set(check_paths)) != 3 or any(not x.startswith(("/nativeState/", "/verification/", "/result/", "/realization/")) for x in check_paths):
                fail("Physical, identity and depiction evidence need distinct measured output paths")
            _ptr(binding["artifact"])
            if not binding["artifact"].startswith("/artifacts/"):
                fail("D07 artifacts must reopen actual specialist outputs")
            artifact = f"{kind}-{i}.{suffix}"
            steps.append(step(f"{kind}-{i}", kind, "derivativeInvoke", operation=binding["operation"],
                inputs={**binding["inputs"], binding["constructionRole"]: {
                    "native": ref("construct", f"/result/population/{i}/native"),
                    "constraints": ref("construct", f"/result/population/{i}/validation"),
                    "integration": ref("construct", f"/result/population/{i}/integrationEvidence"),
                    "retainedBindings": ref("construct", f"/result/population/{i}/bindings")},
                    "seed": ref("construct", f"/result/population/{i}/seed")},
                artifacts=[(artifact, binding["artifact"])]))
            if profile == "E01":
                png_roles.append(artifact)
                reader_policies[artifact] = reader(scope["extent"], scope["maximumBytes"])
            else:
                glb = scope["glb"]
                if not isinstance(glb, dict) or glb.get("includeGeometry") is not True:
                    fail("D07 spatial outputs require a bounded independent geometry re-import")
                reader_policies[artifact] = {**deepcopy(glb), "mediaTypes": ["model/gltf-binary"], "maximumBytes": scope["maximumBytes"]}
    if len({binding["namespace"] for binding in source_pins.values()}) != 3:
        fail("K02, E01 and E03 must be distinct exact independently reopened files")
    tol = scope["tolerance"]
    if type(tol) not in (int, float) or not math.isfinite(tol) or not 0 < tol <= .002:
        fail("D07 tolerance must remain inside the preregistered numerical precision")
    evaluator = scope["evaluator"]
    if not isinstance(evaluator, dict) or set(evaluator) != {"export_policy", "max_input_bytes", "maximum_elements"}:
        fail("D07 requires bounded independently signed instrumentation")
    instruments = {gate: exact_measure("D07/" + facet, "/conventional/" + OUTPUT, [eq("/" + facet, True)], **evaluator)
                   for facet, gate in METRICS.items()}
    review = deepcopy(scope["review"])
    if not isinstance(review, dict) or set(review) != {"namespace", "keys", "role", "criterion"} or not isinstance(scope["reviewTruth"], dict):
        fail("D07 artistic quality must go to the separately enrolled blinded reviewer")
    from .independent_metrics import compile_instrument
    metric = "D07/blinded_integration"
    review_spec = {"schema": "asterion.independent-measurement/1", "metric": metric, "measure": "owner-review",
        "kind": "exact", "actual": "", "truth": "/D07Review", "maximumElements": evaluator["maximum_elements"],
        "maximumChecks": 3, "maximumLoss": 0, "reviewerNamespace": review["namespace"], "reviewerKeys": review["keys"],
        "reviewerRole": review["role"], "reviewCriterion": review["criterion"], "requireBlinded": True,
        "requireNativeInspection": False, "d25BlindPngRoles": png_roles,
        "observationScope": "Independently retained D07 three-carrier artistic comparison"}
    descriptor = {"operation": "evaluation.measure/" + metric, "specification": review_spec,
                  "export_policy": deepcopy(evaluator["export_policy"]), "max_input_bytes": evaluator["max_input_bytes"]}
    compile_instrument(descriptor)
    instruments[WORKED["blinded_integration"]] = descriptor
    return {"fixture": "D07", "request": {KEY: deepcopy(scope),
            "experiments": {"candidate": recipe(steps, tuple(source_pins))},
            "outputObservations": {"candidate": reader_policies}},
            "truth": {"D07Review": deepcopy(scope["reviewTruth"])},
            "instruments": instruments, "workedObservations": dict(WORKED)}, source_pins


def prepare(scope):
    return _definition(scope)[0]


def seal(scope, **independent_allocation):
    from .wp09_shared_trials import freeze_shared_task
    return freeze_shared_task(prepare(scope), profile="K02", gate="G03", **independent_allocation)


def verify(request, truth, frozen, budget):
    if "D07" not in frozen.get("fixtures", ()):
        if KEY in request:
            fail("Unrelated trial cannot borrow D07's exact protected mechanism")
        return
    scope = request.get(KEY)
    expected, pins = _definition(scope)
    proof, instruments = request.get(TRIAL_ENROLLMENT_KEY), frozen.get("instruments", {})
    descriptors = expected["instruments"]
    if (frozen.get("profile") != "K02" or frozen.get("gate") != "G03"
            or frozen.get("workedObservations", {}).get("D07") != WORKED
            or truth != expected["truth"] or set(request) != set(expected["request"]) | {TRIAL_ENROLLMENT_KEY}
            or any(request[key] != value for key, value in expected["request"].items())
            or set(instruments) != set(descriptors) or not isinstance(proof, dict)
            or set(proof) != {desc["specification"]["metric"] for desc in descriptors.values()}):
        fail("D07 cannot substitute a narrower producer, measurement, artifact scope or review")
    for gate, desc in descriptors.items():
        metric = desc["specification"]["metric"]
        if (instruments[gate].get("identity") != metric or instruments[gate].get("kind") != "exact"
                or proof[metric].get("descriptorSha256") != _digest(desc, budget)):
            fail("D07 independent instrument changed after freeze")
    return {"scope": scope, "pins": pins}


def _dispatch(native, key, role, operation, pins, method="nativeInvoke"):
    row = native["steps"][key]
    observation = row.get("observation", {})
    if (observation.get("actualNativeDispatch") is not True
            or observation.get("nativeRequestMethod") != method
            or observation.get("nativeOperation") != operation
            or observation.get("sourceNamespace") != pins[role]["namespace"]
            or observation.get("sourceRevision") != pins[role]["revision"]):
        fail("D07 retained result is not the actual frozen ordinary file invocation", step=key)
    return row["result"]


def _structure(native, case, budget):
    descriptor = {k: _get(native, path) for k,path in case["descriptor"].items()}
    if (not isinstance(descriptor["incidence"], (dict,list)) or not descriptor["incidence"]
            or type(descriptor["loopCount"]) is not int or descriptor["loopCount"] < 0
            or not descriptor["coupling"] or not descriptor["silhouette"]):
        fail("D07 carrier identity alone does not describe real typed incidence, coupling and silhouette")
    return _digest({key:value for key,value in descriptor.items() if key not in {"carrier","palette"}}, budget), descriptor


def observe(outcome, records, allocation, budget):
    scope, pins = allocation["scope"], allocation["pins"]
    state = outcome.native_state
    if (outcome.profile != "K02" or set(state.get("files", ())) != set(pins)
            or any(state["files"][role].get("profile") != p for role, p in (("laboratory","K02"),("visual","E01"),("geometry","E03")))
            or state.get("receiverUnchanged") is not True):
        fail("D07 requires real K02, E01 and E03 ordinary untouched receivers")
    lab = _dispatch(state, "construct", "laboratory", "methodology.produce", pins)["result"]
    if (lab.get("state") != "constructed-native-population" or len(lab.get("population", ())) != 3
            or len(lab.get("outputs", ())) != 3 or lab.get("receiverModified") is not False):
        fail("D07 requires the whole actual successful unadapted K02 population")
    leaves = [scope["leaves"][key] for key in LEAVES]
    structural = set()
    native_models, native_pngs = set(), set()
    for i, (candidate, case) in enumerate(zip(lab["population"], scope["cases"])):
        budget.charge(work=1)
        bindings = candidate.get("bindings", ())
        if [row.get("identity") for row in bindings] != leaves:
            fail("D07 candidate did not retain the exact three actual concept selections")
        full = candidate.get("native")
        signature, descriptor = _structure(full, case, budget)
        support = {k:_get(full, path) for k,path in case["support"].items()}
        if (signature in structural or descriptor["carrier"] != case["topology"]
                or not isinstance(support["loadPaths"], list) or len(support["loadPaths"]) < 2
                or len({_digest(path,budget) for path in support["loadPaths"]}) < 2
                or not support["contactOrder"] or not support["principalAxes"]):
            fail("D07 requires three noncosmetic macro carriers with actual distinct jointly loaded support")
        structural.add(signature)
        tol = scope["tolerance"]
        flex, travels = _mechanics(i, full, case, tol)
        if not .35 <= flex <= .65 or not _near(flex, (.50, .53, .50)[i], tol):
            fail("D07 actual solved backbone violates the independently recomputed flex requirements")
        phases = _numbers(_get(full, case["phases"]), 4)
        if not all(_near(a,b,tol) for a,b in zip(phases, (0.,.5,.75,.25))):
            fail("D07 actual load events do not retain the phased paw ordering")
        integration = candidate.get("integrationEvidence", {})
        rows = integration.get("counterfactuals", ())
        seed = candidate.get("seed")
        if (seed is None or integration.get("allSubsetsResolved") is not True or
                [row.get("mask") for row in rows] != list(range(8))):
            fail("D07 requires all eight actual same-seed native constructions")
        for mask, row in enumerate(rows):
            budget.charge(work=1)
            if (row.get("seed") != seed or not row.get("receipt") or row.get("state") != "constructed"
                    or row.get("active") != [value for idx,value in enumerate(leaves) if mask & (1<<idx)]):
                fail("D07 intervention failed or changed the frozen seed, mask or leaf identities")
            if mask == 7:
                if row.get("native") != full:
                    fail("D07 complete interaction must be the original independently realized candidate")
            elif _structure(row.get("native"),case,budget)[0] == signature:
                fail("D07 a proper same-seed subset preserved the full worked formal structure", mask=mask)
        for kind, suffix, seen in (("visual","png",native_pngs),("geometry","glb",native_models)):
            binding = case[kind]
            result = _dispatch(state, f"{kind}-{i}", kind, binding["operation"], pins, "derivativeInvoke")
            if any(_get(result, p) is not True for p in binding["checks"].values()):
                fail("D07 ordinary realization lacks its three separate scoped native checks", medium=kind)
            artifact_id = f"{kind}-{i}.{suffix}"
            artifact, opened = outcome.outputs.get(artifact_id), records.get(artifact_id, {}).get("decoded", {})
            target_mime = "image/png" if kind == "visual" else "model/gltf-binary"
            if artifact is None or artifact.media_type != target_mime or artifact.sha256 in seen:
                fail("D07 retained realization was absent, the wrong format, or reused in another slot")
            if kind == "geometry" and (opened.get("decoder") != "asterion.independent-glb/1" or not opened.get("poses") or not opened.get("materials")):
                fail("D07 must independently reopen real editable geometry and material state")
            if kind == "visual" and (not opened.get("decoder") or len(opened.get("frames", ())) != 1):
                fail("D07 must independently decode each retained PNG")
            seen.add(artifact.sha256)
    return {**{key: True for key in METRICS}, "carrierCount": len(structural), "actualProperSubsets": 21}
