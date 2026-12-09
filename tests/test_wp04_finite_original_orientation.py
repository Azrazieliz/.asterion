"""Future signed original multi-axis K06/K01 replay; assertion source only."""
import json
import math
import os
from pathlib import Path

from asterion.native_host import NativeLibrary
from asterion.owned.conformance import rational
from asterion.owned.contracts import OwnedFault
from asterion.owned.independent_glb import IndependentGLB


def _quaternion_error(a,b):
    joint_dot=abs(sum(x*y for x,y in zip(a,b,strict=True)))
    return 2*math.acos(min(1.,joint_dot/(math.hypot(*a)*math.hypot(*b))))


def test_future_actual_original_orientation_reaches_owned_joint_and_portable_pose():
    """Only a later separately authorized phase may supply and execute the fixture."""
    from hashlib import sha256
    from asterion.owned.contracts import Budget
    from asterion.owned.conformance import reserved

    path=os.environ.get("ASTERION_WP04_FINITE_ORIGINAL_ORIENTATION_CASE")
    if not path:
        raise OwnedFault("unacquired_acceptance_case","Enroll actual signed K01/K06 and disjoint original K06 fit, selection and independent playback sources.")
    case=json.loads(Path(path).read_text(encoding="utf-8"))
    assert case["schema"]=="asterion.wp04.original-native-orientation-playback/1"
    assert {"product_execution","independent_evaluation"}<=set(case["phaseGrants"])
    target=case["originalJoint"]
    library=NativeLibrary(case["nativeLibrary"])
    inputs=dict(case["ordinaryInputs"],includeAnimatedGlb=True,playback="once")
    source={**case["files"]}
    assert len({row["namespace"] for row in source.values()})==3
    assert inputs["nativeScene"] is None and inputs["retainedSceneSource"] is None
    budget=Budget(**case["observationBudget"])
    glb_limit=case["maximumGlbBytes"]
    with library.open(source["animation"]["path"],**source["animation"]["opening"]) as session:
        for role,field in (("motion","finiteMotionSource"),("character","nativeCharacterScene")):
            attach=case["attachments"][role]
            assert attach["method"]=="clipAttach" and attach["namespace"]==source[role]["namespace"] and attach["revision"]==source[role]["revision"]
            granted=session.request(attach)
            inputs[field]={**case["offers"][role],
                **{k:granted[k] for k in ("namespace","revision","lease","lease_epoch","generation")}}
        outcome=session.request({"method":"nativeInvoke","namespace":source["animation"]["namespace"],
            "revision":source["animation"]["revision"],"operation":case["operation"],"inputs":inputs})["result"]
        construction,=tuple(row["payload"] for row in outcome["objects"] if row["id"]==outcome["construction"])
        assert construction["motionInterpretation"]=="kinematic-observed-local-joint-orientation"
        assert construction["characterSource"]["rigCatalogDigest"]==case["originalRigCatalogDigest"]
        lane,=construction["scene"]["timeline"]["channels"]
        assert lane["nativeBinding"]=="observed-local-orientation-skin"
        assert lane["target"]=={"kind":"joint","id":target}
        for sample,expected in zip(lane["samples"],case["independentOrientationAtKnots"],strict=True):
            assert _quaternion_error(sample,expected)<=case["maximumOrientationErrorRadians"]
        # The independently observed rotations vary on nonparallel axes,
        # ruling out a one-axis hinge dressed up as a quaternion contract.
        spread=case["independentlyObservedAxisCrossMagnitude"]
        assert len(spread)>=2 and max(spread)>0.1
        artifact,=tuple(row for row in outcome["artifacts"] if row["mime"]=="model/gltf-binary")
        raw=artifact["bytes"]
        raw=raw["nativeBytes"] if isinstance(raw,dict) else raw
        assert len(raw)<=glb_limit
        with reserved(budget,len(raw)*2+65536):
            raw=bytes(raw)
            assert sha256(raw).hexdigest()==artifact["sha256"]
            with IndependentGLB(raw,budget,**case["glbReaderLimits"]) as observer:
                rig=observer.document["nodes"]
                heldout=case["independentObservedPoses"]
                native_times={rational(t) for t in construction["scene"]["timeline"]["times"]}
                assert len(heldout)>=3 and any(rational(p["time"]) not in native_times for p in heldout)
                for item in heldout:
                    posed=observer.pose(animation=0,time=float(rational(item["time"])),include_geometry=True)
                    mesh,=tuple(p for p in posed["primitives"] if rig[p["node"]]["name"]==item["component"]
                        and p["primitive"]==item["primitive"])
                    assert mesh["skinJoints"]>0
                    assert math.dist(mesh["actualPositions"][item["vertexOrdinal"]],
                        item["separatelyMeasuredPositionMetres"])<=case["maximumWorldErrorMetres"]
