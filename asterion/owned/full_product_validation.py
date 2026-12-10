"""Frozen complete-product trials through the actual native file host.

This source connects all gate dimensions to actual independently pinned
instruments, real product sequences and conventional byte readers. Evidence,
truth, trained candidate files, host grants and device/runtime availability are
separate later-phase prerequisites. No plan, placeholder model, successful
codec read or coverage declaration can produce release acceptance here.
"""
from __future__ import annotations

from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path
import os
import stat

from .contracts import OwnedFault, digest
from .conformance import CompleteProductPlan, NativeIndependentInstrument, strict_json, reserved
from .conventional_observation import observe_outputs
from .checkpoint19_wp04_scenarios import validate_worked_request, observe_worked_scenario, d24_frame_projection
from .native_evaluation import observed_fingerprint, save_evaluation_record
from .wp04_equipment_view_observation import validate_equipment_request, observe_equipment_views
from .native_experiments import NativeExperimentSession
from .ownership import MemoryOwner


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


@dataclass(frozen=True)
class ObservedProduct:
    profile: str
    native_state: dict
    outputs: dict
    receipts: list
    conventional: dict


def replay_content(result, decoded):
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
            "nativeTask", "derivativeTask", "derivativeAction", "nativeStagePatch", "nativeCommitPatch", "conversationCommit", "nativeExperience", "nativeLearningCycle", "nativeConstruct", "nativeStageCandidate", "nativePublishCandidate", "nativeTransaction", "nativeEvolution", "nativeConformance"}:
            value = {key: item for key, item in value.items() if key not in {"receipt", "budget"}}
        steps[identity] = {"operation": operation, "result": value}
    return {"profile": result.profile, "experiment": state["experiment"], "files": state["files"], "steps": steps,
        "receiversBefore": state["receiversBefore"], "receiversAfter": state["receiversAfter"],
        **({"executionScope":state["executionScope"]} if "executionScope" in state else {}),
        "outputs": {identity: {"mediaType": artifact.media_type, "namespace": artifact.namespace, "revision": artifact.revision,
            "sha256": artifact.sha256, "size": artifact.size} for identity, artifact in result.outputs.items()},
        "conventional": decoded.records}


class FullProductValidation:
    """Run each whole frozen trial, retaining honest failures and resume state.

    The host's session factory selects files, writable fixture copies and
    authority by frozen task identity/side. It receives no independently held
    truth and cannot replace a trial request. Every returned session must be an
    actual NativeExperimentSession backed by the existing C-ABI host.
    """
    def __init__(self, plan, *, task_reader, session_factory, instruments, journal,
                 output_authorities=None, scratch_root=None):
        if not isinstance(plan, CompleteProductPlan):
            fail("incomplete_validation", "The complete checkpoint scope must be frozen before execution")
        self.plan, self.task_reader, self.session_factory = plan, task_reader, session_factory
        self.instruments, self.journal = dict(instruments), Path(journal)
        self.output_authorities = dict(output_authorities or {})
        self.scratch_root = scratch_root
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
                if request.get("wp04Qualification") is not None:
                    from .wp04_instrument_enrollment import verify_wp04_request_enrollment
                    verify_wp04_request_enrollment(request,frozen,self.instruments)
                wp04_scenario = validate_worked_request(request, frozen, truth=task["truth"])
                if isinstance(request.get("wp04Scenario"),dict) and request["wp04Scenario"].get("fixture")=="D01":
                    from .wp04_d01_qualification import SCHEMA as D01_SCHEMA
                    bound=request["wp04Scenario"].get("d01_attachment") is not None
                    if bound!=(request.get("wp04Qualification")==D01_SCHEMA) or bound!=("wp04D01Enrollment" in task["truth"]):
                        fail("invalid_validation","Normal D01 admission requires the exact sealed original native authority and evaluator scope")
                if isinstance(request.get("wp04Scenario"),dict) and request["wp04Scenario"].get("fixture")=="D08":
                    from .wp04_d08_qualification import SCHEMA as D08_SCHEMA
                    binding=request["wp04Scenario"].get("d08_enrollment")
                    enrolled=task["truth"].get("wp04D08Enrollment")
                    if (((binding is not None)!=(request.get("wp04Qualification")==D08_SCHEMA))
                            or ((binding is not None)!=(isinstance(enrolled,dict)))
                            or (binding is not None and any(binding[key]!=enrolled.get(key) for key in ("guard","sources")))):
                        fail("invalid_validation","Normal D08 requires the exact sealed original native authority and authorized edit guard")
                if isinstance(request.get("wp04Scenario"),dict) and request["wp04Scenario"].get("fixture")=="D19":
                    from .wp04_d19_qualification import SCHEMA as D19_SCHEMA
                    bound=request["wp04Scenario"].get("d19_attachments") is not None
                    if bound!=(request.get("wp04Qualification")==D19_SCHEMA) or bound!=("wp04D19Enrollment" in task["truth"]):
                        fail("invalid_validation","Normal D19 requires sealed exact owner clips, replacement body, and evaluator scope")
                from .wp04_g02_geometry_qualification import validate_g02_geometry_request
                wp04_g02_geometry=validate_g02_geometry_request(request,frozen,task["truth"])
                from .wp04_g06_occluded_character_qualification import validate_request as validate_occluded_character
                wp04_occluded_character=validate_occluded_character(request,frozen,task["truth"])
                from .wp04_short_layer_qualification import validate_request as validate_short_layer
                wp04_short_layer=validate_short_layer(request,frozen,task["truth"])
                from .wp04_g02_retained_character import validate_retained_character_request
                wp04_g02_retained=validate_retained_character_request(request,frozen,task["truth"])
                from .wp04_g13_learned_qualification import validate_g13_learned_request
                wp04_g13_learned=validate_g13_learned_request(request,frozen,task["truth"])
                from .wp04_g06_mechanics_qualification import validate_g06_mechanics_request
                wp04_g06_mechanics=validate_g06_mechanics_request(request,frozen,task["truth"])
                from .wp04_character_chart_bank_qualification import validate_character_bank
                wp04_character_bank=validate_character_bank(request,frozen,task["truth"])
                from .wp04_finite_hinge_qualification import validate_finite_hinge
                wp04_finite_hinge=validate_finite_hinge(request,frozen,task["truth"])
                from .wp04_finite_concurrent_qualification import validate_request as validate_finite_concurrent
                wp04_finite_concurrent=validate_finite_concurrent(request,frozen,task["truth"])
                from .wp04_finite_rig_qualification import validate_request as validate_finite_rig
                wp04_finite_rig=validate_finite_rig(request,frozen,task["truth"])
                from .wp04_nested_orientation_qualification import validate_request as validate_nested_orientation
                wp04_nested_orientation=validate_nested_orientation(request,frozen,task["truth"])
                from .wp04_mixed_scene_qualification import validate_request as validate_mixed_scene
                wp04_mixed_scene=validate_mixed_scene(request,frozen,task["truth"])
                from .wp04_stereo_semantic_qualification import validate_stereo_semantic_request
                wp04_stereo_semantic=validate_stereo_semantic_request(request,frozen,task["truth"])
                from .wp04_k01_measured_reuse import validate_k01_measured_reuse
                wp04_k01_reuse=validate_k01_measured_reuse(request,frozen,task["truth"])
                wp04_equipment = validate_equipment_request(request, frozen,
                    expected_binding=isinstance(task.get("truth"),dict) and "wp04EquipmentViews" in task["truth"])
                equipment_edit=request.get("wp04EquipmentEdit")
                if equipment_edit is not None:
                    from .wp04_d29_equipment_edit import validate_edit_truth
                    edit_truth=task["truth"].get("wp04EquipmentEditTruth")
                    validate_edit_truth(edit_truth)
                    if equipment_edit["patchGuard"]!=edit_truth["patchChanges"]:
                        fail("stale_receipt","The native edit commit guard differs from the independently frozen original field scope")
                experiments = request.get("experiments")
                if not isinstance(experiments, dict) or "candidate" not in experiments or not set(experiments) <= {"baseline", "candidate"}:
                    fail("invalid_validation", "Actual trial must bind its candidate and optional comparison sequences")
                if any(binding["kind"] == "empirical" for binding in frozen["instruments"].values()) and "baseline" not in experiments:
                    fail("incomplete_validation", "Paired empirical observations require the actual frozen comparison")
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
                if row.get("complete") or row.get("finalFailure"):
                    continue
                try:
                    with ExitStack() as lifetime:
                        outputs = {}
                        for side in ("baseline", "candidate"):
                            if side not in experiments:
                                continue
                            session = self.session_factory(identity, side, budget, frozenset(grants))
                            if not isinstance(session, NativeExperimentSession) or session.budget is not budget:
                                if hasattr(session, "close"):
                                    session.close()
                                fail("incompatible_host", "Full-product trial requires the actual native host under its aggregate resource grant")
                            lifetime.enter_context(session)
                            if request.get("wp04Qualification") is not None:
                                from .wp04_instrument_enrollment import verify_wp04_runtime_independence
                                verify_wp04_runtime_independence(frozen,session.files)
                            if side=="candidate" and wp04_occluded_character is not None:
                                from .wp04_g06_occluded_character_qualification import validate_host as validate_occluded_host
                                validate_occluded_host(session,wp04_occluded_character)
                            if side=="candidate" and wp04_g13_learned is not None:
                                from .wp04_g13_learned_qualification import validate_g13_learned_host
                                validate_g13_learned_host(session,wp04_g13_learned)
                            if side=="candidate" and wp04_short_layer is not None:
                                from .wp04_short_layer_qualification import validate_host as validate_short_layer_host
                                validate_short_layer_host(session,wp04_short_layer)
                            if side=="candidate" and wp04_finite_hinge is not None:
                                from .wp04_finite_hinge_qualification import validate_hinge_host
                                validate_hinge_host(session,wp04_finite_hinge)
                            if side=="candidate" and wp04_finite_concurrent is not None:
                                from .wp04_finite_concurrent_qualification import validate_host as validate_concurrent_host
                                validate_concurrent_host(session,wp04_finite_concurrent)
                            if side=="candidate" and wp04_finite_rig is not None:
                                from .wp04_finite_rig_qualification import validate_host as validate_rig_host
                                validate_rig_host(session,wp04_finite_rig)
                            if side=="candidate" and wp04_nested_orientation is not None:
                                from .wp04_nested_orientation_qualification import validate_host as validate_nested_host
                                validate_nested_host(session,wp04_nested_orientation)
                            if side=="candidate" and wp04_mixed_scene is not None:
                                from .wp04_mixed_scene_qualification import validate_host as validate_mixed_host
                                validate_mixed_host(session,wp04_mixed_scene)
                            if side=="candidate" and wp04_character_bank is not None:
                                from .wp04_character_chart_bank_qualification import validate_host as validate_character_bank_host
                                validate_character_bank_host(session,wp04_character_bank)
                            result = lifetime.enter_context(session.run(experiments[side]))
                            if side == "candidate" and result.profile != frozen["profile"]:
                                fail("incompatible_validation", "Actual candidate file is not the allocated derivative")
                            reader_requests = request.get("outputObservations", {}).get(side, {})
                            projector=None
                            if side=="candidate" and wp04_scenario is not None:
                                if wp04_scenario["fixture"]=="D24":
                                    projector=d24_frame_projection(reader_requests,task["truth"],budget)
                                elif wp04_scenario["fixture"]=="D10":
                                    from .wp04_d10_frame_projection import d10_frame_projection
                                    projector=d10_frame_projection(reader_requests,task["truth"],budget)
                            if side=="candidate" and wp04_g02_geometry is not None:
                                from .wp04_g02_geometry_observation import g02_frame_projection
                                projector=g02_frame_projection(wp04_g02_geometry,budget)
                            if side=="candidate" and wp04_g13_learned is not None:
                                from .wp04_g13_learned_observation import g13_frame_projection
                                projector=g13_frame_projection(wp04_g13_learned,budget)
                            if side=="candidate" and wp04_g06_mechanics is not None:
                                from .wp04_g06_mechanics_qualification import wp04_g06_projection
                                projector=wp04_g06_projection(wp04_g06_mechanics,budget)
                            if side=="candidate" and wp04_k01_reuse is not None:
                                from .wp04_k01_measured_reuse import measured_reuse_frame_projection
                                projector=measured_reuse_frame_projection(wp04_k01_reuse,budget)
                            if side=="candidate" and wp04_finite_concurrent is not None:
                                from .wp04_finite_concurrent_qualification import frame_projection as concurrent_projection
                                projector=concurrent_projection(wp04_finite_concurrent,budget)
                            if side=="candidate" and wp04_finite_rig is not None:
                                from .wp04_finite_rig_qualification import frame_projection as finite_rig_projection
                                projector=finite_rig_projection(wp04_finite_rig,budget,result.native_state)
                            if side=="candidate" and wp04_nested_orientation is not None:
                                from .wp04_nested_orientation_qualification import frame_projection as nested_projection
                                projector=nested_projection(wp04_nested_orientation,budget,result.native_state)
                            if side=="candidate" and wp04_short_layer is not None:
                                from .wp04_short_layer_qualification import frame_projection as short_layer_projection
                                projector=short_layer_projection(wp04_short_layer,budget)
                            decoded = lifetime.enter_context(observe_outputs(result, reader_requests, budget,
                                authorities=self.output_authorities, scratch_root=self.scratch_root, frame_projection=projector))
                            if side == "candidate" and wp04_scenario is not None:
                                if session.primary != wp04_scenario["primary"]:
                                    fail("incompatible_host", "Actual worked native primary differs from the frozen scenario")
                                observer_key = "wp04-worked-observation"
                                if observer_key in decoded.records:
                                    fail("invalid_observation", "An actual artifact cannot impersonate the independent worked observer")
                                measured = observe_worked_scenario(wp04_scenario["fixture"], result.native_state, decoded.records, budget,
                                    truth=task["truth"],sources=result.sources)
                                observer_owner = lifetime.enter_context(MemoryOwner(budget))
                                observer_owner.claim(measured)
                                decoded.records[observer_key] = measured
                            if side=="candidate" and wp04_g02_geometry is not None:
                                from .wp04_g02_geometry_observation import observe_g02_geometry_cohort
                                from .wp04_g02_geometry_qualification import OUTPUT as geometry_output
                                if geometry_output in decoded.records or session.primary!="character":
                                    fail("invalid_observation","Actual G02 raw media cannot substitute the signed native geometry witness")
                                body=observe_g02_geometry_cohort(result.native_state,decoded.records,wp04_g02_geometry,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(body)
                                decoded.records[geometry_output]=body
                            if side=="candidate" and wp04_occluded_character is not None:
                                from .wp04_g06_occluded_character_qualification import OUTPUT as occluded_output,observe as observe_occluded
                                if occluded_output in decoded.records:
                                    fail("invalid_observation","Candidate bytes cannot replace the independent hidden-geometry check")
                                witness=observe_occluded(result,wp04_occluded_character,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[occluded_output]=witness
                            if side=="candidate" and wp04_short_layer is not None:
                                from .wp04_short_layer_qualification import OUTPUT as short_layer_output,observe as observe_short_layer
                                if short_layer_output in decoded.records:
                                    fail("invalid_observation","Candidate bytes cannot replace the independent original rest-material check")
                                witness=observe_short_layer(result.native_state,decoded.records,wp04_short_layer,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[short_layer_output]=witness
                            if side=="candidate" and wp04_g02_retained is not None:
                                from .wp04_g02_retained_character import OUTPUT as retained_k01_output,observe_retained_character
                                if retained_k01_output in decoded.records or session.primary!="character":
                                    fail("invalid_observation","Actual native Character and independent recipient media are required")
                                summary=observe_retained_character(result.native_state,decoded.records,wp04_g02_retained,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(summary)
                                decoded.records[retained_k01_output]=summary
                            if side=="candidate" and wp04_g13_learned is not None:
                                from .wp04_g13_learned_qualification import OUTPUT as learned_output
                                from .wp04_g13_learned_observation import observe_learned_production
                                if learned_output in decoded.records or session.primary!="producer":
                                    fail("invalid_observation","Actual conventional output cannot replace the independent learned observer")
                                measured=observe_learned_production(result.native_state,decoded.records,wp04_g13_learned,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(measured)
                                decoded.records[learned_output]=measured
                            if side=="candidate" and wp04_g06_mechanics is not None:
                                from .wp04_g06_mechanics_qualification import OUTPUT as mechanics_output,observe_g06_mechanics
                                if mechanics_output in decoded.records or session.primary!="producer":
                                    fail("invalid_observation","Actual conventional artifact cannot substitute the independent G06 mechanics observer")
                                measured=observe_g06_mechanics(result.native_state,decoded.records,wp04_g06_mechanics,budget,outcome=result)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(measured)
                                decoded.records[mechanics_output]=measured
                            if side=="candidate" and wp04_character_bank is not None:
                                from .wp04_character_chart_bank_qualification import OUTPUT as chart_output,observe_character_bank
                                if chart_output in decoded.records:
                                    fail("invalid_observation","Actual conventional bytes cannot replace independent Character depth observations")
                                witness=observe_character_bank(result,decoded.records,wp04_character_bank,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[chart_output]=witness
                            if side=="candidate" and wp04_finite_hinge is not None:
                                from .wp04_finite_hinge_qualification import OUTPUT as finite_hinge_output,observe_finite_hinge,validate_hinge_host
                                if finite_hinge_output in decoded.records:
                                    fail("invalid_observation","Actual finite playback bytes cannot impersonate the independent held-out observer")
                                validate_hinge_host(session,wp04_finite_hinge)
                                witness=observe_finite_hinge(result.native_state,decoded.records,budget,wp04_finite_hinge)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[finite_hinge_output]=witness
                            if side=="candidate" and wp04_finite_concurrent is not None:
                                from .wp04_finite_concurrent_qualification import OUTPUT as concurrent_output,observe as observe_concurrent
                                if concurrent_output in decoded.records:
                                    fail("invalid_observation","Actual bytes cannot impersonate the independent concurrent Motion observer")
                                witness=observe_concurrent(result.native_state,decoded.records,budget,wp04_finite_concurrent)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[concurrent_output]=witness
                            if side=="candidate" and wp04_finite_rig is not None:
                                from .wp04_finite_rig_qualification import OUTPUT as finite_rig_output,observe as observe_finite_rig
                                if finite_rig_output in decoded.records:
                                    fail("invalid_observation","Actual bytes cannot impersonate the independent signed K01 skin observer")
                                witness=observe_finite_rig(result.native_state,decoded.records,budget,wp04_finite_rig)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[finite_rig_output]=witness
                            if side=="candidate" and wp04_nested_orientation is not None:
                                from .wp04_nested_orientation_qualification import OUTPUT as nested_output,observe as observe_nested
                                if nested_output in decoded.records:
                                    fail("invalid_observation","Actual bytes cannot impersonate the independently observed nested rig")
                                witness=observe_nested(result,decoded.records,budget,wp04_nested_orientation)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[nested_output]=witness
                            if side=="candidate" and wp04_mixed_scene is not None:
                                from .wp04_mixed_scene_qualification import OUTPUT as mixed_output,observe as observe_mixed
                                if mixed_output in decoded.records:
                                    fail("invalid_observation","Actual bytes cannot impersonate the independently observed mixed E03 scene")
                                witness=observe_mixed(result,decoded.records,budget,wp04_mixed_scene)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[mixed_output]=witness
                            if side=="candidate" and wp04_stereo_semantic is not None:
                                from .wp04_stereo_semantic_qualification import OUTPUT as stereo_semantic_output,observe_stereo_semantic
                                if stereo_semantic_output in decoded.records or session.primary!="producer" or set(session.files)!={"producer","original"}:
                                    fail("invalid_observation","Stereo role matches require independently reopened actual geometry and held-out originals")
                                owner_file,heldout_file=session.files["producer"],session.files["original"]
                                if (owner_file.path.resolve()==heldout_file.path.resolve() or heldout_file.allowed_effects or
                                        heldout_file.operation_capabilities or any(isinstance(d,dict) and
                                            (d.get("revision")==heldout_file.revision or isinstance(d.get("path"),str) and
                                             Path(d["path"]).resolve()==heldout_file.path.resolve())
                                            for d in session.options["producer"].get("dependencies",()))):
                                    fail("invalid_observation","Ordinary stereo production cannot use the separately withheld semantic originals")
                                summary=observe_stereo_semantic(result.native_state,decoded.records,wp04_stereo_semantic,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(summary)
                                decoded.records[stereo_semantic_output]=summary
                            if side=="candidate" and wp04_k01_reuse is not None:
                                from .wp04_k01_measured_reuse import OUTPUT as measured_reuse_output,observe_k01_measured_reuse
                                if measured_reuse_output in decoded.records or session.primary!="character":
                                    fail("invalid_observation","Actual conventional bytes cannot substitute the independent measured K01 reuse witness")
                                witness=observe_k01_measured_reuse(result.native_state,decoded.records,wp04_k01_reuse,budget)
                                owner=lifetime.enter_context(MemoryOwner(budget))
                                owner.claim(witness)
                                decoded.records[measured_reuse_output]=witness
                            if side == "candidate" and wp04_equipment:
                                observer_key = "wp04-d29-equipment-observation"
                                if observer_key in decoded.records:
                                    fail("invalid_observation", "An actual artifact cannot impersonate the D29 equipment observer")
                                measured=observe_equipment_views(result.native_state, decoded.records,
                                    task["truth"].get("wp04EquipmentViews"), budget)
                                if request["wp04EquipmentObservation"].get("signedOriginals"):
                                    from .wp04_d29_equipment_qualification import observe_equipment_enrollment
                                    measured=observe_equipment_enrollment(result.native_state,measured,
                                        task["truth"].get("wp04EquipmentEnrollment",{}))
                                if request.get("wp04EquipmentEdit") is not None:
                                    from .wp04_d29_equipment_edit import observe_equipment_edit
                                    measured["actualConversationalEdit"]=observe_equipment_edit(result.native_state,decoded.records,
                                        task["truth"].get("wp04EquipmentEditTruth"),measured,task["truth"]["wp04EquipmentViews"],budget)
                                observer_owner=lifetime.enter_context(MemoryOwner(budget))
                                observer_owner.claim(measured)
                                decoded.records[observer_key]=measured
                            fingerprint = observed_fingerprint(replay_content(result, decoded), budget)
                            previous = row["actualOutputs"].get(side)
                            if previous is not None and previous != fingerprint:
                                fail("replay_changed", "Resumed trial changed actual operations, outputs or independent decoded content")
                            row["actualOutputs"][side] = fingerprint
                            if side not in row["executionEvidence"]:
                                row["executionEvidence"][side] = {"native": result.native_state, "receipts": result.receipts}
                            first = row["executionEvidence"][side]
                            actual = ObservedProduct(result.profile, first["native"], result.outputs, first["receipts"], decoded.records)
                            outputs[side] = actual
                            retained.claim(state)
                            save_evaluation_record(self.journal, state, budget)
                        measurement_task,measured_product=task,outputs["candidate"]
                        if request.get("wp04Qualification") is not None:
                            from .wp04_g02_geometry_qualification import SCHEMA as G02_BODY,g02_geometry_measurement_input
                            from .wp04_g06_occluded_character_qualification import SCHEMA as G06_OCCLUSION,measurement_input as occlusion_measurement_input
                            from .wp04_short_layer_qualification import SCHEMA as G05_SHORT_LAYER,measurement_input as short_layer_measurement_input
                            from .wp04_g02_retained_character import SCHEMA as G02_RETAINED,retained_character_measurement_input
                            from .wp04_g13_learned_qualification import SCHEMA as G13_LEARNED,g13_learned_measurement_input
                            from .wp04_k01_measured_reuse import SCHEMA as K01_REUSE,k01_measured_reuse_measurement_input
                            from .wp04_g06_mechanics_qualification import SCHEMA as G06_MECHANICS,g06_mechanics_measurement_input
                            from .wp04_character_chart_bank_qualification import SCHEMA as G06_BANK,character_bank_measurement_input
                            from .wp04_finite_hinge_qualification import SCHEMA as G06_FINITE,finite_hinge_measurement_input
                            from .wp04_finite_concurrent_qualification import SCHEMA as G06_CONCURRENT,measurement_input as concurrent_measurement_input
                            from .wp04_finite_rig_qualification import SCHEMA as G06_FINITE_RIG,measurement_input as finite_rig_measurement_input
                            from .wp04_nested_orientation_qualification import SCHEMA as G06_NESTED,measurement_input as nested_measurement_input
                            from .wp04_mixed_scene_qualification import SCHEMA as G06_MIXED,measurement_input as mixed_measurement_input
                            from .wp04_stereo_semantic_qualification import SCHEMA as G06_STEREO,stereo_semantic_measurement_input
                            from .wp04_d01_qualification import SCHEMA as D01,d01_measurement_input
                            from .wp04_d05_qualification import SCHEMA as D05,d05_measurement_input
                            from .wp04_d08_qualification import SCHEMA as D08,d08_measurement_input
                            from .wp04_d10_qualification import SCHEMA as D10,d10_measurement_input
                            from .wp04_d19_qualification import SCHEMA as D19,d19_measurement_input
                            from .wp04_d23_qualification import SCHEMA as D23,d23_measurement_input
                            from .wp04_d24_qualification import SCHEMA as D24,d24_measurement_input
                            from .wp04_d29_equipment_qualification import SCHEMA as D29,equipment_measurement_input
                            from .wp04_spatial_qualification import SCHEMAS,spatial_measurement_input
                            qualification=request["wp04Qualification"]
                            if qualification not in {G02_BODY,G06_OCCLUSION,G05_SHORT_LAYER,G02_RETAINED,G13_LEARNED,G06_MECHANICS,G06_STEREO,G06_FINITE,G06_CONCURRENT,G06_FINITE_RIG,G06_NESTED,G06_MIXED,G06_BANK,K01_REUSE,D01,D05,D08,D10,D19,D23,D24,D29,*SCHEMAS.values()} or "baseline" in outputs:
                                fail("invalid_validation","Unknown qualification or unexpected paired comparison")
                            project={G02_BODY:g02_geometry_measurement_input,G06_OCCLUSION:occlusion_measurement_input,G05_SHORT_LAYER:short_layer_measurement_input,G02_RETAINED:retained_character_measurement_input,G13_LEARNED:g13_learned_measurement_input,G06_MECHANICS:g06_mechanics_measurement_input,G06_STEREO:stereo_semantic_measurement_input,G06_FINITE:finite_hinge_measurement_input,G06_CONCURRENT:concurrent_measurement_input,G06_FINITE_RIG:finite_rig_measurement_input,G06_NESTED:nested_measurement_input,G06_MIXED:mixed_measurement_input,G06_BANK:character_bank_measurement_input,K01_REUSE:k01_measured_reuse_measurement_input,D01:d01_measurement_input,D05:d05_measurement_input,D08:d08_measurement_input,D10:d10_measurement_input,D19:d19_measurement_input,D23:d23_measurement_input,D24:d24_measurement_input,D29:equipment_measurement_input}.get(qualification,spatial_measurement_input)
                            measurement_task,measured_product=project(task,frozen,outputs["candidate"])
                        for observable, binding in frozen["instruments"].items():
                            if observable in row["observations"]:
                                continue
                            instrument = self.instruments[binding["identity"]]
                            observation = instrument.measure(measurement_task,outputs.get("baseline"),measured_product,budget)
                            if observation.get("kind") != binding["kind"]:
                                fail("invalid_verifier", "Independent instrument returned a different exact/empirical observation kind")
                            if binding["kind"] == "empirical" and observation.get("stratum") != frozen["stratum"]:
                                fail("invalid_verifier", "Independent empirical result changed its preregistered stratum")
                            row["observations"][observable] = observation
                            retained.claim(state)
                            save_evaluation_record(self.journal, state, budget)
                        row["complete"] = True
                        row.pop("failure", None)
                except Exception as error:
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
