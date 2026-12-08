"""Future actual-incidence regressions; no Character competence claim."""
from copy import deepcopy
import unittest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.knowledge_character_isolation import isolate_descriptor, remap_correspondences


class IndependentElementIncidence(unittest.TestCase):
    def budget(self):
        return Budget(16 << 20, 1_000_000, 16 << 20)

    def source(self):
        return {"native":{"vertices":[[0,0,0],[1,0,0],[0,1,0],[3,0,0],[4,0,0],[3,1,0]],
            "faces":[[0,1,2],[3,4,5]],"faceOwnership":[["body"],["coat"]],"frame":"authored","units":"m"},
            "resource":"original-body-and-coat","path":"original.glb","bytesData":b"authored source marker","mime":"model/gltf-binary"}

    def test_isolation_removes_original_resource_and_preserves_shape_and_intrinsic_incidence(self):
        source=self.source();before=deepcopy(source)
        result,witness=isolate_descriptor(source,"coat","clothing/coat/3d",self.budget())
        self.assertEqual(source,before)
        self.assertEqual(result["native"]["vertices"],source["native"]["vertices"][3:])
        self.assertEqual(result["native"]["faces"],[[0,1,2]])
        self.assertFalse(set(result)&{"resource","path","bytesData","mime"})
        character={"correspondences":[{"representation":"clothing/coat/3d","locator":{"kind":"triangle-barycentric","triangle":1,"barycentric":[.25,.25,.5]}}],
            "articulation":{"rules":{"stretch":{"representation":"clothing/coat/3d","kind":"vertex-distance","left":{"kind":"mesh-vertex","vertex":3},"right":{"kind":"mesh-vertex","vertex":5}},
                "orientation":{"representation":"clothing/coat/3d","kind":"triangle-orientation","triangles":[1]}}},
            "nativeShape":{"models":{"coat":{"representation":"clothing/coat/3d","baseNative":deepcopy(source["native"]),"modes":{"size":{"deltas":[[i,0,0] for i in range(6)]}}}}}}
        remap_correspondences(character,"clothing/coat/3d",witness)
        self.assertEqual(character["correspondences"][0]["locator"]["triangle"],0)
        self.assertEqual(character["articulation"]["rules"]["stretch"]["right"]["vertex"],2)
        self.assertEqual(character["articulation"]["rules"]["orientation"]["triangles"],[0])
        self.assertEqual(character["nativeShape"]["models"]["coat"]["modes"]["size"]["deltas"],[[3,0,0],[4,0,0],[5,0,0]])
        self.assertEqual(character["nativeShape"]["models"]["coat"]["baseNative"]["faces"],[[0,1,2]])

    def test_material_appearance_and_persistent_indices_keep_face_and_vertex_incidence(self):
        source=self.source()
        native=source["native"]
        native.update(faceLabels=["body","hem"],faceMaterials=["body-material","cloth-material"],
                      topologyVertices=[20,21,22,10,11,12],
                      texcoords={"1":[[i,0] for i in range(6)]},
                      colors={"0":[[i/6,0,0,1] for i in range(6)]})
        result,_=isolate_descriptor(source,"coat","coat",self.budget())
        actual=result["native"]
        self.assertEqual(actual["faceLabels"],["hem"])
        self.assertEqual(actual["faceMaterials"],["cloth-material"])
        self.assertEqual(actual["topologyVertices"],[10,11,12])
        self.assertEqual(actual["texcoords"]["1"],[[3,0],[4,0],[5,0]])
        self.assertEqual(actual["colors"]["0"],native["colors"]["0"][3:])
        native["faceMaterials"].pop()
        with self.assertRaises(OwnedFault):
            isolate_descriptor(source,"coat","coat",self.budget())

    def test_shared_body_primitive_and_removed_intrinsic_reference_are_unresolved(self):
        source=self.source();source["native"]["faceOwnership"][1]=["body","coat"]
        with self.assertRaises(OwnedFault):isolate_descriptor(source,"coat","coat",self.budget())
        _,witness=isolate_descriptor(self.source(),"coat","coat",self.budget())
        with self.assertRaises(OwnedFault):remap_correspondences({"correspondences":[{"representation":"coat","locator":{"kind":"mesh-vertex","vertex":0}}]},"coat",witness)

    def test_drawing_study_and_correspondence_retain_the_selected_actual_path(self):
        native={"width":12,"height":12,"paths":[{"id":"body","owners":["body"],"points":[[0,0],[1,1]]},
            {"id":"coat","owners":["coat"],"points":[[4,0],[5,1]]}]}
        result,witness=isolate_descriptor({"native":native},"coat","coat/2d",self.budget())
        character={"correspondences":[{"representation":"coat/2d","locator":{"kind":"path-point","path":"/paths/1","id":"coat","index":1}}],
            "nativeStudies":{"models":{"contour":{"representation":"coat/2d","paths":[{"pointer":"/paths/1","id":"coat"}],
                "anchors":{"edge":{"locator":{"kind":"path-point","path":"/paths/1","id":"coat","index":0}}}}}}}
        remap_correspondences(character,"coat/2d",witness)
        self.assertEqual(result["native"]["paths"][0]["id"],"coat")
        self.assertEqual(character["correspondences"][0]["locator"]["path"],"/paths/0")
        self.assertEqual(character["nativeStudies"]["models"]["contour"]["anchors"]["edge"]["locator"]["path"],"/paths/0")

    def test_occluded_mixed_raster_cannot_be_misrepresented_as_separate_foreground(self):
        native={"sampleDomain":"signed-unit","pixels":{"shape":[1,4,1,2],"values":[1.,0.,0.,1.,0.,0.,1.,1.]},"pixelOwnership":[["body","coat"],["coat"]]}
        with self.assertRaises(OwnedFault):isolate_descriptor({"native":native},"coat","coat/2d",self.budget())
        native["pixelOwnership"][0]=["body"]
        result,_=isolate_descriptor({"native":native},"coat","coat/2d",self.budget())
        self.assertEqual(result["native"]["pixels"]["values"][6],-1.)
        self.assertEqual(result["native"]["pixels"]["values"][7],1.)
