"""Future native acceptance for exact E04 channel/clock/region compositing."""
import unittest

from asterion.knowledge_providers import Call, I, Program, R
from test_knowledge_portable import PortableKnowledgeTests


class NativeAnimationCorrection(unittest.TestCase):
    _seed = PortableKnowledgeTests._seed
    _public = PortableKnowledgeTests._public
    setUp = PortableKnowledgeTests.setUp
    write_fixture = PortableKnowledgeTests.write_fixture
    invoke = PortableKnowledgeTests.invoke

    def test_only_selected_time_and_pixel_change_in_every_channel(self):
        shape = [1, 2, 3, 1, 3]
        original = list(range(18))
        proposal = [100 + x for x in original]
        inputs = {"proposed":{"shape":shape,"values":proposal}, "previous":{"shape":shape,"values":original},
            "firstFrame":1,"lastFrameExclusive":2,
            "region":{"shape":[1,3],"values":[False,True,True]},
            "earlierEditable":[True,True,False], "currentEditable":None, "protection":None}
        program = Program(R(result={"op":"media.splice-animation","request":I()}))
        outcome = self.invoke(program,inputs,["result"])["result"]
        expected = list(original)
        for index in (4, 13):
            expected[index] = proposal[index]
        self.assertEqual(outcome, {"media":{"shape":shape, "values":expected}, "editable":[True,True,False]})

    def test_explicit_repeat_does_not_substitute_for_observed_closure(self):
        from asterion.owned.animation_exports import playback_functions
        program = Program(R(playback=Call("animation.loop",I("/choice"),I("/closed"))),playback_functions())
        def play(choice, closed):
            return self.invoke(program,{"choice":choice,"closed":closed},["playback"])["playback"]["repeat"]
        self.assertFalse(play("auto",False))
        self.assertTrue(play("auto",True))
        self.assertFalse(play("once",True))
        with self.assertRaisesRegex(Exception,"explicit-loop-requires-observed-native-closure"):
            play("repeat",False)

    def test_motion_bound_appearance_is_observed_without_splicing_after_verification(self):
        shape=[1,1,2,1,2]
        request={"proposed":{"shape":shape,"values":[0,0,9,0]}, "previous":{"shape":shape,"values":[0,0,0,0]},
            "firstFrame":1,"lastFrameExclusive":2,"observeOnly":True,
            "region":{"shape":[1,2],"values":[True,False]}, "earlierEditable":None,"currentEditable":None,"protection":None}
        program=Program(R(result={"op":"media.splice-animation","request":I()}))
        self.assertEqual(self.invoke(program,request,["result"])["result"]["media"],request["proposed"])
        request["proposed"]["values"][0]=9
        with self.assertRaisesRegex(Exception,"Motion-bound appearance proposal changes protected"):
            self.invoke(program,request,["result"])
