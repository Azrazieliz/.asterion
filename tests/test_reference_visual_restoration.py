"""Future independent restoration fidelity regressions; no empirical qualification."""
from copy import deepcopy
from unittest import TestCase
from unittest.mock import patch
from types import SimpleNamespace

import numpy as np

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.visual_observation import observe_visual_edits


class ExactReferenceRestoration(TestCase):
    def setUp(self):
        self.budget = Budget(32 << 20, 1_000_000, 16 << 20)
        self.policy = {"restoration": {
            "original": "raw", "edited": "detail", "truthKey": "reference",
            "reader": {"maximumFrames": 1, "maximumPixels": 3, "sampleFormat": "rgba16-expanded"}}}
        self.truth = {"reference": {"extent": [3, 1], "editableRuns": [[0, 0, 2]],
            "protectedPoints": {"preserved": [2, 0]}, "restoration": {
                "referenceSha256": "c" * 64, "minimumCodeImprovement": 300,
                "referenceSamples": [[0, 0, 50, 50, 50, 65535], [0, 1, 100, 100, 100, 65535]]}}}

    def observe(self, candidate, truth=None):
        def rgba(codes):
            return np.array([[[code, code, code, 65535] for code in codes]], dtype="<u2")

        def output(which, hash_character, pixels):
            return {"identity": which, "sha256": hash_character * 64, "mediaType": "image/png",
                "decoded": {"decoder": "fixture",
                    "frames": [{"width": 3, "height": 1, "sampleFormat": "rgba16-expanded", "bitDepth": 16,
                                "colorAuthority": "fixed", "rgbaSha256": hash_character * 64, "rgba": pixels}]}}

        records = {"raw": output("raw", "a", rgba([0, 0, 65535])),
                   "detail": output("detail", "b", candidate if isinstance(candidate, np.ndarray) else rgba(candidate))}
        from contextlib import nullcontext
        with patch("asterion.owned.visual_observation.observe_outputs", return_value=nullcontext(SimpleNamespace(records=records))) as reader:
            measured = observe_visual_edits(SimpleNamespace(outputs=records), self.policy,
                                            truth if truth is not None else self.truth, self.budget)
        self.assertEqual(set(reader.call_args.args[1]), {"raw", "detail"})
        return measured["restoration"]["restoration"]

    def test_strict_improvement_selects_exact_candidate_not_an_owner_rating(self):
        measured = self.observe([50, 100, 65535])
        self.assertEqual((measured["rawError"], measured["candidateError"], measured["improvement"]), (450, 0, 450))
        self.assertEqual(measured["selectedArtifact"], "detail")
        self.assertEqual(measured["selectedSha256"], "b" * 64)
        self.assertEqual(measured["ownerAcceptance"], "not-observed")

    def test_tie_loss_threshold_and_changed_protection_keep_exact_raw(self):
        for candidate in ([0, 0, 65535], [65535, 65535, 65535], [10, 10, 65535], [50, 100, 0]):
            with self.subTest(candidate=candidate):
                result = self.observe(candidate)
                self.assertEqual(result["selectedArtifact"], "raw")
                self.assertEqual(result["selectedSha256"], "a" * 64)
        altered_alpha = np.array([[[50, 50, 50, 60000], [100, 100, 100, 65535],
                                  [65535, 65535, 65535, 65535]]], dtype="<u2")
        self.assertEqual(self.observe(altered_alpha)["selectedArtifact"], "raw")

    def test_incomplete_or_unbound_reference_never_promotes(self):
        truth = deepcopy(self.truth)
        spec = truth["reference"]["restoration"]
        spec["referenceSamples"] = [[0, 1, 100, 100, 100, 65535]]
        self.assertEqual(self.observe([0, 100, 65535], truth)["reason"], "incomplete_withheld_reference_coverage")
        spec["referenceSamples"] = [[0, 2, 0, 0, 0, 65535]]
        with self.assertRaises(OwnedFault):
            self.observe([50, 100, 65535], truth)
