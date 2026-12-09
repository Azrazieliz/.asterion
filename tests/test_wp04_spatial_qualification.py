"""Future real native independent G06 enrollment source contracts."""
import pytest

from asterion.owned.checkpoint19_worked_fixtures import numerical_references
from asterion.owned.contracts import OwnedFault
from asterion.owned.wp04_spatial_qualification import compile_spatial_qualification


def _obs(name):
    return {"observedStep":name,"pointer":"/result"}


def _query():
    return [{"request":{"method":"nativeQuery","operation":"get"}}]


def _invoke(name,**args):
    return [{"request":{"method":"nativeInvoke","operation":name,"inputs":args}}]


def _d09_case():
    stages=dict(depth=_query(),construct=_invoke("geometry.construct"),
                adverse=[{**_invoke("geometry.construct")[0],"expectedError":"E_EVIDENCE"}],
                reconstruct=_invoke("geometry.reconstruct",original=_obs("depth")))
    exports={name:dict(pointer="/result/glb") for name in ("constructed-glb","reconstructed-glb")}
    default=dict(mediaTypes=["model/gltf-binary"],maximumBytes=8<<20,maximumNodes=32,maximumVertices=1024,
                 maximumTriangles=2048,maximumPoses=2,maximumTexturePixels=128,includeGeometry=True,
                 uvGeometrySets=["TEXCOORD_0"])
    readers={name:{**default,"poses":[{}]} for name in exports}
    readers["reconstructed-glb"]["poses"]=[{},{"overrides":{"1":{"rotation":[0.,0.,.7071068,.7071068]}}}]
    truth=dict(wp04Geometry={"hinge":{"maximumDecodedPoseErrorMetres":1e-5,"minimumRealPinMovementMetres":.001}},
               wp04DepthReconstruction={"captures":[{"role":"heldout","sha256":"a"*64},
                                                   {"role":"fit","sha256":"b"*64}]},
               wp04HiddenDepthAlternatives={},wp04FEMFieldCrossing={},wp04D09BracketAdverse={},
               wp04SurfaceTopology={"constructed-glb":[{"uvSet":"TEXCOORD_0","eulerCharacteristic":0,
                    "uvSeams":[{"edgeCount":4}],
                    "thinSheet":{"maximumThicknessMetres":.001,"minimumProjectedAreaMetresSquared":.01}}]})
    return dict(stages=stages,exports=exports,readers=readers,truth=truth,
                equation_tolerances={key:.000001 for key in numerical_references("D09")},
                owner_policy={},max_input_bytes=32<<20)


def _d15_case():
    stages={"evidence":_query(),"reconstruct-motion":_invoke("creator.reconstruct-motion",original=_obs("evidence")),
            "sample-motion":_invoke("motion.sample-fields",fitted=_obs("reconstruct-motion")),
            "receiver":_query(),"retarget-motion":_invoke("motion.sample-fields",
                                                         sample=_obs("sample-motion"),receiver=_obs("receiver"))}
    truth={"wp04MotionAcquisition":{
        "fitViews":[{"sha256":"a"*64},{"sha256":"b"*64}],"heldoutViews":[{"sha256":"c"*64},{"sha256":"d"*64}],
        "maximumAngleError":.004,"maximumVelocityError":.005}}
    return dict(stages=stages,exports={},readers={},truth=truth,
                equation_tolerances={key:.000001 for key in numerical_references("D15")},
                owner_policy={},max_input_bytes=32<<20)


def test_d09_native_gate_binds_real_pose_uv_and_heldout_originals():
    enrollment=compile_spatial_qualification("D09",**_d09_case())
    specs={row["specification"]["metric"]:row["specification"] for row in enrollment["independent_measurements"]}
    assert len(specs)==8
    assert enrollment["truth"]["wp04SpatialAdmission"]["heldoutOriginals"]==["a"*64]
    assert specs["G06/D09/held_out_views"]["checks"][1]["actual"].endswith("/independentlyVerifiedHeldoutOriginals")
    assert any("actualThicknessMetres" in p["actual"] for p in specs["G06/D09/thin_surfaces"]["checks"])
    case=_d09_case()
    case["readers"]["constructed-glb"]["uvGeometrySets"]=[]
    with pytest.raises(OwnedFault,match="actual comparison UV coords"):
        compile_spatial_qualification("D09",**case)


def test_d15_native_gate_has_no_source_reuse_or_unearned_complete_k06_scope():
    enrollment=compile_spatial_qualification("D15",**_d15_case())
    assert len(enrollment["independent_measurements"])==5
    gates=[row["specification"] for row in enrollment["independent_measurements"]
           if row["specification"]["metric"]=="G06/D15/new_rig_motion"]
    assert gates[0]["checks"][1]["truth"]=="/wp04SpatialAdmission/heldout"
    case=_d15_case()
    case["truth"]["wp04MotionAcquisition"]["heldoutViews"][0]["sha256"]="a"*64
    with pytest.raises(OwnedFault,match="independently withheld"):
        compile_spatial_qualification("D15",**case)
