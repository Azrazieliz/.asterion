"""Future exact-clock regression for the retained Ugoira export entry."""
import unittest

from asterion.knowledge_providers import I, Program, R
from asterion.owned.animation_exports import exact_ugoira_clock
from test_knowledge_portable import PortableKnowledgeTests


class RetainedUgoiraClock(unittest.TestCase):
    _seed = PortableKnowledgeTests._seed
    _public = PortableKnowledgeTests._public
    setUp = PortableKnowledgeTests.setUp
    invoke = PortableKnowledgeTests.invoke
    write_fixture = PortableKnowledgeTests.write_fixture

    def test_exact_millisecond_schedule_has_no_rounding_fallback(self):
        program = Program(R(exact=exact_ugoira_clock(I("/delay"))), {})
        def check(n, d):
            return self.invoke(program, {"delay": {"numerator": n, "denominator": d}}, ["exact"])["exact"]
        self.assertTrue(check(1, 25))
        self.assertTrue(check(2, 50))
        self.assertFalse(check(1, 30))
        self.assertFalse(check(1001, 30000))
