"""Future actual-source K04 regressions; intentionally unexecuted in this phase.

Authored mathematical correspondences exercise measurement lineage, independent
source-work partitions, selective correction and the real native compositor.
They are not example artwork, acquired Style competence or quality acceptance.
All fixture construction occurs only when separately authorized tests are run.
"""
from copy import deepcopy
from hashlib import sha256
import io
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
import uuid

from asterion.knowledge_providers import Assembly, KnowledgeProvider, Program, R, I, ordinary_contract, compile_style, digest, validate_native_candidate
from asterion.knowledge_style_acquisition import acquire_style_rules
from asterion.knowledge_style_evidence import extract_style_evidence, correction_scope
from asterion.native_host import NativeLibrary
from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.creator import WorkItem


def budget():
    return Budget(64 << 20, 100_000_000, 64 << 20)


def native_identity(label):
    return "authored-native-source:" + sha256(label.encode()).hexdigest()


def response_rule():
    return {"kind": "color-response", "roles": ["surface"], "colorSpace": "linear-srgb", "rangePolicy": "reject",
        "responseInputs": [{"id": "light", "path": "/illumination", "centre": 0.0, "scale": 1.0, "minimum": 0.0, "maximum": 1.0}],
        "responsePowers": [[0], [1]], "responseCoefficients": [[0.1, 0.1], [0.1, 0.1], [0.1, 0.1]],
        "linearBounds": [[0.0, 1.0]] * 3}


def paired_sources(name, partition, illumination, *, kind="color-response", fit="paint"):
    control = {"pose": "authored-matched-pose", "camera": "authored-matched-camera", "lighting": "authored-measured-light"}
    neutral = {"schema": "asterion.style-source/1", "identity": name + "-neutral", "revision": name + "-neutral-revision",
        "sourceWork": name + "-independent-neutral", "frame": "authored-plane", "units": "px",
        "roleAnnotation": {"surface": "authored-correspondence"}, "controlState": control,
        "native": {"illumination": illumination, "anchor": [1.0, 2.0], "salience": 0.5}}
    target = {**deepcopy(neutral), "identity": name + "-treated", "revision": name + "-treated-revision", "sourceWork": name,
        "colorEncoding": "linear-srgb", "native": {"paint": [0.1 + 0.2 * illumination, 0.2 + 0.3 * illumination, 0.3 + 0.4 * illumination, 1.0],
            "anchor": [2.0, 4.0], "path": {"points": [[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]], "widths": [1.0, 2.0, 4.0]}, "included": False}}
    pair = {"id": "native-pair", "role": "surface", "state": "observed", "sigma": 1.0}
    if kind in ("color-response", "material-palette"):
        pair.update(color="/paint", features={"light": "/illumination"}, band="paint")
    elif kind == "stroke-width":
        pair.update(target="/path", targetCoordinate=5 / 7, neutralCoordinate=0.5)
    elif kind == "morphometry":
        pair.update(neutral="/anchor", target="/anchor")
    elif kind == "rule-applicability":
        pair.update(target="/included", features={"salience": "/salience"})
    correspondence = {"schema": "asterion.style-correspondence/1",
        "neutral": {key: neutral[key] for key in ("identity", "revision")}, "target": {key: target[key] for key in ("identity", "revision")},
        "controlState": control, "attribution": "approved-neutral-comparison", "pairs": [pair]}
    records = [{"root": name + suffix, "native": native} for suffix, native in (("/neutral", neutral), ("/target", target), ("/roles", correspondence))]
    plan = {"sourceWork": name, "partition": partition, "kind": kind, "fit": fit,
        **{role: {"evidence": name + suffix} for role, suffix in (("neutral", "/neutral"), ("target", "/target"), ("correspondence", "/roles"))}}
    return plan, records


def authored_acquisition():
    plans, evidence = {}, []
    for name, partition, illumination in (("fit-a", "fit", 0.0), ("fit-b", "fit", 1.0), ("selection", "selection", 0.5)):
        plan, records = paired_sources(name, partition, illumination)
        plans[name], evidence = plan, [*evidence, *records]
    # This authorized test manifest deliberately has no decoded native data.
    # Reading it during acquisition must therefore fail rather than fabricate
    # a pass; correct extraction never opens it.
    evidence.append({"root": "untouched"})
    plans["untouched"] = {"sourceWork": "untouched-independent-work", "partition": "test", "fit": "paint", "kind": "color-response",
        **{role: {"evidence": "untouched"} for role in ("neutral", "target", "correspondence")}}
    style = {"identity": {"title": "Authored native response law"}, "rules": {"paint": response_rule()}, "measurementPlans": plans,
        "measurementPolicy": {"maximumObservations": 16, "maximumPairsPerPlan": 8, "maximumColorSamples": 16, "maximumNativeSourceBytes": 1 << 20},
        "acquisitionPolicy": {"minimumFitWorks": 2, "minimumSelectionWorks": 1, "minimumUntouchedTestWorks": 1,
            "fits": {"paint": {"kind": "color-response", "rule": "paint", "colorSpace": "linear-srgb", "bounds": [[[0.0, 1.0], [0.0, 1.0]]] * 3}},
            "solver": {"maximumIterations": 128, "maximumActiveSetIterations": 64, "maximumConditionNumber": 1e10,
                "rankTolerance": 1e-12, "coefficientTolerance": 1e-10, "kktTolerance": 1e-9, "huberThreshold": 1.0, "lossTolerance": 1e-10}}}
    return style, evidence


class StyleActualEvidenceTests(unittest.TestCase):
    def test_native_measurement_extraction_leaves_test_work_unopened_and_fits_real_response(self):
        style, evidence = authored_acquisition()
        grant = budget()
        with extract_style_evidence(style, evidence, context=None, budget=grant, identity=native_identity) as measured:
            self.assertGreater(grant.reservations, 0)
            self.assertEqual(len(measured["objects"]), 3)
            test = next(row for row in measured["observations"] if row["partition"] == "test")
            self.assertEqual(set(test), {"id", "sourceWork", "partition", "evidence"})
            fitted = acquire_style_rules({**style, "observations": measured["observations"]}, measured["evidence"], budget=grant)
            for actual, expected in zip(fitted["rules"]["paint"]["responseCoefficients"], ([0.1, 0.2], [0.2, 0.3], [0.3, 0.4])):
                for observed, required in zip(actual, expected):
                    self.assertAlmostEqual(observed, required, places=8)
            self.assertEqual(fitted["nativeAcquisition"]["untouchedTestWorks"], ["untouched-independent-work"])
            self.assertFalse(fitted["nativeAcquisition"]["independentStyleIdentityQualityAcceptance"])
        self.assertEqual(grant.reservations, 0)

    def test_geometry_width_and_actual_omission_are_observed_from_source_fields(self):
        style, evidence = authored_acquisition()
        style["measurementPlans"], evidence = {}, []
        for kind in ("morphometry", "stroke-width", "rule-applicability"):
            plan, records = paired_sources(kind, "fit", 0.5, kind=kind)
            style["measurementPlans"][kind] = plan
            evidence.extend(records)
        with extract_style_evidence(style, evidence, context=None, budget=budget(), identity=native_identity) as measured:
            rows = {row["sourceWork"]: row for row in measured["observations"]}
            self.assertEqual(rows["morphometry"]["neutral"], [1.0, 2.0])
            self.assertEqual(rows["morphometry"]["target"], [2.0, 4.0])
            self.assertAlmostEqual(rows["stroke-width"]["target"], 3.0)
            self.assertIs(rows["rule-applicability"]["applicable"], False)

    def test_transparent_source_pixels_do_not_become_a_material_observation(self):
        style, evidence = authored_acquisition()
        target = next(row["native"] for row in evidence if row["root"] == "fit-a/target")
        target["native"] = {"image": {"width": 2, "height": 1, "channels": 4, "sampleType": "u8", "alphaMode": "straight", "colorEncoding": "srgb",
            "pixels": [255, 0, 0, 255, 0, 255, 0, 0]}, "selected": [[0, 0], [1, 0]]}
        pair = next(row["native"] for row in evidence if row["root"] == "fit-a/roles")["pairs"][0]
        pair.pop("color")
        pair.update(image="/image", samples="/selected")
        with extract_style_evidence(style, evidence, context=None, budget=budget(), identity=native_identity) as measured:
            row = next(row for row in measured["observations"] if row["sourceWork"] == "fit-a")
            self.assertEqual(row["target"], [1.0, 0.0, 0.0])

    def test_forged_target_values_fail_against_the_retained_measurement_object(self):
        style, evidence = authored_acquisition()
        with extract_style_evidence(style, evidence, context=None, budget=budget(), identity=native_identity) as measured:
            rows = deepcopy(measured["observations"])
            rows[0]["target"][0] += 0.01
            with self.assertRaises(OwnedFault) as raised:
                acquire_style_rules({**style, "observations": rows}, measured["evidence"], budget=budget())
            self.assertEqual(raised.exception.code, "unsupported_style_measurement")

    def test_changed_control_state_and_missing_native_sources_are_explicit(self):
        for missing in (False, True):
            style, evidence = authored_acquisition()
            target = next(row for row in evidence if row["root"] == "fit-a/target")
            if missing:
                target.pop("native")
            else:
                target["native"]["controlState"]["camera"] = "different-observed-camera"
            grant = budget()
            with self.assertRaises(OwnedFault) as raised:
                with extract_style_evidence(style, evidence, context=None, budget=grant, identity=native_identity):
                    self.fail("An unavailable/confounded actual source was admitted")
            self.assertIn(raised.exception.code, ("confounded_style_source", "unobserved_style_source"))
            self.assertEqual(grant.reservations, 0)

    def test_independent_parameter_correction_preserves_the_unaffected_native_rule(self):
        style, evidence = authored_acquisition()
        with extract_style_evidence(style, evidence, context=None, budget=budget(), identity=native_identity) as measured:
            prior = acquire_style_rules({**style, "observations": measured["observations"]}, measured["evidence"], budget=budget())
        prior.pop("observations")
        prior["rules"]["line"] = {"kind": "stroke", "widthKnots": [[0, 2.0], [1, 3.0]], "color": "#112233", "examples": ["bound-prior-example"]}
        style["rules"]["line"] = {"kind": "stroke", "widthKnots": [[0, 0.1], [1, 0.1]], "color": "#112233", "examples": ["new-descriptor-label"]}
        correction_plan, correction_sources = paired_sources("independent-correction", "fit", 0.25)
        correction = {"schema": "asterion.style-correction/1", "independent": True, "verifierRevision": "actual-independent-instrument-source",
            "styleIdentityDigest": digest(prior["identity"]), "priorRules": {"paint": digest(prior["rules"]["paint"])},
            "fits": ["paint"], "measurementPlans": {"independent-correction": correction_plan}}
        evidence.extend(correction_sources)
        evidence.append({"root": "independent-failure", "native": correction})
        proposal = {"derivative": "K04", "knowledge": style}
        corrected = correction_scope(proposal, [{"source_hash": "independent-failure", "independently_reproduced": True}], evidence,
            {"style": prior}, budget())["knowledge"]
        self.assertEqual(corrected["rules"]["line"]["widthKnots"], prior["rules"]["line"]["widthKnots"])
        self.assertEqual(corrected["rules"]["line"]["examples"], ["new-descriptor-label"])
        self.assertEqual(corrected["nativeCorrection"]["fits"], ["paint"])
        self.assertIn("independent-correction", corrected["measurementPlans"])
        self.assertEqual(set(prior["measurementPlans"]) - set(corrected["measurementPlans"]), set())
        correction["priorRules"]["paint"] = "another-rule-revision"
        with self.assertRaises(OwnedFault) as raised:
            correction_scope(proposal, [{"source_hash": "independent-failure", "independently_reproduced": True}], evidence, {"style": prior}, budget())
        self.assertEqual(raised.exception.code, "stale_style_correction")

    def test_owned_style_candidate_admission_reaches_the_actual_declared_closure(self):
        knowledge = {"identity": {}, "illustrations": ["authored-law-source"], "studies": {}, "variation": {},
            "rules": {"native-operator": {"kind": "owned-learned", "mechanism": "style.actual-native-law"}}}
        candidate = {"derivative": "K04", "knowledge": knowledge, "programs": [{"name": "style.actual-native-law",
            "program": Program(R(native=I("/native"))), "contract": ordinary_contract("style", "law", ["native", "protectedFeatures"], ["native"])}]}
        request = {"derivative": "K04", "evidence": [], "mode": "original"}
        result = validate_native_candidate(request, candidate, SimpleNamespace(budget=budget()))
        self.assertTrue(result["complete"])
        candidate["programs"].clear()
        result = validate_native_candidate(request, candidate, SimpleNamespace(budget=budget()))
        self.assertFalse(result["complete"])
        self.assertEqual(result["code"], "unacquired_style_operator")

    def test_old_proposal_cannot_silently_repeat_after_independent_structural_failure(self):
        style, evidence = authored_acquisition()
        source = {"derivative": "K04", "knowledge": style}
        evidence.append({"root": "original-proposal", "native": source})
        evidence.append({"root": "independent-structural-failure", "native": {"observed": "unconstructed-required-role"}})
        item = SimpleNamespace(derivative="K04", mode="reconstruct", evidence_roots=tuple(row["root"] for row in evidence),
            objective={"counterexamples": [{"source_hash": "independent-structural-failure", "independently_reproduced": True}], "previous_native_state": {"style": style}})
        provider = KnowledgeProvider("K04", None)
        with self.assertRaises(OwnedFault) as raised:
            provider._proposal(item, evidence, None, budget())
        self.assertEqual(raised.exception.code, "unacquired_style_correction")


class StyleResponseNativeTests(unittest.TestCase):
    _seed = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    _public = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"

    def setUp(self):
        self.assertIn("ASTERION_NATIVE_LIBRARY", os.environ,
            "The separately authorized execution phase must provide its actual built native library; missing execution is not a pass.")
        self.library = NativeLibrary(os.environ["ASTERION_NATIVE_LIBRARY"])
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root, self.namespace = Path(self.directory.name), str(uuid.uuid4())
        self.key = self.root / "authored-signing-key"
        self.key.write_bytes(self._seed)
        self.trust = {self.namespace: [self._public]}

    def fixture(self):
        style, evidence = authored_acquisition()
        with extract_style_evidence(style, evidence, context=None, budget=budget(), identity=native_identity) as measured:
            style = acquire_style_rules({**style, "observations": measured["observations"]}, measured["evidence"], budget=budget())
        item = WorkItem("authored-native-Style-regression", "K07", "original", None, (), self.namespace,
            "local-mathematical-fixture", ("native-law-regression",), {"export_policy": {}, "maximum_input_bytes": 32 << 20}, 7)
        assembly = Assembly(item, Budget(512 << 20, 1_000_000_000, 512 << 20), self.namespace)
        assembly.program("style.apply", compile_style(style), ordinary_contract("style", "apply", ["native", "protectedFeatures", "seed"],
            ["native", "protectedFeatures", "receiverModified"], nullable=["seed"]))
        assembly.program("style.encode", {"schema": "asterion.codec/1", "format": "png", "input": "media", "layout": "native-illustration"},
            ordinary_contract("style", "encode", ["media"], ["bytes", "mime", "sha256", "format"]))
        profile = assembly.object("asterion.profile", "asterion:profile", {"content": {}, "data": {}, "operations": assembly.operations})
        native = assembly.finish()
        exports = {**native["exports"], "asterion.profile": {"object": profile, "contract": ordinary_contract("regression", "profile", [], ["native"]),
            "policy": {}, "closureRoots": [{"table": "objects", "id": profile}]}}
        path = self.root / "authored-response-regression.asterion"
        self.library.construct({"construct": True, "edit": True, "path": str(path), "namespace": self.namespace, "profile": "K07",
            "signingKeyFile": str(self.key), "trustedKeys": self.trust, "records": native["records"], "chunks": native["chunks"],
            "exports": exports, "ownedRoots": native["ownedRoots"], "evidenceRoots": [], "validationReceipts": []})
        return path

    def test_acquired_response_reaches_actual_png_pixels_and_preserves_a_protected_region(self):
        from PIL import Image
        path = self.fixture()
        native = {"width": 4, "height": 2, "regions": [
            {"id": "surface", "role": "surface", "illumination": 0.5, "color": [1.0, 1.0, 1.0, 1.0], "closed": True,
                "points": [[0, 0], [2, 0], [2, 2], [0, 2]]},
            {"id": "protected", "role": "surface", "feature": "approved-feature", "illumination": 0.8,
                "color": [1.0, 0.0, 0.0, 1.0], "closed": True, "points": [[2, 0], [4, 0], [4, 2], [2, 2]]}]}
        with self.library.open(path, trustedKeys=self.trust, compute=True) as session:
            result = session.request({"method": "nativeInvoke", "operation": "style.apply", "inputs": {
                "native": native, "protectedFeatures": ["approved-feature"], "seed": None}})["result"]
            self.assertEqual(result["native"]["regions"][1], native["regions"][1])
            self.assertFalse(result["receiverModified"])
            color = result["native"]["regions"][0]["linearColor"]
            for observed, required in zip(color, (0.2, 0.35, 0.5)):
                self.assertAlmostEqual(observed, required, places=8)
            encoded = session.request({"method": "nativeInvoke", "operation": "style.encode", "inputs": {"media": result["native"]}})["result"]
            raw = bytes(encoded["bytes"]["nativeBytes"])
            self.assertEqual(sha256(raw).hexdigest(), encoded["sha256"])
            with Image.open(io.BytesIO(raw)) as image:
                actual = image.convert("RGBA")
                expected = [round(255 * (12.92 * value if value <= 0.0031308 else 1.055 * value ** (1 / 2.4) - 0.055)) for value in (0.2, 0.35, 0.5)]
                self.assertTrue(all(abs(a - b) <= 1 for a, b in zip(actual.getpixel((0, 0))[:3], expected)))
                self.assertEqual(actual.getpixel((3, 0)), (255, 0, 0, 255))

    def test_unknown_or_outside_material_coordinate_is_not_fabricated(self):
        path = self.fixture()
        with self.library.open(path, trustedKeys=self.trust, compute=True) as session:
            for illumination in (None, 1.1):
                region = {"id": "surface", "role": "surface", "color": [1.0, 1.0, 1.0, 1.0], "points": [[0, 0], [1, 0], [1, 1]]}
                if illumination is not None:
                    region["illumination"] = illumination
                with self.assertRaises(Exception):
                    session.request({"method": "nativeInvoke", "operation": "style.apply", "inputs": {
                        "native": {"width": 1, "height": 1, "regions": [region]}, "protectedFeatures": [], "seed": None}})
