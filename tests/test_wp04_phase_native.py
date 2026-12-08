"""Future fixtures for real phase inputs and independently measured cubic jets."""

import unittest
from copy import deepcopy
from pathlib import Path
import json
import os

from asterion.owned.animation_phase_native import compile_continuous_seam_observer, compile_phase_features
from asterion.native_host import NativeLibrary
from asterion.owned.contracts import OwnedFault
from test_knowledge_portable import PortableKnowledgeTests


POLICY = {"schema": "asterion.planar-phase-policy/1", "maximumPeriodFrames": 120,
    "maximumWindowSamples": 16, "maximumHarmonics": 8, "maximumCoordinates": 8, "maximumCells": 16}


def exact(numerator, denominator=1):
    return {"numerator": numerator, "denominator": denominator}


class NativePlanarPhase(unittest.TestCase):
    _seed = PortableKnowledgeTests._seed
    _public = PortableKnowledgeTests._public
    setUp = PortableKnowledgeTests.setUp
    invoke = PortableKnowledgeTests.invoke
    write_fixture = PortableKnowledgeTests.write_fixture

    def test_exact_overlap_after_crossing_the_cycle_has_the_same_phase_bits(self):
        body = compile_phase_features(POLICY)
        outputs = ["schema", "phase", "frameResidues", "channelOrder", "periodFrames", "strideFrames",
            "operatorEvidenceAcquired", "productionRepeatAuthorized"]
        request = {"periodFrames": 12, "strideFrames": 2, "sampleCount": 4, "harmonics": 2}
        a = self.invoke(body, {**request, "originFrame": -4}, outputs)
        b = self.invoke(body, {**request, "originFrame": 8}, outputs)
        c = self.invoke(body, {**request, "originFrame": 0}, outputs)
        self.assertEqual(a, b)
        self.assertEqual(a["frameResidues"], [8, 10, 0, 2])
        self.assertEqual(c["frameResidues"], [0, 2, 4, 6])
        self.assertEqual(a["phase"]["shape"], [1, 4, 4])
        for channel in range(4):
            self.assertEqual(a["phase"]["values"][4*channel+2:4*channel+4],
                c["phase"]["values"][4*channel:4*channel+2])
        self.assertFalse(a["productionRepeatAuthorized"])
        with self.assertRaisesRegex(Exception, "nonaliased-harmonic-admission"):
            self.invoke(body, {**request, "originFrame": 0, "harmonics": 3}, outputs)

    def test_equal_terminal_raster_values_are_not_equal_cubic_velocities(self):
        body = compile_continuous_seam_observer(POLICY)
        outputs = ["schema", "state", "distinctEndpointCells", "period", "startJet", "terminalJet", "seam",
            "interiorJoins", "exactInteriorC1", "nonconstant", "curveDigest", "signedSourceAuthorityVerified",
            "rasterBindingProved", "productionRepeatAuthorized"]
        source = {"schema": "asterion.planar-continuous-phase-trajectory/1", "clockUnit": "s",
            "period": exact(3), "coordinates": ["actual-planar-displacement"], "segments": [
                {"id": "early-generated-cell", "start": exact(0), "end": exact(1),
                    "controls": [[exact(0), exact(1,3), exact(1,3), exact(1)]]},
                {"id": "terminal-generated-cell", "start": exact(1), "end": exact(3),
                    "controls": [[exact(1), exact(7,3), exact(-2,3), exact(0)]]},
            ]}
        actual = self.invoke(body, {"trajectory": source}, outputs)
        self.assertEqual(actual["state"], "exact-moving-coordinate-C1-cycle")
        self.assertEqual(actual["seam"], {"positionExact": True, "velocityExact": True})
        self.assertEqual(actual["startJet"]["velocity"], [exact(1)])
        self.assertEqual(actual["terminalJet"]["velocity"], [exact(1)])
        self.assertTrue(actual["exactInteriorC1"])
        self.assertFalse(actual["productionRepeatAuthorized"])
        wrong = deepcopy(source)
        wrong["segments"][1]["controls"][0][2] = exact(2,3)
        open_seam = self.invoke(body, {"trajectory": wrong}, outputs)
        self.assertEqual(open_seam["terminalJet"]["velocity"], [exact(-1)])
        self.assertEqual(open_seam["seam"], {"positionExact": True, "velocityExact": False})
        self.assertTrue(open_seam["exactInteriorC1"])
        self.assertEqual(open_seam["state"], "not-qualified-as-moving-C1-cycle")
        wrong = deepcopy(source)
        wrong["segments"][1]["id"] = wrong["segments"][0]["id"]
        with self.assertRaisesRegex(Exception, "distinct-native-cells-cover"):
            self.invoke(body, {"trajectory": wrong}, outputs)


def test_frozen_independently_adjudicated_phase_lift_reaches_owned_flow_and_codec():
    location = os.environ.get("ASTERION_PHASE_LIFT_QUALIFICATION_CASE")
    if not location:
        raise OwnedFault("unacquired_acceptance_case", "Exact signed fitted phase lift, independent check and owned base field required")
    case = json.loads(Path(location).read_text("utf-8"))
    if case.get("schema") != "asterion.e04-phase-lift-qualification/1" or case.get("executionAuthorized") is not True:
        raise OwnedFault("permission_denied", "Actual learned phase execution requires the separately authorized phase")
    library = NativeLibrary(case["nativeLibrary"])
    with library.open(case["executable"], **case["openOptions"]) as session:
        for request in case["clipRequests"]:
            assert request["method"] == "clipAttach"
            assert session.request(request)["receiverUnchanged"] is True
        request = deepcopy(case["windowRequest"])
        assert request["method"] == "nativeInvoke" and request["operation"].startswith("produce/planar-phase-conditioned-window/")
        first = session.request(request)["result"]
        request["inputs"]["originFrame"] += request["inputs"]["periodFrames"]
        cycled = session.request(request)["result"]
        assert first["schema"] == "asterion.planar-phase-conditioned-window/1"
        assert first["state"] == "unaccepted-phase-conditioned-candidate"
        assert first["liftPin"] == case["liftPin"] and first["calibrationPin"] == case["calibrationPin"]
        assert first["liftPin"]["namespace"] != first["calibrationPin"]["namespace"]
        assert first["nativeModelRevision"] == case["baseModelRevision"]
        assert first["operatorEvidenceAcquired"] is True
        assert first["productionRepeatAuthorized"] is False and first["rasterBindingProved"] is False
        assert first["phase"] == cycled["phase"] and first["sourceLatent"] == cycled["sourceLatent"]
        assert first["latent"] == cycled["latent"] and first["media"] == cycled["media"]
        source = first["sourceLatent"]
        _, channels, frames, height, width = source["shape"]
        assert len(source["values"]) == channels*frames*height*width
        assert any(len({source["values"][(ch*frames+frame)*height*width] for frame in range(frames)})>1 for ch in range(channels))
        assert first["latent"]["shape"] == source["shape"]
        assert any(sample != first["media"]["values"][0] for sample in first["media"]["values"])
