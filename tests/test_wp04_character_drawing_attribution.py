"""Future D01 integration checks on the actual E01 owned term and PNG decoder."""
from asterion.owned.illustration_character_mark_native import character_mark_functions


def walk(value):
    if isinstance(value,dict):
        yield value
        for child in value.values():
            yield from walk(child)
    elif isinstance(value,list):
        for child in value:
            yield from walk(child)


def test_native_character_mark_reopens_owned_skin_and_counterfactually_checks_exported_pixel():
    functions=character_mark_functions("receiver",{"drawing_export":"drawing","drawing_pixel_decode":"read"},
                                      {"projectionTolerance":1e-8,"maximumPatches":20,"maximumMaterials":20})
    keys={name.rsplit(".",1)[-1]:op["body"] for name,op in functions.items()}
    owned_calls={row["request"]["args"][1]["fields"]["operation"]["value"]
                 for row in walk(keys["authority"]) if row.get("op")=="native.invoke"}
    assert owned_calls=={"character.geometry","character.deform","character.correspondence"}
    assert any(row.get("value")=="outside-frame" for row in walk(keys["observe"]))
    assert any(row.get("name")=="drawing.character-mark.raster-pixel" for row in walk(keys["painted"]))
    assert any(row.get("pointer")=="/sourceFace/source" for row in walk(keys["painted"]))
    assert any(row.get("fields", {}).keys()>={"role","feature","material","materialIndex","opacity","occludes"}
               for row in walk(keys["mount"]))
    assert any(row.get("code")=="actual-E01-pixel-must-come-from-the-bound-original-character-feature"
               for row in walk(keys["painted"]))
    assert any(row.get("code")=="E01-only-observes-the-actual-encoded-drawing-and-native-frame"
               for row in walk(keys["raster-pixel"]))
