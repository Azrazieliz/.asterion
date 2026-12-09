"""Future source-authority regressions for E04's actual automatic roster admission."""
import copy
import unittest

from asterion.owned.animation_continuation_native import animation_window_policy, pin_material_charts
from asterion.owned.contracts import OwnedFault


class PlanarRegisteredMaterialRoster(unittest.TestCase):
    def setUp(self):
        self.target="a"*64
        self.backing={"backingId":"captured-rear","frontRegion":"ribbon","region":"rear",
            "originalOccluder":"mask","artworkSha256":self.target,"sourceRect":[0,0,2,1],"channels":4,
            "samples":[0.125,0.375,0.,0.,0.,0.,1.,1.],
            "sampling":{"mode":"bounded-premultiplied-bilinear/1","maximumTapPremultipliedDifference":1.}}
        self.chart={"chartId":"observed-seam","region":"rear","originalOccluder":["mask","ribbon"],
            "artworkSha256":self.target,"sourceBounds":[0,0,1,1],
            "maximumCoordinateDistance":1.,"maximumSourceGradient":0.1}
        self.ray={"id":"original-heldout","artworkSha256":self.target,"totalFrames":2,
            "frameDelay":{"numerator":1,"denominator":24},"frame":1,"pixel":[0,0],"requireVerifiedStack":False,
            "layers":[{"layer":2,"region":"ribbon","materialCoordinate":[1.,0.],
                       "maximumSourceCoordinateError":0.01,"opacityInterval":[0.49,0.51]}],
            "independentCalibration":{"evidenceRoot":"eval","revision":"exact-capture-revision",
                                    "mediaSha256":"c"*64,"partition":"protected-independent"}}
        self.profile={"maximumFrames":2,"overlapFrames":1,"maximumEncodedFrameBytes":10_000,
            "maximumOverlapRms":0.1,"maximumOverlapAbsolute":0.1,
            "registeredMaterialRoster":{"schema":"asterion.native-registered-material-roster/1",
                "maximumEvidenceRoots":5,"maximumCalibrationRows":8},
            "revealedMaterialContinuity":{"schema":"asterion.native-revealed-material-continuity-policy/11",
                "maximumAtlasSamples":16,"maximumWindowSamples":16,"maximumAppearanceDifference":0.01,
                "minimumEffectiveOpacity":0.1,"maximumSourceUncertainty":0.001,"maximumPigmentLawsPerSample":6,
                "maximumLinearOutputError":0.000001,"maximumLinearSearchNodes":256,"maximumAlphaSearchNodes":256,
                "maximumNeighbourCandidates":16,"coordinateCharts":[],"maximumIsolatedBackingSamples":24,
                "maximumBackedLayersPerRay":4,"maximumBackedRayCellsPerWindow":16,
                "isolatedBackings":[],"heldOutRayTraces":[self.ray]}}
        baseline={k:v for k,v in self.ray.items() if k!="independentCalibration"}
        self.records={
            "backing":self.backing_record("b",self.backing),
            "chart":self.record("d",{"revealedMaterialChartCalibration":{
                "schema":"asterion.native-material-chart-calibration/1","partition":"protected-independent",
                "derivative":"E04","spatialEnvelopeKind":"certified-cross-occluder-same-chart-linf","charts":[self.chart]}}),
            "eval":self.record("c",{"heldOutSolvedArtworkRayCalibration":{
                "schema":"asterion.native-held-out-solved-artwork-ray/1","partition":"protected-independent",
                "derivative":"E04","observationKind":"direct-registered-layer-ray","rays":[baseline]}}),
            "alias-of-eval":self.backing_record("c",{**self.backing,"backingId":"leaked-evaluation"}),
            "not-authorized":self.backing_record("e",{**self.backing,"backingId":"foreign"}),
        }
        self.authorized=["alias-of-eval","eval","chart","backing"]

    def record(self,media,native):
        return {"sha256":media*64,"source":{"revision":"exact-capture-revision"},"native":native}

    def backing_record(self,media,backing):
        return self.record(media,{"isolatedMaterialBackingCalibration":{
            "schema":"asterion.native-isolated-material-backing-calibration/1","partition":"protected-independent",
            "derivative":"E04","observationKind":"direct-isolated-layer-original","backings":[backing]}})

    def enroll(self,authorized=None):
        authorized=self.authorized if authorized is None else authorized
        policy=animation_window_policy(self.profile,(2,3,4),1,actual=self.records,authorized=authorized)
        pin_material_charts(policy,self.records,authorized)
        return policy

    def test_exact_source_records_are_enrolled_without_manual_chart_ids(self):
        original=copy.deepcopy(self.profile)
        first=self.enroll()
        assert first==self.enroll(list(reversed(self.authorized)))
        material=first["revealedMaterialContinuity"]
        assert [row["backingId"] for row in material["isolatedBackings"]]==["captured-rear"]
        assert [row["chartId"] for row in material["coordinateCharts"]]==["observed-seam"]
        assert material["isolatedBackings"][0]["independentCalibration"]=={
            "evidenceRoot":"backing","revision":"exact-capture-revision",
            "mediaSha256":"b"*64,"partition":"protected-independent"}
        assert "registeredMaterialRoster" not in first
        assert self.profile==original
        self.records["backing"]["source"]["revision"]="changed"
        with self.assertRaises(OwnedFault):
            pin_material_charts(first,self.records,self.authorized)

    def test_cannot_invent_missing_original_or_admit_ambiguous_named_evidence(self):
        with self.assertRaises(OwnedFault):
            self.enroll(["eval","alias-of-eval","chart"])
        self.records["conflict"]=self.backing_record("f",{**self.backing,"samples":[0.5]*8})
        with self.assertRaises(OwnedFault):
            self.enroll([*self.authorized,"conflict"])
        self.records["alias-of-backing"]=self.backing_record("b",self.backing)
        material=self.enroll([*self.authorized,"alias-of-backing"])["revealedMaterialContinuity"]
        self.assertEqual(len(material["isolatedBackings"]),1)
        self.profile["revealedMaterialContinuity"]["maximumIsolatedBackingSamples"]=8
        with self.assertRaises(OwnedFault):
            self.enroll([*self.authorized,"alias-of-backing"])
