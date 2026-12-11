"""Future acceptance-routing tests; these do not execute or qualify E07."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.d13_writing_trials import bridge_rejection, freeze_route, independent_clock


def _budget():
    return Budget(16 << 20, 1 << 20, 16 << 20)


def _events():
    return {"closure": "signal", "clue": "radio", "approach": "walk", "ferry": "cross", "retrieval": "archive"}


def _bridge():
    return {"entity":"bridge","property":"open","closureAssertion":"sealed-closure",
            "openValue":True,"closedValue":False,"maximumAssertions":16}


def _clock():
    def event(identity, time, duration, causes=()):
        return {"id":identity,"time":time,"duration":duration,"causes":list(causes)}
    events = {row["id"]:row for row in [
        event("signal",960,0),event("radio",972,0),event("walk",972,4,["radio"]),
        event("cross",{"numerator":977,"denominator":1},7,["walk"]),event("archive",984,6,["cross"])]}
    return {"narrativeMemory":{"events":events},"plan":{"events":[deepcopy(events[k]) for k in ("walk","cross","archive")]},
            "causalTrace":{"canonicalWrite":False,"trace":[{"event":k,"causes":list(events[k]["causes"])}
                for k in ("walk","cross","archive")]}}


def test_d13_independent_clock_reconstructs_wait_and_retains_closure():
    truth = {"events":_events(),"maximumEvents":10,"maximumEdges":20}
    result = independent_clock(_clock(), truth, _budget())
    assert result["bridgeClosureMinutes"] == 960
    assert result["engineerTimelineMinutes"] == [972,976,977,984,990]


def test_d13_independent_clock_rejects_flattened_wait_and_disconnected_plan():
    truth = {"events":_events(),"maximumEvents":10,"maximumEdges":20}
    actual = _clock()
    actual["narrativeMemory"]["events"]["cross"]["time"] = 976
    actual["plan"]["events"][1]["time"] = 976
    with pytest.raises(OwnedFault,match="calculated times"):
        independent_clock(actual,truth,_budget())
    actual = _clock()
    actual["causalTrace"]["trace"][1]["causes"] = []
    actual["narrativeMemory"]["events"]["cross"]["causes"] = []
    with pytest.raises(OwnedFault,match="causal dependencies"):
        independent_clock(actual,truth,_budget())


def test_d13_frozen_route_does_not_accept_capture_from_the_request():
    revision = "a"*64
    route = {"producer":"writer","step":"produce","artifact":"d13-doc","format":"txt","maximumBytes":1024}
    call = {"method":"nativeInvoke","operation":"produce/discourse","revision":revision,
            "inputs":{"outputFormat":"txt"}}
    step = {"id":"produce","file":"writer","request":call,
        "artifacts":[{"id":"d13-doc","pointer":"/result/artifacts/0","kind":"inline-codec",
                      "mediaTypes":["text/plain"],"maximumBytes":1024}]}
    request = {"d13WritingRoute":route,"experiments":{"candidate":
               {"schema":"asterion.native-experiment/1","steps":[step]}}}
    truth = {"D13IndependentWriting":{"evidence":"blind","namespace":"57fc8243-d979-4a56-8629-a3ab6467322b",
             "revision":revision,"events":_events(),"maximumEvents":10,"maximumEdges":20,"bridge":_bridge()}}
    frozen = {"fixtures":["D13"],"evidence":"blind","profile":"E07"}
    assert freeze_route(request,frozen,truth,_budget())["truth"]["revision"] == revision
    step["artifacts"][0]["pointer"] = "/request/artifacts/0"
    with pytest.raises(OwnedFault,match="actual conventional"):
        freeze_route(request,frozen,truth,_budget())


def test_bridge_guard_checks_original_closure_and_rejects_conflicting_open_evidence():
    truth = {"events":_events(),"bridge":_bridge()}
    fact = {"entity":"bridge","property":"open","value":False,"status":"observed","start":960,"source":"signal"}
    body = {"sourceMemory":{"assertions":{"sealed-closure":fact}}}
    assert bridge_rejection(body,truth,_budget())["independentlyClosedAtDeparture"] is True
    wrong = deepcopy(body)
    wrong["sourceMemory"]["assertions"]["sealed-closure"]["end"] = 970
    with pytest.raises(OwnedFault,match="no independently identified closure"):
        bridge_rejection(wrong,truth,_budget())
    wrong = deepcopy(body)
    wrong["sourceMemory"]["assertions"]["unrelated-open"] = {**fact,"value":True,"start":965}
    with pytest.raises(OwnedFault,match="conflicting or actually supports departure"):
        bridge_rejection(wrong,truth,_budget())
