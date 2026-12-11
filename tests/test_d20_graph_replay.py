"""Authored route assertions, not a product run or empirical D20 evidence."""
from copy import deepcopy
from uuid import UUID

import pytest

from asterion.owned.contracts import OwnedFault
from asterion.owned.d20_graph_replay import KEY, METRIC, ORIGINAL, STAGES, verify_route
from asterion.owned.wp09_shared_trials import d20_candidate_trial


def _owner(index):
    return str(UUID(int=index,version=4))


def _pin(index):
    return {"namespace":_owner(index),"revision":str(index)*64}


def _handle(index,operation):
    value=_pin(index)
    return {**value,"object":value["namespace"]+":"+_owner(index+16),
            "lease":"scope-"+str(index),"lease_epoch":1,"generation":1,
            "binding":{"requirement":"c"*64},"operation":operation}


def test_d20_freezes_actual_e08_on_both_sides_of_physical_k07_eviction():
    taxonomy=_handle(2,"taxonomy.page")
    for role,operation in (("compare","taxonomy.compare-page"),("traverse","taxonomy.traverse")):
        taxonomy[role]={key:value for key,value in _handle(2,operation).items() if key!="object"}
    graph={"operation":"produce/recognition","seed":1,"taxonomy":taxonomy,
           "characters":{who:_handle(index,"character.graph-match")
                         for index,who in enumerate(("CH1","CH3","CH4"),3)},
           "source":{"filename":"heldout.png","size":300,"sha256":"a"*64,"extent":[10,20],"maximumBytes":4096}}
    args=dict(taxonomy=_pin(2),recognition=_pin(1),identities=["CH1","CH2","CH3","CH4"],
              family="eye",subject="held-out-subject",observations={"eye":{"family":"eye","subject":"held-out-subject",
              "status":"accepted","visibility":"visible","applicability":"applicable","values":["red"],
              "source":{"evidence":"exact"},"support":{"visible":True}}},weight_variant="exact-owned-weight",
              weight_digest="e"*64,export_policy={},max_input_bytes=1<<20,maximum_elements=1000)
    partial=d20_candidate_trial(**args)
    assert KEY not in partial["request"] and "unchanged_graph_calls" not in partial["workedObservations"]
    trial=d20_candidate_trial(**args,graph_replay=graph)
    request=trial["request"]
    row={"profile":"E08","gate":"G10","fixtures":["D20"],"instruments":{METRIC:{"identity":METRIC,"kind":"exact"}},
         "workedObservations":{"D20":trial["workedObservations"]}}
    assert verify_route(request,row,trial["truth"])==trial["truth"]["D20Graph"]
    steps=request["experiments"]["candidate"]["steps"]
    ids=[step["id"] for step in steps]
    assert ids.index(STAGES[0])<ids.index("delete")<ids.index("reopen-taxonomy")<ids.index(STAGES[1])
    first,second=(steps[ids.index(identity)]["request"] for identity in STAGES)
    assert first==second and first["inputs"]["nativeInputs"]=={"source":[{"observedStep":ORIGINAL,"pointer":""}]}
    bad=deepcopy(request)
    bad["experiments"]["candidate"]["steps"][ids.index(STAGES[1])]["request"]["inputs"]["seed"]=9
    with pytest.raises(OwnedFault,match="both sides"):
        verify_route(bad,row,trial["truth"])
    bad=deepcopy(request)
    bad["experiments"]["candidate"]["steps"][ids.index("still-deleted")]["request"]["operation"]="evict"
    with pytest.raises(OwnedFault,match="physical cache"):
        verify_route(bad,row,trial["truth"])
