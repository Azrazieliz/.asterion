"""Future independent E03 readback fixtures; no production is qualified here."""
from copy import deepcopy
import json
from struct import pack

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.g11_clean_geometry import independently_observe_glb, native_geometry


SCOPE = {"maximumComponents": 2, "maximumVertices": 6, "maximumTriangles": 2}
VERTICES = [[0, 0, 0], [1, 0, 0], [0, 1, 0]]
FACES = [[0, 1, 2]]
AFFINE = [[1, 0, 0, 0.25], [0, 1, 0, -0.5], [0, 0, 1, 1], [0, 0, 0, 1]]
COLUMN = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.25, -0.5, 1, 1]


def fixture():
    native = {"components": [
        {"id": "Frame", "vertices": VERTICES, "triangles": FACES,
         "nodeTransform": {"schema": "asterion.native-component-trs/1", "translation": [5, 1, -3],
                           "rotation": [0, 0, 1, 0], "scale": [1, 3, 0.5]}},
        {"id": "Inlay", "vertices": VERTICES, "triangles": FACES,
         "parentComponent": "Frame", "transform": deepcopy(AFFINE), "matrixConvention": "row-major"},
    ]}
    binary = b"".join(pack("<3f", *vertex) for vertex in VERTICES) + pack("<3I", *FACES[0])
    presentation = [
        {"name": "Inlay", "mesh": 1, "matrix": COLUMN[:]},
        # Physically opposite quaternion signs express the same static rotation.
        {"name": "Frame", "mesh": 0, "translation": [5, 1, -3], "rotation": [0, 0, -1, 0],
         "scale": [1, 3, 0.5], "children": [0]},
    ]
    doc = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [1]}], "nodes": presentation,
           "meshes": [{"name": name, "primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}
                      for name in ("Frame", "Inlay")],
           "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                         {"bufferView": 1, "componentType": 5125, "count": 3, "type": "SCALAR"}],
           "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36},
                           {"buffer": 0, "byteOffset": 36, "byteLength": 12}],
           "buffers": [{"byteLength": len(binary)}]}
    return native, doc, binary


def portable(doc, binary):
    encoded = json.dumps(doc).encode()
    encoded += b" " * (-len(encoded) % 4)
    return (b"glTF" + pack("<IIII", 2, 28 + len(encoded) + len(binary), len(encoded), 0x4e4f534a) + encoded
            + pack("<II", len(binary), 0x004e4942) + binary)


def budget():
    return Budget(32 << 20, 1_000_000, 32 << 20)


@pytest.mark.parametrize("convention", ["row-major", "column-major"])
def test_independently_observed_rest_forest_proves_static_world_placement(convention):
    native, doc, binary = fixture()
    if convention == "column-major":
        native["components"][1]["matrixConvention"] = convention
        native["components"][1]["transform"] = [COLUMN[i:i+4] for i in range(0, 16, 4)]
    expected = native_geometry(native, SCOPE, budget())
    observed = independently_observe_glb(portable(doc, binary), expected, SCOPE, budget())
    assert observed["actualComponents"] == expected
    assert observed["componentRestPlacementEstablished"] is True
    assert observed["worldPlacementEstablished"] is True
    assert observed["materialAndRigEquivalenceEstablished"] is False


@pytest.mark.parametrize("substitution", ["parent", "ancestor", "translation", "affine", "skin", "morph"])
def test_same_local_triangles_do_not_excuse_world_placement_substitutions(substitution):
    native, doc, binary = fixture()
    expected = native_geometry(native, SCOPE, budget())
    if substitution == "parent":
        del doc["nodes"][1]["children"]
        doc["scenes"][0]["nodes"].append(0)
    elif substitution == "ancestor":
        doc["nodes"].append({"name": "Unobserved", "children": [1], "translation": [7, 0, 0]})
        doc["scenes"][0]["nodes"] = [2]
    elif substitution == "translation":
        doc["nodes"][1]["translation"][0] += 1
    elif substitution == "affine":
        doc["nodes"][0]["matrix"][12] += 1
    elif substitution == "skin":
        doc["nodes"][0]["skin"] = 0
    else:
        doc["meshes"][1]["weights"] = [1]
        doc["meshes"][1]["primitives"][0]["targets"] = [{"POSITION": 0}]
    with pytest.raises(OwnedFault):
        independently_observe_glb(portable(doc, binary), expected, SCOPE, budget())
