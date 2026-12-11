"""D16 independent scope and physical readback source regressions, no native execution."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.d16_theme_trials import TRUTH, COORDINATES, _actual_roles, _measure, compile_route, freeze_route
from asterion.owned.wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY


def _case():
    versions=["lit","dark"]
    route={"roles":{"theme":"theme","artwork":"artwork"},"versions":versions,"maximumRules":32,
           "maximumComponents":64,"maximumSemanticBytes":1<<20,"maximumPixels":512*1024,"maximumBytes":1<<20}
    paths={key:"/"+key for key in COORDINATES}
    sides=[{"version":key,"context":{"room":"guide-scene","lights":value},"solutionIndex":0}
           for key,value in zip(versions,(120,10),strict=True)]
    source={"theme":{"namespace":"theme-owner","revision":"1"*64,"manifestChunk":"2"*64,"closureDigest":"3"*64,
                     "resolveMechanism":"actual-resolve-id","studyMechanism":"actual-study-id"},
            "artwork":{"namespace":"art-owner","revision":"4"*64,"manifestChunk":"5"*64,"closureDigest":"6"*64,
                       "operation":"produce/visual","mechanism":"actual-artwork-id"}}
    role_pins={"lit":{"guide":["lantern-guide"],"anchor":["fixed-floor"]},
               "dark":{"guide":["moon-guide"],"anchor":["fixed-floor"]}}
    def semantics(key,digest):
        return {"identitySha256":digest*64,"rules":{"guide":"a"*64,"light":digest*64},
                "origins":{"guide":"shared","light":"local"},"order":["guide","light"],
                "systems":["scene"],"relations":[]}
    truth={"evidence":"independent-original-theme","sources":source,"semantics":{"evidence":"independent-original-theme",
          "sharedRule":"guide","variedRule":"light","versions":{"lit":semantics("lit","b"),"dark":semantics("dark","c")}},
          "roles":role_pins,"changedRoles":["guide"],"coordinates":{key:paths for key in versions},
          "gazeCosine":.99,"contactMetres":.001}
    brief={"title":"Matched ordinary study","sides":sides,"controlledPaths":["/room"],"changedPaths":["/lights"],
           "seed":3,"maximumBranches":8,"maximumSolutions":2,"maximumFrontierStates":16,
           "instruction":"Use each independently signed guide scene","producerInputs":{}}
    return {"route":route,"brief":brief,"truth":truth,"illuminance_tolerance":.001,"export_policy":{},"max_input_bytes":32<<20}


def _admission(compiled):
    request=deepcopy(compiled["request"])
    request[TRIAL_ENROLLMENT_KEY]={}  # Real dispatcher independently verifies actual live signed evaluators.
    frozen={"gate":"G04","profile":"K03","fixtures":["D16"],"evidence":compiled["truth"][TRUTH]["evidence"],
            "instruments":{"one":{"owner":"independent-study-observer"}}}
    return request,frozen


def test_d16_launches_existing_two_version_study_on_exact_nested_native_producer():
    compiled=compile_route(**_case())
    request,frozen=_admission(compiled)
    accepted=freeze_route(request,frozen,compiled["truth"],Budget(1<<20,1<<20,0))
    assert [row["request"]["operation"] for row in accepted["steps"]]==["theme.resolve","theme.resolve","theme.study"]
    study=accepted["steps"][-1]
    assert study["request"]["inputs"]["producer"]["constructionRole"]=="nativeConstruction"
    assert [row["pointer"] for row in study["artifacts"]]==["/result/artifacts/0","/result/artifacts/1"]
    assert len(compiled["independent_measurements"])==4


@pytest.mark.parametrize("defect",("suppressed-version","external-artwork","false-immutable","substituted-case","owner-observer"))
def test_d16_refuses_unbound_original_scope_before_dispatch(defect):
    compiled=compile_route(**_case())
    request,frozen=_admission(compiled)
    candidate=request["experiments"]["candidate"]
    if defect=="suppressed-version":
        candidate["steps"].pop(0)
    elif defect=="external-artwork":
        candidate["steps"][-1]["request"]["inputs"]["producer"]["revision"]="9"*64
    elif defect=="false-immutable":
        candidate["immutableReceivers"]=["artwork"]
    elif defect=="substituted-case":
        candidate["steps"][-1]["request"]["inputs"]["changedPaths"]=[]
    else:
        frozen["instruments"]["one"]["owner"]="theme-owner"
    with pytest.raises(OwnedFault):
        freeze_route(request,frozen,compiled["truth"],Budget(1<<20,1<<20,0))


@pytest.mark.parametrize("candela,lux",((480,120),(40,10)))
def test_d16_independent_light_gaze_contact_and_exact_native_role_selection(candela,lux):
    native={"light":[0,0,2],"sample":[0,0,0],"normal":[0,0,1],"candela":candela,
            "eye":[1,0,0],"gaze":[1,0,0],"target":[2,0,0],
            "contactLeft":[0,0,0],"contactRight":[0,0,.0001]}
    budget=Budget(1<<20,1<<20,0)
    paths={key:"/"+key for key in COORDINATES}
    measured,detail=_measure(native,paths,.99,.001,budget)
    assert measured==pytest.approx(lux)
    assert detail["observedContactMetres"]==pytest.approx(.0001)
    actual={"guide":[{"production":"guide-work","candidate":{"id":"moon-guide"}}]}
    assert _actual_roles(actual,{"guide":["moon-guide"]},4,budget)=={"guide":["moon-guide"]}
    with pytest.raises(OwnedFault):
        _actual_roles(actual,{"guide":["lantern-guide"]},4,budget)
    native["gaze"]=[0,0,1]
    with pytest.raises(OwnedFault):
        _measure(native,paths,.99,.001,budget)
