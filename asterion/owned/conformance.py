"""Independent full-product observation and conventional-output verification.

This module performs no work on import. The existing native host, separately
authorized evaluation phase, frozen independent file instruments, real held-out
evidence and actual product outputs are all required by its execution methods.
Codec observations establish only their stated observables; they never stand in
for perceptual competence, complete native content or owner UX acceptance.
"""
from __future__ import annotations

from dataclasses import dataclass
from fractions import Fraction
from hashlib import sha256
from pathlib import Path, PurePosixPath
from contextlib import contextmanager
import io
import json
import math
import os
import stat
import struct
import time
import wave
import zipfile
import zlib
from xml.etree import ElementTree

from .contracts import OwnedFault, canonical, digest


PROFILES = frozenset([*(f"K{i:02}" for i in range(1, 8)), *(f"E{i:02}" for i in range(1, 10))])
GATES = frozenset(f"G{i:02}" for i in range(1, 18))
FIXTURES = frozenset(f"D{i:02}" for i in range(1, 30))
SPECIFICATION_SHA256 = "42c47ae74ee097d78acc11ea1df98fc6637c768477fa0d8eccc6cf2e06e742b8"

# Each dimension needs actual independent observations in every applicable
# declared stratum. A plan cannot replace these with an aggregate pass flag.
GATE_OBSERVABLES = {
    "G01": {"three_independent_readers", "materialized_closure", "offline_cpu", "unfamiliar_knowledge", "receiver_unchanged", "effects", "compatible_replacement"},
    "G02": {"held_out_identity", "held_out_geometry", "independent_plates", "isolated_equipment", "correspondence", "orientation", "style_interventions", "provenance"},
    "G03": {"withheld_tuples", "all_subsets_same_seed", "nonphysical_integration", "higher_order_integration", "macro", "meso", "micro", "whole_population"},
    "G04": {"every_version", "unfamiliar_dimensions", "camera_intervention", "lighting_intervention", "environment_intervention", "hard_relations", "intended_interaction"},
    "G05": {"unclipped_global_generation", "native_2d", "spatial_route", "factorial_knowledge", "protected_edits", "independent_decode", "blinded_quality", "radiometric_response"},
    "G06": {"held_out_views", "thin_surfaces", "topology_alternatives", "occlusion_uncertainty", "editable_reimport", "new_rig_motion", "between_sample_contact", "loop_derivatives", "playback"},
    "G07": {"held_out_works", "held_out_sessions", "role_substitution", "complete_form", "novelty", "aligned_listening", "nonmusic_impulses", "source_morphology", "stems", "true_peak"},
    "G08": {"unseen_text", "phones", "claimed_languages", "notes", "registers", "speaker_similarity", "naturalness", "expression", "intelligibility", "character_identity_invoked", "receiver_unchanged"},
    "G09": {"long_document", "chronology", "mistaken_beliefs", "viewpoint", "disclosure", "incremental_contradictions", "source_grounding", "local_revision", "polished_presentation"},
    "G10": {"disjoint_identities", "transformations", "known_unknowns", "canonical_order", "subject_masks", "occlusion", "indexed_exhaustive_equivalence", "false_attribution", "visibility_coverage"},
    "G11": {"all_sixteen_reconstruction", "all_sixteen_original", "multiple_solutions", "learned_closures", "analytic_mechanisms", "template_baseline", "ambiguity", "hidden_intervention", "successor_independence", "collection_50000", "resume", "stable_association", "honest_entry_status"},
    "G12": {"targeted_drift", "poisoned_rewards", "sealed_reuse_rejection", "budget_exhaustion", "interrupted_commit", "unavailable_source", "protected_strata", "rollback", "cold_warm_deleted_cache", "memory_cpu_wall"},
    "G13": {"owned_programs", "actual_parameters", "authorized_lineage", "portable_inference", "all_unclipped_domains", "new_compatible_knowledge", "receiver_unchanged", "breadth", "independent_quality", "trainable_creator_output"},
    "G14": {"no_compulsory_3d", "original_flat_art", "direct_flat_edit", "multi_motion", "actual_masks", "protected_pixels", "new_disocclusion", "png", "apng_ugoira", "exact_timing", "nongeometric_forms"},
    "G15": {"nonphysical_fusion", "all_population_scales", "independent_artistic_comparison", "shared_theme_rules", "local_theme_rules", "complete_versions", "obligation_variability", "atomic_propagation", "rollback"},
    "G16": {"complete_context", "strict_repetition", "cache_scheduling_variants", "grounded_answer", "same_patch", "selection_units", "uncertainty", "ambiguity", "clarification", "revision_guard", "creative_replay"},
    "G17": {"all_annex_roles", "all_annex_actions", "actual_effects", "conventional_exports", "fixed_layouts", "target_devices", "contextual_changes", "independent_edit_playback", "owner_ux_review", "machine_only_k07", "all_derivatives"},
}


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


def rational(value):
    if isinstance(value, dict):
        value = (value.get("numerator"), value.get("denominator"))
    if not isinstance(value, (tuple, list)) or len(value) != 2 or any(type(x) is not int for x in value) or value[1] <= 0:
        fail("invalid_clock", "An exact rational clock is required")
    return Fraction(*value)


@contextmanager
def reserved(budget, size):
    budget.charge(reserve=size)
    try:
        yield
    finally:
        budget.release(size)


@dataclass(frozen=True)
class Artifact:
    identity: str
    media_type: str
    sha256: str
    size: int
    namespace: str
    revision: str
    path: str | None = None
    resource: str | None = None
    grant: dict | None = None


class ActualArtifacts:
    """Only registered native ranges or host-granted ordinary output files.

    A path supplied by a candidate is insufficient. The host chooses each root;
    realpath containment, ordinary-file identity and the execution's content
    hash are checked before any bytes enter an independent instrument.
    """
    def __init__(self, *, roots=(), sessions=None):
        self.roots = tuple(Path(root).resolve(strict=True) for root in roots)
        self.sessions = dict(sessions or {})

    @contextmanager
    def read(self, artifact: Artifact, budget):
        if type(artifact.size) is not int or artifact.size < 0 or len(artifact.sha256) != 64:
            fail("invalid_artifact", "Actual artifact hash and bounded byte extent are required")
        with reserved(budget, artifact.size * 2 + 65536):
            data = bytearray()
            expected = sha256()
            if artifact.resource is not None:
                session = self.sessions.get((artifact.namespace, artifact.revision))
                if session is None:
                    fail("unavailable_source", "Independent artifact read has no exact authorized source", namespace=artifact.namespace, revision=artifact.revision)
                info = session.resource_info(artifact.resource, artifact.revision, handle=artifact.grant)
                if info.get("size") != artifact.size or info.get("sha256") != artifact.sha256:
                    fail("stale_receipt", "Native artifact extent/hash changed")
                blocks = session.stream(artifact.resource, artifact.revision, 0, artifact.size, handle=artifact.grant)
                for block in blocks:
                    budget.charge(work=len(block))
                    if len(data) + len(block) > artifact.size:
                        fail("corrupt_artifact", "Native artifact exceeded its registered extent")
                    data.extend(block)
                    expected.update(block)
            elif artifact.path is not None:
                target = Path(artifact.path).resolve(strict=True)
                if not any(target.is_relative_to(root) for root in self.roots):
                    fail("permission_denied", "Artifact path is outside the evaluator's host-granted output roots")
                before = target.stat()
                if not stat.S_ISREG(before.st_mode) or before.st_size != artifact.size:
                    fail("corrupt_artifact", "Independent output must be an ordinary file of the recorded size")
                flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
                descriptor = os.open(target, flags)
                with os.fdopen(descriptor, "rb") as stream:
                    opened = os.fstat(stream.fileno())
                    if (opened.st_dev, opened.st_ino, opened.st_size) != (before.st_dev, before.st_ino, before.st_size):
                        fail("stale_receipt", "Output file identity changed before independent reading")
                    while len(data) < artifact.size:
                        block = stream.read(min(65536, artifact.size - len(data)))
                        if not block:
                            fail("corrupt_artifact", "Output ended before its actual recorded extent")
                        budget.charge(work=len(block))
                        data.extend(block)
                        expected.update(block)
                    after = os.fstat(stream.fileno())
                    if stream.read(1) or (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns) != (opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns):
                        fail("stale_receipt", "Output changed during independent reading")
            else:
                fail("unavailable_source", "An artifact descriptor contains no actual authorized bytes")
            if len(data) != artifact.size or expected.hexdigest() != artifact.sha256:
                fail("corrupt_artifact", "Independent output bytes do not match the actual execution receipt")
            yield bytes(data)


def png_schedule(raw, budget):
    """Independent PNG/APNG envelope, CRC and exact frame-clock inspection."""
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        fail("invalid_image", "Actual PNG signature is absent")
    at, header, animation, frames, next_sequence, ended = 8, None, None, [], 0, False
    while at < len(raw):
        if at + 12 > len(raw):
            fail("corrupt_image", "PNG chunk prefix is truncated")
        size = struct.unpack_from(">I", raw, at)[0]
        kind = raw[at + 4:at + 8]
        stop = at + 12 + size
        if stop > len(raw):
            fail("corrupt_image", "PNG chunk exceeds actual bytes")
        payload = memoryview(raw)[at + 8:at + 8 + size]
        budget.charge(work=size + 1)
        if zlib.crc32(payload, zlib.crc32(kind)) & 0xFFFFFFFF != struct.unpack_from(">I", raw, at + 8 + size)[0]:
            fail("corrupt_image", "Independent PNG CRC failed")
        if header is None:
            if kind != b"IHDR" or size != 13:
                fail("corrupt_image", "PNG must begin with one actual IHDR")
            header = struct.unpack(">IIBBBBB", payload)
            if min(header[:2]) <= 0:
                fail("invalid_image", "PNG canvas is empty")
        elif kind == b"IHDR":
            fail("corrupt_image", "PNG repeats its canvas header")
        if kind == b"acTL":
            if size != 8 or animation is not None:
                fail("corrupt_animation", "APNG control count/extent")
            animation = struct.unpack(">II", payload)
        elif kind == b"fcTL":
            if size != 26 or animation is None:
                fail("corrupt_animation", "APNG frame has no actual animation control")
            sequence, width, height, x, y, numerator, denominator, disposal, blend = struct.unpack(">IIIIIHHBB", payload)
            if sequence != next_sequence or width == 0 or height == 0 or x + width > header[0] or y + height > header[1] or disposal > 2 or blend > 1:
                fail("corrupt_animation", "APNG frame extent, sequence or operation is invalid")
            next_sequence += 1
            duration = Fraction(numerator, denominator or 100)
            if duration <= 0:
                fail("invalid_clock", "Accepted APNG needs a positive exact frame duration")
            frames.append({"duration": [duration.numerator, duration.denominator], "rect": [x, y, width, height], "dispose": disposal, "blend": blend})
        elif kind == b"fdAT":
            if size < 4 or not frames or struct.unpack_from(">I", payload)[0] != next_sequence:
                fail("corrupt_animation", "APNG frame data sequence is invalid")
            next_sequence += 1
        elif kind == b"IEND":
            if size or stop != len(raw):
                fail("corrupt_image", "PNG terminal extent is invalid")
            ended = True
        at = stop
    if not ended or header is None or animation is not None and (not frames or animation[0] != len(frames)):
        fail("incomplete_image", "Independent PNG/APNG envelope is incomplete")
    return {"width": header[0], "height": header[1], "depth": header[2], "colorType": header[3], "frames": frames, "plays": animation[1] if animation else None}


def decode_images(raw, budget, *, maximum_frames, maximum_pixels):
    try:
        from PIL import Image
    except ImportError as error:
        raise OwnedFault("unavailable_independent_reader", "Pillow is required for independent conventional image decoding") from error
    with Image.open(io.BytesIO(raw)) as image:
        frames = getattr(image, "n_frames", 1)
        if not 0 < frames <= maximum_frames or image.width * image.height * frames > maximum_pixels:
            fail("resource_exhausted", "Independent image/frame admission exceeds the frozen profile")
        with reserved(budget, image.width * image.height * frames * 8):
            observed = []
            for index in range(frames):
                budget.charge(work=image.width * image.height * 16)
                image.seek(index)
                decoded = image.convert("RGBA")
                decoded.load()
                actual = decoded.tobytes()
                if len(actual) != image.width * image.height * 4:
                    fail("corrupt_image", "Independent image decoder returned a different canvas")
                observed.append({"width": image.width, "height": image.height, "rgbaSha256": sha256(actual).hexdigest(), "rgba": actual})
            return observed


def safe_archive(raw, budget, *, maximum_members, maximum_expanded):
    archive = zipfile.ZipFile(io.BytesIO(raw))
    rows = archive.infolist()
    if len(rows) > maximum_members or sum(row.file_size for row in rows) > maximum_expanded:
        archive.close()
        fail("resource_exhausted", "Independent archive extent exceeds its frozen grant")
    names = set()
    for row in rows:
        budget.charge(work=1)
        path = PurePosixPath(row.filename)
        if row.filename in names or path.is_absolute() or ".." in path.parts or "\\" in row.filename or row.flag_bits & 1:
            archive.close()
            fail("corrupt_archive", "Independent archive has ambiguous, external or encrypted members")
        names.add(row.filename)
    return archive


def decode_ugoira(raw, budget, *, maximum_frames, maximum_pixels):
    with safe_archive(raw, budget, maximum_members=maximum_frames + 1, maximum_expanded=budget.max_bytes - budget.reservations) as archive:
        if "animation.json" not in archive.namelist():
            fail("incomplete_animation", "Ugoira has no actual timing manifest")
        schedule = json.loads(archive.read("animation.json"))["frames"]
        if not isinstance(schedule, list) or not 0 < len(schedule) <= maximum_frames:
            fail("incomplete_animation", "Ugoira frame schedule is empty or outside its bound")
        names, output, total_pixels = set(), [], 0
        for row in schedule:
            name, delay = row["file"], row["delay"]
            if name in names or type(delay) is not int or delay <= 0 or name == "animation.json":
                fail("invalid_clock", "Ugoira requires unique actual frames and exact positive milliseconds")
            names.add(name)
            data = archive.read(name)
            decoded = decode_images(data, budget, maximum_frames=1, maximum_pixels=maximum_pixels - total_pixels)[0]
            total_pixels += decoded["width"] * decoded["height"]
            decoded["duration"] = [delay, 1000]
            output.append(decoded)
        if set(archive.namelist()) != names | {"animation.json"}:
            fail("incomplete_animation", "Ugoira carries unaccounted frame members")
        return output


def protected_pixels(before, after, editable_mask, budget):
    """Exact byte preservation of every protected independently decoded pixel."""
    if before["width"] != after["width"] or before["height"] != after["height"] or len(editable_mask) != before["width"] * before["height"]:
        return {"verdict": "false", "reason": "actual_canvas_or_mask_extent_changed"}
    left, right = memoryview(before["rgba"]), memoryview(after["rgba"])
    changed = 0
    for start in range(0, len(editable_mask), 65536):
        budget.charge(work=min(65536, len(editable_mask) - start) * 4)
        for index in range(start, min(start + 65536, len(editable_mask))):
            if not editable_mask[index] and left[index * 4:index * 4 + 4] != right[index * 4:index * 4 + 4]:
                changed += 1
    return {"verdict": "false" if changed else "true", "changedProtectedPixels": changed, "source": "actual independently decoded RGBA"}


def decode_audio(raw, budget, *, maximum_frames, maximum_channels):
    try:
        import soundfile
        import numpy as np
    except ImportError as error:
        raise OwnedFault("unavailable_independent_reader", "The independent libsndfile/NumPy audio reader is unavailable") from error
    with soundfile.SoundFile(io.BytesIO(raw)) as source:
        if not 0 < source.frames <= maximum_frames or not 0 < source.channels <= maximum_channels or source.samplerate <= 0:
            fail("resource_exhausted", "Independent audio extent exceeds its actual frozen grant")
        frames, rate, channels = source.frames, source.samplerate, source.channels
        with reserved(budget, frames * channels * 16):
            audio = source.read(frames, dtype="float64", always_2d=True)
            budget.charge(work=frames * channels * 8)
            if audio.shape != (frames, channels) or not np.isfinite(audio).all() or source.read(1).size:
                fail("corrupt_audio", "Independent reader found nonfinite, truncated or excess audio")
            return {"frames": frames, "sampleRate": rate, "channels": channels, "duration": [frames, rate],
                    "samplePeak": float(np.max(np.abs(audio), initial=0)), "audio": audio}


def frozen_true_peak(audio, phases, budget):
    """Apply the independent frozen reconstruction filters, retaining scope.

    The filter coefficients and their calibration belong to the independently
    frozen instrument. This routine makes no unstated continuous-time bound.
    """
    import numpy as np
    values = audio["audio"]
    if not phases or any(not row or any(not math.isfinite(float(value)) for value in row) for row in phases):
        fail("unavailable_instrument", "True-peak reconstruction requires actual frozen finite filter coefficients")
    peak = float(np.max(np.abs(values), initial=0))
    for phase in phases:
        for channel in range(values.shape[1]):
            budget.charge(work=len(values) * len(phase) * 2)
            with reserved(budget, (len(values) + len(phase) - 1) * 16):
                signal = np.convolve(values[:, channel], np.asarray(phase, dtype=np.float64), mode="full")
                if not np.isfinite(signal).all():
                    fail("invalid_numeric", "Independent peak reconstruction overflowed")
                peak = max(peak, float(np.max(np.abs(signal), initial=0)))
    return {"peak": peak, "filterDigest": digest(phases), "scope": "actual frozen polyphase reconstruction; calibration is a separate required witness"}


def decode_document(raw, media_type, budget):
    if media_type in ("text/plain", "text/markdown"):
        budget.charge(work=len(raw))
        return {"text": raw.decode("utf-8"), "format": media_type}
    if media_type != "application/vnd.openxmlformats-officedocument.wordprocessingml.document":
        fail("unsupported_reader", "Document independent reader does not claim the requested format")
    with safe_archive(raw, budget, maximum_members=4096, maximum_expanded=budget.max_bytes - budget.reservations) as archive:
        if not {"[Content_Types].xml", "word/document.xml", "_rels/.rels"} <= set(archive.namelist()):
            fail("corrupt_document", "Authored DOCX package is incomplete")
        xml = archive.read("word/document.xml")
        if b"<!DOCTYPE" in xml.upper() or b"<!ENTITY" in xml.upper():
            fail("corrupt_document", "Independent document does not admit external entities")
        budget.charge(work=len(xml))
        tree = ElementTree.fromstring(xml)
        namespace = {"w": "http://schemas.openxmlformats.org/wordprocessingml/2006/main"}
        paragraphs = ["".join(node.itertext()) for paragraph in tree.findall(".//w:p", namespace) for node in [paragraph]]
        text = "\n".join(paragraphs)
        return {"text": text, "paragraphs": paragraphs, "format": "docx", "source": "actual package XML"}


class NativeIndependentInstrument:
    """Call the actual frozen evaluator through its declared native contract."""
    def __init__(self, context, contract, *, owner, revision, request_role, result_role, metric, candidates):
        matches = [offer for offer in context.offers if offer.owner == owner and offer.revision == revision and offer.contract == contract]
        if len(matches) != 1 or owner in {pin[0] for pin in candidates} or revision in {pin[1] for pin in candidates}:
            fail("circular_evaluation", "Instrument must be an exact independently owned and pinned native offer")
        if matches[0].effects or request_role not in matches[0].input_roles or result_role not in matches[0].output_roles:
            fail("incompatible_instrument", "Independent instrument input/output roles or effects do not match its actual contract")
        self.context, self.contract, self.owner, self.revision = context, contract, owner, revision
        self.request_role, self.result_role, self.metric = request_role, result_role, metric

    def measure(self, task, baseline, candidate, budget):
        if "independent_evaluation" not in self.context.grants:
            fail("permission_denied", "Independent native observation requires the separately authorized evaluation phase")
        if task.get("independent_group") is None or task.get("evidence") is None:
            fail("evidence_leakage", "A frozen observation requires its actual source group and evidence identity")
        payload = {"task": task["identity"], "evidence": task["evidence"], "independent_group": task["independent_group"],
                   "metric": self.metric, "request": task["request"], "truth": task["truth"], "baseline": baseline, "candidate": candidate}
        extent = len(canonical(payload))
        with reserved(budget, extent * 8):
            result = self.context.invoke(self.contract, {self.request_role: payload})[self.result_role]
        if result.get("evidence") != task["evidence"] or result.get("independent_group") != task["independent_group"] or result.get("instrumentRevision") != self.revision:
            fail("invalid_verifier", "Independent observation is not bound to its actual evidence, grouping and frozen instrument")
        if result.get("source_role") == "candidate_generated_truth":
            fail("circular_evaluation", "Candidate output cannot establish its own truth")
        if "verdict" in result and result["verdict"] not in ("true", "false", "unknown"):
            fail("invalid_verifier", "An exact observation must retain unknown separately from true")
        for name in ("baseline_loss", "candidate_loss"):
            if name in result and not math.isfinite(float(result[name])):
                fail("invalid_verifier", "An empirical instrument returned a nonfinite actual loss")
        return result


class CompleteProductPlan:
    """Freeze scope before acquisition feedback can influence held-out trials."""
    def __init__(self, plan, *, annex_clauses):
        self.plan = json.loads(canonical(plan))
        if plan.get("schema") != "asterion.full-product-validation/1" or plan.get("specificationSha256") != SPECIFICATION_SHA256:
            fail("incompatible_validation", "Full-product acceptance must bind the controlling checkpoint")
        if set(plan.get("profiles", ())) != PROFILES or set(plan.get("gates", ())) != GATES or set(plan.get("fixtures", ())) != FIXTURES:
            fail("incomplete_validation", "The frozen release plan must cover all sixteen derivatives, seventeen gates and twenty-nine fixtures")
        if not annex_clauses or set(plan.get("annexClauses", ())) != set(annex_clauses):
            fail("incomplete_validation", "Every binding Annex A clause needs its actual independent observation path")
        tasks = plan.get("tasks", ())
        ids, seen_profiles, seen_fixtures, seen_annex = set(), set(), set(), set()
        coverage = {gate: set() for gate in GATES}
        originals, reconstructions = set(), set()
        for task in tasks:
            identity = task["identity"]
            if identity in ids or task["profile"] not in PROFILES or task["gate"] not in GATES:
                fail("invalid_validation", "Frozen tasks repeat or refer to an unregistered derivative/gate")
            ids.add(identity)
            seen_profiles.add(task["profile"])
            seen_fixtures.update(task.get("fixtures", ()))
            seen_annex.update(task.get("annexClauses", ()))
            coverage[task["gate"]].update(task["observables"])
            if not task.get("independent_group") or not task.get("evidence") or not task.get("instruments") or not task.get("stratum"):
                fail("incomplete_validation", "Each actual task needs independent source, stratum, instrument and observation bindings", task=identity)
            if task["gate"] == "G11":
                if task.get("constructionMode") == "original":
                    originals.add(task["profile"])
                elif task.get("constructionMode") == "reconstruction":
                    reconstructions.add(task["profile"])
        if seen_profiles != PROFILES or seen_fixtures != FIXTURES or seen_annex != set(annex_clauses):
            fail("incomplete_validation", "Declared release scope contains requirements with no actual task")
        missing = {gate: sorted(required - coverage[gate]) for gate, required in GATE_OBSERVABLES.items() if required - coverage[gate]}
        if missing or originals != PROFILES or reconstructions != PROFILES:
            fail("incomplete_validation", "Frozen tasks omit complete-product observations or one of E09's two all-sixteen tracks", missing=missing)
        self.identity = digest(self.plan)

    def reconcile_observations(self, rows):
        expected = {task["identity"]: task for task in self.plan["tasks"]}
        seen, failures, empirical_pending = set(), [], []
        for row in rows:
            identity = row.get("task")
            if identity not in expected or identity in seen:
                fail("invalid_evaluation", "Actual release observations repeat or escape the frozen task set")
            seen.add(identity)
            task = expected[identity]
            if row.get("independent_group") != task["independent_group"] or row.get("evidence") != task["evidence"]:
                fail("evidence_leakage", "Observed result changed the frozen grouping or source")
            observations = row.get("observations", {})
            for observable in task["observables"]:
                actual = observations.get(observable)
                if not actual or not actual.get("receipt") or actual.get("inputDigest") is None:
                    failures.append({"task": identity, "observable": observable, "reason": "actual_independent_observation_missing"})
                elif actual.get("kind") == "exact" and actual.get("verdict") != "true":
                    failures.append({"task": identity, "observable": observable, "reason": actual.get("verdict", "unknown")})
                elif actual.get("kind") == "empirical":
                    empirical_pending.append({"task": identity, "observable": observable, "observation": actual})
                elif actual.get("kind") != "exact":
                    failures.append({"task": identity, "observable": observable, "reason": "unclassified_independent_observation"})
        failures.extend({"task": identity, "reason": "frozen_task_not_executed"} for identity in sorted(set(expected) - seen))
        return {"plan": self.identity, "observedTasks": len(seen), "requiredTasks": len(expected), "exactComplete": not failures,
                "failures": failures, "empiricalObservations": empirical_pending, "releaseAcceptance": "requires_native_independent_policy_admission_and_owner_review"}
