"""D12/D13 technical traces: exact allocation, signed selectors and completed evidence.

Additional delivery, listening and owner-review tasks are not technical cases.
In particular, no acoustic gate here awards identity or naturalness.
"""
from .checkpoint19_worked_fixtures import numerical_references
from .contracts import OwnedFault
from .native_evaluation import observed_fingerprint


def _fail(message):
    raise OwnedFault("incomplete_worked_fixture", message)


def _scope(fixture):
    if fixture == "D12":
        from .d12_voice_trials import GATES, WORKED
        return "E06", "G08", GATES, WORKED
    if fixture == "D13":
        from .d13_writing_trials import GATES, WORKED
        return "E07", "G09", GATES, WORKED
    _fail("No technical trace for this fixture")


def _equations(fixture):
    return {fixture + "/" + name for name in numerical_references(fixture)}


def validate_allocation(task):
    """One actual coherent branch per technical trace, never a mosaic of generic rows."""
    for fixture in {"D12", "D13"}.intersection(task.get("fixtures", ())):
        profile, gate, gates, worked = _scope(fixture)
        mapping = task.get("workedObservations", {}).get(fixture, {})
        equations = set(task.get("workedEquations", ()))
        if "independent_identity" in mapping and (fixture != "D12" or mapping["independent_identity"] != "speaker_similarity"
                or task["profile"] != profile or task["gate"] != gate):
            _fail("D12 independent vocal identity needs a separate actual speaker similarity allocation")
        if not (set(mapping) & set(worked) or equations & _equations(fixture)):
            continue
        expected = {**gates, **{name: name for name in _equations(fixture)}}
        bindings = task.get("instruments", {})
        if (task["profile"] != profile or task["gate"] != gate or mapping != worked
                or equations != _equations(fixture) or set(task.get("observables", ())) != set(gates)
                or set(bindings) != set(expected) or any(bindings[key].get("kind") != "exact"
                or bindings[key].get("identity") != metric for key, metric in expected.items())):
            _fail(fixture + " must retain its exact gate, equations and actual technical behavior together")


def require_enrollment(fixture, compiled, frozen, request, truth, budget):
    """Re-derive each selector, algorithm, expected truth and bound, not just metric names."""
    from .wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY
    validate_allocation(frozen)
    proofs = request.get(TRIAL_ENROLLMENT_KEY)
    expected = compiled["independent_measurements"]
    if (not isinstance(proofs, dict) or set(proofs) != {d["specification"]["metric"] for d in expected}
            or observed_fingerprint(truth, budget) != observed_fingerprint(compiled["truth"], budget)
            or any(request.get(key) != value for key, value in compiled["request"].items())
            or request.get("processTrials") or request.get("wp04Qualification")):
        _fail(fixture + " signed technical request, protected truth or native route changed")
    for descriptor in expected:
        metric = descriptor["specification"]["metric"]
        proof = proofs[metric]
        if not isinstance(proof, dict) or proof.get("descriptorSha256") != observed_fingerprint(descriptor, budget):
            _fail(fixture + " instrument does not implement its actual technical measurement")


def completed(fixture, frozen, row):
    from .conformance import validate_observation_binding
    observations = row.get("observations", {})
    evidence = row.get("executionEvidence", {}).get("candidate", {})
    if (row.get("complete") is not True or row.get("finalFailure") is not False or row.get("failure") is not None
            or not row.get("actualOutputs", {}).get("candidate") or not isinstance(evidence, dict)
            or evidence.get("schema") != "asterion.retained-native-trial/1"
            or evidence.get("phase", "complete") != "complete" or not evidence.get("retainedDigest")
            or set(observations) != set(frozen["instruments"])):
        return False
    for key, binding in frozen["instruments"].items():
        actual = observations[key]
        if (validate_observation_binding(actual, frozen, binding) is not None
                or actual.get("kind") != "exact" or actual.get("verdict") != "true"):
            return False
        if key in {"notes", "D12/speech_frequency_endpoints_hz", "D12/singing_frequency_hz", "D12/singing_period_samples"}:
            measure = "voice-periodicity"
        elif key in _equations(fixture):
            measure = "numeric"
        elif key == "disclosure":
            measure = "writing-commitments"
        else:
            measure = "assertions"
        if actual.get("measurement") != measure:
            return False
    return True


def reconcile(technical, expected, rows, protected, missing, unverified):
    for fixture, eligible in technical.items():
        relevant = {key for key, spec in expected.items() if fixture in spec.get("fixtures", ())}
        if not relevant:
            continue
        eligible = sorted(name for name in eligible if completed(fixture, expected[name], rows.get(name, {})))
        obligations = set(_scope(fixture)[3]) | _equations(fixture)
        protected[fixture] = {name: eligible for name in sorted(obligations)}
        if not eligible:
            missing[fixture] = sorted(obligations)
            unverified.update(relevant)
