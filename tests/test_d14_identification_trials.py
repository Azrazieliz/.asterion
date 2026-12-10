"""Authored D14 routing/instrument regressions, not recorded acceptance evidence."""
from copy import deepcopy

import pytest

from asterion.owned.conformance import Budget
from asterion.owned.contracts import OwnedFault
from asterion.owned.d14_identification_trials import KEY, OUTPUT, _match, _truth, d14_subject_trial, verify_d14_request


def fixture():
    e08="0a000000-1100-4000-8000-000000000001"
    k07="0a000000-1100-4000-8000-000000000002"
    k01="0a000000-1100-4000-8000-000000000003"

    def id_(owner,n):
        return owner+f":00000000-0000-4000-8000-00000000000{n}"

    def cooperation(owner,revision,operation):
        return {"namespace":owner,"revision":revision*64,"operation":operation,
            "lease":"fixture-lease","lease_epoch":1,"generation":1,"binding":{"requirement":"e"*64}}

    taxonomy={**cooperation(k07,"b","taxonomy.page"),"object":id_(k07,1),
        "traverse":cooperation(k07,"b","taxonomy.traverse"),"compare":cooperation(k07,"b","taxonomy.compare-page")}
    binding={"actionObject":id_(e08,1),"producer":{"namespace":e08,"revision":"a"*64},
        "taxonomy":taxonomy,"characters":[{**cooperation(k01,"c","character.graph-match"),"object":id_(k01,1)}],
        "source":{"filename":"unexecuted-original.png","size":1000,"sha256":"d"*64,"extent":[4,2],
                  "maximumBytes":2000,"maximumPixels":8},"seed":3,"limits":{"maximumStages":8,"maximumAttempts":16,
            "runBudget":{"work":1000},"resultBudget":{"work":1000},"recoveryBudget":{"work":1000},
            "maximumEventPages":2,"eventPageSize":20}}
    annotation={"grid":[4,2],"supports":{"A":[[0,2]],"B":[[3,2]],"scene":[[6,1]]},"minimumIoU":.85,
        "families":{"hair":"hair","eyes":"eyes","height":"height","horn":"horn","sceneProp":"scene/prop"},
        "terms":{"A-hair":"HC-blue","A-eyes":"left-eye-mark","scene-prop":"scene-horn-prop"}}
    return binding,annotation


def test_d14_real_ordinary_task_cannot_receive_its_held_out_mask_labels_or_changed_bytes():
    binding,annotation=fixture()
    trial=d14_subject_trial(binding=binding,annotation=annotation,export_policy={},max_input_bytes=1<<20,maximum_elements=64)
    frozen={"fixtures":["D14"],"profile":"E08","gate":"G10","instruments":trial["instruments"],
            "workedObservations":{"D14":trial["workedObservations"]}}
    assert verify_d14_request(trial["request"],frozen,trial["truth"],Budget(1<<20,10000,1<<20))
    rows={step["id"]:step for step in trial["request"]["experiments"]["candidate"]["steps"]}
    assert rows["start"]["request"]["operation"]=="start"
    assert rows["start"]["request"]["inputs"]["nativeInputs"]=={"source":[{"observedStep":"d14-original","pointer":""}]}
    assert rows["start"]["request"]["inputs"]["taxonomy"]==binding["taxonomy"]
    assert "minimumIoU" not in repr(rows["start"])
    assert rows["construction"]["request"]["id"]=={"observedStep":"complete","pointer":"/construction"}
    assert any("/conventional/"+OUTPUT+"/" in check["actual"]
               for check in trial["instruments"]["subject_masks"]["specification"]["checks"])
    changed=deepcopy(trial["request"])
    changed["experiments"]["candidate"]["steps"][0]["request"]["expectedSha256"]="e"*64
    with pytest.raises(OwnedFault,match="differs from"):
        verify_d14_request(changed,frozen,trial["truth"],Budget(1<<20,10000,1<<20))
    changed=deepcopy(trial["request"])
    changed.pop(KEY)
    with pytest.raises(OwnedFault,match="without the native route"):
        verify_d14_request(changed,frozen,trial["truth"],Budget(1<<20,10000,1<<20))


def test_d14_independent_mask_matching_is_not_based_on_e08_return_order():
    _,annotation=fixture()
    budget=Budget(1<<20,10000,1<<20)
    n=_truth(annotation,budget)
    a=[True,True,False,False,False,False,False,False]
    b=[False,False,False,True,True,False,False,False]
    assert _match([b,a],annotation,n,budget)=={"A":(1,1.),"B":(0,1.)}
    with pytest.raises(OwnedFault,match="distinguishable"):
        _match([a,a],annotation,n,budget)
    overlap=deepcopy(annotation)
    overlap["supports"]["scene"]=[[1,1]]
    with pytest.raises(OwnedFault,match="disjoint"):
        _match([b,a],overlap,n,budget)
