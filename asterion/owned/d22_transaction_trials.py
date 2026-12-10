"""Actual D22 durable joint-transaction admission and recovery instrument.

The owners supply existing independent, signed package revisions and their
signed full-scope prepare proposal. The recipe requests genuine live participant
attestations, coordinator signing, durable delivery, recovery and readback
through the standard native experiment host. Historical and pending are kept
distinct. This stage does not claim process-crash injection, a missing-source
failure, old material replay, independent conflict resolution, or rollback.
"""
from __future__ import annotations

from copy import deepcopy
import re
from uuid import UUID

from .contracts import OwnedFault
from .experiment_authority import ExperimentCapability
from .wp03_visual_trials import eq, exact_measure, ref, relative_equal, result_path, truth_check
from .wp09_shared_trials import freeze_shared_task


ROLES=("character","theme")
IDENTIFIER=re.compile(r"[A-Za-z0-9_-]{1,160}")
HEX64=re.compile(r"[0-9a-f]{64}")
PROPOSAL_FIELDS={"id","parent","heads","reads","writes","obligations","witnesses",
                 "authority","retention_roots","coordinator"}
STAGE_METRIC="D22/joint_durable_recovery"


def fail(message,**details):
    raise OwnedFault("incomplete_worked_fixture",message,**details)


def _identity(value,field):
    if not isinstance(value,str) or not IDENTIFIER.fullmatch(value):
        fail("D22 requires an exact bounded transaction or participant identity",field=field)
    return value


def _namespace(value):
    try:
        if str(UUID(value))!=value:
            raise ValueError
    except (AttributeError,TypeError,ValueError) as error:
        raise OwnedFault("incomplete_worked_fixture","D22 requires an exact canonical signed package namespace") from error
    return value


def _sha(value):
    return isinstance(value,str) and HEX64.fullmatch(value) is not None


def _proposal(proposal,owners):
    if not isinstance(proposal,dict) or set(proposal)!=PROPOSAL_FIELDS:
        fail("D22 needs the actual signed full-scope prepare proposal")
    parent=proposal["parent"]
    heads=proposal["heads"]
    names=set(owners)
    if (not isinstance(parent,dict) or set(parent)!={"epoch","heads","transaction"}
            or type(parent["epoch"]) is not int or parent["epoch"]!=0 or parent["transaction"] is not None
            or not isinstance(parent["heads"],dict) or not isinstance(heads,dict)
            or set(parent["heads"])!=names or set(heads)!=names
            or any(not _sha(heads[owner]) or not _sha(parent["heads"][owner])
                   or heads[owner]==parent["heads"][owner] for owner in names)):
        fail("D22 needs the exact initial and new Character/Theme revisions in both participants")
    authority=proposal["authority"]
    grants=authority.get("grants") if isinstance(authority,dict) else None
    if (not isinstance(grants,list) or len(grants)!=2 or any(not isinstance(item,dict) for item in grants)
            or {item.get("namespace") for item in grants}!=names):
        fail("D22 needs both actual independent signed owner grants, not a joined or assumed owner")
    writes=proposal["writes"]
    if (not isinstance(writes,dict) or set(writes)!=names or any(not isinstance(writes[owner],list)
            or not writes[owner] or any(not isinstance(value,str) or not value.startswith(owner+":")
                                        for value in writes[owner]) for owner in names)):
        fail("D22 requires the nonempty native write footprint of each participant")
    for key in ("witnesses","retention_roots"):
        values=proposal[key]
        if not isinstance(values,list) or not values or any(not _sha(value) for value in values):
            fail("D22 requires the actual retained independent witness and required closure roots",field=key)
    if not isinstance(proposal["obligations"],list) or not proposal["obligations"]:
        fail("D22 must verify the actual protected contact and correspondence before joint publication")
    reads=proposal["reads"]
    if (not isinstance(reads,list) or not all(isinstance(row,dict) for row in reads)
            or not names<={row.get("namespace") for row in reads
                           if row.get("revision")==parent["heads"].get(row.get("namespace"))}):
        fail("D22 must carry an exact unchanged parent read guard from both signed owners")
    _namespace(proposal["coordinator"])
    _identity(proposal["id"],"transaction")
    return deepcopy(proposal)


def _step(identity,role,operation,*,expected_error=None,**arguments):
    row={"id":identity,"file":role,"request":{"method":"nativeTransaction","operation":operation,
                                               "hostBinding":identity,**deepcopy(arguments)}}
    if expected_error is not None:
        row["expectedError"]=expected_error
    return row


def d22_joint_recovery_trial(*,participants,owner_namespaces,signed_proposal,
                            export_policy,max_input_bytes,maximum_elements):
    """Freeze real 2PC stages with live authentic result selectors, no supplied votes."""
    if (not isinstance(participants,dict) or set(participants)!=set(ROLES)
            or not isinstance(owner_namespaces,dict) or set(owner_namespaces)!=set(ROLES)):
        fail("D22 must separately bind two actual native participant stores")
    ids={role:_identity(participants[role],"participant") for role in ROLES}
    owners={role:_namespace(owner_namespaces[role]) for role in ROLES}
    if len(set(ids.values()))!=2 or len(set(owners.values()))!=2:
        fail("D22 Character and Theme cannot share a participant or an owner namespace")
    proposal=_proposal(signed_proposal,owners.values())
    coordinator,transaction=proposal["coordinator"],proposal["id"]
    initial=deepcopy(proposal["parent"]["heads"])
    target=deepcopy(proposal["heads"])
    steps=[]
    steps.extend(_step("initialize-"+role,role,"initialize",heads=initial) for role in ROLES)
    steps.extend(_step("prepare-"+role,role,"prepare",proposal=proposal) for role in ROLES)
    steps.extend(_step("pending-"+role,role,"recover") for role in ROLES)
    steps.append(_step("pending-no-decision","coordinator","coherentState",transaction=transaction,expected_error="E_PENDING"))
    steps.extend(_step("vote-"+role,role,"attestPrepareVote",transaction=transaction,namespace=owners[role]) for role in ROLES)

    votes={ids[role]:ref("vote-"+role,"/body/proposalDigest") for role in ROLES}
    vote_authorities={ids[role]:owners[role] for role in ROLES}
    body={"transaction":transaction,"decision":"commit","proposals":votes,"votes":votes,
          "participantVoteAuthorities":vote_authorities}
    steps.append(_step("sign-common","coordinator","signCoordinator",namespace=coordinator,body=body))
    receipts={}
    for role in ROLES:
        receipt={"transaction":transaction,"proposal_digest":votes[ids[role]],"coordinator":coordinator,
                 "decision":"commit","participants":votes}
        steps.append(_step("sign-receipt-"+role,"coordinator","signDecision",namespace=coordinator,receipt=receipt))
        receipts[ids[role]]={**receipt,"signature":ref("sign-receipt-"+role,"/proof")}
    common={"coordinator":coordinator,"body":body,"proof":ref("sign-common","/proof"),
            "prepareVotes":{ids[role]:ref("vote-"+role) for role in ROLES}}
    steps.append(_step("durable-outbox","coordinator","recordCoordinatorOutbox",record=common,receipts=receipts))
    steps.append(_step("pending-after-decision","coordinator","coherentState",transaction=transaction,expected_error="E_PENDING"))
    for role in ROLES:
        steps.append(_step("read-delivery-"+role,"coordinator","coordinatorDelivery",transaction=transaction))
        steps.append(_step("stage-delivery-"+role,role,"stageDecisionDelivery",
                           delivery=ref("read-delivery-"+role,"/delivery")))
        steps.append({"id":"reopen-"+role,"kind":"reopen","file":role})
    steps.append(_step("pending-before-recover","coordinator","coherentState",transaction=transaction,expected_error="E_PENDING"))
    steps.append(_step("recover-character","character","recover"))
    steps.append(_step("pending-partial-publication","coordinator","coherentState",transaction=transaction,
                       expected_error="E_PENDING"))
    steps.append(_step("recover-theme","theme","recover"))
    steps.append(_step("coherent-current","coordinator","coherentState",transaction=transaction))
    steps.append(_step("exact-history","coordinator","coherentHistorical",transaction=transaction,
                       commonDecisionDigest=ref("coherent-current","/commonDecisionDigest")))
    steps.extend(_step("completion-"+role,role,"completion",transaction=transaction) for role in ROLES)

    prepare=[]
    for role in ROLES:
        prepare.extend([
            eq(result_path("prepare-"+role,"/status"),"prepared"),
            eq(result_path("prepare-"+role,"/published"),False),
            eq(result_path("pending-"+role,"/recovery/0/status"),"prepared_pending_decision"),
            truth_check(result_path("pending-"+role,"/recovery/0/historical/heads"),"/D22/initialHeads"),
            eq(result_path("vote-"+role,"/body/participant"),ids[role]),
            eq(result_path("vote-"+role,"/body/issuer"),owners[role]),
            relative_equal(result_path("vote-"+role,"/body/proposalDigest"),result_path("prepare-"+role,"/proposalDigest")),
            eq(result_path("stage-delivery-"+role,"/status"),"participant_delivery_staged"),
            eq(result_path("stage-delivery-"+role,"/claimsCommonCurrent"),False),
            eq(result_path("recover-"+role,"/recovery/0/decision"),"commit"),
            truth_check(result_path("recover-"+role,"/recovery/0/vector/heads"),"/D22/committedHeads"),
            eq(result_path("completion-"+role,"/status"),"historical_completion"),
            truth_check(result_path("completion-"+role,"/historicalVector/heads"),"/D22/committedHeads"),
            eq(result_path("completion-"+role,"/claimsCurrent"),False),
        ])
    pending=[]
    for phase in ("pending-no-decision","pending-after-decision","pending-before-recover","pending-partial-publication"):
        path="/native_state/steps/"+phase+"/observation"
        pending.extend([eq(path+"/actualNativeDispatch",True),eq(path+"/nativeRequestMethod","nativeTransaction"),
                        eq(path+"/actualCode","E_PENDING")])
    checks=[*prepare,*pending,eq(result_path("durable-outbox","/status"),"coordinator_outbox_staged"),
            eq(result_path("durable-outbox","/claimsCommonCurrent"),False),eq(result_path("durable-outbox","/deliveries"),2),
            eq(result_path("coherent-current","/status"),"coherent_current"),
            eq(result_path("coherent-current","/claimsCurrent"),True),
            truth_check(result_path("coherent-current","/heads"),"/D22/committedHeads"),
            eq(result_path("exact-history","/status"),"coherent_historical"),
            eq(result_path("exact-history","/claimsCurrent"),False),
            truth_check(result_path("exact-history","/heads"),"/D22/committedHeads"),
            relative_equal(result_path("exact-history","/commonDecisionDigest"),result_path("coherent-current","/commonDecisionDigest"))]
    descriptor=exact_measure(STAGE_METRIC,"",checks,export_policy=export_policy,max_input_bytes=max_input_bytes,
                             maximum_elements=maximum_elements)
    return {"fixture":"D22","request":{"experiments":{"candidate":{"schema":"asterion.native-experiment/1",
                "steps":steps,"immutableReceivers":list(ROLES)}}},
            "truth":{"D22":{"transaction":transaction,"initialHeads":initial,"committedHeads":target,
                            "participantVoteAuthorities":vote_authorities,"participants":ids}},
            "instruments":{"interrupted_commit":descriptor},
            "workedObservations":{"actual_joint_prepare":"interrupted_commit","durable_common_decision":"interrupted_commit",
                                  "unresolved_prepare":"interrupted_commit"}}


def d22_capabilities(trial,host_bindings):
    """Enroll each native request only under its exact independently allocated paths."""
    steps=trial["request"]["experiments"]["candidate"]["steps"]
    requests=[row for row in steps if row.get("request",{}).get("method")=="nativeTransaction"]
    if not isinstance(host_bindings,dict) or set(host_bindings)!={row["id"] for row in requests}:
        fail("D22 host capabilities must bind the exact actual transaction step roster")
    owners=trial["truth"]["D22"]
    participants=owners["participants"]
    participant_initial={role:host_bindings["initialize-"+role] for role in ROLES}
    coordinator=host_bindings["durable-outbox"]
    if any(not isinstance(value,dict) for value in (coordinator,*participant_initial.values())):
        fail("D22 actual participant journals and coordinator outbox are independently allocated records")
    if len({value.get("/journal") for value in (coordinator,*participant_initial.values())})!=3:
        fail("D22 two participant journals and the durable coordinator outbox must be distinct")
    expected={participants[role]:{"journal":value.get("/journal"),"files":value.get("/files")}
              for role,value in participant_initial.items()}
    result={}
    for row in requests:
        request=row["request"]
        operation=request["operation"]
        binding=host_bindings[row["id"]]
        scope={"/journal","/files","/participant","/coordinators","/trustedKeys"}
        if operation in {"coherentState","coherentHistorical"}:
            scope|={"/coordinatorJournal","/participants"}
        if operation in {"attestPrepareVote","signCoordinator","signDecision"}:
            scope.add("/signingKeyFile")
        if operation in {"recordCoordinatorOutbox","stageDecisionDelivery"}:
            scope.add("/participantVoteAuthorities")
        if operation not in {"coherentState","coherentHistorical","state","coordinatorDelivery","completion"}:
            scope.add("/transactionGrant")
        if (not isinstance(binding,dict) or not scope<=set(binding)
                or "/transactionGrant" in scope and binding["/transactionGrant"] is not True
                or "/participantVoteAuthorities" in scope and binding["/participantVoteAuthorities"]!=trial["truth"]["D22"]["participantVoteAuthorities"]):
            fail("D22 host step lacks its exact independent storage, owner and operation authority",step=row["id"])
        role=row["file"]
        root=coordinator if role=="coordinator" else participant_initial[role]
        if binding.get("/journal")!=root.get("/journal") or binding.get("/files")!=root.get("/files"):
            fail("D22 cannot substitute a journal or physical package across native steps",step=row["id"])
        delivered=row["id"].removeprefix("read-delivery-")
        participant=(participants[delivered] if operation=="coordinatorDelivery" and delivered in participants
                     else root.get("/participant") if role=="coordinator" else participants[role])
        if binding["/participant"]!=participant:
            fail("D22 actual operation dispatched to a different participant",step=row["id"])
        if operation in {"coherentState","coherentHistorical"} and (
                binding["/coordinatorJournal"]!=coordinator["/journal"] or binding["/participants"]!=expected):
            fail("D22 coherent read substituted one or more exact durable participant journals",step=row["id"])
        result.setdefault(row["file"],{})[row["id"]]=ExperimentCapability(
            "nativeTransaction",operation,deepcopy(binding),1)
    return result


def freeze_d22_joint_task(trial,**allocation):
    if trial.get("fixture")!="D22":
        fail("This actual durable recovery allocation belongs to checkpoint D22 only")
    return freeze_shared_task(trial,profile="K01",gate="G12",**allocation)
