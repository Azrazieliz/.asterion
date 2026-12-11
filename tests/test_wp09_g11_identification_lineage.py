"""Future guard regressions; no actual Creator or E08 artifact is qualified here."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.g11_clean_identification import _partition_subjects, check_construction_partition


def fixture():
    held, trained = "a" * 64, "b" * 64
    scope = {"source": {"sha256": held, "workGroups": ["source:independent", "work:independent"]}}
    publication = {"job": "probe", "namespace": "target", "revision": "c" * 64}
    native = {"protocol": "asterion.native-creator/1", "phase": "complete", "derivative": "E08",
              "status": "independently_admitted_native_file", "published": True, **publication,
              "directConstructionLineage": {"schema": "asterion.e08-direct-construction-lineage/1",
                  **publication, "roots": [trained], "groups": ["work:training"],
                  "protectedGroups": [*scope["source"]["workGroups"], "native-measurement-root:" + held]}}
    return scope, native, {"constructionOriginals": [trained]}


def test_direct_observations_reconcile_to_independent_allocation():
    scope, publication, truth = fixture()
    budget = Budget(1 << 20, 1 << 20, 1 << 20)
    check_construction_partition(publication, scope, budget, expected=truth)
    with pytest.raises(OwnedFault, match="contradict"):
        check_construction_partition(publication, scope, budget,
                                     expected={"constructionOriginals": ["d" * 64]})


def test_same_work_group_different_bytes_is_still_overlap():
    scope, publication, truth = fixture()
    budget = Budget(1 << 20, 1 << 20, 1 << 20)
    publication["directConstructionLineage"]["groups"].append("work:independent")
    with pytest.raises(OwnedFault, match="contradict"):
        check_construction_partition(publication, scope, budget, expected=truth)


def test_absent_or_substituted_native_lineage_does_not_authorize_observation():
    scope, publication, truth = fixture()
    budget = Budget(1 << 20, 1 << 20, 1 << 20)
    no_receipt = deepcopy(publication)
    del no_receipt["directConstructionLineage"]
    with pytest.raises(OwnedFault, match="completed direct Creator lineage"):
        check_construction_partition(no_receipt, scope, budget, expected=truth)
    publication["directConstructionLineage"]["revision"] = "e" * 64
    with pytest.raises(OwnedFault, match="completed direct Creator lineage"):
        check_construction_partition(publication, scope, budget, expected=truth)

def grouped_observations():
    source, revision = {"sha256": "a" * 64}, "d" * 64
    status = "characterized-with-owned-default"
    subjects = [{"identity": k, "region": i, "source": source} for i, k in enumerate(("left", "right"))]
    readings = [
        {"subject": member["identity"], "identity": None, "status": status, "canonical_write": False,
         "corpusIdentityAuthority": False, "taxonomyRevision": revision,
         "characterization": {"subject": member["identity"], "state": "traversed", "canonicalFactsAssertedVisible": False,
             "corpusIdentityAuthority": False, "taxonomyRevision": revision, "rows": [
                 {"family": "visible", "subject": member["identity"], "observation": {"status": "unavailable"},
                  "authority": {"scope": "subject"}}]}}
        for member in reversed(subjects)
    ]
    groups = [{"identity": "whole", "regions": [0, 1], "members": deepcopy(subjects), "mask": [True, True, False],
               "source": source, "canonicalWrite": False}]
    decisions = [{"subject": "whole", "identity": None, "status": status, "canonical_write": False, "members": readings}]
    return subjects, groups, decisions, [[True, False, False], [False, True, False]], 3, revision, source, 8


def test_correlated_regions_preserve_one_independently_recomputed_subject():
    observed = _partition_subjects(*grouped_observations(), Budget(1 << 20, 1 << 20, 1 << 20))
    assert observed == [{"mask": [True, True, False], "order": ["visible"]}]


def test_subject_partition_rejects_an_invented_mask_and_duplicate_reading():
    inputs = grouped_observations()
    inputs[1][0]["mask"][-1] = True
    with pytest.raises(OwnedFault, match="independent union"):
        _partition_subjects(*inputs, Budget(1 << 20, 1 << 20, 1 << 20))
    inputs = grouped_observations()
    inputs[2][0]["members"][1] = deepcopy(inputs[2][0]["members"][0])
    with pytest.raises(OwnedFault, match="substituted an identity"):
        _partition_subjects(*inputs, Budget(1 << 20, 1 << 20, 1 << 20))
