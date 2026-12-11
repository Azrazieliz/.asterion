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


def test_d14_retained_candidate_evidence_and_native_sequential_query_do_not_depend_on_held_out_roster():
    binding,annotation=fixture()
    binding["candidateReplay"]={"pageSize":4,"pageCount":2,"evidencePageCount":5,"maximumEvidencePageBytes":10000}
    roster=[f"CH{i:06d}" for i in range(1,9)]
    annotation["candidateReplay"]={"canonicalRoster":roster,"frontiers":{"A":roster[:3],"B":roster[2:]}}
    trial=d14_subject_trial(binding=binding,annotation=annotation,export_policy={},max_input_bytes=1<<20,maximum_elements=64)
    experiment=trial["request"]["experiments"]["candidate"]
    steps={step["id"]:step for step in experiment["steps"]}
    assert experiment["immutableReceivers"]==["identification","taxonomy"]
    assert steps["canonical-page-1"]["request"]["inputs"]["cursor"]=={
        "observedStep":"canonical-page-0","pointer":"/result/next_cursor"}
    assert steps["candidate-sequential-0-1"]["request"]["mode"]=="sequential"
    assert steps["candidate-indexed-0-1"]["request"]["candidates"]==steps["candidate-sequential-0-1"]["request"]["candidates"]
    assert steps["candidate-indexed-0-1"]["request"]["observations"]=={
        "observedStep":"construction","pointer":"/records/0/payload/regionSubjects/1/observations"}
    assert steps["complete"]["artifactSets"][0]["maximumCount"]==5
    assert "canonicalRoster" not in repr(experiment)
    assert trial["workedObservations"]["indexed_candidate_sets"]=="indexed_exhaustive_equivalence"
    assert trial["workedObservations"]["canonical_order"]=="canonical_order"
    wrong=deepcopy(annotation)
    wrong["candidateReplay"]["frontiers"]["B"]=roster[1:]  # Unknown is not a seventh canonical CH ID.
    with pytest.raises(OwnedFault,match="three/six"):
        d14_subject_trial(binding=binding,annotation=wrong,export_policy={},max_input_bytes=1<<20,maximum_elements=64)


def test_d14_abstention_reuses_held_out_candidate_pages_without_exposing_calibration_truth():
    binding,annotation=fixture()
    binding["candidateReplay"]={"pageSize":4,"pageCount":2,"evidencePageCount":5,"maximumEvidencePageBytes":10000}
    roster=[f"CH{i:06d}" for i in range(1,9)]
    annotation["candidateReplay"]={"canonicalRoster":roster,"frontiers":{"A":roster[:3],"B":roster[2:]}}
    annotation["abstention"]={"identityCalibration":"1"*64,"knownnessCalibration":"2"*64,
        "identityA":roster[0],"scoreWindows":{"A":[[.965,.975],[.015,.025]],"B":[[.455,.465],[.415,.425]]}}
    trial=d14_subject_trial(binding=binding,annotation=annotation,export_policy={},max_input_bytes=1<<20,maximum_elements=64)
    assert trial["workedObservations"]["calibrated_abstention"]=="known_unknowns"
    assert "scoreWindows" not in repr(trial["request"]["experiments"])
    checks=trial["instruments"]["known_unknowns"]["specification"]["checks"]
    assert any(row["actual"].endswith("/B/openSetRetained") for row in checks)
    assert any(row["actual"].endswith("/A/catalogPosteriorAvailable") and row["literal"] is False for row in checks)
    bad=deepcopy(annotation)
    bad["abstention"]["knownnessCalibration"]=bad["abstention"]["identityCalibration"]
    with pytest.raises(OwnedFault,match="separate held-out calibration"):
        d14_subject_trial(binding=binding,annotation=bad,export_policy={},max_input_bytes=1<<20,maximum_elements=64)


def test_open_set_scope_distinguishes_explicit_unknown_from_an_unavailable_catalog_comparison():
    from asterion.owned.identification_open_set import open_set_result

    knownness={"openSetUnknown":True,"probability":.15,"supported":True,"calibration":"1"*64}
    incomplete=open_set_result(False,knownness,False,False,1,{"revision":"2"*64})
    assert incomplete["state"]=="unresolved-candidate-coverage"
    assert incomplete["perceptualDomainUnknown"] is True
    assert incomplete["missingCandidateComparisons"]==1
    assert incomplete["catalogPosteriorAvailable"] is False and incomplete["catalogPosterior"] is None
    adequate=open_set_result(True,knownness,False,False,0,{"revision":"2"*64})
    assert adequate["state"]=="supported-outside-perceptual-domain"
    assert adequate["identity"] is None


def test_d14_crop_swap_uses_two_real_native_imports_and_a_separate_exact_pixel_permutation():
    from asterion.owned.d14_swapped_crops import SWAP, prove_pixels, reassign_annotation

    binding,annotation=fixture()
    binding[SWAP]={"afterSource":{**binding["source"],"filename":"unexecuted-swapped.png","sha256":"9"*64},
                   "rectangles":[[0,0,2,1],[2,0,2,1]]}
    annotation["supports"]={"A":[[0,2]],"B":[[2,2]],"scene":[[6,1]]}
    trial=d14_subject_trial(binding=binding,annotation=annotation,export_policy={},max_input_bytes=1<<20,maximum_elements=64)
    requests=trial["request"]["experiments"]
    assert set(requests)=={"candidate","baseline"}
    assert requests["baseline"]["steps"][0]["request"]["expectedSha256"]==binding["source"]["sha256"]
    assert requests["candidate"]["steps"][0]["request"]["expectedSha256"]==binding[SWAP]["afterSource"]["sha256"]
    assert requests["baseline"]["steps"][1:]==requests["candidate"]["steps"][1:]
    assert trial["workedObservations"]["swapped_crop_attribution"]=="false_attribution"
    budget=Budget(1<<20,10000,1<<20)
    expected=reassign_annotation(binding,annotation,budget)
    assert expected["supports"]=={"A":[[2,2]],"B":[[0,2]],"scene":[[6,1]]}
    before=b"".join(bytes((sample,0,0,255)) for sample in range(8))
    after=before[8:16]+before[:8]+before[16:]
    assert prove_pixels(before,after,4,2,binding[SWAP]["rectangles"],budget)=={
        "movedPixels":4,"unchangedPixels":4,"exactExchange":True}
    with pytest.raises(OwnedFault,match="outside"):
        prove_pixels(before,after[:-1]+bytes([0]),4,2,binding[SWAP]["rectangles"],budget)
    bad=deepcopy(annotation)
    bad["supports"]["scene"]=[[0,1]]
    with pytest.raises(OwnedFault,match="outside both"):
        reassign_annotation(binding,bad,budget)


def test_d14_pregraph_case_does_not_equate_cue_support_or_missing_values_with_likelihood():
    from asterion.owned.d14_candidate_replay import pregraph_case

    mask=[True,False]
    cue={"status":"accepted","subject":"observed-subject","source":"original","applicability":"applicable","visibility":"visible",
         "support":{"mask":mask,"probability":0.97,"epistemic":"inferred-observation"},
         "calibration":"cue-fit","evidenceGroup":"same-aperture","values":["blue"]}
    member={"observations":{"hair":cue},"identity":"observed-subject","source":"original","region":0}
    row={"identity":"CH000001","evidence":[{"family":"hair","observed":cue,"state":"supported-alternative",
        "canonical":{"status":"known","applicability":"applicable","evidence":["enrolled"],"values":["blue"]}},
        {"family":"eyes","observed":{"status":"missing-evidence"},"canonical":{"status":"unknown"},"state":"unknown-preserved"}]}
    truth={"candidate":"CH000001","independentIdentity":"CH000002","work":"a"*64,"reviewEvidence":"b"*64}
    pins={"namespace":"scope","revision":"c"*64}
    actual=pregraph_case(row,{**row,"probability":0.99},member,mask,truth,pins,pins,"d"*64,Budget(1<<20,10000,1<<20))
    assert actual["label"] is False
    assert actual["orderedJointPattern"]==[{"family":"hair","comparison":"supported-alternative","calibration":"cue-fit"}]
    assert actual["sourceEvidenceGroups"]=={"hair":"same-aperture"}
    assert not actual["cueGroupsAdditive"] and not actual["posteriorAsserted"] and not actual["exclusionAuthority"]
    with pytest.raises(OwnedFault,match="postgraph evidence"):
        pregraph_case({**row,"graph":{}},row,member,mask,truth,pins,pins,"d"*64,Budget(1<<20,10000,1<<20))
