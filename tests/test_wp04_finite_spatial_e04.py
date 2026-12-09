"""Future independent native/standard playback qualification of finite K06 → E04."""
from fractions import Fraction
import json
import os
from pathlib import Path
import shutil
import tempfile

from asterion.native_host import NativeLibrary
from asterion.owned.conformance import rational
from asterion.owned.contracts import Budget,OwnedFault
from asterion.owned.conventional_observation import observe_outputs
from asterion.owned.native_experiments import ExperimentFile,ExperimentGrant,NativeExperimentSession
from asterion.owned.spatial_finite_motion_native import defaults


def test_signed_finite_ordinary_e04_renders_one_shot_apng_and_refuses_gaps_and_loops():
    path=os.environ.get("ASTERION_WP04_FINITE_E04_CASE")
    if not path:
        raise OwnedFault("unacquired_acceptance_case","Enroll independently the owned nonperiodic K06 and ordinary E04 playback files.")
    case=json.loads(Path(path).read_text(encoding="utf-8"))
    if case["schema"]!="asterion.wp04.finite-k06-e04-playback/1":
        raise OwnedFault("incomplete_worked_fixture","Expected the exact independently measured finite replay cohort.")
    grants=frozenset(case["phaseGrants"])
    receiver,motion=(case[role] for role in ("animation","motion"))
    attach=case["attachment"]
    assert attach["method"]=="clipAttach" and (attach["namespace"],attach["revision"])==(motion["namespace"],motion["revision"])
    assert receiver["namespace"]!=motion["namespace"] and receiver["opening"].get("edit") is True
    assert not (receiver["opening"].get("dependencies") or motion["opening"].get("dependencies"))
    assert not any(motion["opening"].get(key) for key in ("signingKeyFile","edit","construct","publication"))
    library=NativeLibrary(case["nativeLibrary"])
    budget=Budget(**case["observationBudget"])
    ref=lambda step,pointer:{"observedStep":step,"pointer":pointer}
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="wp04-finite-spatial-") as directory:
        scratch=Path(directory)
        animation=scratch/"animation.asterion"
        shutil.copyfile(receiver["path"],animation)
        receiver_options={**receiver["opening"],"dependencies":[{"path":motion["path"],"revision":motion["revision"]}]}
        files={"animation":ExperimentFile(animation,receiver["namespace"],receiver["revision"],"E04",receiver_options,
                    writable_root=scratch,allowed_effects=frozenset({"clipAttach"})),
               "motion":ExperimentFile(Path(motion["path"]),motion["namespace"],motion["revision"],"K06",motion["opening"])}
        handle={key:ref("attach","/"+key) for key in ("namespace","revision","lease","lease_epoch","generation")}
        inputs={**defaults(),**case["ordinaryInputs"],"finiteMotionSource":handle,"playback":"once","outputFormat":"apng",
                "revision":receiver["revision"]}
        invocation={"method":"nativeInvoke","namespace":receiver["namespace"],"revision":receiver["revision"],
            "operation":case["operation"],"inputs":inputs}
        trial={"schema":"asterion.native-experiment/1","immutableReceivers":["animation","motion"],"steps":[
            {"id":"attach","file":"animation","request":attach},
            {"id":"play-once","request":invocation},
            {"id":"retained","request":{"method":"nativeQuery","operation":"get","kind":"objects",
                "id":ref("play-once","/result/construction")}},
            {"id":"conventional","request":{"method":"nativeExport","object":ref("play-once","/result/outputs/0"),"format":"apng"},
                "artifacts":[{"id":"actual-once","pointer":""}]},
            {"id":"wrong-loop","request":{**invocation,"inputs":{**inputs,"playback":"repeat"}},"expectedError":"E_ASSERT"},
            {"id":"missing-original-interval","request":{**invocation,"inputs":{**inputs,**case["gapControls"]}},"expectedError":"E_ASSERT"},
        ]}
        with NativeExperimentSession(library,files,primary="animation",grant=ExperimentGrant(**case["experimentGrant"]),
                budget=budget,phase_grants=grants,capture_root=scratch) as runner,runner.run(trial) as observed,observe_outputs(observed,
                {"actual-once":{**case["reader"],"mediaTypes":["image/apng"]}},budget,scratch_root=scratch) as conventional:
            rows=observed.native_state["steps"]
            retained,=rows["retained"]["result"]["records"]
            authored=retained["payload"]
            timeline=authored["scene"]["timeline"]
            assert authored["collisionClaimed"] is False and authored["playback"]["repeat"] is False
            assert timeline["periodic"] is False
            assert (timeline["sourcePins"][0]["namespace"],timeline["sourcePins"][0]["revision"])==(motion["namespace"],motion["revision"])
            lane,=timeline["channels"]
            assert lane["target"]=={"kind":"component","id":case["component"]} and lane["path"]=="translation"
            assert [rational(key) for key in timeline["times"]]==[rational(key) for key in case["measuredKnots"]]
            tracks=case["measuredTranslationsMetres"]
            assert len(tracks)==len(lane["samples"])
            assert all(abs(a-b)<=case["maximumErrorMetres"] for observed,expected in zip(lane["samples"],tracks,strict=True)
                        for a,b in zip(observed,expected,strict=True))
            reopened=conventional.records["actual-once"]["decoded"]
            assert reopened["envelope"]["plays"]==1
            assert len(reopened["frames"])==len(authored["samples"])
            assert sum((rational(frame["duration"]) for frame in reopened["frames"]),Fraction(0))==rational(timeline["duration"])
            assert all(rows[key]["observation"]["actualNativeDispatch"] for key in ("wrong-loop","missing-original-interval"))
