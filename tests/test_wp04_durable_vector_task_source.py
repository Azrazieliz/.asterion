"""Authored future source checks; this does not initialize a device or run a codec."""
from asterion.owned.animation_vector_continuation import vector_task_program


def _walk(value):
    if isinstance(value,dict):
        yield value
        for child in value.values():
            yield from _walk(child)
    elif isinstance(value,list):
        for child in value:
            yield from _walk(child)


def test_frame_journal_retains_source_lease_and_exact_independently_sampled_terminal():
    keys=("frame","png","apng","ugoira","mov")
    plan={"operation":"produce/planar-vector-task/main","entries":{name:name for name in keys},
        "mechanism_identity":"E04-private:8cda0c8a-fe23-49bd-8d3e-dc435fb21927","request_defaults":{},
        "vector_long_policy":{"maximumFrames":400,"maximumEncodedFrameBytes":4<<20},
        "vector_motion_policy":{"limits":{"drivers":8,"motion_sources":4},"maximumCycles":16}}
    terms=vector_task_program("E04-private",plan,{name:name for name in keys})
    functions=terms["functions"]
    checks=list(_walk(functions["vector.task.live"]["body"]))
    assert any(row.get("name")=="vector.motion.fields" for row in checks)
    assert any(row.get("code")=="live original vector authority before resuming" for row in checks)
    single=list(_walk(functions["vector.task.append"]["body"]))
    assert any(row.get("path")=="/observation/rawDigest" for row in single)
    assert any(row.get("op")=="record" and "taskArtifactName" in row["fields"] for row in single)
    completion=list(_walk(functions["vector.task.finish"]["body"]))
    assert any(row.get("path")=="/observation/startRasterDigest" for row in completion)
    assert any(row.get("path")=="/observation/closed" for row in completion)
    assert any(row.get("value")=="asterion.native-animation-frames/1" for row in completion)
