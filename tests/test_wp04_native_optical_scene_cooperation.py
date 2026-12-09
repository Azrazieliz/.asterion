"""Future WP04 native-only optical admission beside unchanged interchange."""


def _walk(value):
    if isinstance(value,dict):
        yield value
        for child in value.values():
            yield from _walk(child)
    elif isinstance(value,list):
        for child in value:
            yield from _walk(child)


def test_native_optical_receiver_keeps_legacy_route_and_rechecks_actual_observed_scope():
    from asterion.owned.spatial_retained_scene_native import environment_function, slot, source_functions

    old=source_functions()
    admitted=source_functions(allow_native_optical=True)
    assert "nativeOnlyMeasuredOptics" not in slot()
    assert slot(allow_native_optical=True)["nativeOnlyMeasuredOptics"] is True
    assert "retained-scene.optional-field" not in old
    assert "retained-scene.optional-field" in admitted
    for name in ("retained-scene.read","retained-scene.renew"):
        nodes=list(_walk(admitted[name]["body"]))
        assert any(n.get("value")=="verified-structure" for n in nodes)
        assert any(n.get("value")=="/payload/asset/extras/asterionMeasuredAbsorption" for n in nodes)
        assert any(n.get("domain")=="E03-to-E04-native-measured-optical-scope/v1" for n in nodes)
    assert any(n.get("path")=="/nativeMeasuredOpticalScope" for n in _walk(environment_function()["body"]))
