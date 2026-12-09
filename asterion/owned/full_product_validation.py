"""Frozen complete-product trials through the actual native file host.

This source connects all gate dimensions to actual independently pinned
instruments, real product sequences and conventional byte readers. Evidence,
truth, trained candidate files, host grants and device/runtime availability are
separate later-phase prerequisites. No plan, placeholder model, successful
codec read or coverage declaration can produce release acceptance here.
"""
from __future__ import annotations

from contextlib import ExitStack
from dataclasses import dataclass, field
from pathlib import Path
import os
import stat

from .contracts import OwnedFault, digest
from .conformance import CompleteProductPlan, NativeIndependentInstrument, strict_json, reserved, validate_observation_binding
from .conventional_observation import observe_outputs
from .visual_observation import observe_visual_edits, observe_visual_images, observe_visual_sets
from .radiometric_observation import observe_radiometry
from .native_evaluation import observed_fingerprint, save_evaluation_record
from .native_experiments import NativeExperimentSession, recovery_submission
from .ownership import MemoryOwner
from .retained_trial import RetainedTrialStore
from .process_trial import ProcessTrialHost, process_policy


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


@dataclass(frozen=True)
class ObservedProduct:
    profile: str
    native_state: dict
    outputs: dict
    receipts: list
    conventional: dict
    independentVisual: dict = field(default_factory=dict)


def replay_content(result, decoded, visual=None):
    """The actual semantic/export state, excluding measured execution timing.

    Only transport-level receipts/counters are removed, at the exact native
    result envelope. A same-named field inside an owned output stays content.
    The first execution's complete timing/receipt evidence is retained in the
    durable journal and reused after a byte-identical result is reconstructed.
    """
    state = result.native_state
    steps = {}
    for identity, step in state["steps"].items():
        value = step["result"]
        operation = step["observation"].get("operation")
        if isinstance(value, dict) and operation in {"nativeInvoke", "derivativeInvoke", "viewOperation", "nativeQuery", "query", "nativeResourceRead", "nativeVerify", "conversationResolve",
            "nativeTask", "derivativeTask", "derivativeAction", "nativeExperience", "nativeLearningCycle", "nativeConstruct", "nativeStageCandidate", "nativePublishCandidate", "nativeTransaction", "nativeEvolution", "nativeConformance"}:
            value = {key: item for key, item in value.items() if key not in {"receipt", "budget"}}
        steps[identity] = {"operation": operation, "result": value}
    return {"profile": result.profile, "experiment": state["experiment"], "files": state["files"], "steps": steps,
        "receiversBefore": state["receiversBefore"], "receiversAfter": state["receiversAfter"],
        "outputs": {identity: {"mediaType": artifact.media_type, "namespace": artifact.namespace, "revision": artifact.revision,
            "sha256": artifact.sha256, "size": artifact.size} for identity, artifact in result.outputs.items()},
        "conventional": decoded.records, "independentVisual": visual or {}}


def require_observation_binding(observation, frozen, binding):
    reason = validate_observation_binding(observation, frozen, binding)
    if reason is not None:
        fail("invalid_verifier", "Independent observation differs from its frozen allocation", reason=reason)


def reobserve_measurement(previous, actual, budget):
    """Only transport receipts may differ when a pure instrument is replayed."""
    retained = {key: value for key, value in previous.items() if key != "receipt"}
    measured = {key: value for key, value in actual.items() if key != "receipt"}
    if observed_fingerprint(retained, budget) != observed_fingerprint(measured, budget):
        fail("replay_changed", "Retained independent measurement differs from the actual pinned re-observation")


def validate_recovered_trial(row, frozen, experiments):
    """Reject incomplete or substituted resume records before reusing evidence."""
    if not isinstance(row, dict) or row.get("task") != frozen["identity"]:
        fail("stale_receipt", "Resume row changed its frozen trial identity")
    if any(row.get(key) != frozen[key] for key in ("gate", "profile", "stratum", "evidence", "independent_group")):
        fail("stale_receipt", "Resume row changed the independent trial scope")
    instruments = frozen["instruments"]
    for field, allocated in (("observations", instruments), ("actualOutputs", experiments), ("executionEvidence", experiments)):
        if not isinstance(row.get(field), dict) or not set(row[field]) <= set(allocated):
            fail("stale_receipt", "Resume row contains unallocated or malformed evidence", field=field)
    if type(row.get("complete")) is not bool or type(row.get("finalFailure")) is not bool:
        fail("stale_receipt", "Resume state is not an exact terminal or nonterminal state")
    if not set(row["actualOutputs"]) <= set(row["executionEvidence"]):
        fail("stale_receipt", "Decoded output has no retained execution evidence")
    if row["observations"] and set(row["actualOutputs"]) != set(experiments):
        fail("unavailable_observation", "Independent results precede complete conventional observation")
    original = row.get("originalObservationReceipts", {})
    if not isinstance(original, dict) or not set(original) <= set(row["observations"]) or not all(original.values()):
        fail("stale_receipt", "Original independent receipts do not match retained observations")
    for observable, observation in row["observations"].items():
        require_observation_binding(observation, frozen, instruments[observable])
    if row["complete"]:
        if row["finalFailure"] or row.get("failure") is not None or any(
                set(row[field]) != set(allocated) for field, allocated in
                (("observations", instruments), ("actualOutputs", experiments), ("executionEvidence", experiments))):
            fail("unavailable_observation", "Completed trial lacks its full retained independent evidence")
    return row["complete"]


class FullProductValidation:
    """Run each whole frozen trial, retaining honest failures and resume state.

    The host's session factory selects files, writable fixture copies and
    authority by frozen task identity/side. It receives no independently held
    truth and cannot replace a trial request. Every returned session must be an
    actual NativeExperimentSession backed by the existing C-ABI host.
    """
    def __init__(self, plan, *, task_reader, session_factory, instruments, journal,
                 output_authorities=None, scratch_root=None, process_host=None):
        if not isinstance(plan, CompleteProductPlan):
            fail("incomplete_validation", "The complete checkpoint scope must be frozen before execution")
        self.plan, self.task_reader, self.session_factory = plan, task_reader, session_factory
        self.instruments, self.journal = dict(instruments), Path(journal)
        self.output_authorities = dict(output_authorities or {})
        self.scratch_root = scratch_root
        if process_host is not None and not isinstance(process_host, ProcessTrialHost):
            fail("incompatible_host", "Independent process observations require their actual protected process host")
        self.process_host = process_host
        # The independent journal's host-owned sibling is its durable
        # conventional evidence store, never a path supplied by a candidate.
        self.trial_store = RetainedTrialStore(self.journal)
        expected = {}
        for task in plan.plan["tasks"]:
            for binding in task["instruments"].values():
                name = binding["identity"]
                if name in expected and expected[name] != binding:
                    fail("invalid_validation", "One independent instrument name refers to conflicting frozen authority")
                expected[name] = binding
        if set(self.instruments) != set(expected):
            fail("unavailable_verifier", "Complete-product execution requires every frozen actual instrument")
        for name, binding in expected.items():
            instrument = self.instruments[name]
            if not isinstance(instrument, NativeIndependentInstrument) or instrument.owner != binding["owner"] or instrument.revision != binding["revision"] or instrument.metric != name:
                fail("circular_evaluation", "The host did not bind the exact independently owned native evaluator", instrument=name)

    def _recover(self, budget, retained):
        initial = {"schema": "asterion.full-product-observations/1", "plan": self.plan.identity, "tasks": {}}
        if not self.journal.exists():
            retained.claim(initial)
            return initial
        descriptor = os.open(self.journal, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0))
        with os.fdopen(descriptor, "rb") as stream:
            before = os.fstat(stream.fileno())
            if not stat.S_ISREG(before.st_mode):
                fail("invalid_evaluation", "Resume journal must be a host-owned ordinary record")
            with reserved(budget, before.st_size * 64 + 65536):
                raw = stream.read(before.st_size + 1)
                after = os.fstat(stream.fileno())
                if len(raw) != before.st_size or (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns):
                    fail("stale_receipt", "Independent resume journal changed during bounded reading")
                record = strict_json(raw, budget)
                if any(record.get(key) != initial[key] for key in ("schema", "plan")) or not isinstance(record.get("tasks"), dict):
                    fail("stale_receipt", "Resumed full-product observations belong to another frozen plan")
                retained.claim(record)
                return record

    def run(self, *, budget, grants):
        if not {"product_execution", "independent_evaluation"} <= set(grants):
            fail("execution_not_authorized", "Complete-product experiments require the later execution/validation phase")
        if digest(self.plan.plan) != self.plan.identity:
            fail("stale_receipt", "The complete plan changed after its independent scope was frozen")
        expected = {task["identity"]: task for task in self.plan.plan["tasks"]}
        with MemoryOwner(budget) as retained:
            state = self._recover(budget, retained)
            if not set(state["tasks"]) <= set(expected):
                fail("stale_receipt", "The resume journal contains an unallocated trial")
            seen = set()
            for task in self.task_reader(self.plan.identity):
                budget.charge(work=1)
                identity = task.get("identity")
                if identity not in expected or identity in seen:
                    fail("evidence_leakage", "Actual held-out task repeats or escapes the complete frozen allocation")
                seen.add(identity)
                frozen = expected[identity]
                if any(task.get(key) != frozen[key] for key in ("evidence", "independent_group", "profile", "stratum")):
                    fail("evidence_leakage", "Actual task changed its source, grouping, derivative or stratum")
                if observed_fingerprint(task.get("request"), budget) != frozen["requestDigest"] or observed_fingerprint(task.get("truth"), budget) != frozen["truthDigest"]:
                    fail("stale_receipt", "Actual request/truth differs from the pre-feedback frozen bytes")
                request = task["request"]
                experiments = request.get("experiments")
                if not isinstance(experiments, dict) or "candidate" not in experiments or not set(experiments) <= {"baseline", "candidate"}:
                    fail("invalid_validation", "Actual trial must bind its candidate and optional comparison sequences")
                if any(binding["kind"] == "empirical" for binding in frozen["instruments"].values()) and "baseline" not in experiments:
                    fail("incomplete_validation", "Paired empirical observations require the actual frozen comparison")
                process_trials = request.get("processTrials", {})
                if not isinstance(process_trials, dict) or not set(process_trials) <= set(experiments):
                    fail("invalid_validation", "Process observations must select exact frozen experiment sides")
                process_trials = {side: process_policy(policy) for side, policy in process_trials.items()}
                required = set(frozen["observables"])
                d21 = frozen.get("workedObservations", {}).get("D21", {})
                offline_observables = ({"offline_cpu"} & required) | {name for key, name in d21.items() if key in {"network_confinement", "cpu_only"}}
                process_observables = offline_observables | ({"memory_cpu_wall"} & required)
                offline = bool(offline_observables)
                if process_observables:
                    if "candidate" not in process_trials or offline and not process_trials["candidate"]["requireCpuDispatch"]:
                        fail("incomplete_validation", "Offline/CPU and process resource gates require actual frozen independent process trials")
                if process_trials and self.process_host is None:
                    fail("unavailable_process_isolation", "The actual protected process observer was not allocated")
                full_digest = observed_fingerprint(task, budget)
                row = state["tasks"].get(identity)
                if row is None:
                    row = {"task": identity, "taskDigest": full_digest, "evidence": task["evidence"], "independent_group": task["independent_group"],
                        "gate": frozen["gate"], "profile": task["profile"], "stratum": task["stratum"], "observations": {},
                        "actualOutputs": {}, "executionEvidence": {}, "complete": False, "finalFailure": False}
                    state["tasks"][identity] = row
                    retained.claim(state)
                    save_evaluation_record(self.journal, state, budget)
                if row.get("taskDigest") != full_digest:
                    fail("stale_receipt", "A resumed task cannot change truth, instructions or exact source bindings")
                completed = validate_recovered_trial(row, frozen, experiments)
                if row["finalFailure"]:
                    continue
                try:
                    with ExitStack() as lifetime:
                        outputs = {}
                        for side in ("baseline", "candidate"):
                            if side not in experiments:
                                continue
                            experiment = experiments[side]
                            evidence = row["executionEvidence"].get(side)
                            if evidence is not None:
                                # Never rerun a completed creative or mutating
                                # side merely to reconstruct its observations.
                                # Its original source/task IDs, receipts and
                                # conventional bytes remain exact.
                                result = self.trial_store.restore(evidence, experiment, budget, retained)
                            elif side in process_trials:
                                submission = None
                                if experiment.get("recovery") is not None or experiment.get("publicationRecovery") is not None:
                                    submission = recovery_submission(experiment, self.plan.identity, identity, side)
                                evidence = self.process_host.run(identity, side, experiment, process_trials[side],
                                    store=self.trial_store, budget=budget, grants=frozenset(grants), submission=submission)
                                row["executionEvidence"][side] = evidence
                                retained.claim(state)
                                save_evaluation_record(self.journal, state, budget)
                                result = self.trial_store.restore(evidence, experiment, budget, retained)
                            else:
                                with ExitStack() as actual_execution:
                                    session = self.session_factory(identity, side, budget, frozenset(grants))
                                    if not isinstance(session, NativeExperimentSession) or session.budget is not budget:
                                        if hasattr(session, "close"):
                                            session.close()
                                        fail("incompatible_host", "Full-product trial requires the actual native host under its aggregate resource grant")
                                    actual_execution.enter_context(session)
                                    if experiment.get("recovery") is None and experiment.get("publicationRecovery") is None:
                                        observed = actual_execution.enter_context(session.run(experiment))
                                    else:
                                        submission = recovery_submission(experiment, self.plan.identity, identity, side)
                                        observed = actual_execution.enter_context(session.run(experiment, retained_store=self.trial_store, submission_binding=submission))
                                    if side == "candidate" and observed.profile != frozen["profile"]:
                                        fail("incompatible_validation", "Actual candidate file is not the allocated derivative")
                                    evidence = self.trial_store.capture(observed, experiment, budget)
                                    row["executionEvidence"][side] = evidence
                                    retained.claim(state)
                                    # All actual bytes are fsynced before
                                    # the side is admitted into the journal.
                                    save_evaluation_record(self.journal, state, budget)
                                result = self.trial_store.restore(evidence, experiment, budget, retained)
                            if side == "candidate" and result.profile != frozen["profile"]:
                                fail("incompatible_validation", "Actual candidate file is not the allocated derivative")
                            if side in process_trials:
                                actual_process = result.native_state.get("processObservation")
                                if (not isinstance(actual_process, dict) or actual_process.get("schema") != "asterion.independent-process-observation/1"
                                        or actual_process.get("policy") != process_trials[side] or actual_process.get("experiment") != digest(experiment)):
                                    fail("unavailable_observation", "Actual retained process observation is missing or differs from frozen policy")
                            decoded = lifetime.enter_context(observe_outputs(result, request.get("outputObservations", {}).get(side, {}), budget,
                                authorities=self.output_authorities, scratch_root=self.scratch_root))
                            visual = {"edits": observe_visual_edits(result, request.get("visualObservations", {}).get(side, {}), task["truth"], budget),
                                      "images": observe_visual_images(result, request.get("visualImageObservations", {}).get(side, {}), task["truth"], budget),
                                      "sets": observe_visual_sets(result, request.get("visualSetObservations", {}).get(side, {}), task["truth"], budget),
                                      "radiometry": observe_radiometry(result, request.get("radiometricObservations", {}).get(side, {}), task["truth"], budget)}
                            retained.claim(visual)
                            fingerprint = observed_fingerprint(replay_content(result, decoded, visual), budget)
                            previous = row["actualOutputs"].get(side)
                            if (completed or side in row["actualOutputs"]) and previous != fingerprint:
                                fail("replay_changed", "Independent decoding of retained trial evidence changed")
                            row["actualOutputs"][side] = fingerprint
                            outputs[side] = ObservedProduct(result.profile, result.native_state, result.outputs, result.receipts, decoded.records, visual)
                            if not completed:
                                retained.claim(state)
                                save_evaluation_record(self.journal, state, budget)
                        for observable, binding in frozen["instruments"].items():
                            previous = row["observations"].get(observable)
                            # Re-measure only the pure pinned instrument, against restored
                            # actual outputs. Never trust a journal verdict or re-run a
                            # completed creative, mutating or process experiment.
                            instrument = self.instruments[binding["identity"]]
                            observation = instrument.measure(task, outputs.get("baseline"), outputs["candidate"], budget)
                            require_observation_binding(observation, frozen, binding)
                            if observable in process_observables and observation.get("measurement") != "process-observation":
                                fail("invalid_verifier", "Offline/resource acceptance must measure the actual protected process, not candidate flags")
                            if previous is not None:
                                reobserve_measurement(previous, observation, budget)
                                # Preserve the first invocation and use a fresh actual
                                # receipt as the current evidence, not a copied verdict.
                                original = row.setdefault("originalObservationReceipts", {})
                                original.setdefault(observable, previous["receipt"])
                            row["observations"][observable] = observation
                            retained.claim(state)
                            save_evaluation_record(self.journal, state, budget)
                        row["complete"] = True
                        row.pop("failure", None)
                except Exception as error:
                    if completed:
                        # Never silently downgrade or reexecute accepted mutating work.
                        raise
                    code = getattr(error, "code", "unclassified_execution_failure")
                    row["failure"] = {"code": code, "message": str(error)}
                    row["finalFailure"] = code not in {"cancelled", "E_CANCELLED", "resource_exhausted", "E_RESOURCE_EXHAUSTED", "resumable_pause", "review_pending"}
                    if not row["finalFailure"]:
                        # The last successfully fsynced observation remains
                        # the resume point; no emergency unbounded snapshot
                        # bypasses cancellation or an exhausted grant.
                        raise
                retained.claim(state)
                save_evaluation_record(self.journal, state, budget)
            if seen != set(expected):
                fail("incomplete_validation", "Actual held-out allocation omitted frozen complete-product trials", missing=sorted(set(expected) - seen))
            review = self.plan.reconcile_observations(state["tasks"].values())
            review["completedTasks"] = sum(row["complete"] for row in state["tasks"].values())
            review["failedTasks"] = {identity: row["failure"] for identity, row in state["tasks"].items() if "failure" in row}
            review["sourceCompleteness"] = "requires_separate_source_reconciliation"
            review["productAccepted"] = False
            state["review"] = review
            retained.claim(state)
            save_evaluation_record(self.journal, state, budget)
            return review
