"""Sound's independent post-render comparison against authorized samples."""
from .resolver_native import const, var, record, get, bind, call, compare, branch, map_, merge, require, function
from .identification_native import filter_, all_
from .production_native import length, native_invocation


def report_functions(namespace, comparison_operation, sample_rate):
    fingerprint = get(var("row"), "/kind")
    recognized = compare("eq", fingerprint, const("sample-fingerprint"))
    supported = filter_(var("fingerprints"), "row", recognized)
    unsupported = filter_(var("fingerprints"), "row", compare("ne", fingerprint, const("sample-fingerprint")))
    tail = get(var("component"), "/signal")
    checked = get(native_invocation(namespace, comparison_operation, record(
        signal=tail, sampleRate=const(sample_rate), references=var("supported"))), "/result/measurement")
    reviews = map_(var("components"), "component", merge(checked, record(role=get(var("component"), "/id"))))
    comparable = filter_(var("reports"), "report", compare("gt", get(var("report"), "/compared"), const(0)))
    unresolved = filter_(var("reports"), "report", {"op":"or","items":[
        compare("gt", get(var("report"), "/differentSampleClock"), const(0)),
        compare("gt", get(var("report"), "/noObservableSpan"), const(0))]})
    state = branch(compare("eq", length(var("fingerprints")), const(0)), const("no-enrolled-fingerprint-evidence"),
        branch(compare("eq", length(var("supported")), const(0)), const("only-unhandled-fingerprint-evidence"),
            branch(compare("eq", length(var("comparable")), const(0)), const("no-comparable-calibrated-original-clock-span"),
                branch({"op":"or","items":[compare("gt", length(var("unhandled")), const(0)),
                    compare("gt", length(var("unresolved")), const(0))]}, const("partial-known-sample-comparison"),
                    const("known-sample-comparisons-clear-for-observed-spans")))))
    return {"sound.sample-originality":function(["fingerprints", "components"], bind([
        ("supported", supported), ("unhandled", unsupported),
        ("reports", branch(compare("gt", length(var("supported")), const(0)), reviews, const([]))),
        ("comparable", comparable), ("unresolved", unresolved)],
        require(all_(var("reports"), "report", compare("eq", get(var("report"), "/veto"), const(False))),
            record(state=state, observations=var("reports"),
                unhandledFingerprintKinds=map_(var("unhandled"), "row", get(var("row"), "/kind")),
                perceptualOriginality=const("unverified"), tempoAndPitchInvariance=const(False)),
            "actual-Sound-component-matches-a-calibrated-source-sample")))}
