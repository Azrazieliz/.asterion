"""Future source fixtures for native K06 period candidates on a common support."""
from fractions import Fraction

from asterion.knowledge_motion_acquisition import _compare_native_period_candidates
from asterion.owned.contracts import Budget


def test_motion_period_ranking_uses_the_same_independent_observations_not_raw_fit_totals():
    budget = Budget(1 << 24, 1 << 24, 1 << 24)
    measured = [{"time": Fraction(i, 4), "value": [value], "sigma": [1.0], "visible": [True]}
                for i, value in enumerate([0.0, 1.0, 0.0, -1.0])]
    selection = [{"id": "independent-study", "sourceWork": "selection-original", "dimensions": 1, "rows": measured,
                  "phaseAnchor": {"time": 0, "phase": 0, "evidence": ["actual-observed-phase-origin"]}}]
    native = {"offset": [0.0], "harmonics": [{"order": 1, "sin": [1.0], "cos": [0.0]}]}
    actual = {"id": "correct-period", "native": native, "nativePeriod": {"numerator": 1, "denominator": 1},
              "fit": {"weightedResidual": 100.0}}
    rival = {"id": "poorer-period", "native": native, "nativePeriod": {"numerator": 1, "denominator": 2},
             "fit": {"weightedResidual": 0.0}}
    basis = {"kind": "harmonic", "order": 1}
    policy = {"minimumIndependentWinnerMargin": 0.01, "minimumTrackSamples": 3}
    result = _compare_native_period_candidates([rival, actual], selection, basis, policy, budget)
    assert result["selectedCandidate"] == "correct-period"
    assert all(row["observedScalars"] == 4 for row in result["scores"])
    tie = _compare_native_period_candidates([actual, {**actual, "id": "equal-fit"}], selection, basis, policy, budget)
    assert tie["selectedCandidate"] is None
    selection[0]["phaseAnchor"] = None
    assert _compare_native_period_candidates([actual, rival], selection, basis, policy, budget)["state"] ==         "unresolved-independent-period-comparison"
