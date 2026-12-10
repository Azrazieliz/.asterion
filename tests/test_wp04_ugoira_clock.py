"""Future exact-clock regression for the retained Ugoira export entry."""
import unittest

from asterion.store import Fault
from asterion.knowledge_providers import I, Program, R
from asterion.owned.animation_exports import exact_ugoira_clock
import test_knowledge_portable as portable_fixtures


class RetainedUgoiraClock(unittest.TestCase):
    _seed = portable_fixtures.PortableKnowledgeTests._seed
    _public = portable_fixtures.PortableKnowledgeTests._public
    setUp = portable_fixtures.PortableKnowledgeTests.setUp
    invoke = portable_fixtures.PortableKnowledgeTests.invoke
    write_fixture = portable_fixtures.PortableKnowledgeTests.write_fixture

    def test_exact_millisecond_schedule_has_no_rounding_fallback(self):
        program = Program(R(exact=exact_ugoira_clock(I("/delay"))), {})
        def check(n, d):
            return self.invoke(program, {"delay": {"numerator": n, "denominator": d}}, ["exact"])["exact"]
        self.assertTrue(check(1, 25))
        self.assertTrue(check(3, 25))
        # The portable rational contract requires canonical reduced clocks.
        # Equivalent unreduced input must not silently bypass that admission.
        with self.assertRaises(Fault):
            check(2, 50)
        self.assertFalse(check(1, 30))
        self.assertFalse(check(1001, 30000))
