"""Future independent D15 stereo and actual-native Motion sampling regressions."""
from fractions import Fraction
from hashlib import sha256
import json
import math

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_motion_fit_observation import observe_motion_acquisition


def original_views(mode, phases, first, state, defect):
    captures=[]
    for index,camera_x in enumerate((-.4,.4)):
        rows=[]
        for phase in phases:
            q=.1*math.sin(2*math.pi*float(phase))
            if defect=="alias" and mode=="heldout":
                q+=.025*math.sin(8*math.pi*float(phase))
            pixel=lambda x,y:[x-camera_x,y]
            rows.append({"phase":[phase.numerator,phase.denominator],"root":pixel(0.,0.),
                         "hinge":pixel(.30,0.),"tip":pixel(.30+.30*math.cos(q),.30*math.sin(q))})
        projection=[[1,0,0,-camera_x],[0,1,0,0],[0,0,1,1]]
        source={"work":"fit" if defect=="reused-work" else mode+"-original",
                "camera":projection,"observedFrames":rows}
        original=json.dumps(source,separators=(",",":")).encode()
        key=f"evidence:{first+index}"
        state[key]={"result":{"bytes":list(original)},"observation":{"operation":"nativeResourceRead"}}
        captures.append({"step":key,"pointer":"/bytes","sha256":sha256(original).hexdigest(),
                         "workPointer":"/work","projectionPointer":"/camera","framesPointer":"/observedFrames"})
    return captures


def case(defect):
    steps={}
    fit=original_views("fit",[Fraction(i,4) for i in range(5)],0,steps,defect)
    heldout=original_views("heldout",[Fraction(0),Fraction(1,16),Fraction(1)],2,steps,defect)
    steps["reconstruct-motion"]={"result":{"measured":{"derivative":"K06","kind":"periodic-field","independentlyAccepted":False,
        "value":{"schema":"asterion.fitted-native-periodic-field/1","basis":"harmonic","period":[2,1],"offset":[0.],
            "harmonics":[{"order":1,"sin":[.1],"cos":[0.]}],"hiddenGeometryAndForces":"not-inferred-from-periodic-fields-alone"},
        "sourceScope":{"sourceRoots":[item["sha256"] for item in fit]}}}}
    native={"namespace":"frozen-motion","revision":"heldout-motion-revision"}
    receiver={"namespace":"separate-receiver","revision":"measured-receiver-revision"}
    def samples(phases, mapped):
        points=[]
        for phase in phases:
            ptime=2*phase
            turn=2*math.pi*float(phase)
            points.append({"time":[ptime.numerator,ptime.denominator],"value":[.1*math.sin(turn)],
                           "derivative":[.1*math.pi*math.cos(turn)]})
        return {"result":{"actual":{"state":"native-sampled-fields","sourceAuthorityUnchanged":True,
            "receiverModified":False,"source":native,"fields":[{"id":"garment-hinge",
                "nativeDriver":{"period":[2,1]},"samples":points,"transfer":{"id":"garment-hinge"} if mapped else None}],
            "retargeting":{"state":"native-retarget-candidate","receiver":receiver} if mapped else None}}}
    steps["sample-motion"]=samples([Fraction(0),Fraction(1,16),Fraction(1)],False)
    steps["retarget-motion"]=samples([Fraction(1,8)],True)
    steps["receiver"]={"result":{"hinge":[.30,0.,0.],"tip":[.70,0.,0.]}}
    if defect=="static":
        steps["sample-motion"]["result"]["actual"]["fields"][0]["samples"][1]["value"]=[0.]
    if defect=="invented-force":
        steps["reconstruct-motion"]["result"]["measured"]["value"]["hiddenGeometryAndForces"]="fully-identified-from-pixels"
    reference={"fitViews":fit,"heldoutViews":heldout,"frame":{"forward":[1,0,0],"lateral":[0,1,0],"normal":[0,0,1]},
            "maximumBytes":8192,"maximumRayError":.001,"maximumLengthError":.002,"maximumAngleError":.004,
            "maximumPositionError":.002,"maximumVelocityError":.005,"fitPointer":"/measured",
            "samplePointer":"/actual","retargetPointer":"/actual","driver":"garment-hinge",
            "receiverPoints":{"hinge":"/hinge","tip":"/tip"}}
    return {"steps":steps,"files":{"motion":native,"receiver":receiver}},reference


@pytest.mark.parametrize("defect",(None,"static","alias","reused-work","invented-force"))
def test_d15_original_stereo_and_actual_native_retarget_reject_aliases_and_leaked_evidence(defect):
    native,truth=case(defect)
    budget=Budget(1<<24,1_000_000,0)
    if defect is None:
        result=observe_motion_acquisition(native,truth,budget)
        assert result["actualFitBiasCosSin"]==pytest.approx([0.,0.,.1],abs=1e-10)
        assert result["actualRetargetLateralMetres"]==pytest.approx(.0282607,abs=1e-6)
        assert result["forceIdentification"]=="not-established-by-kinematic-evidence"
    else:
        with pytest.raises(OwnedFault):
            observe_motion_acquisition(native,truth,budget)
