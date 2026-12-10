"""Future authored checks for the real E04 posed view → K04 visibility route."""
from asterion.owned.spatial_style_visibility_native import style_highlight_program, style_sampling_functions


def walk(term):
    if isinstance(term,dict):
        yield term
        for child in term.values():
            yield from walk(child)
    elif isinstance(term,list):
        for child in term:
            yield from walk(child)


def test_k04_file_owned_ordinary_highlight_uses_actual_posed_face_and_camera_interval_math():
    rule={"kind":"contour-extraction","cameraTolerance":1e-8,"creaseRadians":1.0,
          "classOrder":["silhouette","material","crease"],"roles":[]}
    program=style_highlight_program(rule,"own-style","own-profile")
    assert "style.contour.own-style.visible" in program["functions"]
    assert any(value.get("op")=="call" and value.get("name")=="style.contour.own-style.visible" for value in walk(program["body"]))
    assert any(value.get("path")=="/faceSemantics" for value in walk(program["body"]))
    assert any(value.get("path")=="/sourceComponent" for value in walk(program["body"]))
    assert any(value.get("path")=="/occlusionIntervals" for value in walk(program["body"]))


def test_e04_style_call_conveys_actual_renderer_native_projection_and_rebinds_exact_clock():
    functions=style_sampling_functions("actual-e04")
    body=functions["spatial.style.observe"]["body"]
    native_calls=[row for row in walk(body) if row.get("op")=="native.invoke"]
    assert len(native_calls)==1
    assert any(value.get("path")=="/metadata/posedStyleProjection" for value in walk(native_calls[0]))
    assert any(value.get("path")=="/sourceClock" for value in walk(body))
    assert any(value.get("path")=="/renderClocks" or value.get("name")=="renderClocks"
               for value in walk(functions["spatial.style.admit"]["body"]))
