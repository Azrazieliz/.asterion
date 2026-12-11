"""Authored authority regressions. None of these fixtures is release evidence."""
from copy import deepcopy
from types import SimpleNamespace

import pytest

from asterion.owned.conformance import NativeIndependentInstrument
from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.native_evaluation import observed_fingerprint
from asterion.owned.wp04_instrument_enrollment import (
    TRIAL_ENROLLMENT_KEY, VerifiedDefinition, add_trial_evaluators, seal_trial_request,
    verify_trial_request_enrollment, verify_trial_runtime_independence,
)


METRIC = "D21/three_readers"


def descriptor():
    return {"operation": "evaluation.measure/" + METRIC, "export_policy": {}, "max_input_bytes": 1 << 20,
            "specification": {"schema": "asterion.independent-measurement/1", "metric": METRIC,
                              "measure": "assertions", "kind": "exact",
                              "actual": "/native_state/steps/readers/result/comparison", "truth": "",
                              "maximumElements": 32, "maximumChecks": 1, "maximumLoss": 0,
                              "checks": [{"actual": "/verdict", "literal": "true", "relation": "equal"}],
                              "observationScope": "unit shape of a D21 actual byte-reader agreement instrument"}}


def allocation(budget):
    # This unit exercises the proof/router boundary only. It never signs or
    # claims to reopen a file; actual byte admission remains the real binder.
    live = object.__new__(NativeIndependentInstrument)
    live.metric = METRIC
    live.owner, live.revision = "independent-observer", "a" * 64
    live.offer = SimpleNamespace(mechanism="bound-program")
    proof = VerifiedDefinition(METRIC, observed_fingerprint(descriptor(), budget),
        live.owner, live.revision, "b" * 64, live.offer.mechanism, "c" * 64, "d" * 64, "e" * 64)
    live.verified_trial_definition = proof
    binding = {"identity": METRIC, "owner": live.owner, "revision": live.revision, "kind": "exact"}
    return {METRIC: live}, {"three_independent_readers": binding}


def test_shared_experiment_binds_compiled_definition_before_invocation():
    budget = Budget(1 << 24, 1 << 24, 1 << 24)
    instruments, bindings = allocation(budget)
    request = {"experiments": {"candidate": {"schema": "asterion.native-experiment/1"}}}
    sealed = seal_trial_request(request, [descriptor()], instruments=instruments, bindings=bindings, budget=budget)
    assert TRIAL_ENROLLMENT_KEY not in request
    verify_trial_request_enrollment(sealed, {"instruments": bindings}, instruments)

    # A same-name, same-owner observer testing the opposite condition cannot
    # be selected or replace the enrolled proof, even if its own body signed.
    decoy = deepcopy(descriptor())
    decoy["specification"]["checks"][0]["literal"] = "false"
    with pytest.raises(OwnedFault, match="exact authored predicate"):
        seal_trial_request(request, [decoy], instruments=instruments, bindings=bindings, budget=budget)
    forged = deepcopy(sealed)
    forged[TRIAL_ENROLLMENT_KEY][METRIC]["bodySha256"] = "f" * 64
    with pytest.raises(OwnedFault, match="live instrument differs"):
        verify_trial_request_enrollment(forged, {"instruments": bindings}, instruments)
    with pytest.raises(OwnedFault, match="cannot supply or override"):
        seal_trial_request(sealed, [descriptor()], instruments=instruments, bindings=bindings, budget=budget)


def test_shared_experiment_uses_same_actual_authority_check_for_live_and_process_pins():
    budget = Budget(1 << 24, 1 << 24, 1 << 24)
    _, bindings = allocation(budget)
    verify_trial_runtime_independence(bindings, {"candidate": {"namespace": "maker", "revision": "b" * 64}})
    for file in ({"namespace": "independent-observer", "revision": "b" * 64},
                 SimpleNamespace(namespace="maker", revision="a" * 64)):
        with pytest.raises(OwnedFault, match="overlaps the independently signed evaluator"):
            verify_trial_runtime_independence(bindings, {"candidate": file})


def test_d28_instrument_distinguishes_decoded_pixels_and_replays_same_raster():
    from asterion.owned.wp09_shared_trials import d28_creative_trial

    declared = d28_creative_trial(
        character={"namespace": "4c4c4c4c-4c4c-4c4c-8c4c-4c4c4c4c4c4c", "revision": "a" * 64},
        equipment="shared-equipment", authorizations=[{"task_id": "first", "seed": [1] * 32},
                                                       {"task_id": "second", "seed": [2] * 32}],
        locale="en", units={"length": "m"}, limits={"maximumStages": 4, "runBudget": {"work": 1}, "resultBudget": {"work": 1}},
        extent=(18, 30), maximum_bytes=8192, artifact_pointer="/outputs/0", export_policy={},
        max_input_bytes=1 << 20, maximum_elements=1024)
    check = declared["instruments"]["creative_replay"]["specification"]["checks"]
    path = lambda name: "/conventional/" + name + "/decoded/frames/0/rgbaSha256"
    assert {"actual": path("study-0-0"), "otherActual": path("study-0-1"), "relation": "different"} in check
    assert {"actual": path("study-0-0"), "otherActual": path("study-0-0-replay"), "relation": "equal"} in check
    assert {"actual": "/conventional/study-1-3/decoded/frames/0/width", "literal": 18, "relation": "equal"} in check


def test_shared_evaluator_authoring_does_not_copy_protected_truth_into_the_file():
    native = {"content": {}, "data": {}, "operations": {}, "records": {}, "namespace": "observer"}
    metric = descriptor()
    result = add_trial_evaluators(native, [metric], Budget(1 << 24, 1 << 24, 1 << 24))
    assert result["independent_measurements"] == [metric]
    assert result["independent_measurements"][0] is not metric
    assert native.get("independent_measurements") is None
