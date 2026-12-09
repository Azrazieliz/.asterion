"""Future static contracts for explicit signed Character choices in production."""
from asterion.owned.character_scene_cooperation import ROLE,character_scene_contract,character_slot,invoke_character_cooperation
from asterion.owned.character_reconstruction_native import metric_scene_contract
from asterion.owned.geometry_character_native import character_geometry_slots


def walk(value):
    if isinstance(value,dict):
        yield value
        for child in value.values():
            yield from walk(child)
    elif isinstance(value,list):
        for child in value:
            yield from walk(child)


def test_native_character_choices_bind_real_owner_exports_and_distinguish_frozen_and_rigged():
    assert character_geometry_slots()==[character_slot(),character_slot(frozen=True)]
    assert character_scene_contract()==metric_scene_contract()
    for frozen,required in [(False,"nativeMesh"),(True,"asset")]:
        choice=character_slot(frozen=frozen)
        contract=character_scene_contract(frozen=frozen)
        assert choice["semanticRole"]==contract["inputs"]["request"]["semantic_id"]==ROLE
        assert choice["requiredContract"]==contract and choice["requiredProfile"]=="K01"
        assert required in contract["outputs"]
        nodes=list(walk(invoke_character_cooperation(frozen)["body"]))
        assert any(n.get("op")=="native.invoke" for n in nodes)
        assert any(n.get("path")=="/"+required for n in nodes)
        assert any(n.get("code")=="actual sovereign K01 anatomy, material and articulation under exact signed scope" for n in nodes)
        assert not any(n.get("op")=="native.query" for n in nodes)
