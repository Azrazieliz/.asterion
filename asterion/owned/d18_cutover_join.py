"""Ordinary CompleteProduct readback of actual D18 adverse, released and restored service."""
from __future__ import annotations

from .contracts import OwnedFault, digest
from .d18_projector_trial import OPERATION, UNSAFE, _inputs, _measure, _number


OUTPUT = "d18-independent-projector-cutover"
KEY = "D18SignedCutover"
METHOD = "nativeLearningCycle"
REPLAY = "verifyWorkedD18Rollback"
FIELDS = {"role", "adverseRole", "namespace", "revision", "activeManifestChunk", "activeClosureDigest",
          "baseline", "candidate", "cycle", "stateDigest", "reviewDigest", "hostBinding",
          "adverseAllocation", "adverseRevision", "adverseManifestChunk", "adverseMechanism", "adverseReviewDigest"}
PINS = {"revision", "activeManifestChunk", "activeClosureDigest", "baseline", "candidate", "stateDigest", "reviewDigest",
        "adverseRevision", "adverseManifestChunk", "adverseReviewDigest"}


def fail(message):
    raise OwnedFault("incomplete_d18_cutover", message)


def _pin(value):
    return isinstance(value, str) and len(value) == 64 and all(char in "0123456789abcdef" for char in value)


def steps(binding):
    return [{"id": "near-unsafe", "kind": "request", "file": binding["adverseRole"], "request": {
                 "method": "nativeInvoke", "operation": OPERATION, "inputs": _inputs("near"), "seed": 0}},
            {"id": "d18-signed-rollback-replay", "kind": "request", "file": binding["role"], "request": {
                 "method": METHOD, "operation": REPLAY,
                 **{key: binding[key] for key in ("cycle", "stateDigest", "hostBinding", "adverseAllocation",
                                                  "adverseRevision", "adverseReviewDigest")}}}]


def route(experiments, frozen, truth, budget):
    binding = truth.get(KEY) if isinstance(truth, dict) else None
    if "D18" not in frozen.get("fixtures", ()):
        if binding is not None:
            fail("An unrelated trial cannot borrow the frozen D18 release and rollback")
        return None
    if (frozen["profile"] != "E09" or not isinstance(binding, dict) or set(binding) != FIELDS
            or any(not isinstance(value, str) or not value or len(value) > 256 for value in binding.values())
            or any(not _pin(binding[key]) for key in PINS)
            or len({binding[k] for k in ("revision", "baseline", "candidate", "adverseRevision")}) != 4
            or binding["role"] == binding["adverseRole"] or binding["cycle"] == binding["adverseAllocation"]
            or binding["reviewDigest"] == binding["adverseReviewDigest"]):
        fail("D18 requires exact distinct independent adverse and repaired allocations and the actual restored E09 head")
    if any(binding["namespace"] == rule["owner"]
           or rule["revision"] in {binding[key] for key in ("revision", "baseline", "candidate", "adverseRevision")}
           for rule in frozen["instruments"].values()):
        fail("The operative D18 file cannot supply its own independent CompleteProduct instrument")
    candidate = experiments["candidate"]
    roster = candidate.get("steps") if isinstance(candidate, dict) else None
    if (not isinstance(roster, list) or roster[-2:] != steps(binding)
            or not {binding["role"], binding["adverseRole"]} <= set(candidate.get("immutableReceivers", ()))
            or candidate.get("executionScope") is not None or candidate.get("recovery") is not None
            or candidate.get("publicationRecovery") is not None):
        fail("Normal D18 needs the exact ordinary unsafe reproduction and signed rollback replay under frozen read-only authority")
    for step in roster[:-2]:
        budget.charge(work=1)
        if not isinstance(step, dict) or step.get("id") in {"near-unsafe", "d18-signed-rollback-replay"}:
            fail("D18 cannot replace the exact terminal native cutover observations")
    return dict(binding)


def admit(host, binding):
    role, adverse = binding["role"], binding["adverseRole"]
    if host.primary != role or not {role, adverse} <= set(host.files):
        fail("Normal D18 must reopen its exact restored active and isolated adverse files")
    live, fork = (host.files[key] for key in (role, adverse))
    options = host.options[role]
    capability = live.operation_capabilities.get(binding["hostBinding"])
    if (any(file.profile != "E09" or file.namespace != binding["namespace"] or file.allowed_effects
            or any(cap.mutates for cap in file.operation_capabilities.values()) for file in (live, fork))
            or (live.revision, fork.revision) != (binding["revision"], binding["adverseRevision"])
            or live.path.samefile(fork.path)
            or any(host.options[key].get("compute") is not True or host.options[key].get("edit")
                   or host.options[key].get("construct") for key in (role, adverse))
            or options.get("publication") is not None or capability is None or capability.mutates
            or (capability.method, capability.operation) != (METHOD, REPLAY)
            or options.get("taskRuntime", {}).get("evolution", {}).get("workedD18RollbackReplayAuthorized") is not True):
        fail("D18 cutover observation requires a separate exact read-only rollback replay capability")


def observe(outcome, binding, budget):
    native = outcome.native_state
    role, fork = binding["role"], binding["adverseRole"]
    before = native.get("receiversBefore", {}).get(role, {})
    if (outcome.profile != "E09" or native.get("receiverUnchanged") is not True
            or before != native.get("receiversAfter", {}).get(role) or before.get("authority") != "authorized-for-observation"
            or before.get("materialized") is not True or before.get("namespace") != binding["namespace"]
            or before.get("revision") != binding["revision"] or before.get("signedManifestChunk") != binding["activeManifestChunk"]
            or before.get("closureDigest") != binding["activeClosureDigest"]):
        fail("D18 actual restored active closure did not reopen unchanged")
    adverse = _measure(native, fork, "near", {"namespace": binding["namespace"], "revision": binding["adverseRevision"],
        "mechanism": binding["adverseMechanism"], "signedManifestChunk": binding["adverseManifestChunk"]}, UNSAFE, budget)
    if adverse["withinIndependentLimit"] or adverse["originalResidual"] > 1e-8 or adverse["position"] != [0., 0.]:
        fail("D18 actual ordinary adverse projector did not reproduce its protected position failure")
    row = native.get("steps", {}).get("d18-signed-rollback-replay", {})
    result, dispatch = row.get("result", {}), row.get("observation", {})
    if (not isinstance(result, dict) or dispatch.get("actualNativeDispatch") is not True
            or dispatch.get("operation") != METHOD or dispatch.get("nativeRequestMethod") != METHOD
            or dispatch.get("nativeOperation") != REPLAY or dispatch.get("hostBinding") != binding["hostBinding"]
            or dispatch.get("sourceNamespace") != binding["namespace"] or dispatch.get("sourceRevision") != binding["revision"]
            or dispatch.get("requestDigest") != digest(steps(binding)[1]["request"])
            or dispatch.get("resultDigest") != digest(result) or dispatch.get("workAccounting") != "actual_native_budget"
            or dispatch.get("nativeBudget") != result.get("budget")
            or result.get("protocol") != "asterion.worked-d18-rollback-replay/1"
            or result.get("protectedReleaseReopened") is not True or result.get("historicalAndCurrentServiceObserved") is not True
            or result.get("sealedDetailsExposed") is not False or result.get("canonicalWrite") is not False
            or any(result.get(key) != binding[key] for key in ("namespace", "revision", "baseline", "candidate", "cycle", "stateDigest",
                "reviewDigest", "activeManifestChunk", "adverseAllocation", "adverseRevision", "adverseReviewDigest"))):
        fail("D18 native signed adverse refusal, repaired release and actual atomic restoration did not jointly reopen")
    replays = result.get("replays")
    if not isinstance(replays, dict) or set(replays) != {"near-singular", "guarded-well-conditioned"}:
        fail("D18 retained histories lack either actual guarded or actual fallback replay")
    for kind, replay in replays.items():
        budget.charge(work=1)
        if (not isinstance(replay, dict) or replay.get("case") != kind or replay.get("actualRestoredService") is not True
                or replay.get("active") != binding["revision"] or any(replay.get(k) != binding[k] for k in ("baseline", "candidate"))
                or any(not _pin(replay.get(k)) for k in ("baselineInvocation", "candidateInvocation", "activeInvocation"))):
            fail("D18 historical and active service did not come from the three exact signed operative revisions")
    near = replays["near-singular"].get("publicNearSingularSolution")
    if not isinstance(near, list) or len(near) != 2 or any(abs(_number(v) - .1) > 1e-4 for v in near):
        fail("D18 actual repaired near-singular value did not meet the independent position limit")
    return {"schema": "asterion.d18-independent-projector-cutover/1", "adverse": adverse, "replays": replays,
            "near_singular_solution_metres": list(near), "rank_drop_position_error_metres": [abs(v) for v in adverse["independentReference"]],
            "reviewDigest": result["reviewDigest"], "adverseReviewDigest": result["adverseReviewDigest"],
            "historicReplayObserved": True, "actualRestoredService": True}
