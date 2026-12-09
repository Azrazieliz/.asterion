"""Future source contract checks for independently signed direct E03 reuse."""
from asterion.owned.spatial_retained_scene_native import source_functions,slot


def walk(term):
    if isinstance(term,dict):
        yield term
        for x in term.values():
            yield from walk(x)
    elif isinstance(term,list):
        for x in term:
            yield from walk(x)


def test_retained_scene_receiver_reads_real_verified_editable_construction_and_checks_live_grant():
    functions=source_functions()
    read=list(walk(functions["retained-scene.read"]["body"]))
    renew=list(walk(functions["retained-scene.renew"]["body"]))
    assert slot()["requiresQuery"] and slot()["nativeRetainedSceneChoice"]
    assert any(row.get("op")=="native.invoke" and "expectedProfile" in row["request"]["args"][1]["fields"] for row in read)
    assert any(row.get("path")=="/payload/asset" for row in read)
    assert any(row.get("path")=="/payload/exportVerification/state" for row in read)
    assert any(row.get("op")=="native.query" for row in renew)
    assert any(row.get("value")=="/payload/exportVerification/state" for row in renew)
    assert not any(row.get("path")=="/payload/resource" for row in read)
