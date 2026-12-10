"""Actual native experiments for the separately authorized full-product phase.

This is an adapter to the existing C-ABI host and independent byte observers.
It does not build a library, acquire a model, manufacture a fixture, interpret
an expected answer as evidence, or introduce a product application. Host file,
owner and storage grants are supplied separately from frozen trial requests.
Nothing executes or opens a product file on import.
"""
from __future__ import annotations

from copy import deepcopy
from dataclasses import dataclass, field, replace
from hashlib import sha256
from pathlib import Path
from types import MappingProxyType
import math
import os
import stat
import time

from .contracts import OwnedFault, canonical, digest
from .conformance import Artifact, ActualArtifacts, reserved
from .independent_package import IndependentPackageReader, Limits as ReaderLimits
from .ownership import MemoryOwner, inventory
from .package_observation import native_deadline, observe_three_readers, ReaderGrant
from .experiment_authority import ExperimentCapability, HOST_METHODS, SENSITIVE_FIELDS, operation_capability
from .native_backend import _native_grant


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


INSPECTION = frozenset({"capabilities", "inspect", "packages", "nativeQuery", "query", "nativeResourceRead", "resourceInfo", "nativeVerify", "characterGraphMatch",
    "derivativeDescribe", "derivativeSelect", "derivativeValidate", "derivativeProfiles", "verifyClosure", "viewState",
    "derivativeView", "sceneDescribe", "scenePick", "imagePick", "viewSection", "viewSelect", "viewOrbit", "viewMode",
    "viewIsolate", "viewImage", "viewPalette", "viewScroll", "viewGraph", "viewVersion", "viewMenu", "mediaInfo", "mediaWaveform",
    "mediaSelect", "mediaSeek", "audio", "toggle", "tick", "textScale", "history", "compare", "nativeText",
    "viewStudy", "mediaCompare", "viewScore", "mediaStem", "viewEditorial", "viewRecognitionEvidence"})
EXECUTION = frozenset({"nativeInvoke", "derivativeInvoke", "viewOperation", "nativeExport", "conversationResolve", "contextCommand"})
OWNER_EFFECTS = frozenset({"conversationCommit", "nativeStagePatch", "nativeCommitPatch", "clipIssue", "clipAttach", "clipRevoke", "clipDetach"})
HOST_FIELDS = frozenset({"path", "journal", "directory", "outputPath", "signingKeyFile", "trustedKeys", "revokedKeys",
    "minimumEpochs", "dependencies", "publication", "inspectUntrusted", "compute", "edit", "construct"}) | SENSITIVE_FIELDS


def exact_pointer(value, pointer):
    if not isinstance(pointer, str) or pointer and not pointer.startswith("/"):
        fail("invalid_experiment", "An observation reference needs an exact JSON pointer")
    if not pointer:
        return value
    current = value
    for token in pointer[1:].split("/"):
        # Reject malformed escapes instead of silently pointing elsewhere.
        index = 0
        while index < len(token):
            if token[index] == "~":
                if index + 1 == len(token) or token[index + 1] not in "01":
                    fail("invalid_experiment", "Malformed observation pointer escape")
                index += 2
            else:
                index += 1
        token = token.replace("~1", "/").replace("~0", "~")
        if isinstance(current, dict) and token in current:
            current = current[token]
        elif isinstance(current, list) and token.isascii() and token.isdecimal() and (token == "0" or not token.startswith("0")) and int(token) < len(current):
            current = current[int(token)]
        else:
            fail("missing_observation", "Frozen experiment refers to an absent actual result", pointer=pointer)
    return current


def resolve_observed(value, observations, budget, depth=0):
    """References select actual preceding results; literals remain literals."""
    budget.charge(work=1)
    if depth > 128:
        fail("resource_exhausted", "Frozen experiment reference depth")
    if isinstance(value, dict):
        if set(value) == {"observedStep", "pointer"}:
            if value["observedStep"] not in observations:
                fail("missing_observation", "A future or missing operation cannot supply trial input")
            selected = exact_pointer(observations[value["observedStep"]]["result"], value["pointer"])
            extent = sum(inventory(selected).values())
            with reserved(budget, extent * 2 + 4096):
                return deepcopy(selected)
        return {key: resolve_observed(item, observations, budget, depth + 1) for key, item in value.items()}
    if isinstance(value, list):
        return [resolve_observed(item, observations, budget, depth + 1) for item in value]
    if value is None or type(value) in (str, bool, int) or type(value) is float and math.isfinite(value):
        return value
    fail("invalid_experiment", "A frozen request must be a finite JSON value")


@dataclass(frozen=True)
class ExperimentGrant:
    """Per-native-operation ceilings plus a complete sequence step/wall cap.

    The separate shared Budget is the aggregate Python/observation/work grant.
    Each open native session retains its entire memory ceiling in that shared
    budget, including caches and native runtime workspaces, until it closes.
    """
    work: int
    read_bytes: int
    memory_bytes: int
    output_bytes: int
    wall_seconds: int
    maximum_steps: int
    depth: int = 128
    branches: int = 1_000_000

    def __post_init__(self):
        if any(type(value) is not int or value <= 0 for value in vars(self).values()):
            fail("invalid_budget", "Each native experiment needs explicit positive frozen resource limits")

    def native(self):
        return {name: getattr(self, name) for name in ("work", "read_bytes", "memory_bytes", "output_bytes", "depth", "branches")}


@dataclass(frozen=True)
class ExperimentFile:
    """A host-selected exact file, with secrets excluded from trial data."""
    path: Path
    namespace: str
    revision: str
    profile: str
    options: dict
    writable_root: Path | None = None
    allowed_effects: frozenset[str] = frozenset()
    operation_capabilities: dict[str, ExperimentCapability] = field(default_factory=dict)

    def validate(self):
        path = self.path.resolve(strict=True)
        if not path.is_file() or len(self.revision) != 64 or any(c not in "0123456789abcdef" for c in self.revision):
            fail("invalid_experiment", "A trial file needs an ordinary source and an exact revision")
        if self.options.get("inspectUntrusted") or not self.options.get("trustedKeys"):
            fail("untrusted_experiment", "Production experiments require the actual admitted file authority")
        if not self.allowed_effects <= OWNER_EFFECTS:
            fail("invalid_experiment", "Unknown native owner effect in the host experiment grant")
        if self.allowed_effects:
            if self.writable_root is None or not path.is_relative_to(self.writable_root.resolve(strict=True)):
                fail("permission_denied", "Mutation experiments must use a host-created disposable fixture copy")
            if self.options.get("edit") is not True:
                fail("permission_denied", "Fixture mutation requires the independent owner's actual native edit grant")
        for identity, capability in self.operation_capabilities.items():
            if not isinstance(identity, str) or not identity or not isinstance(capability, ExperimentCapability):
                fail("invalid_experiment", "Each host operation needs a distinct exact capability")
            capability.validate(self.writable_root)
            if capability.method in {"nativeExperience", "nativeLearningCycle"} and capability.mutates:
                if self.options.get("edit") is not True or not path.is_relative_to(self.writable_root.resolve(strict=True)):
                    fail("permission_denied", "Owned memory and promotion trials require a disposable writable owner file")
        return path


@dataclass
class NativeExperimentOutcome:
    profile: str
    native_state: dict
    outputs: dict
    receipts: list
    _owner: MemoryOwner
    _sources: ActualArtifacts

    @property
    def sources(self):
        return self._sources

    def close(self):
        self._owner.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


class MeteredExperimentResources:
    """Independent byte reads use the same actual bounded native boundary."""
    def __init__(self, experiment, role, deadline):
        self.experiment, self.role, self.deadline = experiment, role, deadline

    def _request(self, method, resource, revision, handle, **fields):
        if self.experiment._closed:
            fail("closed_observation", "Independent native artifact source is closed")
        namespace = resource.split(":", 1)[0]
        scope = {key: handle[key] for key in ("lease", "lease_epoch", "generation", "hostView", "outputView") if handle is not None and key in handle}
        return {"method": method, "namespace": namespace, "revision": revision, "id": resource, **scope, **fields}

    def resource_info(self, resource, revision=None, *, handle=None):
        if revision is None:
            fail("stale_receipt", "Independent resource reading requires its exact source revision")
        request = self._request("nativeQuery", resource, revision, handle, operation="resourceInfo")
        with MemoryOwner(self.experiment.budget) as owner:
            result, _ = self.experiment._invoke(self.role, request, self.deadline, owner)
            info = result.get("info")
            if not isinstance(info, dict) or type(info.get("size")) is not int or info["size"] < 0 or not isinstance(info.get("sha256"), str) or len(info["sha256"]) != 64:
                fail("invalid_artifact", "Actual native resource metadata has no exact hash/extent")
            mime = info.get("mime")
            if not isinstance(mime, str) or not 0 < len(mime) <= 256:
                fail("invalid_artifact", "Actual native resource media type is not bounded text")
            return {"size": info["size"], "sha256": info["sha256"], "mime": mime}

    def stream(self, resource, revision, start=0, end=None, *, handle=None):
        info = self.resource_info(resource, revision, handle=handle)
        end = info["size"] if end is None else end
        if type(start) is not int or type(end) is not int or not 0 <= start <= end <= info["size"]:
            fail("invalid_artifact", "Independent byte range escapes its actual native extent")
        while start < end:
            available = self.experiment.budget.max_bytes - self.experiment.budget.reservations
            width = min(65536, max(0, (available - (1 << 20)) // 512), max(0, (self.experiment.grant.output_bytes - 4096) // 4))
            if width <= 0:
                fail("resource_exhausted", "Independent range has no complete native JSON/byte workspace")
            stop = min(end, start + width)
            request = self._request("nativeResourceRead", resource, revision, handle, start=start, end=stop)
            with MemoryOwner(self.experiment.budget) as owner:
                result, _ = self.experiment._invoke(self.role, request, self.deadline, owner)
                values = result.get("bytes")
                if result.get("revision") != revision or not isinstance(values, list) or len(values) != stop - start or any(type(value) is not int or not 0 <= value <= 255 for value in values):
                    fail("invalid_artifact", "Actual independent native read changed revision/extent/octet type")
                with reserved(self.experiment.budget, len(values)):
                    raw = bytes(values)
                    yield raw
                    raw = None
            start = stop


class NativeExperimentSession:
    """Execute real query/invoke/edit/view/export sequences on exact files.

    Host-selected authority and paths never come from the trial or its result.
    A reopened session really discards its disposable session caches. Offline
    confinement and process-wide peaks are deliberately separate observations;
    this in-process adapter cannot certify either from a requested flag.
    """
    def __init__(self, library, files, *, primary, grant, budget, phase_grants, artifact_roots=(), capture_root=None, reader_configuration=None):
        if not {"product_execution", "independent_evaluation"} <= set(phase_grants):
            fail("execution_not_authorized", "Native product experiments belong to the later validation phase")
        if not isinstance(grant, ExperimentGrant) or primary not in files:
            fail("invalid_experiment", "Native experiment has no frozen primary file/resource grant")
        if any(not isinstance(file, ExperimentFile) for file in files.values()):
            fail("invalid_experiment", "Trial files must be separate host-granted exact bindings")
        self.library = library
        self.files = MappingProxyType({role: replace(file, options=deepcopy(file.options),
            operation_capabilities={name: replace(capability, bindings=deepcopy(capability.bindings))
                for name, capability in file.operation_capabilities.items()}) for role, file in files.items()})
        self.primary, self.grant, self.budget = primary, grant, budget
        self.phase_grants = frozenset(phase_grants)
        self.reader_configuration = reader_configuration
        self.sessions, self.options, self.paths = {}, {}, {}
        self._capability_uses = {role: {} for role in self.files}
        self._reopen_required = set()
        self.revisions = {role: file.revision for role, file in self.files.items()}
        self.artifact_roots = tuple(Path(root).resolve(strict=True) for root in artifact_roots)
        self.capture_root = None if capture_root is None else Path(capture_root).resolve(strict=True)
        if self.capture_root is not None and not self.capture_root.is_dir():
            fail("permission_denied", "Actual frame capture requires its host-granted output directory")
        if self.capture_root is not None and self.capture_root not in self.artifact_roots:
            self.artifact_roots += (self.capture_root,)
        self._closed = False
        self._capture_directory = None
        self._native_reservations = {}
        self._retained = MemoryOwner(budget)
        try:
            if self.capture_root is not None:
                self._capture_directory = os.open(self.capture_root, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0))
            self._retained.claim({"files": {role: {"namespace": file.namespace, "revision": file.revision, "profile": file.profile} for role, file in files.items()}})
            for role, file in self.files.items():
                self.paths[role] = file.validate()
                options = deepcopy(file.options)
                if options.get("revision") not in (None, file.revision):
                    fail("stale_receipt", "Host options and frozen file revision differ", role=role)
                options.update(revision=file.revision, compute=True, budget=grant.native())
                self.options[role] = options
            if primary=="motion" and "acquisition-original" in self.files:
                # Positively establish raw-pair closure before _open makes
                # any Creator dependency visible. A contaminated host fails
                # before any native session is allocated.
                from .wp04_d15_candidate import preflight_d15_acquisition
                self._d15_original_preflight=preflight_d15_acquisition(self,frozenset(self.files))
                self._retained.claim(self._d15_original_preflight)
            for role in self.files:
                self._open(role)
        except BaseException:
            self.close()
            raise

    def _open(self, role):
        # NativeSession enforces this aggregate for its reader, closures,
        # caches, registered children and working allocations. Reserving the
        # whole grant here prevents independent opened files from each
        # reusing the Python host's same unoccupied memory allowance.
        memory = self.grant.memory_bytes
        self.budget.charge(work=self.grant.work * 2, reserve=memory)
        session = None
        try:
            with reserved(self.budget, 1 << 20):
                session = self.library.open(self.paths[role], **self.options[role])
                observed = session.request({"method": "capabilities", "budget": {**self.grant.native(), "output_bytes": min(self.grant.output_bytes, 8192)}})
            file = self.files[role]
            if observed.get("namespace") != file.namespace or observed.get("revision") != self.revisions[role] or observed.get("profile") != file.profile:
                fail("stale_receipt", "Actual native file differs from its frozen experiment binding", role=role)
        except BaseException:
            if session is not None:
                session.close()
            self.budget.release(memory)
            raise
        self.sessions[role] = session
        self._native_reservations[role] = memory
        self._reopen_required.discard(role)
        return observed

    def _close_file(self, role):
        session = self.sessions.pop(role, None)
        if session is not None:
            session.close()
        retained = self._native_reservations.pop(role, 0)
        self.budget.release(retained)

    def close(self):
        if self._closed:
            return
        for role in tuple(self.sessions):
            self._close_file(role)
        if self._capture_directory is not None:
            os.close(self._capture_directory)
            self._capture_directory = None
        self._retained.close()
        self._closed = True

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _invoke(self, role, request, deadline, owner, *, rejected_dispatch=None):
        if role in self._reopen_required:
            fail("stale_receipt", "An actual publication requires the explicit native reopen step before further use", file=role)
        method = request.get("method")
        if not isinstance(request.get("params", {}), dict):
            fail("invalid_experiment", "Native request parameters must be a named record")
        if method not in INSPECTION | EXECUTION | OWNER_EFFECTS | HOST_METHODS.keys():
            fail("invalid_experiment", "A frozen native sequence cannot create a new host capability", method=method)
        forbidden = HOST_FIELDS - {"dependencies"} if method in {"nativeConstruct", "nativeStageCandidate"} else HOST_FIELDS
        if set(request) & forbidden or set(request.get("params", {})) & forbidden:
            fail("permission_denied", "Trial input cannot replace host paths, sources or authority")
        if method in OWNER_EFFECTS and method not in self.files[role].allowed_effects:
            fail("permission_denied", "This native owner effect is not granted on the disposable trial file", method=method)
        call, binding = operation_capability(request, self.files[role].operation_capabilities,
            self._capability_uses[role], self.files[role].writable_root)
        remaining_work = min(self.grant.work, self.budget.max_work - self.budget.work)
        available = self.budget.max_bytes - self.budget.reservations
        request_size = sum(inventory(call).values())
        # The C call's output bytes and Python's decoded tree coexist. The
        # complete configured worst case is admitted before crossing the ABI.
        output_limit = min(self.grant.output_bytes, self.budget.max_outputs - self.budget.output_bytes)
        reply_limit = min(output_limit, max(0, (available - request_size * 3 - 65536) // 96))
        if reply_limit <= 0:
            fail("resource_exhausted", "No complete native response/JSON workspace remains")
        bridge = reply_limit * 96 + request_size * 3 + 65536
        native_memory = self._native_reservations[role]
        if native_memory < 65536 or remaining_work <= 0:
            fail("resource_exhausted", "Native call, retained observations and host projection exceed the trial grant")
        limits = {**self.grant.native(), "work": remaining_work, "memory_bytes": native_memory, "output_bytes": output_limit}
        selected = request.get("budget", request.get("params", {}).get("budget"))
        if selected is not None:
            if not isinstance(selected, dict) or set(selected) != set(limits) or any(type(value) is not int or value < 0 for value in selected.values()):
                fail("invalid_budget", "A shortened native trial budget must give every exact resource dimension")
            limits = {key: min(value, selected[key]) for key, value in limits.items()}
        if limits["work"] <= 0 or limits["output_bytes"] <= 0:
            fail("resource_exhausted", "No execution or retained-output allowance remains")
        call["budget"] = limits
        # A retained conventional artifact or candidate container spends the
        # output allowance while remaining on the bounded native store. Only
        # the actual reply enters the C buffer and Python projection.
        reply_limit = min(reply_limit, limits["output_bytes"])
        call["maximumReplyBytes"] = reply_limit
        if isinstance(call.get("params"), dict):
            call["params"].pop("budget", None)
        session = self.sessions[role]
        self.budget.charge(reserve=bridge)
        retained_bridge = bridge
        try:
            start = time.monotonic_ns()
            # Debit before crossing the effectful ABI. Interrupted calls and
            # malformed/missing receipts retain their admitted work/output
            # ceiling, including when cancellation remains asserted.
            with _native_grant(self.budget, limits) as debit:
                granted = debit["limits"]
                call["budget"] = granted
                call["maximumReplyBytes"] = min(reply_limit, granted["output_bytes"])
                with native_deadline(session, deadline, self.budget.cancelled):
                    try:
                        result = session.request(call)
                    except Exception:
                        if rejected_dispatch is not None:
                            # Proof of an actual native call, not a local
                            # request-resolution or privilege check failure.
                            rejected_dispatch.update(actualNativeDispatch=True,
                                requestDigest=digest(request),nativeRequestMethod=method,
                                sourceNamespace=self.files[role].namespace,sourceRevision=self.revisions[role])
                        raise
                if not isinstance(result, dict):
                    fail("invalid_receipt", "Native experiment returned no named result envelope")
                reply_bytes = len(canonical(result))
                if reply_bytes > call["maximumReplyBytes"]:
                    fail("invalid_receipt", "Actual native reply exceeds its separately admitted transfer extent")
                receipt = result.get("receipt", {})
                observed = result.get("budget", {})
                if not isinstance(receipt, dict) or not isinstance(observed, dict):
                    fail("invalid_receipt", "Native accounting must be an actual named receipt")
                if any(name in observed and (type(observed[name]) is not int or observed[name] < 0)
                       for name in ("work", "outputBytes")):
                    fail("invalid_receipt", "Native resource counters must be nonnegative integers")
                if type(observed.get("work")) is int:
                    work = observed["work"]
                    accounting = "actual_native_budget"
                elif type(receipt.get("fuel")) is int and type(receipt.get("hostWork")) is int:
                    work = receipt["fuel"] + receipt["hostWork"]
                    accounting = "actual_native_receipt"
                else:
                    work = granted["work"]
                    accounting = "reserved_unreported_ceiling"
                if type(observed.get("outputBytes")) is int:
                    output = max(reply_bytes, observed["outputBytes"])
                    output_accounting = "actual_native_budget"
                else:
                    output = granted["output_bytes"]
                    output_accounting = "reserved_unreported_ceiling"
                if not 0 <= work <= granted["work"] or not 0 <= output <= granted["output_bytes"]:
                    fail("invalid_receipt", "Native resource observation exceeds its actual granted ceiling")
                debit["work"], debit["output"] = work, output
            elapsed = time.monotonic_ns() - start
            extent = sum(inventory(result).values())
            if extent > bridge:
                fail("resource_exhausted", "Actual native response escaped its admitted Python projection")
            observation = {"operation": method, "requestDigest": digest(request), "resultDigest": digest(result),
                "wallNanoseconds": elapsed, "nativeReceipt": receipt, "nativeBudget": observed,
                "workAccounting": accounting, "outputAccounting": output_accounting,
                "replyBytes": reply_bytes, "chargedOutputBytes": output}
            if method == "nativeInvoke":
                # Positive proof belongs to the actual host dispatch, not to
                # the producer result. Expected-error evidence is recorded by
                # the separate exception path and cannot impersonate success.
                observation.update(actualNativeDispatch=True, nativeRequestMethod=method,
                    nativeOperation=request.get("operation"), sourceNamespace=self.files[role].namespace,
                    sourceRevision=self.revisions[role])
            if binding is not None:
                observation["hostBinding"] = binding
                observation["nativeOperation"] = request.get("operation")
            own_construct = method in {"nativeConstruct", "nativePublishCandidate"} and call.get("path") == str(self.paths[role])
            memory_publication = result.get("operationalMemory", {}).get("publication", {})
            own_memory = (method in {"nativeExperience", "nativeLearningCycle"} and result.get("published") is True) or memory_publication.get("published") is True
            if method in {"conversationCommit", "nativeCommitPatch"} or own_construct or own_memory:
                # Both actual owner-commit boundaries return the committed
                # immutable revision. Do not start an unbudgeted second call
                # after publication merely to reconstruct that observation.
                publication = memory_publication if memory_publication.get("published") is True else result
                if (method in {"conversationCommit", "nativeCommitPatch"} and publication.get("status") != "committed") or publication.get("namespace", self.files[role].namespace) != self.files[role].namespace:
                    fail("invalid_publication", "Actual native owner publication returned another identity/status")
                revision = publication.get("revision")
                if not isinstance(revision, str) or len(revision) != 64 or any(c not in "0123456789abcdef" for c in revision):
                    fail("invalid_publication", "Actual fixture publication returned no immutable revision")
                observation["previousRevision"], observation["publishedRevision"] = self.revisions[role], revision
                self.revisions[role] = revision
                self.options[role]["revision"] = revision
                if own_construct or publication.get("sessionState") == "reopen-required":
                    self._reopen_required.add(role)
            call = None
            owner.claim({"result": result, "observation": observation}, credit=retained_bridge)
            retained_bridge = 0
            return result, observation
        finally:
            if retained_bridge:
                self.budget.release(retained_bridge)

    def _capture(self, raw, *, identity, role, media_type="image/png"):
        if self.capture_root is None:
            fail("unavailable_output", "The host did not grant a directory for actual device observations")
        self.budget.charge(work=len(raw))
        fingerprint = sha256(raw).hexdigest()
        path = self.capture_root / (("native-frame-" + fingerprint + ".png") if media_type == "image/png"
            else ("native-codec-" + fingerprint + ".bin"))
        try:
            descriptor = os.open(path.name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0), 0o600, dir_fd=self._capture_directory)
        except FileExistsError:
            descriptor = os.open(path.name, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0), dir_fd=self._capture_directory)
            with os.fdopen(descriptor, "rb") as stream:
                before = os.fstat(stream.fileno())
                if not stat.S_ISREG(before.st_mode) or before.st_size != len(raw):
                    fail("changed_observation", "An existing capture does not contain the observed frame")
                h = sha256()
                while block := stream.read(65536):
                    self.budget.charge(work=len(block))
                    h.update(block)
                after = os.fstat(stream.fileno())
                if (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns):
                    fail("changed_observation", "A retained capture changed while it was independently read")
            if h.hexdigest() != fingerprint:
                fail("changed_observation", "Actual prior capture bytes differ from their observed digest")
        else:
            try:
                with os.fdopen(descriptor, "wb") as stream:
                    for offset in range(0, len(raw), 65536):
                        self.budget.charge(work=min(65536, len(raw) - offset), output=min(65536, len(raw) - offset))
                        stream.write(memoryview(raw)[offset:offset + 65536])
                    stream.flush()
                    os.fsync(stream.fileno())
                os.fsync(self._capture_directory)
            except BaseException:
                try:
                    os.unlink(path.name, dir_fd=self._capture_directory)
                except FileNotFoundError:
                    pass
                raise
        return Artifact(identity, media_type, fingerprint, len(raw), self.files[role].namespace, self.revisions[role], path=str(path))

    def _capture_inline_codec(self, result, export, role):
        # Actual nativeInvoke production artifacts can be returned as codec
        # bytes before publication. Observe those bytes directly rather
        # than treating a claimed output resource or a producer hash as
        # conventional reimport. The host owns the disposable destination.
        if set(export) != {"id", "pointer", "kind", "mediaTypes", "maximumBytes"}:
            fail("invalid_artifact", "Inline codec selection must freeze its exact output extent and media scope")
        if not isinstance(result, dict) or not isinstance(result.get("bytes"), dict):
            fail("invalid_artifact", "Actual native inline artifact omitted its codec octets")
        media = result.get("mime")
        allowed = export["mediaTypes"]
        maximum = export["maximumBytes"]
        if not isinstance(allowed, list) or not allowed or any(not isinstance(item, str) or not item for item in allowed) or media not in allowed:
            fail("invalid_artifact", "Actual inline codec media differs from the frozen independent reader")
        if type(maximum) is not int or maximum <= 0:
            fail("invalid_artifact", "Inline codec maximum extent must be frozen")
        octets = result["bytes"].get("nativeBytes")
        claimed = result.get("sha256")
        if not isinstance(octets, list) or not 0 < len(octets) <= maximum or not isinstance(claimed, str) or len(claimed) != 64:
            fail("invalid_artifact", "Actual bounded native inline bytes and digest are required")
        self.budget.charge(work=len(octets))
        if any(type(value) is not int or not 0 <= value <= 255 for value in octets):
            fail("invalid_artifact", "Native codec reply contains a non-octet")
        with reserved(self.budget, 2 * len(octets) + 65536):
            raw = bytes(octets)
            self.budget.charge(work=len(raw))
            if sha256(raw).hexdigest() != claimed:
                fail("changed_observation", "Actual native codec bytes disagree with the producer's content identity")
            return self._capture(raw, identity=export["id"], role=role, media_type=media)

    def closure_observation(self, role, *, include_replay=False, include_manifest_profiles=False):
        """Independently hash actual owned closure bytes before/after use."""
        file = self.files[role]
        limits = ReaderLimits(read_bytes=self.grant.read_bytes, closure_bytes=self.grant.read_bytes)
        with self.paths[role].open("rb") as source, IndependentPackageReader(source, self.budget, limits=limits,
            trusted_keys=file.options["trustedKeys"], revoked_keys=file.options.get("revokedKeys", ()),
            minimum_epoch=file.options.get("minimumEpochs", {}), revision=self.revisions[role]) as reader:
            report, closure = reader.report(), reader.closure(include_replay=include_replay,
                include_manifest_profiles=include_manifest_profiles)
            result = {"namespace": report["namespace"], "revision": report["revision"], "authority": report["authority"],
                "signedManifestChunk": report["signedManifestChunk"], "closureDigest": closure["closureDigest"],
                "materialized": closure["complete"], "chunks": closure["chunks"], "rawBytes": closure["rawBytes"]}
            if include_manifest_profiles:
                result["requiredManifestProfiles"] = closure["reachableManifestProfiles"]
            reader.unchanged_source()
            return result

    def run(self, experiment):
        if self._closed or experiment.get("schema") != "asterion.native-experiment/1":
            fail("invalid_experiment", "A live native session and frozen native experiment are required")
        steps = experiment.get("steps")
        if not isinstance(steps, list) or not 0 < len(steps) <= self.grant.maximum_steps:
            fail("invalid_experiment", "Native experiment step extent")
        if any(not isinstance(step, dict) for step in steps):
            fail("invalid_experiment", "Each native operation is a named frozen record")
        ids = [step.get("id") for step in steps]
        if any(not isinstance(identity, str) or not identity for identity in ids) or len(set(ids)) != len(ids):
            fail("invalid_experiment", "Each actual experiment operation needs a unique stable identity")
        fixed = frozenset(experiment.get("immutableReceivers", ()))
        if not fixed <= self.files.keys():
            fail("invalid_experiment", "Immutable receiver scope is not a host-selected file")
        deadline = time.monotonic() + self.grant.wall_seconds
        owner = MemoryOwner(self.budget)
        results, receipts, artifacts = {}, [], {}
        owner.claim(results)
        try:
            scope = experiment.get("executionScope")
            execution_scope = None
            if scope is not None:
                from .wp04_planar_dependency_scope import D24_SCOPE, admit_planar_host
                from .wp04_d23_seed_observation import D23_SCOPE,admit_precreator_host
                from .wp04_d15_candidate import D15_CLEAN_SCOPE,admit_d15_acquisition
                from .wp04_k01_measured_reuse import EXECUTION_SCOPE as K01_REUSE_SCOPE,admit_measured_k01_reuse
                from .wp04_g02_retained_character import EXECUTION_SCOPE as G02_RETAINED_SCOPE,admit_retained_character_reuse
                if scope==D24_SCOPE and self.primary=="animation" and self.files[self.primary].profile=="E04":
                    execution_scope={"schema":scope,"hostGrants":admit_planar_host(
                        self.files,self.options,self.paths,self.revisions,fixed,self.budget,retained=owner)}
                elif scope==D23_SCOPE and self.primary=="motion" and self.files[self.primary].profile=="K06":
                    execution_scope={"schema":scope,**admit_precreator_host(self.files,self.options,self.paths,fixed,self.budget,
                                                                       maximum_seed_bytes=self.grant.read_bytes)}
                elif scope==D15_CLEAN_SCOPE:
                    execution_scope=admit_d15_acquisition(self,fixed,experiment)
                elif scope==K01_REUSE_SCOPE:
                    execution_scope=admit_measured_k01_reuse(self,fixed)
                elif scope==G02_RETAINED_SCOPE:
                    execution_scope=admit_retained_character_reuse(self,fixed)
                else:
                    fail("invalid_experiment", "Unknown or unrelated scoped native experiment")
                owner.claim(execution_scope)
            def observe_closures():
                observed = {}
                for role in sorted(fixed):
                    if time.monotonic() >= deadline:
                        fail("resource_exhausted", "Independent closure observations exceeded the frozen experiment wall grant")
                    result = self.closure_observation(role, include_manifest_profiles=execution_scope is not None)
                    if scope==D24_SCOPE and any(row["profile"]=="E03" for row in result["requiredManifestProfiles"]):
                        fail("incomplete_worked_fixture", "D24 signed required dependency closure contains a 3D specialist",role=role)
                    if scope in ("asterion.wp04.measured-k01-self-owned-consumers/1","asterion.wp04.g02-retained-k01-clean-signed-consumers/1") and role!="original" and any(
                            row["profile"]=="E09" for row in result["requiredManifestProfiles"]):
                        fail("incomplete_worked_fixture","Measured portable K01 and recipients must not retain an E09 dependency",role=role)
                    if scope=="asterion.wp04.d15-clean-portable-motion/1" and role in {"motion","receiver"} and any(
                            row["profile"]=="E09" for row in result["requiredManifestProfiles"]):
                        fail("incomplete_worked_fixture","D15 working K06 and novel receiver must independently reopen without E09",role=role)
                    if scope=="asterion.d23-precreator-motion-seed/1" and any(
                            row["profile"] not in (None,"neutral","K06") for row in result["requiredManifestProfiles"]):
                        fail("incomplete_worked_fixture","D23 real seed closure has an unexpected specialist dependency",role=role)
                    observed[role] = result
                    owner.claim(observed)
                return observed
            before = (observe_closures() if execution_scope is not None
                      else {role: self.closure_observation(role) for role in sorted(fixed)})
            owner.claim(before)
            for step in steps:
                self.budget.charge(work=1)
                if time.monotonic() >= deadline:
                    fail("resource_exhausted", "Full native experiment exceeded its frozen wall grant")
                role = step.get("file", self.primary)
                if role not in self.files:
                    fail("invalid_experiment", "Native step selected an unregistered file")
                kind = step.get("kind", "request")
                expected_error = step.get("expectedError")
                result, observation = None, None
                rejected_dispatch={} if expected_error is not None and kind=="request" else None
                try:
                    if kind == "request":
                        if scope=="asterion.wp04.d15-clean-portable-motion/1" and role in {"motion","receiver"} and "creator" in self.sessions:
                            fail("invalid_experiment","D15 ordinary receiving call cannot run while the Creator session is available")
                        with MemoryOwner(self.budget) as transient:
                            request = resolve_observed(step["request"], results, self.budget)
                            transient.claim(request)
                            result, observation = self._invoke(role, request, deadline, owner, rejected_dispatch=rejected_dispatch)
                            request = None
                    elif kind=="d15RetireCreator":
                        replay=results.get("reconstruct-motion",{})
                        actual=replay.get("result",{})
                        if (scope!="asterion.wp04.d15-clean-portable-motion/1" or role!="creator" or role not in self.sessions
                                or set(step)!={"id","kind","file","namespace","revision"} or expected_error is not None
                                or replay.get("observation",{}).get("operation")!="nativeInvoke"
                                or any(actual.get(k)!=step[k] for k in ("namespace","revision"))
                                or (step["namespace"],step["revision"])!=(self.files[role].namespace,self.revisions[role])):
                            fail("invalid_experiment", "D15 Creator must actually close after the exact pinned replay")
                        self._close_file(role)
                        result={"namespace":step["namespace"],"revision":step["revision"]}
                        observation={"operation":"closed_creator_before_ordinary_reuse"}
                    elif kind in {"d24Task","d24AcceptedPlate"}:
                        from .wp04_d24_task_runner import bind_edited_plate,run_durable
                        allowed={"id","kind","file","request"}|({"controller","artifacts"} if kind=="d24Task" else set())
                        if scope!="asterion.d24-native-flat-experiment/1" or set(step)-allowed or expected_error is not None:
                            fail("invalid_experiment", "D24 durable calls require their exact admitted closed host scope")
                        with MemoryOwner(self.budget) as transient:
                            request=resolve_observed(step["request"],results,self.budget)
                            transient.claim(request)
                            if kind=="d24Task":
                                result,observation=run_durable(self,role,request,step["controller"],deadline,owner)
                            else:
                                result,observation=bind_edited_plate(self,role,request,deadline,owner)
                    elif kind == "g06Task":
                        from .wp04_g06_native_task import run_g06
                        if (set(step)!={"id","kind","file","recipe","artifacts"} or role!=self.primary
                                or fixed!={role} or expected_error is not None or scope is not None
                                or not isinstance(step["artifacts"],list)):
                            fail("invalid_experiment", "G06 mechanics must remain in its exact signed native spatial task")
                        result,observation=run_g06(self,role,step["recipe"],deadline,owner)
                    elif kind == "g13LearnedClosure":
                        from .wp04_g13_learned_closure import observe_owned_learned
                        if (set(step)!={"id","kind","file","operation","bindings","source","maximumInputBytes"}
                                or role!=self.primary or self.files[role].profile not in ("E03","E04")
                                or expected_error is not None or not fixed==self.files.keys()):
                            fail("invalid_experiment", "G13 learned production audit must retain all authorized immutable files")
                        result=observe_owned_learned(self,role,step["operation"],step["bindings"],step["source"],step["maximumInputBytes"])
                        observation={"operation":"independent_owned_learned_read","implementation":"asterion.independent-python-reader/1"}
                    elif kind == "reopen":
                        if set(step) - {"id", "kind", "file"}:
                            fail("invalid_experiment", "Reopen cannot replace a captured source or its policy")
                        self._close_file(role)
                        result = self._open(role)
                        observation = {"operation": "reopen", "actualSessionReplaced": True, "cacheScope": "native session-owned disposable caches"}
                    elif kind == "closure":
                        result = self.closure_observation(role, include_replay=step.get("includeReplay", False))
                        observation = {"operation": "independent_closure_read", "implementation": "asterion.independent-python-reader/1"}
                    elif kind in {"d29AdmitPrivateEdit","d29CommitPrivateEdit","d29SignedPrivateEdit"}:
                        from .wp04_d29_equipment_edit import (ROLE,STEPS,admit_edit_host,admit_resolved_patch,
                                                             edit_selectors,patch_selector,read_signed_edit)
                        if role!=ROLE or self.primary!="character":
                            fail("invalid_experiment", "D29 edit steps cannot select an unrelated owner or writer")
                        if kind=="d29AdmitPrivateEdit":
                            if set(step)!={"id","kind","file"}:
                                fail("invalid_experiment", "D29 private fork admission cannot override a native source")
                            admit_edit_host(self.files,self.paths,self.revisions,fixed)
                            result=self.closure_observation(role)
                            original=before["character"]
                            if any(result[key]!=original[key] for key in ("namespace","revision","authority",
                                   "materialized","signedManifestChunk","closureDigest")):
                                fail("invalid_experiment", "D29 private edit fork differs from the original owner-signed closure")
                            observation={"operation":"actual_independently_admitted_private_equipment_fork"}
                        elif kind=="d29CommitPrivateEdit":
                            if (set(step)!={"id","kind","file","request","patchGuard"} or STEPS+"admit" not in results
                                    or results[STEPS+"admit"]["result"].get("revision")!=self.revisions[role]
                                    or step["request"]!={"method":"conversationCommit",
                                          "resolution":{"observedStep":STEPS+"resolve","pointer":"/resolution"},
                                          "patch":{"observedStep":STEPS+"resolve","pointer":"/patch"}}):
                                fail("invalid_experiment", "D29 commit must follow its own actual admitted resolver and unchanged fork")
                            with MemoryOwner(self.budget) as transient:
                                request=resolve_observed(step["request"],results,self.budget)
                                transient.claim(request)
                                admit_resolved_patch(request,step["patchGuard"],self.files[role].namespace,self.revisions[role],self.budget)
                                result,observation=self._invoke(role,request,deadline,owner)
                        else:
                            if (set(step)!={"id","kind","file","objects","changes"} or step["objects"]!=edit_selectors()
                                    or step["changes"]!=patch_selector() or self.revisions[role]==self.revisions["character"]):
                                fail("invalid_experiment", "D29 edit signature read must follow actual native publication and reselection")
                            with MemoryOwner(self.budget) as transient:
                                objects=resolve_observed(step["objects"],results,self.budget)
                                changes=resolve_observed(step["changes"],results,self.budget)
                                transient.claim({"objects":objects,"changes":changes})
                                result=read_signed_edit(self.paths,self.files,self.revisions,objects,changes,
                                                        self.budget,self.grant.read_bytes,deadline)
                                owner.claim(result)
                            observation={"operation":"independent_signed_equipment_edit",
                                         "implementation":"asterion.independent-python-reader/1"}
                    elif kind in {"d08AdmitFile","d08GuardResolvedPatch","d08SignedHistory"}:
                        from .wp04_d08_qualification import admit_d08_host,guard_d08_resolved,read_d08_publication
                        if role!="character" or self.primary!=role:
                            fail("invalid_experiment", "D08 cannot substitute another mutation authority or private writer")
                        if kind=="d08AdmitFile":
                            if set(step)!={"id","kind","file"}:
                                fail("invalid_experiment", "D08 admission cannot override a source package")
                            admit_d08_host(self.files,self.paths,fixed)
                            result=self.closure_observation(role)
                            original=before["original"]
                            if any(result[key]!=original[key] for key in ("namespace","revision","authority","materialized",
                                                                          "signedManifestChunk","closureDigest")):
                                fail("invalid_experiment", "D08 mutation copy differs from the independently pinned original")
                            observation={"operation":"admit_signed_private_character_publication"}
                        elif kind=="d08GuardResolvedPatch":
                            if (set(step)!={"id","kind","file","guard"} or "d08-private-authority" not in results
                                    or results["d08-private-authority"]["result"].get("revision")!=self.revisions[role]):
                                fail("invalid_experiment", "D08 actual resolver requires the initially admitted unchanged private fork")
                            result=guard_d08_resolved(results,step["guard"],self.files[role].namespace,self.revisions[role],self.budget)
                            observation={"operation":"independent_guard_actual_resolved_edit"}
                        else:
                            if (set(step)!={"id","kind","file","sources"} or "d08-authorized-resolver" not in results
                                    or "reopened" not in results or "published-closure" not in results or "prior-closure" not in results
                                    or self.revisions[role]==self.revisions["original"]):
                                fail("invalid_experiment", "D08 signed historical product read cannot precede actual controlled publication")
                            result=read_d08_publication(self.paths[role],self.files[role],
                                (results["prior-closure"]["result"]["revision"],self.revisions[role]),step["sources"],
                                self.budget,self.grant.read_bytes,deadline)
                            owner.claim(result)
                            observation={"operation":"independent_signed_character_history","implementation":"asterion.independent-python-reader/1"}
                    elif kind == "d29SignedEquipment":
                        if set(step)!={"id","kind","file","objects"} or role!="character" or self.primary!=role or role not in fixed:
                            fail("invalid_experiment", "D29 signed equipment read cannot replace the immutable actual K01 authority")
                        from .wp04_d29_equipment_qualification import read_equipment_originals
                        from .wp04_equipment_view_observation import _equipment_original_selectors
                        if step["objects"]!=_equipment_original_selectors():
                            fail("invalid_experiment", "D29 independent read must follow the actual two selected equipment cards")
                        with MemoryOwner(self.budget) as transient:
                            objects=resolve_observed(step["objects"],results,self.budget)
                            transient.claim(objects)
                            result=read_equipment_originals(self.paths[role],self.files[role],self.revisions[role],
                                objects,self.budget,self.grant.read_bytes,deadline)
                            owner.claim(result)
                        observation={"operation":"independent_signed_equipment_objects",
                                     "implementation":"asterion.independent-python-reader/1"}
                    elif kind == "d19SignedReplacement":
                        if set(step)!={"id","kind","file","operation"} or role!="animation" or self.primary!=role:
                            fail("invalid_experiment", "D19 signed read cannot substitute another host file or authority")
                        from .wp04_d19_signed_replacement import observe_signed_replacement
                        result=observe_signed_replacement(self.paths,self.revisions,self.files,step["operation"],
                            self.budget,self.grant.read_bytes,deadline)
                        observation={"operation":"independent_signed_export_replacement",
                                     "implementation":"asterion.independent-python-reader/1"}
                    elif kind == "threeReaders":
                        if self.reader_configuration is None:
                            fail("unavailable_independent_reader", "The host did not grant the three actual reader implementations")
                        configuration = dict(self.reader_configuration)
                        grants = configuration.get("grants")
                        if not isinstance(grants, dict) or set(grants) != {"native", "python", "javascript"} or any(not isinstance(value, ReaderGrant) for value in grants.values()):
                            fail("invalid_budget", "Each actual independent reader needs its frozen host resource grant")
                        if set(configuration) - {"javascript_binary", "worker_path", "worker_digest", "reader_digest", "grants", "limits"}:
                            fail("invalid_experiment", "Independent reader host configuration contains another authority/input")
                        self.budget.charge(work=sum(value.work for value in grants.values()))
                        with reserved(self.budget, sum(value.memory_bytes for value in grants.values())):
                            file = self.files[role]
                            result = observe_three_readers(self.paths[role], native_library=self.library, **configuration,
                                phase_grants=self.phase_grants, revision=self.revisions[role], trusted_keys=file.options["trustedKeys"],
                                revoked_keys=file.options.get("revokedKeys", ()), minimum_epoch=file.options.get("minimumEpochs", {}),
                                include_replay=step.get("includeReplay", False), include_optional=step.get("includeOptional", False),
                                cancelled=lambda: self.budget.cancelled() or time.monotonic() >= deadline)
                            owner.claim(result)
                        observation = {"operation": "actual_three_independent_readers", "executionEffectsObserved": False}
                    elif kind == "verifyContinuous":
                        from .independent_mechanics import verify_continuous
                        names = {"certificate", "constraints", "expectedPath", "productionPolicy"}
                        if any(not isinstance(step.get(name), dict) or set(step[name]) != {"observedStep", "pointer"} for name in names):
                            fail("invalid_experiment", "Continuous checking must bind actual preceding source/path/certificate observations")
                        with MemoryOwner(self.budget) as transient:
                            inputs = {name: resolve_observed(step[name], results, self.budget) for name in names}
                            transient.claim(inputs)
                            result = verify_continuous(inputs["certificate"], constraints=inputs["constraints"], expected_path=inputs["expectedPath"],
                                production_policy=inputs["productionPolicy"], arithmetic_policy=step["arithmeticPolicy"], budget=self.budget)
                            owner.claim(result)
                        observation = {"operation": "independent_continuous_predicate_check", "sourceReferences": {name: step[name] for name in sorted(names)},
                            "implementation": "independent-directed-integer-dyadic-series/1", "geometryCompletenessObserved": False}
                    elif kind == "captureFrame":
                        width, height = step.get("width"), step.get("height")
                        if type(width) is not int or type(height) is not int or min(width, height) <= 0 or width * height > 16_777_216:
                            fail("invalid_experiment", "Actual device frame extent")
                        view = resolve_observed(step.get("view"), results, self.budget)
                        self.budget.charge(work=self.grant.work)
                        with reserved(self.budget, width * height * 40 + (1 << 20)), native_deadline(self.sessions[role], deadline, self.budget.cancelled):
                            raw = self.sessions[role].frame(width, height, view=view)
                            identity = step.get("artifact")
                            if not isinstance(identity, str) or not identity or identity in artifacts:
                                fail("invalid_experiment", "Each actual captured frame needs a unique output identity")
                            artifact = self._capture(raw, identity=identity, role=role)
                            artifacts[identity] = artifact
                            result = {"width": width, "height": height, "sha256": artifact.sha256, "mediaType": "image/png", "artifact": identity}
                            raw = None
                        owner.claim(artifacts)
                        observation = {"operation": "actual_native_frame", "file": role, "view": view}
                    else:
                        fail("invalid_experiment", "Unknown actual native experiment operation", kind=kind)
                except Exception as error:
                    code = getattr(error, "code", None)
                    if expected_error is None or code != expected_error or code in {"cancelled", "E_CANCELLED", "resource_exhausted"}:
                        raise
                    result = {"actualError": code, "message": str(error)}
                    observation = {"operation": kind, "expectedFailureObserved": True, "actualCode": code,
                                   **(rejected_dispatch or {})}
                else:
                    if expected_error is not None:
                        fail("unexpected_success", "An invalid/conflicting trial operation unexpectedly succeeded", step=step["id"])
                results[step["id"]] = {"result": result, "observation": observation}
                receipts.append({"step": step["id"], **observation})
                owner.claim(results)
                owner.claim(receipts)
                # Conventional outputs are selected explicitly from actual
                # returned handles. A candidate filename never grants a path.
                for export in step.get("artifacts", ()):
                    handle = exact_pointer(result, export["pointer"])
                    identity = export["id"]
                    if identity in artifacts or not isinstance(identity, str) or not identity:
                        fail("invalid_artifact", "Trial export must select a unique actual native artifact identity")
                    if export.get("kind")=="g06-task-codec":
                        from .wp04_g06_native_task import capture_g06
                        if kind!="g06Task":
                            fail("invalid_artifact","Only an actual authenticated G06 task can supply its retained artifact")
                        artifacts[identity]=capture_g06(self,role,result,handle,export,step["recipe"],deadline)
                        owner.claim(artifacts)
                        continue
                    if export.get("kind")=="d24-task-codec":
                        from .wp04_d24_task_runner import capture_durable
                        if kind!="d24Task" or scope!="asterion.d24-native-flat-experiment/1":
                            fail("invalid_artifact", "D24 retained bytes require their actual dedicated ordinary task")
                        artifacts[identity]=capture_durable(self,role,result,handle,export,step["controller"],deadline)
                        owner.claim(artifacts)
                        continue
                    if export.get("kind") == "inline-codec":
                        artifacts[identity] = self._capture_inline_codec(handle, export, role)
                        owner.claim(artifacts)
                        continue
                    if export.get("kind") is not None or not isinstance(handle, dict) or not isinstance(handle.get("resource"), str):
                        fail("invalid_artifact", "Trial export must select an actual native resource handle or explicitly bounded codec bytes")
                    namespace = handle.get("namespace", handle.get("package", self.files[role].namespace))
                    revision = handle.get("revision", self.revisions[role])
                    info = MeteredExperimentResources(self, role, deadline).resource_info(handle["resource"], revision, handle=handle)
                    artifact = Artifact(identity, info["mime"], info["sha256"], info["size"], namespace, revision,
                        resource=handle["resource"], grant={key: handle[key] for key in ("lease", "lease_epoch", "generation", "hostView", "outputView") if key in handle})
                    artifacts[identity] = artifact
                    owner.claim(artifacts)
            after = (observe_closures() if execution_scope is not None
                     else {role: self.closure_observation(role) for role in sorted(fixed)})
            if before != after:
                fail("receiver_adaptation", "Native experiment changed an actual immutable receiver closure")
            observed = {"experiment": digest(experiment), "files": {role: {"namespace": file.namespace, "revision": self.revisions[role], "profile": file.profile} for role, file in self.files.items()},
                "steps": results, "receiversBefore": before, "receiversAfter": after, "receiverUnchanged": before == after,
                "networkConfinementObserved": False, "processPeakMemoryObserved": False}
            if execution_scope is not None:
                observed["executionScope"] = execution_scope
            owner.claim(observed)
            sources = ActualArtifacts(roots=self.artifact_roots,
                sessions={(self.files[role].namespace, self.revisions[role]): MeteredExperimentResources(self, role, deadline) for role in self.sessions})
            # Output views may belong to another actual producer. The same
            # host session mediates that handle's independent read authority.
            for artifact in artifacts.values():
                if artifact.resource is None:
                    continue
                matching = [MeteredExperimentResources(self, step.get("file", self.primary), deadline) for step in steps for export in step.get("artifacts", ()) if export["id"] == artifact.identity]
                if len(matching) != 1:
                    fail("invalid_artifact", "Observed producer-resource source is ambiguous")
                sources.sessions[(artifact.namespace, artifact.revision)] = matching[0]
            return NativeExperimentOutcome(profile=self.files[self.primary].profile, native_state=observed,
                outputs=artifacts, receipts=receipts, _owner=owner, _sources=sources)
        except BaseException:
            owner.close()
            raise
