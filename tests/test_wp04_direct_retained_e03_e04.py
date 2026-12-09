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


def test_future_ordinary_spatial_animation_reads_signed_3d_scene_under_actual_clip():
    """Requires a saved nonstatic E03→E04 qualification cohort and real file authorities."""
    from copy import deepcopy
    from fractions import Fraction
    import json
    import os
    from pathlib import Path
    import shutil
    import tempfile

    from asterion.native_host import NativeLibrary
    from asterion.owned.contracts import Budget,OwnedFault
    from asterion.owned.conventional_observation import observe_outputs
    from asterion.owned.native_experiments import ExperimentFile,ExperimentGrant,NativeExperimentSession

    path=os.environ.get("ASTERION_WP04_DIRECT_SAVED_3D_CASE")
    if not path:
        raise OwnedFault("unacquired_acceptance_case","Enroll independently an actual saved E03 scene, signed E04 consumer lease, and nonstatic rigged production case.")
    case=json.loads(Path(path).read_text(encoding="utf-8"))
    grants=frozenset(case["phaseGrants"])
    assert case["schema"]=="asterion.wp04.direct-saved-3d-e04-cohort/1"
    assert {"product_execution","independent_evaluation","private_fixture_construction"}<=grants
    source,receiver=case["files"]["geometry"],case["files"]["animation"]
    assert source["namespace"]!=receiver["namespace"]
    assert receiver["options"].get("edit") is True and not receiver["options"].get("dependencies")
    reader=case["independentAPNG"]
    assert set(reader)=={"maximumBytes","maximumFrames","maximumPixels"}
    source_id=case["selectedConstruction"]
    budget=Budget(**case["observationBudget"])
    library=NativeLibrary(case["nativeLibrary"])
    def pin(file):
        return {key:file[key] for key in ("namespace","revision")}
    def ref(step,pointer):
        return {"observedStep":step,"pointer":pointer}
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="private-e03-to-e04-") as location:
        root=Path(location)
        private=root/"receiver.asterion"
        shutil.copyfile(receiver["path"],private)
        files={
            "geometry":ExperimentFile(Path(source["path"]),source["namespace"],source["revision"],"E03",source["options"]),
            "animation":ExperimentFile(private,receiver["namespace"],receiver["revision"],"E04",{
                **receiver["options"],"dependencies":[{"path":source["path"],"revision":source["revision"]}]},
                writable_root=root,allowed_effects=frozenset({"clipAttach"})),
        }
        attach=case["attachment"]
        assert attach["method"]=="clipAttach" and all(attach[field]==source[field] for field in ("namespace","revision"))
        form={"method":"derivativeAction","operation":"prepare",**pin(receiver), "object":case["ordinarySpatialCard"],"action":"produce"}
        # The cohort freezes the actual retained-scene slot and offer index
        # before execution, then binds only the actual prepared option handle.
        offer=f"/actionPrompt/cooperationSlots/{case['retainedSceneSlotOrdinal']}/offers/{case['retainedSceneOfferOrdinal']}"
        handle={field:ref("form",f"{offer}/{field}") for field in ("namespace","revision","operation","lease","lease_epoch","generation","binding")}
        inputs=deepcopy(case["nativeActionInputs"])
        assert not any(key in inputs for key in ("nativeScene","nativeCharacterScene","nativeEditableCharacterScene","retainedSceneSource","retainedSceneObject","nativeInputs"))
        request={**form,"operation":"invoke","inputs":{**inputs,"nativeInputs":{},"outputFormat":"apng",
            "retainedSceneSource":handle,"retainedSceneObject":source_id}}
        trial={"schema":"asterion.native-experiment/1","immutableReceivers":["geometry","animation"],"steps":[
            {"id":"signed-scene","file":"geometry","request":{"method":"nativeQuery",**pin(source),"operation":"get","kind":"objects","id":source_id}},
            {"id":"attach","file":"animation","request":attach},
            {"id":"form","file":"animation","request":form},
            {"id":"animated","file":"animation","request":request,
             "artifacts":[{"id":"actual-apng","pointer":"/artifacts/0"}]},
            {"id":"retained-animation","file":"animation","request":{"method":"nativeQuery",**pin(receiver),
                "operation":"get","kind":"objects","id":ref("animated","/construction")}},
        ]}
        with NativeExperimentSession(library,files,primary="animation",grant=ExperimentGrant(**case["experimentGrant"]),
            phase_grants=grants,budget=budget,capture_root=root) as runner, runner.run(trial) as actual,observe_outputs(actual,
                {"actual-apng":{**reader,"mediaTypes":["image/apng"]}},budget,scratch_root=root) as read:
            steps=actual.native_state["steps"]
            option=steps["form"]["result"]["actionPrompt"]["cooperationSlots"][case["retainedSceneSlotOrdinal"]]["offers"][case["retainedSceneOfferOrdinal"]]
            assert any(row["object"]==source_id for row in option["retainedSceneOptions"])
            saved,=steps["signed-scene"]["result"]["records"]
            retained,=steps["retained-animation"]["result"]["records"]
            saved=saved["payload"];retained=retained["payload"]
            assert saved["exportVerification"]["state"]=="verified-structure"
            inherited=retained["retainedE03Scene"]
            assert inherited["object"]==source_id and inherited["receiverTrainingRequired"] is False
            assert all(inherited[key]==source[key] for key in ("namespace","revision"))
            assert isinstance(inherited["nativeDigest"],str) and len(inherited["nativeDigest"])==64
            used=retained["spatialRevision"]["restScene"]
            for key in ("frame","lengthUnit","components","materials","joints","inverse_bind_matrices"):
                if key in saved["asset"]:
                    assert used[key]==saved["asset"][key]
            independent=read.records["actual-apng"]["decoded"]
            frames=independent["frames"]
            assert len(frames)>1 and len({frame["rgbaSha256"] for frame in frames})>1
            def rational(value):
                return Fraction(value["numerator"],value["denominator"]) if isinstance(value,dict) else Fraction(*value)
            assert sum((rational(frame["duration"]) for frame in frames),Fraction())==rational(retained["mechanicalPlan"]["duration"])
            assert actual.native_state["receiverUnchanged"] is True


def test_character_environment_composition_retains_two_simultaneous_source_authorities():
    from asterion.owned.spatial_retained_scene_native import environment_function
    terms=list(walk(environment_function()["body"]))
    assert any(row.get("code")=="direct saved environment must share the Character's named metric bind frame and contain no foreign rig or curves" for row in terms)
    assert any(row.get("name")=="motion.compose-character-supplement" for row in terms)
    assert any(row.get("path")=="/nativeCharacterSource/bindingGeometryDigest" for row in terms)
    assert any(row.get("path")=="/nativeRetainedScene" for row in terms)
