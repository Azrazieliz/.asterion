"""Future native-closure regressions; never an artistic acceptance substitute.

Run only in the separately authorized execution/validation phase, against the
explicitly installed source-built native library. The fixtures are authored
mathematical counterexamples, not acquired Character/Methodology intelligence.
No learned checkpoint is initialized or substituted by these tests.
"""
import math
import os
import tempfile
import unittest
import uuid
from copy import deepcopy
from pathlib import Path

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import Budget
from asterion.owned.creator import WorkItem
from asterion.knowledge_providers import (
    Assembly, Program, C, V, I, G, R, Q, Call,
    ordinary_contract, compile_character_fit, compile_character_deform, compile_character_graph_match,
    compile_motion, motion_program_functions, compile_methodology_population,
    compile_knowledge_reconciliation,
)
from asterion.knowledge_scene import scene_math, compile_solver, compile_theme_construction


class PortableKnowledgeTests(unittest.TestCase):
    # Published Ed25519 test-vector material, exclusively for local test files.
    # It is never a user credential or a production authority.
    _seed = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    _public = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"

    def setUp(self):
        self.assertIn("ASTERION_NATIVE_LIBRARY", os.environ,
            "The authorized validation environment must provide its actual built native library; missing execution is not a pass.")
        self.library = NativeLibrary(os.environ["ASTERION_NATIVE_LIBRARY"])
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.namespace = str(uuid.uuid4())
        key = self.root / "test-signing-key"
        key.write_bytes(self._seed)
        self.key = key
        item = WorkItem("authored-native-regression", "K07", "original", None, (), self.namespace,
            "local-test-fixture", ("native-mathematical-regression",), {"export_policy": {}, "maximum_input_bytes": 32 << 20}, 7)
        self.assembly = Assembly(item, Budget(512 << 20, 1_000_000_000, 512 << 20), self.namespace)
        self.profile_id = self.assembly.identity("asterion.profile")

    def invoke(self, program, inputs, outputs, *, data=None, setup=None):
        if setup:
            setup(self.assembly)
        self.assembly.program("regression", program, ordinary_contract("regression", "law", inputs.keys(), outputs))
        path, trust = self.write_fixture(data)
        with self.library.open(path, trustedKeys=trust) as session:
            return session.request({"method": "nativeInvoke", "operation": "regression", "inputs": inputs})["result"]

    def write_fixture(self, data=None):
        self.assembly.object("asterion.profile", "asterion:profile", {"content": {}, "data": data or {}, "operations": self.assembly.operations})
        native = self.assembly.finish()
        exports = {**native["exports"], "asterion.profile": {"object": self.profile_id,
            "contract": ordinary_contract("regression", "profile", [], ["native"]), "policy": {},
            "closureRoots": [{"table": "objects", "id": self.profile_id}]}}
        path = self.root / "mathematical-regression.asterion"
        trust = {self.namespace: [self._public]}
        self.library.construct({"construct": True, "edit": True, "path": str(path), "namespace": self.namespace,
            "profile": "K07", "signingKeyFile": str(self.key), "trustedKeys": trust,
            "records": native["records"], "chunks": native["chunks"], "exports": exports,
            "ownedRoots": native["ownedRoots"], "evidenceRoots": [], "validationReceipts": []})
        return path, trust

    def test_calibrated_native_landmarks_recover_actual_position(self):
        cameras = [[[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]],
                   [[1, 0, 0, -1], [0, 1, 0, 0], [0, 0, 1, 0]]]
        observations = [{"feature": "authored-point", "projection": camera, "pixel": pixel,
            "frame": "calibrated-world", "sigmaPixels": 0.1, "depthSign": 1,
            "visibility": "visible", "evidence": {"revision": f"authored-view-{index}"}}
            for index, (camera, pixel) in enumerate(zip(cameras, ([0.2, 0.4], [0.0, 0.4])))]
        result = self.invoke(compile_character_fit(), {"observations": observations, "iterations": 8,
            "tolerance": 1e-10, "robustThreshold": 2.5}, ["features", "scope", "canonicalMutation", "hiddenFeaturesInferred"])
        for actual, expected in zip(result["features"][0]["position"], (1, 2, 5)):
            self.assertAlmostEqual(actual, expected, places=8)
        self.assertFalse(result["canonicalMutation"])
        self.assertFalse(result["hiddenFeaturesInferred"])

    def test_underobserved_native_feature_remains_unknown(self):
        result = self.invoke(compile_character_fit(), {"observations": [{"feature": "hidden",
            "visibility": "occluded", "evidence": {"revision": "authored-occlusion"}}],
            "iterations": 8, "tolerance": 1e-10, "robustThreshold": 2.5},
            ["features", "scope", "canonicalMutation", "hiddenFeaturesInferred"])
        self.assertEqual(result["features"][0]["state"], "underdetermined")
        self.assertNotIn("position", result["features"][0])

    def test_owned_skinning_preserves_bind_geometry_and_updates_surface_and_anchor(self):
        mesh_id = self.assembly.identity("body")
        bind = {"vertices": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "faces": [[0, 1, 2]],
            "vertexFaces": [[0], [0], [0]], "frame": "body-local",
            "skinWeights": [[{"joint": "root", "weight": 1.0}] for _ in range(3)]}
        correspondence = {"feature": "authored-anchor", "representation": mesh_id,
            "locator": {"kind": "triangle-barycentric", "triangle": 0, "barycentric": [0.5, 0.25, 0.25]}}
        result = self.invoke(compile_character_deform(self.profile_id), {"mesh": mesh_id, "frame": "body-local",
            "transforms": {"root": [[1.0, 0.0, 0.0, 2.0], [0.0, 1.0, 0.0, 3.0], [0.0, 0.0, 1.0, 4.0], [0.0, 0.0, 0.0, 1.0]]}},
            ["mesh", "native", "anchors", "scope", "receiverModified"],
            data={"character": {"correspondences": [correspondence]}},
            setup=lambda assembly: assembly.object("body", "native:mesh", bind))
        self.assertEqual(bind["vertices"][0], [0, 0, 0])
        self.assertEqual(result["native"]["vertices"][0], [2, 3, 4])
        self.assertEqual(result["native"]["normals"], [[0, 0, 1]] * 3)
        self.assertEqual(result["anchors"][0]["position"], [2.25, 3.25, 4])
        self.assertFalse(result["receiverModified"])

    def _graph_inputs(self, maximum_work):
        def node(value):
            return {"role": "measured-joint", "quantities": {"local/position": {
                "value": value, "uncertainty": 1.0, "units": "m", "frame": "authored-world", "status": "known"}}}
        canonical = {"nodes": {"u": node(0.0), "v": node(1.0)},
            "relations": {"edge": {"type": "supports", "ports": {"from": "v", "to": "u"}}},
            "closedRelationTypes": ["supports"]}
        inputs = {"observed": {"nodes": {"a": node(0.0), "b": node(1.0)},
            "relations": {"observed-edge": {"type": "supports", "ports": {"from": "a", "to": "b"}}}},
            "unmatchedCost": 5.0, "relationMismatchCost": 10.0, "unmatchedRelationCost": 0.0,
            "maximumSearchWork": maximum_work, "maximumFrontierStates": 32}
        return canonical, inputs

    def _graph_result(self, maximum_work):
        graph, inputs = self._graph_inputs(maximum_work)
        return self.invoke(compile_character_graph_match(self.profile_id), inputs,
            ["assignments", "relations", "unaryLowerBound", "bestCost", "costBounds", "exactCost", "searchWork", "unexpandedStates", "state", "identityEstablished",
             "equivalentMappingsEnumerated", "globalOptimumWithinTolerance", "numericTolerance", "completeness", "resourceLimit", "continuation", "source", "receiverModified"],
            data={"character": {"graph": graph}})

    def test_owned_graph_relation_changes_the_unary_best_correspondence(self):
        result = self._graph_result(200)
        self.assertEqual({row["observed"]: row["canonical"] for row in result["assignments"]}, {"a": "v", "b": "u"})
        self.assertEqual(result["bestCost"], 2.0)
        self.assertEqual(result["unaryLowerBound"], 0.0)
        self.assertTrue(result["globalOptimumWithinTolerance"])
        self.assertFalse(result["identityEstablished"])
        self.assertIsNone(result["continuation"])

    def test_owned_graph_bounded_search_preserves_unaccepted_frontier(self):
        result = self._graph_result(1)
        self.assertFalse(result["globalOptimumWithinTolerance"])
        self.assertEqual(result["state"], "bounded-partial-correspondence")
        self.assertGreater(result["unexpandedStates"], 0)
        self.assertEqual(result["continuation"]["coverage"], "requires-authorized-pinned-task-state")

    def test_graph_task_rejects_caller_asserted_checkpoint_authority(self):
        graph, request = self._graph_inputs(1)
        mechanism = self.assembly.identity("mechanism/regression")
        with self.assertRaisesRegex(Exception, "(?i)task"):
            self.invoke(compile_character_graph_match(self.profile_id, task_operation=mechanism),
                {"protocol": "asterion.continuation/1", "request": request, "context": {}, "task": {"id": "caller-assertion", "stage": 1},
                 "nativeState": {"authenticated": True}, "continuation": {"authenticated": True, "frontier": []},
                 "streams": {}, "artifacts": {}, "operationSeed": 7},
                ["protocol", "status", "phase", "nativeState", "continuation", "retainedArtifacts"], data={"character": {"graph": graph}})

    def test_motion_phase_is_read_from_actual_revision(self):
        original = {"drivers": {"hair": {"target": "hair-region", "effect": "displacement", "frame": "art", "units": "px",
            "basis": "harmonic", "period": [2, 1], "phase": 0.0, "offset": [0.0], "harmonics": [{"order": 1, "sin": [6.0], "cos": [0.0]}]}}}
        updated = deepcopy(original)
        updated["drivers"]["hair"]["phase"] = 0.25
        result = self.invoke(compile_motion(original, self.profile_id), {"time": 0.0},
            ["time", "drivers", "scope", "receiverModified"], data={"motion": updated})
        self.assertAlmostEqual(result["drivers"][0]["value"][0], 6.0, places=9)
        self.assertAlmostEqual(result["drivers"][0]["derivative"][0], 0.0, places=9)

    def test_periodic_force_and_contact_keep_distinct_units_in_one_solve(self):
        system = {"rest": [0.0], "mass": [[1.0]], "damping": [[0.4]], "stiffness": [[20.0]],
            "stateUnits": "m", "forceUnits": "N", "frame": "world", "authority": self.namespace, "residualTolerance": 1e-7}
        drivers = [{"target": "panel", "effect": effect, "frame": "world", "units": units, "basis": "harmonic",
            "period": [2, 1], "offset": [0.0], "harmonics": [{"order": 1, "sin": [amplitude], "cos": [0.0]}]}
            for effect, units, amplitude in (("force", "N", 1.0), ("hard-contact", "m", 0.1))]
        program = Program(R(solution=Call("motion.periodic-response", I("/system"), I("/drivers"), I("/frames"), I("/duration"))), motion_program_functions())
        result = self.invoke(program, {"system": system, "drivers": drivers, "frames": 15, "duration": 2.0}, ["solution"])["solution"]
        self.assertEqual(result["state"], "periodic-boundary-solved")
        self.assertEqual(len(result["trajectory"]), 15)
        for index, sample in enumerate(result["trajectory"]):
            self.assertAlmostEqual(sample["value"][0], 0.1 * math.sin(math.tau * index / 15), places=8)
        self.assertGreater(max(abs(row["contactReaction"][0]) for row in result["trajectory"]), 0.01)

    def test_population_pairwise_difference_does_not_replace_whole_population_coverage(self):
        method = {"differentiation": {"minimumDistance": 0.1, "descriptors": {
            "torso": {"path": "/torso", "metric": "categorical", "weight": 1.0, "minimumDistinct": 3},
            "silhouette": {"path": "/silhouette", "metric": "categorical", "weight": 1.0, "minimumDistinct": 3}}}}
        candidates = [{"native": {"torso": "same-actual-structure", "silhouette": f"different-{index}"},
            "validation": {"valid": True}, "integrationEvidence": {"valid": True}} for index in range(3)]
        result = self.invoke(compile_methodology_population(method), {"candidates": candidates, "requested": 3},
            ["state", "pairs", "dimensions", "failures", "accepted", "artisticDifferentiation"])
        self.assertEqual(len(result["pairs"]), 3)
        self.assertTrue(all(row["state"] == "distinct-under-native-metric" for row in result["pairs"]))
        self.assertEqual(result["state"], "incomplete")
        self.assertTrue(any(row.get("descriptor") == "torso" for row in result["failures"]))
        self.assertFalse(result["accepted"])

    def test_theme_projective_camera_and_actual_light_ratio_match_analytic_observations(self):
        camera = [[1.2, 0.0, 0.0, 0.0], [0.0, 1.2, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
        result = self.invoke(Program(R(
            giver=Call("scene.project", C(camera), C([-1.0, 0.0, 3.0]), C(1), C(0.1)),
            receiver=Call("scene.project", C(camera), C([1.0, 0.0, 3.0]), C(1), C(0.1)),
            key=Call("scene.illuminance", C([0.0, 0.0, 2.0]), C([0.0, 0.0, 0.0]), C([0.0, 0.0, 1.0]), C(80.0)),
            fill=Call("scene.illuminance", C([0.0, 0.0, 2.0]), C([0.0, 0.0, 0.0]), C([0.0, 0.0, 1.0]), C(40.0))), scene_math()), {},
            ["giver", "receiver", "key", "fill"])
        self.assertAlmostEqual(result["giver"]["screen"][0], -0.4)
        self.assertAlmostEqual(result["receiver"]["screen"][0], 0.4)
        self.assertAlmostEqual(result["key"] / result["fill"], 2.0)
        self.assertEqual(result["giver"]["depthResidual"], 0.0)

    def test_theme_visibility_handles_actual_crossing_and_distant_coplanar_geometry(self):
        origin, target = C([0.0, 0.0, 0.0]), C([0.0, 0.0, 2.0])
        hit = lambda triangle: Call("scene.ray-obstructed", origin, target, C(triangle), C(1e-12), C(1e-12), C(1e-12), C(0.0), C(1.0))
        result = self.invoke(Program(R(
            crossing=hit([[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [0.0, 1.0, 1.0]]),
            coplanarCrossing=hit([[-1.0, 0.0, 0.5], [1.0, 0.0, 0.5], [0.0, 0.0, 1.5]]),
            coplanarSeparate=hit([[5.0, 0.0, 0.5], [7.0, 0.0, 0.5], [6.0, 0.0, 1.5]])), scene_math()), {},
            ["crossing", "coplanarCrossing", "coplanarSeparate"])
        self.assertTrue(result["crossing"])
        self.assertTrue(result["coplanarCrossing"])
        self.assertFalse(result["coplanarSeparate"])

    def test_theme_soft_improvement_cannot_erase_a_hard_contact(self):
        construction = {"variables": {"x": {"units": "m", "frame": "authored-world", "minimum": -3.0, "maximum": 3.0,
            "step": 0.01, "initial": C(0.0)}}, "constraints": {},
            "solver": {"iterations": 24, "lineSearchSteps": 16, "damping": 1e-6, "stepTolerance": 1e-12},
            "materialize": R(position=V("values"))}
        for identity, target, obligation in (("hard-contact", 1.0, "mandatory"), ("soft-staging", -2.0, "preferred")):
            construction["constraints"][identity] = {"kind": "vector-equality", "obligation": obligation,
                "authority": self.namespace, "scope": "authored-contact", "units": "m", "frame": "authored-world",
                "scale": 1.0, "tolerance": 1e-8, "weight": 1.0,
                "left": {"vector": [{"variable": "x"}]}, "right": {"value": [target]}}
        functions = scene_math()
        compile_solver("contact", construction, functions)
        result = self.invoke(Program(R(solution=Call("contact/solve", C({"native": {}}), C({}))), functions), {}, ["solution"])["solution"]
        self.assertTrue(result["verification"]["hardValid"])
        self.assertLessEqual(abs(result["parameters"]["x"] - 1.0), 1e-8)
        self.assertGreater(result["verification"]["softCost"], 8.9)
        self.assertFalse(result["globalInfeasibilityProved"])

    def _theme_branch_fixture(self):
        metadata = {"obligation": "mandatory", "authority": self.namespace, "scope": "authored-attention"}
        construction = {
            "initial": C({"relations": {}}), "slots": {"partition": {"minimum": 1, "maximum": 1, "nativeType": "native:partition", "dependencies": [],
                "candidates": C([{"id": "blocked", "nativeType": "native:partition", "object": "partition-blocked", "authority": self.namespace,
                    "triangles": [[[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [0.0, 1.0, 1.0]]]},
                    {"id": "clear", "nativeType": "native:partition", "object": "partition-clear", "authority": self.namespace,
                    "triangles": [[[4.0, -1.0, 1.0], [6.0, -1.0, 1.0], [5.0, 1.0, 1.0]]]}])}},
            "productions": {"place-partition": {"slot": "partition", "guard": C(True), "apply": R(relations=C({}), triangles=G(V("candidate"), "/triangles"))}},
            "variables": {}, "constraints": {"attention-ray": {**metadata, "kind": "ray-visibility", "units": "boolean-obstruction", "frame": "authored-world",
                "scale": 1.0, "tolerance": 0.0, "weight": 1.0, "origin": {"value": [0.0, 0.0, 0.0]}, "target": {"value": [0.0, 0.0, 2.0]},
                "triangles": {"expression": G(V("state"), "/native/triangles")}, "determinantTolerance": 1e-12, "planeTolerance": 1e-12,
                "barycentricTolerance": 1e-12, "startFraction": 0.0, "endFraction": 1.0}},
            "ruleBindings": {"unobstructed-attention": ["attention-ray"]},
            "solver": {"iterations": 2, "lineSearchSteps": 2, "damping": 1e-4, "stepTolerance": 0.0},
            "materialize": G(V("state"), "/native"), "authorityChecks": {},
            "support": {"rootRoles": [], "requiredRoles": [], "relations": [], "scope": "authored-noncontact-ray-case"}}
        theme = {"authority": self.namespace, "shared": {"rules": {"unobstructed-attention": metadata}},
            "versions": {"authored": {"identity": {"title": "Authored geometric counterexample"}, "construction": construction}}}
        request = {"version": "authored", "context": {}, "seed": 7, "maximumBranches": 32, "maximumSolutions": 2, "maximumFrontierStates": 16}
        outputs = ["version", "solutions", "unresolved", "rejected", "explored", "remainingBranches", "completeDiscreteSearch", "requestedSolutionsReached",
            "globalContinuousInfeasibilityProved", "state", "source", "receiverModified", "resourceLimit", "continuation", "requiredAcceptance"]
        return theme, request, outputs

    def test_theme_retries_an_actual_structural_branch_after_hard_visibility_failure(self):
        theme, request, outputs = self._theme_branch_fixture()
        result = self.invoke(compile_theme_construction(theme, self.profile_id), request, outputs, data={"theme": theme})
        self.assertEqual(len(result["solutions"]), 1)
        self.assertEqual(result["solutions"][0]["bindings"]["partition"][0]["candidate"]["id"], "clear")
        self.assertEqual(len(result["unresolved"]), 1)
        self.assertTrue(result["completeDiscreteSearch"])
        self.assertFalse(result["globalContinuousInfeasibilityProved"])
        self.assertFalse(result["receiverModified"])

    def test_theme_stale_compiled_rule_cannot_be_relabelled_as_current_knowledge(self):
        theme, request, outputs = self._theme_branch_fixture()
        program = compile_theme_construction(theme, self.profile_id)
        changed = deepcopy(theme)
        changed["shared"]["rules"]["unobstructed-attention"]["scope"] = "different-canonical-scope"
        with self.assertRaisesRegex(Exception, "Theme-construction-closure-must-match"):
            self.invoke(program, request, outputs, data={"theme": changed})

    def test_staged_candidate_executes_its_changed_program_before_activation(self):
        old_program = Program(R(complete=C(True), valid=C(True), candidate=I("/candidate")))
        self.assembly.program("coherence", old_program, ordinary_contract("regression", "coherence", ["before", "candidate", "affected"], ["complete", "valid", "candidate"]))
        data = {"mandatoryReconciliation": ["coherence"],
            "taxonomy": {"families": {"authored-kind": {"role": "mathematical-regression"}}, "terms": {"authored-term": {"family": "authored-kind"}},
                "candidates": {"authored-entry": {"canonical": {"authored-kind": "authored-term"}, "authority": self.namespace}}}}
        path, trust = self.write_fixture(data)
        program_id = self.assembly.identity("program/coherence")
        with self.library.open(path, trustedKeys=trust, edit=True, signingKeyFile=str(self.key)) as session:
            original_revision = session.request({"method": "capabilities"})["revision"]
            old_result = session.request({"method": "nativeInvoke", "operation": "coherence", "inputs": {"before": {}, "candidate": {}, "affected": []}})["result"]
            self.assertTrue(old_result["valid"])
            patch = {"namespace": self.namespace, "expected_revision": original_revision,
                "targets": [{"kind": "objects", "id": program_id, "pointer": "/payload", "expected": old_program,
                    "replacement": Program(R(complete=C(True), valid=C(False), candidate=I("/candidate"))), "authority": self.namespace, "evidence": []}],
                "preconditions": [], "protected": {}, "reconciliation": ["coherence"], "effects": ["canonical"],
                "retention": "local-test-fixture", "interpreted_intent": "Authored regression: reject the candidate's actual changed validator"}
            with self.assertRaisesRegex(Exception, "changed native program failed its staged coherence"):
                session.request({"method": "nativeStagePatch", "patch": patch})
            self.assertEqual(session.request({"method": "capabilities"})["revision"], original_revision)
            current = session.request({"method": "nativeQuery", "operation": "get", "kind": "objects", "id": program_id,
                "revision": original_revision, "limit": 1})
            self.assertEqual(current["records"][0]["payload"], old_program)


if __name__ == "__main__":
    unittest.main()
