"""Independent durable observation retention, not another production mechanism.

The complete-product host owns the journal and its sibling artifact directory.
Capture exhausts the existing authenticated resource reader before publishing
a content-addressed byte object. Recovery uses the original execution record
and checks every retained object; it never creates another creative execution.
Nothing is opened or produced on import.
"""
from __future__ import annotations

from dataclasses import asdict, dataclass, replace
from pathlib import Path
from contextlib import contextmanager, closing
import os
import stat
import tempfile

from .contracts import OwnedFault, digest
from .conformance import Artifact, ActualArtifacts, strict_json, reserved
from .native_evaluation import observed_fingerprint, save_evaluation_record


def fail(code, message):
    raise OwnedFault(code, message)


@dataclass(frozen=True)
class RetainedTrial:
    profile: str
    native_state: dict
    outputs: dict
    receipts: list
    sources: object


class RetainedSources:
    def __init__(self, root, artifacts):
        self.root, self.artifacts = root, artifacts
        self.reader = ActualArtifacts(roots=(root,))

    def local(self, artifact):
        if self.artifacts.get(artifact.identity) != artifact:
            fail("stale_receipt", "Retained evidence differs from its original execution descriptor")
        name = artifact.sha256
        if not isinstance(name, str) or len(name) != 64 or any(c not in "0123456789abcdef" for c in name):
            fail("invalid_artifact", "Retained output digest is not a content address")
        path = self.root / name
        if not path.exists():
            fail("unavailable_source", "The retained actual output bytes are missing; replay unavailable")
        if path.is_symlink() or path.resolve(strict=True) != path:
            fail("permission_denied", "Retained output cannot follow a substituted storage alias")
        return replace(artifact, path=str(path), resource=None, grant=None)

    @contextmanager
    def read(self, artifact, budget):
        with self.reader.read(self.local(artifact), budget) as data:
            yield data

    def blocks(self, artifact, budget):
        yield from self.reader.blocks(self.local(artifact), budget)

    def verify(self, artifact, budget):
        for _ in self.blocks(artifact, budget):
            pass


class CombinedSources:
    """Keep actual restored prefix and current native output grants distinct."""
    def __init__(self, retained, live):
        self.retained, self.live = retained, live

    def _source(self, artifact):
        if self.retained is not None and artifact.identity in self.retained.artifacts:
            return self.retained
        return self.live

    def blocks(self, artifact, budget):
        yield from self._source(artifact).blocks(artifact, budget)

    @contextmanager
    def read(self, artifact, budget):
        with self._source(artifact).read(artifact, budget) as data:
            yield data


class RetainedTrialStore:
    """Retain original observations under the independently selected journal."""
    def __init__(self, journal):
        self.journal = Path(journal)

    def root(self):
        parent = self.journal.parent
        parent.mkdir(parents=True, exist_ok=True)
        parent = parent.resolve(strict=True)
        root = parent / (self.journal.name + ".artifacts")
        root.mkdir(mode=0o700, exist_ok=True)
        if root.is_symlink() or not root.is_dir() or root.resolve(strict=True) != root:
            fail("permission_denied", "Independent evidence store must be its actual host-owned directory")
        return root

    def capture(self, outcome, experiment, budget, *, phase="complete"):
        if phase not in {"prefix", "complete"}:
            fail("invalid_observation", "Unknown retained trial boundary")
        if outcome.native_state.get("experiment") != digest(experiment):
            fail("stale_receipt", "Actual observation belongs to another frozen experiment")
        root = self.root()
        descriptors = {}
        for identity, artifact in outcome.outputs.items():
            budget.charge(work=1)
            if not isinstance(artifact, Artifact) or artifact.identity != identity:
                fail("invalid_artifact", "A retained trial requires its actual registered output identity")
            # Verify syntax before using a content address as a filename.
            name = artifact.sha256
            if not isinstance(name, str) or len(name) != 64 or any(c not in "0123456789abcdef" for c in name):
                fail("invalid_artifact", "Actual output has no valid content address")
            target = root / name
            fd, temporary = tempfile.mkstemp(prefix=".retaining-", dir=root)
            try:
                # The native source must be read and verified even if this
                # digest is already in the independent store. A stale handle
                # or forged descriptor cannot borrow another trial's bytes.
                with os.fdopen(fd, "wb") as stream, closing(outcome.sources.blocks(artifact, budget)) as blocks:
                    for block in blocks:
                        budget.charge(output=len(block))
                        stream.write(block)
                    stream.flush()
                    os.fsync(stream.fileno())
                try:
                    os.link(temporary, target)
                except FileExistsError:
                    pass
                RetainedSources(root, {identity: artifact}).verify(artifact, budget)
                descriptors[identity] = asdict(artifact)
            finally:
                os.unlink(temporary)
        if hasattr(os, "O_DIRECTORY"):
            directory = os.open(root, os.O_RDONLY | os.O_DIRECTORY | getattr(os, "O_NOFOLLOW", 0))
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        record = {"schema": "asterion.retained-native-trial/1", "phase": phase, "experiment": digest(experiment),
                  "profile": outcome.profile, "native": outcome.native_state,
                  "receipts": outcome.receipts, "artifacts": descriptors}
        return {**record, "retainedDigest": observed_fingerprint(record, budget)}

    def capture_prefix(self, outcome, experiment, budget):
        """Publish the immutable exact prefix before submitting the action.

        A native task stores this digest in its authenticated specification.
        Concurrent attempts cannot overwrite another submitted prefix.
        """
        evidence = self.capture(outcome, experiment, budget, phase="prefix")
        target = self.root() / ("prefix-" + evidence["retainedDigest"] + ".json")
        fd, temporary = tempfile.mkstemp(prefix=".prefix-", dir=target.parent)
        os.close(fd)
        try:
            save_evaluation_record(temporary, evidence, budget)
            try:
                os.link(temporary, target)
            except FileExistsError:
                pass
            if hasattr(os, "O_DIRECTORY"):
                directory = os.open(target.parent, os.O_RDONLY | os.O_DIRECTORY | getattr(os, "O_NOFOLLOW", 0))
                try:
                    os.fsync(directory)
                finally:
                    os.close(directory)
        finally:
            os.unlink(temporary)
        return evidence["retainedDigest"]

    def restore_prefix(self, identity, experiment, budget, owner):
        if not isinstance(identity, str) or len(identity) != 64 or any(c not in "0123456789abcdef" for c in identity):
            fail("stale_receipt", "Actual submission has no valid retained prefix identity")
        target = self.root() / ("prefix-" + identity + ".json")
        try:
            descriptor = os.open(target, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0))
        except FileNotFoundError as error:
            raise OwnedFault("unavailable_observation", "The exact submitted trial prefix is unavailable") from error
        with os.fdopen(descriptor, "rb") as stream:
            before = os.fstat(stream.fileno())
            if not stat.S_ISREG(before.st_mode):
                fail("invalid_observation", "Retained trial prefix must be an ordinary protected record")
            with reserved(budget, before.st_size * 64 + 65536):
                raw = stream.read(before.st_size + 1)
                after = os.fstat(stream.fileno())
                if (len(raw) != before.st_size or (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns)
                        != (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns)):
                    fail("stale_receipt", "Retained submitted prefix changed during bounded reading")
                record = strict_json(raw, budget)
                if not isinstance(record, dict) or record.get("retainedDigest") != identity:
                    fail("stale_receipt", "Retained prefix differs from its authenticated native submission")
                owner.claim(record)
        return self.restore(record, experiment, budget, owner, phase="prefix")

    def restore(self, evidence, experiment, budget, owner, *, phase="complete"):
        if (not isinstance(evidence, dict) or evidence.get("schema") != "asterion.retained-native-trial/1"
                or evidence.get("phase", "complete") != phase or evidence.get("experiment") != digest(experiment)):
            fail("unavailable_observation", "No exact retained execution evidence for this frozen side; replay cannot substitute new work")
        record = {key: value for key, value in evidence.items() if key != "retainedDigest"}
        if observed_fingerprint(record, budget) != evidence.get("retainedDigest"):
            fail("stale_receipt", "Retained actual execution record changed")
        if (not isinstance(record.get("native"), dict) or record["native"].get("experiment") != record["experiment"]
                or not isinstance(record.get("receipts"), list) or not isinstance(record.get("artifacts"), dict)):
            fail("invalid_observation", "Retained trial has no complete original execution state")
        artifacts = {}
        for identity, descriptor in record["artifacts"].items():
            try:
                artifact = Artifact(**descriptor)
            except (TypeError, ValueError) as error:
                raise OwnedFault("invalid_artifact", "Malformed retained actual descriptor") from error
            if artifact.identity != identity:
                fail("stale_receipt", "Retained artifact identity changed")
            artifacts[identity] = artifact
        sources = RetainedSources(self.root(), artifacts)
        for artifact in artifacts.values():
            sources.verify(artifact, budget)
        result = RetainedTrial(record["profile"], record["native"], artifacts, record["receipts"], sources)
        owner.claim({"native": result.native_state, "outputs": artifacts, "receipts": result.receipts})
        return result
