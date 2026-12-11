"""Authored authority checks for the direct private initial seed entry."""
import unittest

from asterion.owned.contracts import OwnedFault
from asterion.owned.initial_seed import prepare_initial_owned_seed, stage_authored_initial_seed


class InitialSeedAuthorityTests(unittest.TestCase):
    def test_denies_ordinary_private_staging_without_all_separate_grants(self):
        class MustNotWrite:
            def prepare(self, *args):
                raise AssertionError("unauthorized publication attempted")
        for missing in ("private_fixture_construction", "product_execution", "independent_evaluation"):
            grants = {"private_fixture_construction", "product_execution", "independent_evaluation"} - {missing}
            with self.assertRaises(OwnedFault) as outcome:
                stage_authored_initial_seed(None, {}, MustNotWrite(), maximum_signed_bytes=1,
                                            open_options={}, budget=None, phase_grants=grants)
            self.assertEqual(outcome.exception.code, "execution_not_authorized")
            with self.assertRaises(OwnedFault) as outcome:
                prepare_initial_owned_seed(None, None, MustNotWrite(), resolver={}, maximum_signed_bytes=1,
                                            open_options={}, budget=None, phase_grants=grants)
            self.assertEqual(outcome.exception.code, "execution_not_authorized")
