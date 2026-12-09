"""Future independent D19 compatibility source regressions."""
from copy import deepcopy
import math

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_replacement_observation import observe_motion_replacement


def case():
    angle=math.sqrt(.005)
    omega=.1*math.pi/math.sqrt(2)
    point=[.4*math.cos(angle),.4*math.sin(angle),0.]
    derivative=[-.4*math.sin(angle)*omega,.4*math.cos(angle)*omega,0.]
    original={"source":{"namespace":"hinge","revision":"exact-motion-pin","object":"source","lease":"retained-lease"},
              "position":point,"velocity":derivative,"phase":[1,8],"role":"hinge"}
    unfamiliar={"source":{"namespace":"unseen","revision":"exact-second-pin","object":"alternate","lease":"second-lease"},
                "position":[.2,.3,.4],"velocity":[-.1,.1,.2],"phase":[1,4],"role":"hinge"}
    names=("before","after","unfamiliar","history")
    steps={name:{"result":{"actual":deepcopy(unfamiliar if name=="unfamiliar" else original)}} for name in names}
    steps["adverse"]={"result":{"actualError":"E_BINDING","message":"actual incompatible role binding"},
                      "observation":{"expectedFailureObserved":True,"actualCode":"E_BINDING"}}
    files={"animation":{"namespace":"animation", "profile":"E04","revision":"new-receiver"},
           "predecessor":{"namespace":"animation","profile":"E04","revision":"old-receiver"},
           "motion":{"namespace":"hinge","profile":"K06","revision":"exact-motion-pin"},
           "unfamiliar":{"namespace":"unseen","profile":"K06","revision":"exact-second-pin"}}
    closures={key:row["revision"] for key,row in files.items()}
    state={"steps":steps,"files":files,"receiverUnchanged":True,"receiversBefore":closures,"receiversAfter":deepcopy(closures)}
    truth={"pointers":{name:"/actual" for name in names},"phase":[1,8],"maximumPositionError":.00001,
           "maximumVelocityError":.00001,"role":"hinge","unfamiliar":{"phase":[1,4],
               "role":"hinge","position":[.2,.3,.4],"velocity":[-.1,.1,.2]}}
    return state,truth


@pytest.mark.parametrize("defect",(None,"velocity","retargeted-lease","different-role","changed-history","false-failure","forgotten-closure"))
def test_d19_independent_replacement_must_preserve_source_phase_velocity_and_predecessor(defect):
    state,truth=case()
    steps=state["steps"]
    budget=Budget(1<<20,10_000,0)
    if defect is None:
        result=observe_motion_replacement(state,truth,budget)
        assert result["actualPredecessorReplayUnchanged"] is True
        assert result["actualUnfamiliarMotionExercised"] is True
        return
    if defect=="velocity":
        steps["after"]["result"]["actual"]["velocity"]=[0.,0.,0.]
    elif defect=="retargeted-lease":
        steps["after"]["result"]["actual"]["source"]["lease"]="different"
    elif defect=="different-role":
        steps["unfamiliar"]["result"]["actual"]["role"]="unrelated"
    elif defect=="changed-history":
        steps["history"]["result"]["actual"]["position"][0]+=.000001
    elif defect=="false-failure":
        steps["adverse"]["result"]["message"]="unrelated resource exhaustion"
    else:
        state["receiversAfter"]["motion"]="changed-clip"
    with pytest.raises(OwnedFault):
        observe_motion_replacement(state,truth,budget)
