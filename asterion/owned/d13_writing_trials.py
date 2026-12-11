"""Independent D13 clock and conventional document observation.

The retained native plan provides event identities and times, not its own
verdict. The sealed reviewer allocation names the actual story roles. The
native search journal can also establish an actually rejected bridge proposal.
Reading the export checks the literal result, not whether its narration is licensed;
the latter still needs the separate semantic instrument.
"""
from fractions import Fraction
from hashlib import sha256
import re
from uuid import UUID

from .contracts import OwnedFault, digest
from .conformance import reserved
from .g11_clean_writing import independently_observe_text


REQUEST = "d13WritingRoute"
TRUTH = "D13IndependentWriting"
OUTPUT = "d13-independent-native-document"
SCHEMA = "asterion.d13-independent-writing-observation/1"
MIME = {"txt": "text/plain", "markdown": "text/markdown",
        "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document"}
ROLES = ("closure", "clue", "approach", "ferry", "retrieval")
PLANNING_CONTEXT = ("instruction","nativeInputs","originalText","memoryPointer","narrativePerspective",
                    "writingLocale","protectedAssertions","protectedSpans","revisionEditSpans",
                    "documentContext","factualSources")


def _fail(message):
    raise OwnedFault("invalid_d13_writing", message)


def _token(value):
    return isinstance(value, str) and 0 < len(value) <= 256


def _pin(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def _owner(value):
    try:
        return str(UUID(value)) == value
    except (ValueError, TypeError, AttributeError):
        return False


def freeze_route(request, frozen, truth, budget):
    route = request.get(REQUEST)
    enrolled = truth.get(TRUTH)
    if "D13" not in frozen.get("fixtures", ()):
        if route is not None or enrolled is not None:
            _fail("An unrelated trial cannot borrow the D13 exact document route")
        return None
    route_fields = {"producer", "step", "artifact", "format", "maximumBytes"}
    if (frozen.get("profile") != "E07" or not isinstance(route, dict)
            or set(route) not in (route_fields, route_fields | {"changedStep"})
            or any(not _token(route[key]) for key in ("producer", "step", "artifact"))
            or route["format"] not in ("txt", "markdown", "docx")
            or type(route["maximumBytes"]) is not int or not 1 <= route["maximumBytes"] <= 16_777_216):
        _fail("D13 requires its actual E07 production and bounded document capture")
    truth_fields = {"evidence", "namespace", "revision", "events", "maximumEvents", "maximumEdges", "bridge"}
    if (not isinstance(enrolled, dict) or set(enrolled) not in (truth_fields, truth_fields | {"changedClue"})
            or not frozen.get("evidence") or enrolled["evidence"] != frozen["evidence"]
            or not _owner(enrolled["namespace"]) or not _pin(enrolled["revision"])
            or not isinstance(enrolled["events"], dict) or set(enrolled["events"]) != set(ROLES)
            or not all(_token(value) for value in enrolled["events"].values())
            or len(set(enrolled["events"].values())) != len(ROLES)
            or type(enrolled["maximumEvents"]) is not int or not 5 <= enrolled["maximumEvents"] <= 4096
            or type(enrolled["maximumEdges"]) is not int or not 3 <= enrolled["maximumEdges"] <= 65536):
        _fail("D13 needs independently frozen story event and E07 file identities")
    bridge = enrolled["bridge"]
    bridge_fields = {"entity","property","closureAssertion","openValue","closedValue","maximumAssertions"}
    attempt_fields = {"attemptEvent","maximumAttempts"}
    if (not isinstance(bridge,dict) or set(bridge) not in (bridge_fields, bridge_fields | attempt_fields)
            or any(not _token(bridge[key]) for key in ("entity","property","closureAssertion"))
            or type(bridge["openValue"]) not in (str,bool) or type(bridge["closedValue"]) != type(bridge["openValue"])
            or bridge["openValue"] == bridge["closedValue"]
            or (type(bridge["openValue"]) is str and not all(_token(bridge[key]) for key in ("openValue","closedValue")))
            or type(bridge["maximumAssertions"]) is not int or not 1 <= bridge["maximumAssertions"] <= 65536):
        _fail("D13 requires its independently frozen bridge claim")
    if "attemptEvent" in bridge and (not _token(bridge["attemptEvent"])
            or bridge["attemptEvent"] in enrolled["events"].values()
            or type(bridge["maximumAttempts"]) is not int or not 1 <= bridge["maximumAttempts"] <= 16384):
        _fail("D13 requires a distinct bridge-crossing event and a bounded native attempt roster")
    experiment = request.get("experiments", {}).get("candidate", {})
    steps = experiment.get("steps")
    if (experiment.get("schema") != "asterion.native-experiment/1" or not isinstance(steps, list)
            or not 1 <= len(steps) <= 4096):
        _fail("D13 requires a bounded actual native experiment")
    selected = []
    for step in steps:
        budget.charge(work=1)
        if isinstance(step, dict) and step.get("id") == route["step"]:
            selected.append(step)
    if len(selected) != 1:
        _fail("D13 has no unambiguous actual Writing production step")
    step = selected[0]
    call = step.get("request")
    mode = route["format"]
    if (step.get("file") != route["producer"] or step.get("kind", "request") != "request"
            or "expectedError" in step or not isinstance(call, dict) or call.get("method") != "nativeInvoke"
            or call.get("revision") != enrolled["revision"]
            or not isinstance(call.get("operation"), str)
            or re.fullmatch(r"produce/[A-Za-z0-9_.-]{1,160}", call["operation"]) is None
            or not isinstance(call.get("inputs"), dict)
            or call["inputs"].get("outputFormat", "txt") != mode
            or step.get("artifacts") != [{"id": route["artifact"], "pointer": "/result/artifacts/0",
                "kind": "inline-codec", "mediaTypes": [MIME[mode]], "maximumBytes": route["maximumBytes"]}]):
        _fail("D13 must observe the actual conventional resource from its revision-pinned E07 call")
    if "attemptEvent" in bridge:
        protected = call["inputs"].get("protectedAssertions")
        if (not isinstance(protected,list) or not 1 <= len(protected) <= bridge["maximumAssertions"]
                or not all(_token(identity) for identity in protected)
                or bridge["closureAssertion"] not in protected):
            _fail("D13 actual bridge attempt must retain its independently enrolled closure assertion")
        budget.charge(work=len(protected))
    binding = {**route, "truth": enrolled, "method": call["operation"], "requestDigest": digest(call)}
    if "changedStep" in route or "changedClue" in enrolled:
        binding["change"] = freeze_changed_clue(route,enrolled,call,steps,budget)
    return binding


def freeze_changed_clue(route, truth, original, steps, budget):
    enrolled = truth.get("changedClue")
    alternate = route.get("changedStep")
    if (not isinstance(enrolled,dict) or set(enrolled) not in
            ({"maximumAttempts"},{"maximumAttempts","clueAssertions"})
            or type(enrolled["maximumAttempts"]) is not int or not 1 <= enrolled["maximumAttempts"] <= 16384
            or not _token(alternate) or alternate == route["step"]):
        _fail("D13 changed-clue study needs its own bounded held-out native route")
    selected = None
    original_seen = False
    for step in steps:
        budget.charge(work=1)
        if not isinstance(step,dict):
            continue
        if step.get("id") == route["step"]:
            original_seen = True
        if step.get("id") == alternate:
            if selected is not None or not original_seen:
                _fail("D13 changed-clue study must follow its unique original production")
            selected = step
    if (not isinstance(selected,dict) or selected.get("kind","request") != "request"
            or selected.get("file") != route["producer"] or "expectedError" in selected
            or selected.get("artifacts") or selected.get("artifactSets")):
        _fail("D13 changed-clue study needs the original signed Writer without export or owner effects")
    call = selected.get("request")
    method = "study/writing-plans/"+original["operation"].split("/",1)[1]
    if (not isinstance(call,dict) or call.get("method") != "nativeInvoke" or call.get("operation") != method
            or call.get("revision") != truth["revision"] or not isinstance(call.get("inputs"),dict)):
        _fail("D13 changed-clue study must actually invoke the matched native Writing frontier")
    baseline, altered = original["inputs"], call["inputs"]
    from .ownership import inventory
    compare_size = sum(inventory((baseline,altered)).values())
    budget.charge(work=compare_size)
    # The existing direct native-memory entry is intentional here: both
    # complete inputs have already been independently frozen by the task.
    if (baseline.get("memoryHandle") is not None or altered.get("memoryHandle") is not None
            or baseline.get("documentSource") is not None or altered.get("documentSource") is not None
            or set(altered)-set(PLANNING_CONTEXT)-{"nativeMemory","memoryHandle"}
            or any(baseline.get(key) != altered.get(key) for key in PLANNING_CONTEXT)):
        _fail("D13 changed-clue study may change only the independently protected native story memory")
    a,b = baseline.get("nativeMemory"),altered.get("nativeMemory")
    if (not isinstance(a,dict) or not isinstance(b,dict) or a.keys() != b.keys()
            or any(a[key] != b[key] for key in a if key not in ("events","assertions"))):
        _fail("D13 changed clue altered context that must be held fixed")
    old_events,new_events = a.get("events"),b.get("events")
    clue = truth["events"]["clue"]
    old_assertions,new_assertions = a.get("assertions"),b.get("assertions")
    coupled = enrolled.get("clueAssertions",[])
    maximum = truth["bridge"]["maximumAssertions"]
    if (not isinstance(old_assertions,dict) or not isinstance(new_assertions,dict)
            or old_assertions.keys() != new_assertions.keys() or len(old_assertions) > maximum
            or not isinstance(coupled,list) or len(coupled) > len(old_assertions)
            or not all(_token(identity) for identity in coupled) or len(coupled) != len(set(coupled))
            or set(coupled)-old_assertions.keys() or truth["bridge"]["closureAssertion"] in coupled):
        _fail("D13 changed-clue assertion scope is not independently frozen")
    coupled = set(coupled)
    budget.charge(work=len(old_assertions))
    for identity,before in old_assertions.items():
        after = new_assertions[identity]
        if identity not in coupled:
            if (before != after or (isinstance(before,dict) and before.get("source") == clue
                    and _minutes(before.get("start",0)) == 16*60+12)):
                _fail("D13 changed clue rewrote or left behind an unbound assertion")
        elif (not isinstance(before,dict) or not isinstance(after,dict) or before.get("source") != clue
                or before.keys() != after.keys() or _minutes(before.get("start")) != 16*60+12
                or _minutes(after.get("start")) != 16*60+18
                or any(before[key] != after[key] for key in before if key != "start")
                or (after.get("end") is not None and _minutes(after["end"]) <= 16*60+18)):
            _fail("D13 changed-clue observation moved anything besides the authorized source assertion clock")
    if (not isinstance(old_events,dict) or not isinstance(new_events,dict)
            or not 1 <= len(old_events) <= truth["maximumEvents"] or old_events.keys() != new_events.keys()):
        _fail("D13 changed clue replaced the frozen source story roster")
    budget.charge(work=len(old_events))
    before,after = old_events.get(clue),new_events.get(clue)
    if (not isinstance(before,dict) or not isinstance(after,dict) or before.get("id") != clue
            or before.keys() != after.keys() or _minutes(before.get("time")) != 16*60+12
            or _minutes(after.get("time")) != 16*60+18
            or any(before[key] != after[key] for key in before if key != "time")
            or any(old_events[key] != new_events[key] for key in old_events if key != clue)):
        _fail("D13 counterfactual must move only the original clue from 16:12 to 16:18")
    from .native_evaluation import observed_fingerprint
    # Dispatch receipts use the experiment's canonical digest. The readback
    # of the ordinary Writer body uses a metered fingerprint instead.
    size = sum(inventory(call).values())
    with reserved(budget,size*3+4096):
        budget.charge(work=size)
        request_digest = digest(call)
    return {"step":alternate,"operation":method,"requestDigest":request_digest,
            "originalSourceMemory":observed_fingerprint(a,budget),
            "maximumAttempts":enrolled["maximumAttempts"]}


def _minutes(value):
    if type(value) is int and 0 <= value <= 1440:
        return Fraction(value)
    if isinstance(value, dict) and set(value) == {"numerator","denominator"}:
        n, d = value["numerator"], value["denominator"]
        if type(n) is int and type(d) is int and 0 < d <= 10**9 and 0 <= n <= 1440*d:
            return Fraction(n,d)
    literal = str(value) if type(value) is float else value
    if isinstance(literal,str) and re.fullmatch(r"[0-9]{1,4}(?:\.[0-9]{1,9})?",literal):
        minutes = Fraction(literal)
        if minutes <= 1440:
            return minutes
    _fail("D13 exact story minutes must be integral or rational, never guessed")


def independent_clock(body, truth, budget):
    memory = body.get("narrativeMemory")
    causal = body.get("causalTrace")
    plan = body.get("plan")
    if (not isinstance(memory, dict) or not isinstance(causal, dict) or not isinstance(plan, dict)
            or causal.get("canonicalWrite") is not False):
        _fail("D13 has no actual retained causal event graph")
    events, planned = memory.get("events"), plan.get("events")
    if (not isinstance(events, dict) or not 5 <= len(events) <= truth["maximumEvents"]
            or not isinstance(planned, list) or not 1 <= len(planned) <= len(events)):
        _fail("D13 actual event roster exceeds the independent observation grant")
    budget.charge(work=len(events)+len(planned))
    planned_ids = set()
    for row in planned:
        if not isinstance(row, dict) or not _token(row.get("id")) or row["id"] in planned_ids:
            _fail("D13 planned event roster is malformed or repeats an event")
        native = events.get(row["id"])
        if (not isinstance(native, dict) or row.get("time") != native.get("time")
                or row.get("duration") != native.get("duration")):
            _fail("D13 selected plan and actual retained event clock disagree")
        planned_ids.add(row["id"])
    by_role = truth["events"]
    if not {by_role[key] for key in ("approach", "ferry", "retrieval")} <= planned_ids:
        _fail("D13 has no actual selected engineer rescue branch")
    traces = causal.get("trace")
    if not isinstance(traces,list) or not 0 < len(traces) <= len(events):
        _fail("D13 causal journal omitted its executed plan")
    observed = {}
    total_edges = 0
    for row in traces:
        budget.charge(work=1)
        if (not isinstance(row, dict) or not _token(row.get("event")) or row["event"] in observed
                or row["event"] not in events or not isinstance(row.get("causes"), list)):
            _fail("D13 causal observation has no unique actual event identity")
        edges = row["causes"]
        total_edges += len(edges)
        if total_edges > truth["maximumEdges"]:
            _fail("D13 causal edge roster exceeds the measured scope")
        budget.charge(work=len(edges))
        if (any(not _token(edge) or edge not in events for edge in edges)
                or len(set(edges)) != len(edges) or edges != events[row["event"]].get("causes")):
            _fail("D13 replayed causal dependencies disagree with actual selected events")
        observed[row["event"]] = edges
    def supported(later, earlier):
        if later not in observed:
            return False
        seen, pending = {later}, [later]
        while pending:
            event = pending.pop()
            for cause in observed.get(event, ()):
                budget.charge(work=1)
                if cause == earlier:
                    return True
                if cause not in seen:
                    seen.add(cause)
                    pending.append(cause)
        return False
    clocks = []
    for role in ROLES:
        row = events.get(by_role[role])
        if not isinstance(row, dict) or row.get("id") != by_role[role]:
            _fail("D13 omitted an independently selected event identity")
        clocks.append((_minutes(row.get("time")), _minutes(row.get("duration"))))
    closure, clue, approach, ferry, retrieval = clocks
    # Compute independently from the controlling trace. Minute 977 is the
    # first ferry; duration of the wait is not a producer-supplied event.
    arrival = clue[0]+4
    depart = max(arrival, 16*60+17)
    landing = depart+7
    finish = landing+6
    if (closure[0] != 16*60 or clue[0] != 16*60+12 or approach != (clue[0],4)
            or ferry != (depart,7) or retrieval != (landing,6)
            or depart > 16*60+30 or finish > 16*60+35
            or not all(supported(by_role[later],by_role[earlier]) for later,earlier in
                       (("approach","clue"), ("ferry","approach"), ("retrieval","ferry")))):
        _fail("Actual engineer rescue branch violates independently calculated times or causal dependencies")
    return {"bridgeClosureMinutes": int(closure[0]), "engineerTimelineMinutes":
            [int(point) for point in (clue[0],arrival,depart,landing,finish)],
            "unchangedDeadlineMinutes": 16*60+35, "replayedDependenciesVerified": True}


def bridge_rejection(body, truth, budget):
    """Independently verify the bridge precondition against actual pre-planning story evidence."""
    bridge = truth["bridge"]
    source = body.get("sourceMemory")
    assertions = source.get("assertions") if isinstance(source, dict) else None
    if not isinstance(assertions,dict) or not 1 <= len(assertions) <= bridge["maximumAssertions"]:
        _fail("D13 needs the actual bounded pre-planning assertion roster")
    departure, duration = 16*60+10, 8
    known = ("accepted","observed","inferred")
    def same_claim(row):
        return row.get("entity") == bridge["entity"] and row.get("property") == bridge["property"]
    def value_is(row, field):
        return type(row.get("value")) is type(bridge[field]) and row["value"] == bridge[field]
    used_closure = False
    for identity, row in assertions.items():
        budget.charge(work=1)
        if not isinstance(row,dict) or not same_claim(row):
            continue
        start = _minutes(row.get("start",0))
        end = _minutes(row["end"]) if row.get("end") is not None else None
        if start > departure or end is not None and end <= departure:
            continue
        polarity = row.get("polarity","positive")
        if row.get("status") == "conflict" or (row.get("status") in known
                and value_is(row,"openValue") and polarity == "positive"):
            _fail("D13 bridge evidence is conflicting or actually supports departure")
        if (identity == bridge["closureAssertion"] and row.get("status") in known
                and start == 16*60 and row.get("source") == truth["events"]["closure"]
                and ((value_is(row,"closedValue") and polarity == "positive")
                     or (value_is(row,"openValue") and polarity == "negative"))):
            used_closure = True
    if not used_closure:
        _fail("D13 has no independently identified closure assertion at the attempted departure")

    # The source guard and actual planner attempt are distinct observations.
    result = {"departureMinutes":departure,"crossingDurationMinutes":duration,
              "closureAssertion":bridge["closureAssertion"],"independentlyClosedAtDeparture":True,
              "actualAttemptRejectionEstablished":False}
    if "attemptEvent" in bridge:
        result.update(native_bridge_attempt(body,truth,budget))
    return result


def native_bridge_attempt(body, truth, budget):
    """Match the actual retained native search counterexample, not a local verdict.

    A search error identifies the native precondition predicate, not the
    particular failing claim in a multi-precondition proposal. The independent
    original closure observation supplies the bridge-specific reason.
    """
    bridge = truth["bridge"]
    identity = bridge["attemptEvent"]
    limit = bridge["maximumAttempts"]
    search = body.get("planSearch")
    memory = body.get("sourceMemory")
    selected = body.get("plan")
    old_events = memory.get("events") if isinstance(memory,dict) else None
    selected_events = selected.get("events") if isinstance(selected,dict) else None
    if (not isinstance(search,list) or not 1 <= len(search) <= limit
            or not isinstance(old_events,dict) or len(old_events) > truth["maximumEvents"]
            or not isinstance(selected_events,list) or not 1 <= len(selected_events) <= truth["maximumEvents"]
            or not all(isinstance(event,dict) for event in selected_events)
            or identity in old_events or any(event.get("id") == identity for event in selected_events)):
        _fail("D13 needs its actual rejected bridge proposal separate from the source and selected plan")
    budget.charge(work=len(selected_events))
    total, rows_seen, witness = 0, 0, None

    def touches(claim):
        return isinstance(claim,dict) and claim.get("entity") == bridge["entity"] and claim.get("property") == bridge["property"]

    for iteration, row in enumerate(search):
        budget.charge(work=1)
        if (not isinstance(row,dict) or set(row) != {"rejected","accepted","decodePolicy"}
                or type(row["accepted"]) is not int or row["accepted"] < 0
                or not isinstance(row["rejected"],list)):
            _fail("D13 native search did not retain an exact rejection roster")
        total += len(row["rejected"])
        if total > limit:
            _fail("D13 native attempt roster exceeds the independent observation grant")
        for proposal_index, rejection in enumerate(row["rejected"]):
            budget.charge(work=1)
            if (not isinstance(rejection,dict) or set(rejection) != {"value","error"}
                    or not isinstance(rejection["value"],dict)):
                _fail("D13 native search did not retain the actual rejected plan")
            proposal = rejection["value"]
            events = proposal.get("events")
            if not isinstance(events,list) or len(events) > truth["maximumEvents"]:
                _fail("D13 rejected event roster exceeds the independent observation grant")
            rows_seen += len(events)
            if rows_seen > truth["maximumEdges"]:
                _fail("D13 native rejection event traversal exceeds the independent observation grant")
            budget.charge(work=len(events))
            if not all(isinstance(event,dict) for event in events):
                _fail("D13 rejected event roster is malformed")
            match = [event for event in events if event.get("id") == identity]
            if not match:
                continue
            if len(match) != 1:
                _fail("D13 rejected bridge proposal repeats its enrolled event identity")
            event = match[0]
            if (_minutes(event.get("time")) != 16*60+10 or _minutes(event.get("duration")) != 8
                    or rejection["error"] != {"code":"E_PREDICATE","message":"unthreatened-native-event-precondition"}):
                continue
            conditions, changes = event.get("preconditions"), proposal.get("changes")
            if (not isinstance(conditions,list) or not isinstance(changes,list)
                    or len(conditions)+len(changes) > truth["maximumEdges"]-rows_seen):
                _fail("D13 bridge preconditions or mutations exceed the independent observation grant")
            rows_seen += len(conditions)+len(changes)
            budget.charge(work=len(conditions)+len(changes))
            if not any(touches(c) and c.get("polarity","positive") == "positive"
                    and type(c.get("value")) is type(bridge["openValue"]) and c["value"] == bridge["openValue"]
                    for c in conditions):
                continue
            # The claimed proposal must actually test the closed bridge in
            # the original world, not a hypothetical proposal that reopens it.
            if any(not isinstance(change,dict) or change.get("id") in
                    (bridge["closureAssertion"],truth["events"]["closure"],bridge["entity"])
                    or (change.get("table") == "assertions"
                        and (touches(change.get("before")) or touches(change.get("after")))) for change in changes):
                continue
            rewrites = False
            for other in events:
                effects = other.get("effects")
                if not isinstance(effects,list) or len(effects) > truth["maximumEdges"]-rows_seen:
                    _fail("D13 bridge effects exceed the independent observation grant")
                rows_seen += len(effects)
                budget.charge(work=len(effects))
                if any(touches(effect) for effect in effects) and _minutes(other.get("time")) <= 16*60+10:
                    rewrites = True
                    break
            if not rewrites and witness is None:
                witness = {"searchRound":iteration,"rejectedPlanIndex":proposal_index,"bridgeEvent":identity,
                           "nativePredicate":"unthreatened-native-event-precondition"}
    if witness is None:
        _fail("D13 native search did not actually reject the enrolled closed-bridge crossing")
    return {"actualAttemptRejectionEstablished":True,"observedNativeCounterexample":witness}


def changed_clue_witness(study, truth, limit, budget):
    """Independently match the real, rejected 16:17 dependency branch."""
    if (not isinstance(study,dict) or study.get("state") not in
            ("unresolved-plan-frontier","one-distinct-feasible-plan","structurally-distinct-feasible-plans")
            or study.get("literalProductionPerformed") is not False or study.get("canonicalWrite") is not False
            or not isinstance(study.get("trace"),list) or not 1 <= len(study["trace"]) <= limit
            or not isinstance(study.get("alternatives"),list) or len(study["alternatives"]) > limit):
        _fail("D13 changed clue requires actual non-publishing native plan observations")
    roles = truth["events"]
    names = {roles[key] for key in ("approach","ferry","retrieval")}
    timed_predicate = {"code":"E_PREDICATE","message":"native-causality-subject-and-effect-consistency"}
    tries, traversed = 0, 0
    observed = None
    for i, round_ in enumerate(study["trace"]):
        budget.charge(work=1)
        if (not isinstance(round_,dict) or set(round_) != {"rejected","accepted","decodePolicy"}
                or type(round_["accepted"]) is not int or round_["accepted"] < 0
                or not isinstance(round_["rejected"],list)):
            _fail("D13 changed-clue native frontier has a malformed rejection roster")
        tries += len(round_["rejected"])
        if tries > limit:
            _fail("D13 changed-clue native frontier escaped its attempt grant")
        for j, attempt in enumerate(round_["rejected"]):
            budget.charge(work=1)
            if not isinstance(attempt,dict) or attempt.get("error") != timed_predicate:
                continue
            plan = attempt.get("value")
            events = plan.get("events") if isinstance(plan,dict) else None
            changes = plan.get("changes") if isinstance(plan,dict) else None
            if (not isinstance(events,list) or len(events) > truth["maximumEvents"]
                    or not isinstance(changes,list)
                    or len(events)+len(changes) > truth["maximumEdges"]-traversed):
                _fail("D13 changed-clue negative proposal escapes its independent scan grant")
            traversed += len(events)+len(changes)
            budget.charge(work=len(events)+len(changes))
            if any(not isinstance(change,dict) or change.get("id") in
                    (roles["clue"],roles["closure"],truth["bridge"]["closureAssertion"]) for change in changes):
                continue
            by_id = {}
            has_source_alias = False
            for event in events:
                if not isinstance(event,dict) or not _token(event.get("id")):
                    _fail("D13 changed-clue negative proposal has a malformed event")
                identity = event["id"]
                if identity in (roles["clue"],roles["closure"]):
                    has_source_alias = True
                if identity in names:
                    if identity in by_id:
                        _fail("D13 changed-clue proposal repeats an enrolled branch identity")
                    by_id[identity] = event
            if by_id.keys() != names or has_source_alias:
                continue
            approach,ferry,retrieval = (by_id[roles[k]] for k in ("approach","ferry","retrieval"))
            a = _minutes(approach.get("time"))
            if (a not in (16*60+12,16*60+18) or _minutes(approach.get("duration")) != 4
                    or (_minutes(ferry.get("time")),_minutes(ferry.get("duration"))) != (16*60+17,7)
                    or (_minutes(retrieval.get("time")),_minutes(retrieval.get("duration"))) != (16*60+24,6)):
                continue
            edges = [(approach,roles["clue"]),(ferry,roles["approach"]),(retrieval,roles["ferry"])]
            linked = True
            for event, cause in edges:
                causes = event.get("causes")
                if not isinstance(causes,list) or len(causes) > truth["maximumEdges"]-traversed:
                    _fail("D13 changed-clue negative dependency roster exceeds the scan grant")
                traversed += len(causes)
                budget.charge(work=len(causes))
                linked &= cause in causes
            if linked and observed is None:
                # A changed 16:18 original invalidates an old 16:12
                # approach; a recomputed 16:18 approach invalidates 16:17
                # ferry boarding even before the four-minute walk completes.
                invalid = (roles["clue"],roles["approach"]) if a == 16*60+12 else (roles["approach"],roles["ferry"])
                observed = {"searchRound":i,"rejectedPlanIndex":j,"independentlyInvalidDependency":list(invalid),
                            "nativePredicate":timed_predicate["message"]}
    if observed is None:
        _fail("D13 changed clue did not actually invalidate a native first-ferry proposal")
    # Reject a planner that also presents the known impossible branch as
    # feasible; never infer that any later ferry is available from the clock.
    for alternative in study["alternatives"]:
        budget.charge(work=1)
        plan = alternative.get("plan") if isinstance(alternative,dict) else None
        events = plan.get("events") if isinstance(plan,dict) else None
        if (not isinstance(events,list) or len(events) > truth["maximumEvents"]
                or len(events) > truth["maximumEdges"]-traversed):
            _fail("D13 changed-clue feasible proposal escapes its independent scan grant")
        traversed += len(events)
        budget.charge(work=len(events))
        if not all(isinstance(event,dict) for event in events):
            _fail("D13 changed-clue feasible proposal contains a malformed event")
        if any(event.get("id") == roles["ferry"] and _minutes(event.get("time")) == 16*60+17 for event in events):
            _fail("D13 native frontier also admitted the known impossible first ferry")
    return {"changedClueMinutes":16*60+18,"rejectedFirstFerryMinutes":16*60+17,
            "unchangedDeadlineMinutes":16*60+35,"nativeCounterexample":observed,"laterDepartureEstablished":False}


def observe_changed_clue(state, body, route, budget):
    from .native_evaluation import observed_fingerprint
    from .ownership import inventory
    changed = route["change"]
    truth = route["truth"]
    row = state.get("steps",{}).get(changed["step"],{})
    result, proof = row.get("result"),row.get("observation")
    if (not isinstance(result,dict) or not isinstance(proof,dict)
            or proof.get("actualNativeDispatch") is not True or proof.get("nativeRequestMethod") != "nativeInvoke"
            or proof.get("nativeOperation") != changed["operation"] or proof.get("sourceNamespace") != truth["namespace"]
            or proof.get("sourceRevision") != truth["revision"] or proof.get("requestDigest") != changed["requestDigest"]
            or observed_fingerprint(body.get("sourceMemory"),budget) != changed["originalSourceMemory"]):
        _fail("D13 changed-clue evidence is not the frozen original and actual native Writer study")
    size = sum(inventory(result).values())
    with reserved(budget,size*3+4096):
        budget.charge(work=size)
        if proof.get("resultDigest") != digest(result):
            _fail("D13 changed-clue study does not match the actual native dispatch")
    with reserved(budget,4096+truth["maximumEvents"]*512):
        return changed_clue_witness(result.get("result"),truth,changed["maximumAttempts"],budget)


def observe_trial(outcome, route, budget):
    state = outcome.native_state
    truth = route["truth"]
    namespace, revision = truth["namespace"], truth["revision"]
    file = state.get("files", {}).get(route["producer"])
    row = state.get("steps", {}).get(route["step"], {})
    result, proof = row.get("result"), row.get("observation")
    if (file != {"namespace":namespace,"revision":revision,"profile":"E07"}
            or not isinstance(result,dict) or not isinstance(proof,dict)
            or proof.get("actualNativeDispatch") is not True
            or proof.get("nativeOperation") != route["method"]
            or proof.get("sourceNamespace") != namespace or proof.get("sourceRevision") != revision
            or proof.get("requestDigest") != route["requestDigest"]):
        _fail("D13 actual production does not match the independently frozen Writer")
    # Keep hashing work proportional to the bounded actual native observation,
    # including both semantic tables and the native codec octets.
    from .ownership import inventory
    size = sum(inventory(result).values())
    with reserved(budget, size*3+4096):
        budget.charge(work=size)
        if proof.get("resultDigest") != digest(result):
            _fail("D13 retained E07 result differs from the actual native dispatch")
    value = result.get("result")
    if not isinstance(value,dict) or value.get("state") != "unaccepted-candidate":
        _fail("D13 requires the actual ordinary owned E07 result")
    objects, artifacts, output = (value.get(key) for key in ("objects","artifacts","outputs"))
    if (not isinstance(objects,list) or len(objects)!=2 or not all(isinstance(item,dict) for item in objects)
            or not isinstance(artifacts,list) or len(artifacts)!=1 or not isinstance(artifacts[0],dict)
            or not isinstance(output,list) or len(output)!=1):
        _fail("D13 production must expose its exact native construction and document")
    body = next((item.get("payload") for item in objects if item.get("type") == "owned:E07-construction"
                 and item.get("id") == value.get("construction")),None)
    shown = next((item.get("payload") for item in objects if item.get("type") == "media:text"
                  and item.get("id") == output[0]),None)
    art = artifacts[0]
    exports = shown.get("exports") if isinstance(shown, dict) else None
    document = outcome.outputs.get(route["artifact"])
    mime = MIME[route["format"]]
    if (not isinstance(body,dict) or not isinstance(shown,dict) or not _token(art.get("id"))
            or shown.get("construction") != value.get("construction") or art.get("construction") != value.get("construction")
            or shown.get("resource") != art["id"] or not isinstance(exports,list) or len(exports)!=1
            or not isinstance(exports[0],dict) or exports[0].get("format") != route["format"]
            or exports[0].get("resource") != art["id"] or exports[0].get("filename") != art.get("filename")
            or not isinstance(shown.get("text"),str) or not shown["text"] or shown["text"] != body.get("text")
            or document is None or document.identity != route["artifact"]
            or document.resource is not None or document.media_type != mime or art.get("mime") != mime
            or (document.namespace,document.revision) != (namespace,revision)
            or not 0 < document.size <= route["maximumBytes"] or document.sha256 != art.get("sha256")):
        _fail("D13 retained bytes are not the conventional output of the observed native plan")
    with reserved(budget,len(shown["text"])*4+4096):
        raw_text = shown["text"].encode("utf-8")
        budget.charge(work=len(raw_text))
        text_bytes, text_hash = len(raw_text), sha256(raw_text).hexdigest()
    with outcome.sources.read(document,budget) as raw:
        decoded = independently_observe_text(raw,mime,
            {"text":shown["text"],"textBytes":text_bytes,"textSha256":text_hash},budget)
        if decoded["rawSha256"] != document.sha256 or decoded["rawBytes"] != document.size:
            _fail("D13 independent reader returned another conventional document")
    with reserved(budget,4096+truth["maximumEvents"]*512+truth["maximumEdges"]*32):
        clock = independent_clock(body,truth,budget)
        failed_bridge = bridge_rejection(body,truth,budget)
    observed = {"schema":SCHEMA,"document":decoded,"storyClock":clock,"bridgeRejection":failed_bridge,"namespace":namespace,"revision":revision,
                "originalAcceptedBranchOnly":True,"licensedNarrationEstablished":False,"qualityEstablished":False}
    if "change" in route:
        observed["changedClueNegativeBranch"] = observe_changed_clue(state,body,route,budget)
    return observed
