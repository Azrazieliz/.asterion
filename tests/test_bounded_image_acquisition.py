"""Future code-only regression fixtures for actual bounded native-image consumers."""
from asterion.owned.preparation_native import protected_image_acquisition, source_program
from asterion.owned.observation_native import observation_program


def walk(value):
    yield value
    if isinstance(value, dict):
        for child in value.values():
            yield from walk(child)
    elif isinstance(value, list):
        for child in value:
            yield from walk(child)


def test_image_acquisition_binds_authenticated_native_window_and_no_full_source_read():
    plan = {"modality": "image", "entries": {"decode": "decode"}, "maximum_source_bytes": 1 << 30,
            "maximum_source_pixels": 40_000_000, "source_extent": [4, 64, 32]}
    program = source_program("owner", plan, {"decode": "owner:decode"})
    body = list(walk(program["body"]))
    assert any(isinstance(v, dict) and v.get("op") == "call" and v.get("name") == "image.describe" for v in body)
    assert any(isinstance(v, dict) and v.get("op") == "call" and v.get("name") == "image.window" for v in body)
    assert not any(isinstance(v, dict) and v.get("op") == "call" and v.get("name") == "read_resource" for v in body)
    actual = list(walk(program["functions"]["image.window"]))
    assert "native-source-window" in actual
    assert "authenticated-original-image-window" in actual
    assert "/native/conditioning/validExtent" in actual
    assert "/sourceSha256" in actual
    assert any(isinstance(v, dict) and v.get("op") == "image.protectedMask" for v in body)


def test_protected_original_preparation_binds_operational_l1_fields():
    preparation, objective = protected_image_acquisition("acquire/prepare/observe/image/actual", "source",
        window=4, source_sha256="b" * 64, protected_runs=[[8, 2, 3]], output="actualDecodedMedia",
        field_prefix="protected/actual")
    assert preparation["selection"]["imageProtection"]["window"] == 4
    assert preparation["selection"]["imageProtection"]["sourceSha256"] == "b" * 64
    assert preparation["fields"] == {"protected/actual.original": "/media", "protected/actual.protected": "/protected"}
    assert objective == {"kind": "l1", "output": "actualDecodedMedia", "target": "/protected~1actual.original",
                         "validity": "/protected~1actual.protected", "validityTopology": "image-protection-nchw",
                         "weight": 1.0}
