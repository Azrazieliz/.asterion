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

    def test_initial_roster_preserves_separate_targets_and_creator_last(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from asterion.owned.creator import WorkItem
        from asterion.owned.initial_seed import INITIAL_SEED_ORDER, _independent_initial_targets
        with TemporaryDirectory() as directory:
            root = Path(directory)
            plans = {
                profile: (WorkItem(profile, profile, "original", None, (), "owner-" + profile,
                                   "exact-grant", ("profile_valid",), {}, 42),
                          root / (profile + ".private"), root / (profile + ".final"))
                for profile in INITIAL_SEED_ORDER
            }
            self.assertEqual(len(INITIAL_SEED_ORDER), 16)
            self.assertEqual(_independent_initial_targets(plans)[-1], "E09")
            missing = dict(plans)
            del missing["K07"]
            with self.assertRaises(OwnedFault):
                _independent_initial_targets(missing)
            item, target, publication = plans["E09"]
            with self.assertRaises(OwnedFault):
                _independent_initial_targets({**plans, "E09": (item, plans["E01"][1], publication)})
            with self.assertRaises(OwnedFault):
                _independent_initial_targets({**plans, "E09": (item, plans["E01"][2], publication)})
            with self.assertRaises(OwnedFault):
                _independent_initial_targets({**plans, "E09": (item, target, plans["E01"][2])})
            with self.assertRaises(OwnedFault):
                _independent_initial_targets(plans, {"K99"})
            with self.assertRaises(OwnedFault):
                _independent_initial_targets(plans, {"E09"})
            target.write_bytes(b"retain immutable private bytes")
            with self.assertRaises(OwnedFault):
                _independent_initial_targets(plans)
            self.assertEqual(_independent_initial_targets(plans, {"E09"}), INITIAL_SEED_ORDER)
            self.assertEqual(target.read_bytes(), b"retain immutable private bytes")
