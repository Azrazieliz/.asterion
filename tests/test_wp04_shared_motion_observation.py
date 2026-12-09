"""Future D05 independent request and observed source regressions."""
from copy import deepcopy

import pytest

from asterion.owned.checkpoint19_wp04_scenarios import compile_worked_scenario
from asterion.owned.contracts import OwnedFault
from asterion.owned.wp04_shared_motion_observation import _driver


def test_worked_d05_keeps_render_source_clock_and_real_third_motion_dependency():
    ref=lambda name:{"observedStep":name,"pointer":"/result"}
    query=[{"request":{"method":"nativeQuery"}}]
    stage={key:query for key in ("character","breathing","wind","conflicting")}
    stage["solve"]=[{"request":{"method":"nativeInvoke","inputs":{"character":ref("character"),
        "motionSources":[ref("breathing"),ref("wind")]}}}]
    for part,t,clock in (("opening",0,[0,1]),("closing",6,[6,1]),("inside",1.5,[3,2])):
        stage[part]=[{"request":{"method":"nativeInvoke","inputs":{"scene":ref("solve"),
                     "view":{"time":t,"loopAnimation":False,"cameraSourceTime":clock}}}}]
    stage["adverse"]=[{"request":{"method":"nativeInvoke","inputs":{"motionSources":[ref("breathing"),ref("wind"),ref("conflicting")]}},
                       "expectedError":"E_CONFLICT"}]
    fixture=compile_worked_scenario("D05",stages=stage,exports={},readers={})
    assert fixture["experiment"]["steps"][-1]["expectedError"]=="E_CONFLICT"
    for reject in ("aliased-final","missing-conflicting-source"):
        altered=deepcopy(stage)
        if reject=="aliased-final":
            altered["closing"][0]["request"]["inputs"]["view"]["cameraSourceTime"]=[0,1]
        else:
            altered["adverse"][0]["request"]["inputs"]["motionSources"].pop()
        with pytest.raises(OwnedFault):
            compile_worked_scenario("D05",stages=altered,exports={},readers={})


def test_original_d05_driver_cannot_be_substituted_by_same_duration_without_calibrated_axis():
    source={"basis":"harmonic","units":"m","period":[2,1],"offset":[0.],
            "harmonics":[{"order":1,"cos":[0.],"sin":[.008]}]}
    _driver(source,2,.008,"m")
    source["harmonics"][0]["sin"]=[0.]
    with pytest.raises(OwnedFault):
        _driver(source,2,.008,"m")
