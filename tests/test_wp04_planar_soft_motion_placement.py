"""Deferred structural and actual signed soft-target placement instruments."""
from copy import deepcopy
from fractions import Fraction
import json
import math
import os
from pathlib import Path

import unittest

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import OwnedFault
from asterion.knowledge_providers import Call, I, Program, R
from test_artwork_motion_native import reachable_functions
import test_knowledge_portable
from test_wp04_planar_correction_qualification import _value
from test_wp04_planar_motion_placement import _field_value, _same, _time


def _projection_case():
    op = lambda name,*args: {"op":name,"args":list(args)}
    lit = lambda value: {"op":"constant","value":value}
    clock = lambda n,d: {"numerator":n,"denominator":d}
    phase = [{"value":{"op":"time"},"derivative":lit(1.)}]
    law = op("add",op("mul",lit(7.),op("sub",phase[0]["value"],{"op":"coordinate","index":3})),
             op("mul",lit(2.),op("sub",phase[0]["derivative"],{"op":"velocity","index":3})))
    field = {"units":"px","effect":"soft-trajectory","phaseExpressions":phase,
        "coordinateBinding":{"indices":[3],"scope":"receiver-native"},
        "nativeDriver":{"representation":"native-2d","composition":"additive","basis":"harmonic",
            "stiffness":7.,"damping":2.,"periodInterval":[[1,2],[4,1]],
            "responseRetarget":{"forceUnitScale":2.,"coordinateScale":3.}},
        "forceExpressions":[law],
        "samples":[{"time":clock(1,2),"value":[0.5],"derivative":[1.]},
                   {"time":clock(3,2),"value":[1.5],"derivative":[1.]}]}
    row = {"effectScope":"time-only-soft-target","firstFrame":0,"lastFrameExclusive":1,
        "fadeInFrames":0,"fadeOutFrames":0,"strength":1,"sourceTimeShift":clock(1,2)}
    return {"field":field,"placement":row,"times":[clock(0,1),clock(1,1)]}


class TestNativeSoftTargetAlgebra(unittest.TestCase):
    _seed = test_knowledge_portable.PortableKnowledgeTests._seed
    _public = test_knowledge_portable.PortableKnowledgeTests._public
    setUp = test_knowledge_portable.PortableKnowledgeTests.setUp
    invoke = test_knowledge_portable.PortableKnowledgeTests.invoke
    write_fixture = test_knowledge_portable.PortableKnowledgeTests.write_fixture

    def evaluate(self, name, inputs):
        body = R(result=Call(name, *(I("/" + key) for key in inputs)))
        return self.invoke(Program(body, reachable_functions(name)), inputs, ["result"])["result"]

    def test_only_the_target_clock_changes(self):
        sample = _projection_case()
        native = self.evaluate("artwork.placeSoft.project",sample)
        law = native["forceExpressions"][0]
        spring, damper = law["args"]
        assert spring["args"][0]["value"] == 7.
        assert damper["args"][0]["value"] == 2.
        assert spring["args"][1]["args"][1] == {"op":"coordinate","index":3}
        assert damper["args"][1]["args"][1] == {"op":"velocity","index":3}
        assert spring["args"][1]["args"][0] == {"op":"add","args":[{"op":"time"},{"op":"constant","value":0.5}]}
        assert native["samples"][1]["sourceTime"] == sample["field"]["samples"][1]["time"]
        assert native["samples"][1]["time"] == sample["times"][1]

    def test_no_taper_or_forged_feedback_for_an_absolute_target(self):
        sample = _projection_case()
        changed = deepcopy(sample)
        changed["placement"]["strength"] = 0.4
        with self.assertRaisesRegex(Exception,"unchanged-receiver-feedback-law"):
            self.evaluate("artwork.placeSoft.project",changed)
        changed = deepcopy(sample)
        changed["field"]["forceExpressions"][0]["args"][1]["args"][1]["args"][1]["index"] = 0
        with self.assertRaisesRegex(Exception,"unchanged-receiver-feedback-law"):
            self.evaluate("artwork.placeSoft.project",changed)


def test_frozen_planar_soft_retiming_preserves_same_state_feedback_on_two_actual_sources():
    filename = os.environ.get("ASTERION_WP04_SOFT_TARGET_PLACEMENT_QUALIFICATION_CASE")
    if not filename:
        raise OwnedFault("unacquired_acceptance_case","Freeze the independent signed E04 soft-trajectory result")
    case = json.loads(Path(filename).read_text("utf-8"))
    if case.get("schema")!="asterion.e04-soft-target-placement-qualification/1" or case.get("executionAuthorized") is not True:
        raise OwnedFault("permission_denied","Native soft-target qualification requires separate execution authorization")
    library = NativeLibrary(case["nativeLibrary"])
    source = case["produced"]
    with library.open(source["package"],**source["openOptions"]) as session:
        motion = _value(session,source,"/payload/motionConstruction")
        verification = _value(session,source,"/payload/motionVerification")
    assert verification["complete"] is True and verification["coherent"] is True
    sampled = motion["sampled"]
    assert sampled["softTrajectoryPlacement"] is True and sampled["externalForcePlacement"] is False
    times = list(map(_time,sampled["times"]))
    placed_sources = [c["placement"] for c in sampled["calls"] if c["placement"]]
    assert len(placed_sources) >= 2 and any(_time(row["speed"]) != 1 for row in placed_sources)
    assert all(row["effectScope"]=="time-only-soft-target" and row["strength"]==1 for row in placed_sources)
    solved = motion["solved"]
    assert solved["converged"] is True
    assert solved["externalForcePlacementObservation"] is None
    receipt = solved["softTrajectoryPlacementObservation"]
    assert receipt["retimedTargetOnly"] is True and receipt["receiverFeedbackPreserved"] is True
    assert receipt["betweenStepForceBalanceProved"] is False
    local_loads = (solved.get("physicalCorrection") or {}).get("loads")
    spring_was_used = damping_was_used = overlapping = False
    for i,frame in enumerate(solved["nativeMechanicalCycle"]["frames"],1):
        assert frame["step"] == i-1 and frame["forceVerification"]["state"] == "converged"
        assert _time(frame["integration"]["sourceClock"]["end"]) == times[i]
        q,v = frame["state"]["coordinates"], frame["state"]["velocity"]
        baseline = [0.] * len(q)
        if local_loads and local_loads["firstStep"] <= i <= local_loads["lastStep"]:
            baseline = local_loads["values"][i-local_loads["firstStep"]]
        summed = [[load] for load in baseline]
        pins = [set() for _ in q]
        for call in sampled["calls"]:
            pin = call["pin"]
            assert pin in receipt["sourcePins"]
            placement = call["placement"] or {}
            shift = _time(placement["sourceTimeShift"]) if placement else Fraction(0)
            raw = {f["id"]:f for f in call["invocation"]["result"]["fields"]}
            for placed in call["fields"]:
                field = raw[placed["id"]]
                driver = field["nativeDriver"]
                assert field["coordinateBinding"] == placed["coordinateBinding"]
                actual_ratio = driver["responseRetarget"]["forceUnitScale"]/driver["responseRetarget"]["coordinateScale"]
                k,d = (driver["responseRetarget"][x]*actual_ratio for x in ("stiffness","damping"))
                assert k==placed["nativeDriver"]["stiffness"] and d==placed["nativeDriver"]["damping"]
                target,target_rate = _field_value(driver,times[i]+shift)
                _same(target,placed["samples"][i]["value"])
                _same(target_rate,placed["samples"][i]["derivative"])
                for j,desired,velocity in zip(field["coordinateBinding"]["indices"],target,target_rate,strict=True):
                    spring, damper = k*(desired-q[j]),d*(velocity-v[j])
                    if abs(spring)>1e-8:spring_was_used=True
                    if abs(damper)>1e-8:damping_was_used=True
                    if abs(spring+damper)>1e-8:pins[j].add((pin["namespace"],pin["revision"]))
                    summed[j].append(spring+damper)
        overlapping |= any(len(group)>=2 for group in pins)
        _same(frame["forceVerification"]["evaluatedForces"],[math.fsum(row) for row in summed])
    assert spring_was_used and damping_was_used and overlapping
