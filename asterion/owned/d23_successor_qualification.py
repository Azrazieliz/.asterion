"""D23 successor slice: author a signed review plan and consume real native receipts.

The WP04 K06 pre-Creator seed instrument remains independent. This module
does not author substitute seed files, cast votes, or synthesize expected
provider results. Exact expected outcomes come from the independent owner.
"""
from copy import deepcopy

from .contracts import OwnedFault
from .native_backend import metered_host_call


def _fail(code, message):
    raise OwnedFault(code, message)


def _mapping(value, label):
    if not isinstance(value, dict):
        _fail("incomplete_successor_scope", f"Missing actual {label}")
    return value


def freeze_d23_successor_scope(*, reviewer_plan, successor_plan, behavior_delta, host_authority):
    """Build the payload to sign in the actual separate evaluator package.

    No host grant is manufactured. The supplied host authorization and its
    approved behavior case must already equal the independently authored
    evidence. The host can obtain the real signed plan digest after opening
    the evaluator with nativeCreator/reviewPlanStatus.
    """
    base = _mapping(reviewer_plan, "independent reviewer plan")
    scope = _mapping(successor_plan, "frozen D23 successor scope")
    probe = _mapping(behavior_delta, "independent behavioral contrast")
    host = _mapping(host_authority, "opening successor host authority")
    expected = _mapping(probe.get("expected"), "expected predecessor and successor outcomes")
    operations = probe.get("operations")
    if operations is None:
        operations = {"predecessor": probe.get("operation"), "successor": probe.get("operation")}
    elif probe.get("operation") is not None:
        _fail("ambiguous_successor_scope", "Use a shared operation or the exact two operations, not both")
    if (set(_mapping(operations, "actual behavior operation names")) != {"predecessor", "successor"}
            or any(not isinstance(value, str) or not value for value in operations.values())
            or not isinstance(probe.get("pointer"), str) or not probe["pointer"].startswith("/")
            or {"namespace","owner","revision","sourceRevision","receipt","provenance","dependencies","manifestChunk"}.intersection(probe["pointer"].split("/"))
            or not isinstance(probe.get("inputs"), dict) or "revision" in probe["inputs"]
            or probe.get("seed") is None
            or set(expected) != {"predecessor", "successor"} or expected["predecessor"] == expected["successor"]):
        _fail("incomplete_successor_scope", "D23 needs an independently frozen common-input semantic change, not metadata or namespace differences")
    trials = scope.get("trials")
    if trials is None:
        trials = [{"id": "single", "request": scope.get("request"), "derivative": scope.get("derivative")}]
    if not isinstance(trials, list) or not trials:
        _fail("incomplete_successor_scope", "Actual predecessor-absent held-out production must be frozen separately")
    requests = {}
    for trial in trials:
        if not isinstance(trial, dict):
            _fail("incomplete_successor_scope", "Each successor trial needs its exact ordinary production request")
        key, request = trial.get("id"), _mapping(trial.get("request"), "held-out construction request")
        if (not isinstance(key, str) or not key or key in requests or request.get("derivative") in {None, "E09"}
                or trial.get("derivative") != request.get("derivative") or not request.get("operation")
                or not request.get("evidence") or "acquisitionJob" in request or "profile_valid" not in request.get("obligations", ())):
            _fail("incomplete_successor_scope", "D23 held-out production must be a different newly authored derivative with exact independent obligations")
        requests[key] = request
    granted_trials = host.get("trials", [{"id": "single", "request": host.get("request")}])
    if (host.get("behaviorProbeGrant") is not True or host.get("behaviorDelta") != probe
            or not isinstance(granted_trials, list) or [row["id"] for row in trials] != [row.get("id") for row in granted_trials]
            or requests != {row.get("id"): row.get("request") for row in granted_trials}):
        _fail("permission_denied", "The separately approved native behavior and held-out construction grants must match the independent frozen case")
    if base.get("verifier") not in {None, "self"} or base.get("nativeCandidateQueries") is not True or not base.get("tasks") or not base.get("inspections"):
        _fail("incomplete_successor_scope", "An actual read-only independent review law and candidate tasks must already be authored")
    if "behaviorDelta" in scope and scope["behaviorDelta"] != probe:
        _fail("conflicting_successor_scope", "Do not replace an already frozen independent behavior case")
    plan = deepcopy(base)
    plan["verifier"] = "self"
    plan["successor"] = {**deepcopy(scope), "behaviorDelta": deepcopy(probe)}
    return plan


def read_d23_successor_witness(session, job, plan, *, approval_digest, budget):
    """Observe the actual native signed work, never a caller-provided result."""
    if not isinstance(job, str) or not job:
        _fail("incomplete_successor_scope", "An actual native Creator work item is required")
    status = metered_host_call(session.request, {"method":"nativeCreator", "operation":"reviewPlanStatus"}, budget)
    if (status.get("protocol") != "asterion.native-creator-review-plan/1" or status.get("approved") is not True
            or status.get("successorBehaviorFrozen") is not True or status.get("planDigest") != approval_digest):
        _fail("stale_verifier", "The actual independently signed reviewer froze a different plan or has not been approved")
    actual = metered_host_call(session.request, {"method":"nativeCreator", "operation":"successorEvidence", "job":job}, budget)
    probe = plan["successor"]["behaviorDelta"]
    behavior = _mapping(actual.get("behavior"), "native observed changed behavior")
    expected = probe["expected"]
    operations = probe.get("operations") or {name:probe["operation"] for name in ("predecessor","successor")}
    if (actual.get("protocol") != "asterion.native-successor-evidence/1" or actual.get("planDigest") != approval_digest
            or any(actual.get(key) is not True for key in ("predecessorAbsent", "seedExecutableAbsent", "actualNewDerivativeConstruction"))
            or behavior.get("complete") is not True or behavior.get("operations") != operations or behavior.get("pointer") != probe["pointer"]
            or any(behavior.get(name,{}).get("value") != expected[name] for name in ("predecessor","successor"))
            or behavior["predecessor"].get("namespace") == behavior["successor"].get("namespace")):
        _fail("unproved_successor", "Actual successor code, behavioral contrast and clean held-out authoring do not match the independently frozen D23 scope")
    expected_trials = plan["successor"].get("trials") or [{"id":"single", "derivative":plan["successor"]["derivative"]}]
    trials = _mapping(actual.get("trials"), "actual independently reviewed held-out derivative roster")
    if len(trials) != len(expected_trials) or actual.get("actualTrialCount") != len(expected_trials):
        _fail("unproved_successor", "D23 needs the complete exact held-out suite")
    for expected_trial in expected_trials:
        trial = _mapping(trials.get(expected_trial["id"]), "actual held-out derivative")
        produced = _mapping(trial.get("produced"), "actual newly authored file")
        review = _mapping(trial.get("independentReview"), "actual independent held-out review")
        if (produced.get("profile") != expected_trial["derivative"] or review.get("independent") is not True
                or review.get("actualExecution") is not True or review.get("candidateRevision") != produced.get("revision")
                or review.get("candidateSha256") != produced.get("sha256")):
            _fail("unproved_successor", "No independent native readback of the exact newly authored file")
    return actual
