"""Future guard regressions; no actual Creator or E08 artifact is qualified here."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.g11_clean_identification import check_construction_partition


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
