"""Future independent D09 original depth and active GLB counterexamples."""
from copy import deepcopy
from hashlib import sha256
import json

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_depth_observation import observe_depth_reconstruction


def case(defect=None):
    captures=[]
    states={}
    for index,name in enumerate(("fit","heldout")):
        fit=name=="fit"
        width,height=(373,241) if fit else (1,1)
        n=width*height
        depth=.8 if fit else 1.2
        camera=[[400,0,320,0],[0,400,240,0],[0,0,1,0]] if fit else (
            [[-1,0,0,0],[0,1,0,0],[0,0,-1,2]] if defect!="same-side" else
            [[1,0,0,0],[0,1,0,0],[0,0,1,-1.6]])
        work="same" if defect=="leakage" else "work-"+name
        record={"schema":"asterion.depth-observations/1","imageOrigin":"top-left-pixel-centers",
            "depthConvention":"projective-denominator","lengthUnit":"m","frame":"world",
            "measurementState":"source-asserted-measured","calibration":{"original":True},
            "sourceGroup":"capture-"+name,"independentPartition":{"role":name,"sourceWork":work,"captureLineage":["lineage-"+name]},
            "width":width,"height":height,"projection":camera,"depth":[depth]*n,"valid":[True]*n,"sigma":[.01]*n}
        raw=json.dumps(record,separators=(",",":")).encode()
        step=f"depth:{index}" if fit else "depth"
        states[step]={"result":{"bytes":list(raw)},"observation":{"operation":"nativeResourceRead"}}
        pin=sha256(raw).hexdigest()
        captures.append({"step":step,"pointer":"/bytes","sha256":pin,"role":name,
                         "rays":[{"pixel":[372,240] if fit else [0,0],"component":"eyelet"}]})
    mesh={"actualPositions":[[-1.,-1.,.8],[1.,-1.,.8],[0.,1.,.8]],"actualIndices":[0,1,2],"node":0,"mode":4}
    decoded={"document":{"nodes":[{"name":"eyelet"},{"name":"decoy"}]},"poses":[{"primitives":[mesh]}]}
    if defect=="occluded":
        decoy=deepcopy(mesh)
        decoy["actualPositions"]=[[-1.,-1.,1.1],[1.,-1.,1.1],[0.,1.,1.1]]
        decoy["node"]=1
        decoded["poses"][0]["primitives"].append(decoy)
    return {"steps":states},decoded,{"frame":"world","captures":captures,"maximumBytes":2<<20,
        "maximumPixels":100_000,"maximumTriangles":4,"maximumRayTests":20,"sigmaLimit":2.}


def test_d09_backprojects_real_measured_original_and_uses_opposite_first_hit():
    original,decoded,truth=case()
    result=observe_depth_reconstruction(original,decoded,truth,Budget(1<<28,12_000_000,0))
    assert result["actualWorkedBackProjectionMetres"] == pytest.approx([.104,0.,.8],abs=1e-14)
    assert result["heldoutFirstHits"] == result["fitFirstHits"] == 1


@pytest.mark.parametrize("defect",("leakage","occluded","same-side","changed-bytes"))
def test_d09_rejects_relabelled_shifted_or_unobserved_original_support(defect):
    original,decoded,truth=case(defect)
    if defect=="changed-bytes":
        original["steps"]["depth"]["result"]["bytes"][0]=0
    with pytest.raises(OwnedFault):
        observe_depth_reconstruction(original,decoded,truth,Budget(1<<28,12_000_000,0))
