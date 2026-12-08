"""Future native acceptance for exact E04 channel/clock/region compositing."""
import unittest

from asterion.knowledge_providers import I, Program, R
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
