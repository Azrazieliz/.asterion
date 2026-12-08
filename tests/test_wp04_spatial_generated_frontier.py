"""Future native verification of generated spatial task frontier separation."""
import unittest

from asterion.knowledge_providers import C, Call, I, Program, R, V
from asterion.owned.spatial_animation_continuation_native import spatial_continuation
from test_knowledge_portable import PortableKnowledgeTests


class GeneratedSpatialFrontier(unittest.TestCase):
    _seed = PortableKnowledgeTests._seed
    _public = PortableKnowledgeTests._public
    setUp = PortableKnowledgeTests.setUp
    invoke = PortableKnowledgeTests.invoke
    write_fixture = PortableKnowledgeTests.write_fixture

    def test_generated_candidate_has_a_recoverable_native_solver_before_any_assessment(self):
        plan = {"extent": [4, 8, 8], "spatial_long_render": {"maximumFrames": 16, "maximumEncodedFrameBytes": 4096},
                "operation": "fixture/long-spatial", "mechanism_identity": "fixture", "request_defaults": {}}
        entries = {name: "fixture/" + name for name in (
            "mechanical_cycle_stage", "mechanical_step", "spatial_render", "spatial_frame_png",
            "spatial_frames_mov", "spatial_frames_ugoira", "spatial_frames_apng")}
        def fn(parameters, body):
            return {"parameters": parameters, "body": body}
        motion = {"periodic":False,"steps":[{"id":"one"},{"id":"two"}]}
        prepared = {"motion":motion,"initial":{"coordinates":[0.],"velocity":[0.]},
                    "collisionGeometry":{"scope":"fixture"},"receiverState":{"scope":"fixture"}}
        definitions = {
            "motion.validate":fn(["scene","motion"],V("motion")),
            "motion.prepare-receiver":fn(["scene","motion","sources"],C(prepared)),
            "motion.prepare-solve":fn(["scene","motion","sources"],C(None)),
            "motion.correction-proposal":fn(["scene","base","sources","search","iteration"],C(None)),
        }
        stages = spatial_continuation("fixture",plan,entries,definitions,C(None),2)["functions"]
        prefix = "spatialTask."
        names = {*definitions, prefix+"begin-generated-candidate", prefix+"retain-generated-assessment"}
        program = Program(R(result=Call(prefix+"begin-generated-candidate",I("/state"))),{key:stages[key] for key in names})
        initial = {"setup":{"scene":{"id":"fixture"},"motion":motion,"observations":[],"prior":None,"edit":None},
                   "search":None,"candidate":None,"failed":None}
        result = self.invoke(program,{"state":initial},["result"])["result"]
        self.assertIsNone(result["search"])
        self.assertEqual(result["candidate"]["work"]["frames"],[])
        self.assertEqual(result["candidate"]["work"]["planned"]["motion"]["steps"],motion["steps"])
        self.assertEqual(result["candidate"]["work"]["current"],prepared["initial"])
