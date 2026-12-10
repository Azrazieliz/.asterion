"""Authored D22 routing regression fixtures, never release evidence."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import OwnedFault
from asterion.owned.d22_transaction_trials import d22_capabilities, d22_joint_recovery_trial
from asterion.owned.experiment_authority import OPERATIONS, READ_ONLY


CHARACTER="0a000000-1100-4000-8000-000000000001"
THEME="0a000000-1100-4000-8000-000000000002"
COORDINATOR="0a000000-1100-4000-8000-000000000003"


def proposal():
    initial={CHARACTER:"a"*64,THEME:"b"*64}
    return {"id":"joint-d22","parent":{"epoch":0,"heads":initial,"transaction":None},
            "heads":{CHARACTER:"c"*64,THEME:"d"*64},
            "reads":[{"namespace":owner,"revision":revision,"records":{},"ranges":{},"constraints":[]}
                     for owner,revision in initial.items()],
            "writes":{owner:[owner+":00000000-0000-4000-8000-000000000004"] for owner in initial},
            "obligations":[{"predicate":"unit-shape-only"}],"witnesses":["e"*64],"retention_roots":["f"*64],
            "authority":{"grants":[{"namespace":owner,"proof":{"not-real":"unit shape only"}} for owner in initial]},
            "coordinator":COORDINATOR}


def trial(signed=None):
    return d22_joint_recovery_trial(participants={"character":"k01","theme":"k03"},
        owner_namespaces={"character":CHARACTER,"theme":THEME},signed_proposal=proposal() if signed is None else signed,
        export_policy={},max_input_bytes=1<<20,maximum_elements=128)


def requests(value):
    return value["request"]["experiments"]["candidate"]["steps"]


def test_d22_signed_vote_delivery_and_historical_query_use_live_actual_result_paths():
    frozen=trial()
    steps={step["id"]:step for step in requests(frozen)}
    pending=[step for step in steps.values() if step.get("expectedError")=="E_PENDING"]
    assert {step["id"] for step in pending}=={"pending-no-decision","pending-after-decision","pending-before-recover",
                                              "pending-partial-publication"}
    assert steps["durable-outbox"]["request"]["record"]["prepareVotes"]["k01"]=={"observedStep":"vote-character","pointer":""}
    assert steps["durable-outbox"]["request"]["receipts"]["k03"]["signature"]=={"observedStep":"sign-receipt-theme","pointer":"/proof"}
    assert steps["stage-delivery-theme"]["request"]["delivery"]=={"observedStep":"read-delivery-theme","pointer":"/delivery"}
    assert steps["exact-history"]["request"]["commonDecisionDigest"]=={
        "observedStep":"coherent-current","pointer":"/commonDecisionDigest"}
    assert set(frozen["workedObservations"])=={"actual_joint_prepare","durable_common_decision","unresolved_prepare"}
    for step in steps.values():
        if step.get("request"):
            assert step["request"]["operation"] in OPERATIONS["nativeTransaction"]
    assert {"coherentHistorical","coordinatorDelivery","completion"}<=READ_ONLY["nativeTransaction"]
    assert {"attestPrepareVote","stageDecisionDelivery","recordCoordinatorOutbox"}.isdisjoint(READ_ONLY["nativeTransaction"])


def test_d22_does_not_accept_an_assumed_joint_owner_or_unchanged_signed_candidate():
    value=proposal()
    value["authority"]["grants"].pop()
    with pytest.raises(OwnedFault,match="independent signed owner grants"):
        trial(value)
    value=proposal()
    value["heads"][CHARACTER]=value["parent"]["heads"][CHARACTER]
    with pytest.raises(OwnedFault,match="initial and new"):
        trial(value)


def test_d22_host_journal_and_recipient_cannot_change_mid_recovery():
    frozen=trial()
    participants={"character":"k01","theme":"k03","coordinator":"coordinator"}
    files={CHARACTER:"/fixture/k01",THEME:"/fixture/k03"}
    journals={role:"/fixture/"+role+"-journal" for role in participants}
    vote_authorities=frozen["truth"]["D22"]["participantVoteAuthorities"]
    hosts={}
    for step in requests(frozen):
        request=step.get("request")
        if request is None:
            continue
        role,operation=step["file"],request["operation"]
        hosts[step["id"]]={"/journal":journals[role],"/files":files,
            "/participant":participants[step["id"].removeprefix("read-delivery-")] if operation=="coordinatorDelivery" else participants[role],
            "/coordinators":[COORDINATOR],"/trustedKeys":{},"/coordinatorJournal":journals["coordinator"],
            "/participants":{participants[x]:{"journal":journals[x],"files":files} for x in ("character","theme")},
            "/transactionGrant":True,"/signingKeyFile":"/fixture/"+role+"-key","/participantVoteAuthorities":vote_authorities}
    caps=d22_capabilities(frozen,hosts)
    assert caps["coordinator"]["exact-history"].operation=="coherentHistorical"
    assert caps["theme"]["recover-theme"].maximum_calls==1
    swapped=deepcopy(hosts)
    swapped["stage-delivery-character"]["/journal"]=journals["theme"]
    with pytest.raises(OwnedFault,match="cannot substitute a journal"):
        d22_capabilities(frozen,swapped)
    swapped=deepcopy(hosts)
    swapped["read-delivery-theme"]["/participant"]=participants["character"]
    with pytest.raises(OwnedFault,match="different participant"):
        d22_capabilities(frozen,swapped)
