"""Future D29 source regressions; physical and runtime acceptance are separate."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import OwnedFault
from asterion.owned.wp04_equipment_view_observation import equipment_observation_steps, validate_equipment_request


def test_two_real_atlas_selections_bind_both_decoded_viewport_captures():
    pointers=["/sections/0/cards/5/id","/sections/0/cards/6/id"]
    picks={"first":[320,320,165,148],"second":[320,320,144,157]}
    steps,readers=equipment_observation_steps(pointers,picks)
    request={"wp04EquipmentObservation":{"cardPointers":pointers,"picks":picks},
        "experiments":{"candidate":{"schema":"asterion.native-experiment/1","immutableReceivers":["character"],"steps":steps}},
        "outputObservations":{"candidate":readers}}
    frozen={"fixtures":["D29"],"profile":"K01"}
    assert validate_equipment_request(request,frozen,expected_binding=True)
    by_id={row["id"]:row for row in steps}
    assert by_id["d29-second-select"]["request"]["object"]=={"observedStep":"d29-atlas","pointer":pointers[1]}
    assert by_id["d29-second-pick"]["request"]["object"]=={"observedStep":"d29-second-select","pointer":"/content/mesh/id"}
    assert by_id["d29-second-feature"]["request"]["feature"]=={"observedStep":"d29-second-pick","pointer":"/feature"}
    assert by_id["d29-second-orbited"]["kind"]=="captureFrame"

    forged=deepcopy(request)
    forged["experiments"]["candidate"]["steps"][1]["request"]["object"]="forged"
    with pytest.raises(OwnedFault,match="sequence was replaced"):
        validate_equipment_request(forged,frozen,expected_binding=True)
    forged=deepcopy(request)
    forged["outputObservations"]["candidate"]["d29-second-orbited"]["maximumPixels"]-=1
    with pytest.raises(OwnedFault,match="sequence was replaced"):
        validate_equipment_request(forged,frozen,expected_binding=True)
    with pytest.raises(OwnedFault,match="requires the actual source experiment"):
        validate_equipment_request({},frozen,expected_binding=True)


def test_equipment_correspondence_observer_discriminates_copied_other_asset_relations():
    from asterion.owned.contracts import Budget
    from asterion.owned.wp04_equipment_view_observation import _feature_links
    budget=Budget(1<<20,100_000,1<<20)
    mesh={"id":"own:3d"}
    vector={"id":"own:2d","native":{"paths":[{"id":"trim"}]},
        "palette":{"native":{"swatches":[{"feature":"own:trim","rgb":[55,75,95]}]}}}
    steps={"correspondence":{"correspondences":[
        {"feature":"own:trim","representation":"own:3d","locator":{"kind":"triangle-barycentric","triangle":1}},
        {"feature":"own:trim","representation":"own:2d","locator":{"kind":"path-point","path":"/paths/0","id":"trim"}}]}}
    witness={"triangle":1,"vectorPath":"/paths/0","vectorPathId":"trim"}
    _feature_links(steps,mesh,vector,"own:trim",witness,{"triangle":1},budget)
    copied=deepcopy(steps)
    copied["correspondence"]["correspondences"][1]["representation"]="other:2d"
    with pytest.raises(OwnedFault,match="both exact independent representations"):
        _feature_links(copied,mesh,vector,"own:trim",witness,{"triangle":1},budget)
    swapped=deepcopy(vector)
    swapped["palette"]["native"]["swatches"][0]["feature"]="other:trim"
    with pytest.raises(OwnedFault,match="same exact selected feature"):
        _feature_links(steps,mesh,swapped,"own:trim",witness,{"triangle":1},budget)
