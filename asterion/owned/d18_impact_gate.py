"""D18 reverse-impact evidence from existing independently executed product gates."""
from __future__ import annotations

from .contracts import OwnedFault, digest
from .d18_projector_native import OPERATION


SUMMARY = "d18-existing-gate-impact-observation"
REQUIRED = "D18ImpactRequirements"
WITNESS = "D18ImpactWitness"

# The established instruments remain responsible for their actual numerical,
# visual, audio and portable measurements. This joins them; it invents no fixture.
ROLES = {
    "contact": ("G06", ("between_sample_contact",)),
    "portable": ("G01", ("three_independent_readers", "materialized_closure")),
    "loop": ("G06", ("loop_derivatives",)),
    "appearance": ("G05", ("radiometric_response",)),
    "render": ("G05", ("independent_decode",)),
    "audio": ("G07", ("stems", "true_peak")),
}
AFFECTED = {"contact", "portable", "loop", "appearance"}
MEDIA = {"render": {"image/png", "image/apng"}, "audio": {"audio/wav", "audio/flac", "audio/x-wav"}}


def fail(message):
    raise OwnedFault("incomplete_d18_impact", message)


def _pin(value):
    return isinstance(value, str) and len(value) == 64 and all(char in "0123456789abcdef" for char in value)


def _record(token):
    return isinstance(token, str) and bool(token) and len(token) <= 256


def requirements(truth, frozen, known, cutover):
    value = truth.get(REQUIRED)
    if cutover is None:
        if value is not None:
            fail("Only D18 can allocate its protected reverse-impact suite")
        return None
    if (not isinstance(value, dict) or set(value) != set(ROLES) or not all(_record(v) for v in value.values())
            or len(set(value.values())) != len(ROLES) or frozen["identity"] in value.values()):
        fail("Normal D18 needs the finite independent contact, portable, loop, appearance, rendering and audio allocations")
    for role, identity in value.items():
        linked = known.get(identity, {})
        gate, instruments = ROLES[role]
        if (linked.get("gate") != gate or any(linked.get("instruments", {}).get(name, {}).get("kind") != "exact"
                                             for name in instruments)):
            fail("D18 reverse-impact role is not allocated to its existing independent exact gate instruments")
    return {"tasks": dict(value), "namespace": cutover["namespace"], "baseline": cutover["baseline"], "candidate": cutover["candidate"]}


def selection(truth, frozen, experiments, known):
    value = truth.get(WITNESS)
    if value is None:
        return None
    fields = {"cutover", "role", "step", "producer", "namespace", "revision"}
    if (not isinstance(value, dict) or value.get("role") not in ROLES
            or set(value) != (fields | {"artifact", "artifactSha256", "closureDigest"}
                              if value["role"] in MEDIA else fields)
            or not all(_record(v) for v in value.values())
            or not _pin(value["revision"])
            or value["role"] in MEDIA and not all(_pin(value[k]) for k in ("artifactSha256", "closureDigest"))
            or "D18" not in known.get(value["cutover"], {}).get("fixtures", ())):
        fail("Existing gate has no exact independent D18 reverse-impact producer selection")
    gate, instruments = ROLES[value["role"]]
    if (gate != frozen["gate"] or any(frozen["instruments"].get(name, {}).get("kind") != "exact" for name in instruments)):
        fail("D18 cannot substitute an unrelated fixture or evaluator for the selected impact role")
    candidate = experiments["candidate"]
    roster = candidate.get("steps") if isinstance(candidate, dict) else None
    matches = ([step for step in roster if isinstance(step, dict) and step.get("id") == value["step"]
                and step.get("file") == value["producer"]] if isinstance(roster, list) else [])
    if (len(matches) != 1 or matches[0].get("kind", "request") not in {"request", "completeDerivativeTask", "g06Task"}
            or matches[0].get("kind", "request") == "request"
            and matches[0].get("request", {}).get("method") != "nativeInvoke"):
        fail("D18 must inspect actual ordinary invocation or the exact retained durable producer stage")
    if value["role"] in MEDIA and value["producer"] not in candidate.get("immutableReceivers", ()):
        fail("D18 cannot reuse an unaffected witness without immutable original producer readback")
    return {**value, "kind": matches[0].get("kind", "request")}


def _producer_rows(outcome, binding, budget):
    native = outcome.native_state
    source = native.get("files", {}).get(binding["producer"], {})
    if any(source.get(k) != binding[k] for k in ("namespace", "revision")):
        fail("D18 existing gate must originate in the exact independently frozen producer")
    step = native.get("steps", {}).get(binding["step"], {})
    envelope, receipt = step.get("result", {}), step.get("observation", {})
    if not isinstance(envelope, dict) or not isinstance(receipt, dict):
        fail("D18 selected producer omitted its actual native result and receipt")
    if binding["kind"] == "g06Task":
        stages = envelope.get("d18ActualDependencyStages")
        if (receipt.get("actualDurableOutput") is not True or receipt.get("operation") != "nativeTask"
                or not isinstance(stages, list) or type(receipt.get("terminalStage")) is not int
                or len(stages) != receipt["terminalStage"]):
            fail("D18 native mechanics task must reopen all actual stage consumption receipts")
        groups = []
        for local, stage in enumerate(stages, 1):
            budget.charge(work=1)
            if (not isinstance(stage, dict) or stage.get("stage") != local or not _pin(stage.get("receiptDigest"))
                    or not isinstance(stage.get("dependencies"), list)):
                fail("D18 mechanical stage dependency receipt is missing or out of sequence")
            groups.extend(stage["dependencies"])
        return groups
    if binding["kind"] == "completeDerivativeTask":
        if (receipt.get("operation") != "completeDerivativeTask" or receipt.get("actualCompletedTask") is not True
                or envelope.get("taskCheckpoint", {}).get("recoveredActualBytes") is not True):
            fail("D18 portable/ordinary task readback is not an authenticated completed native state")
        receipt = receipt.get("resultObservation", {})
        method, operation = "derivativeTask", "result"
    else:
        method, operation = "nativeInvoke", None
    if (receipt.get("actualNativeDispatch") is not True or receipt.get("nativeRequestMethod") != method
            or method != receipt.get("operation") or operation is not None and receipt.get("nativeOperation") != operation
            or receipt.get("sourceNamespace") != binding["namespace"] or receipt.get("sourceRevision") != binding["revision"]
            or receipt.get("resultDigest") != digest(envelope) or not isinstance(envelope.get("dependencies"), list)):
        fail("D18 existing gate lacks the actual producer's complete native dependency envelope")
    return envelope["dependencies"]


def observe(outcome, decoded, binding, budget):
    rows = _producer_rows(outcome, binding, budget)
    uses = []
    for row in rows:
        budget.charge(work=1)
        if not isinstance(row, dict):
            fail("D18 cannot classify a truncated or fabricated native dependency row")
        if row.get("operation") != OPERATION:
            continue
        if (row.get("leaseOperation") != "invoke" or row.get("consistency") != "historically_verified"
                or not all(_record(row.get(k)) for k in ("namespace", "revision", "caller", "consumerRevision", "lease"))
                or any(type(row.get(k)) is not int or row[k] < 0 for k in ("lease_epoch", "generation"))):
            fail("D18 affected classification requires actual historically verified leased native projector execution")
        uses.append({k: row[k] for k in ("namespace", "revision", "caller", "consumerRevision")})
    result = {"cutover": binding["cutover"], "role": binding["role"], "producer": binding["producer"],
              "namespace": binding["namespace"], "revision": binding["revision"], "actualProjectorUses": uses,
              "nativeDependencyDigest": digest(rows)}
    if binding["role"] in MEDIA:
        artifact_id = binding["artifact"]
        reader = decoded.get(artifact_id, {})
        artifact = outcome.outputs.get(artifact_id)
        state = outcome.native_state
        before = state.get("receiversBefore", {}).get(binding["producer"], {})
        after = state.get("receiversAfter", {}).get(binding["producer"], {})
        if (artifact is None or artifact.media_type not in MEDIA[binding["role"]] or uses
                or artifact.sha256 != binding["artifactSha256"] or reader.get("sha256") != artifact.sha256
                or reader.get("mediaType") != artifact.media_type or reader.get("size") != artifact.size
                or not isinstance(reader.get("decoded"), dict) or not reader["decoded"]
                or (artifact.namespace, artifact.revision) != (binding["namespace"], binding["revision"])
                or before != after or before.get("authority") != "authorized-for-observation" or before.get("materialized") is not True
                or any(before.get(k) != binding[k] for k in ("namespace", "revision", "closureDigest"))):
            fail("D18 unaffected witness reuse requires unchanged opened production roots and actual independently decoded original artifact")
        result["retainedArtifact"] = {"identity": artifact_id, "sha256": artifact.sha256, "mediaType": artifact.media_type,
                                      "closureDigest": before["closureDigest"], "reopenedUnchanged": True}
    return result


def reconcile(allocations, observations, rows):
    reports = {}
    for cutover, allocation in allocations.items():
        accepted, failed = {}, {}
        for role, identity in allocation["tasks"].items():
            actual, row = observations.get(identity, {}), rows.get(identity, {})
            if (actual.get("cutover") != cutover or actual.get("role") != role or row.get("complete") is not True
                    or any(row.get("observations", {}).get(metric, {}).get("verdict") != "true" for metric in ROLES[role][1])):
                failed[role] = "existing_independent_gate_or_actual_witness_missing"
                continue
            uses = actual["actualProjectorUses"]
            if role in AFFECTED:
                if not uses or any((entry["namespace"], entry["revision"]) !=
                                   (allocation["namespace"], allocation["candidate"]) for entry in uses):
                    failed[role] = "gate_did_not_actually_use_exact_released_projector"
                    continue
            elif (uses or actual["namespace"] == allocation["namespace"]
                  or actual.get("retainedArtifact", {}).get("reopenedUnchanged") is not True):
                failed[role] = "retained_render_or_audio_is_not_proven_unaffected"
                continue
            accepted[role] = {"task": identity, "nativeDependencyDigest": actual["nativeDependencyDigest"],
                              **({"retainedArtifact": actual["retainedArtifact"]} if role in MEDIA else {})}
        reports[cutover] = {"satisfied": not failed, "actualExistingGateWitnesses": accepted,
                            "unverified": failed, "releaseCandidate": allocation["candidate"]}
    return reports
