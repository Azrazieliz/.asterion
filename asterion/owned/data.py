"""Authorized streaming evidence and provenance-group isolation.

Acquisition has no import-time effects. The caller must pass a current authority
receipt, exact source URL and expected bytes. No external dataset is selected.
"""
from __future__ import annotations

from dataclasses import asdict
from pathlib import Path
from hashlib import sha256
import json
import os
import urllib.request
import urllib.parse
from .contracts import AcquisitionRecord, EvidenceGrant, OwnedFault, canonical, digest
from .bundle import hashlib_file


def validate_partitions(records):
    groups, sources = {}, {}
    for record in records:
        record.validate()
        for category, group in (("source", record.source_group), ("identity", record.identity_group), ("work", record.work_group)):
            key = (category, group)
            if key in groups and groups[key] != record.split:
                raise OwnedFault("evidence_leakage", "Related evidence crosses an independent partition", group=key)
            groups[key] = record.split
        for root in (record.sha256, *record.lineage):
            if root in sources and sources[root] != record.split:
                raise OwnedFault("evidence_leakage", "Derived source crosses independent partition", root=root)
            sources[root] = record.split
    return digest([asdict(r) for r in sorted(records, key=lambda x: (x.source, x.sha256))])


class Corpus:
    """Manifest-indexed, hash-verified examples; no pickle and no hidden holdout."""
    def __init__(self, records, root, grant, observed_time, *, max_sample_bytes):
        self.records = tuple(records)
        self.revision = validate_partitions(self.records)
        self.root, self.grant, self.observed_time = Path(root).resolve(), grant, observed_time
        self.max_sample_bytes = max_sample_bytes

    def samples(self, split, *, start=0, evaluation_grant=None):
        import numpy as np
        if split == "sealed" and evaluation_grant is None:
            raise OwnedFault("permission_denied", "Sealed evidence belongs to independent evaluation")
        selected = sorted((r for r in self.records if r.split == split), key=lambda r: (r.source_group, r.sha256))
        for index, record in enumerate(selected[start:], start):
            purpose = "independent_evaluation" if split == "sealed" else "training" if split == "construction" else "development"
            self.grant.require(record.source, purpose, self.observed_time)
            path = (self.root / record.path).resolve()
            if not path.is_relative_to(self.root) or path.stat().st_size > self.max_sample_bytes:
                raise OwnedFault("invalid_evidence", "Evidence path/size exceeds granted scope")
            with path.open("rb") as stream:
                if hashlib_file(stream) != record.sha256:
                    raise OwnedFault("corrupt_evidence", "Evidence hash changed")
            with np.load(path, allow_pickle=False) as archive:
                sample, size = {}, 0
                for name in archive.files:
                    value = archive[name]
                    size += value.nbytes
                    if size > self.max_sample_bytes or value.dtype.kind not in "biuf" or not np.isfinite(value).all():
                        raise OwnedFault("invalid_evidence", "Decoded example violates its numeric/size contract")
                    sample[name] = value.copy()
                yield index, record, sample


class ScopedRedirect(urllib.request.HTTPRedirectHandler):
    def __init__(self, hosts):
        self.hosts = hosts

    def redirect_request(self, request, fp, code, message, headers, newurl):
        parsed = urllib.parse.urlsplit(newurl)
        if parsed.scheme != "https" or parsed.hostname not in self.hosts or parsed.username or parsed.password:
            raise OwnedFault("permission_denied", "Evidence redirect leaves the authorized source scope")
        return super().redirect_request(request, fp, code, message, headers, newurl)


def acquire(source, url, destination, expected_sha256, expected_bytes, grant, observed_time, *, budget, etag=None):
    """Resumable authenticated-host acquisition under an explicit evidence grant.

    Credential injection belongs to the authorized host connector, not URLs or
    persisted checkpoints. A changed ETag restarts only after explicit caller
    reconciliation; content identity is always checked before publication.
    """
    grant.require(source, "acquire", observed_time)
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme != "https" or parsed.hostname not in grant.allowed_hosts or parsed.username or parsed.password:
        raise OwnedFault("permission_denied", "Source endpoint is not authorized")
    path = Path(destination)
    if path.exists():
        with path.open("rb") as stream:
            if path.stat().st_size == expected_bytes and hashlib_file(stream) == expected_sha256:
                return {"sha256": expected_sha256, "bytes": expected_bytes, "reused": True}
        raise OwnedFault("revision_collision", "Existing evidence has a different identity")
    path.parent.mkdir(parents=True, exist_ok=True)
    partial = path.with_suffix(path.suffix + ".part")
    offset = partial.stat().st_size if partial.exists() else 0
    if offset > expected_bytes:
        raise OwnedFault("corrupt_evidence", "Partial evidence exceeds expected extent")
    headers = {"Accept-Encoding": "identity"}
    if offset:
        headers["Range"] = f"bytes={offset}-"
        if etag:
            headers["If-Range"] = etag
    request = urllib.request.Request(url, headers=headers)
    opener = urllib.request.build_opener(ScopedRedirect(grant.allowed_hosts))
    with opener.open(request, timeout=30) as response:
        if offset and response.status != 206:
            raise OwnedFault("resume_conflict", "Source did not honor the pinned byte range")
        if offset and response.headers.get("Content-Range", "").split(" ")[-1].split("-")[0] != str(offset):
            raise OwnedFault("resume_conflict", "Source returned a different byte range")
        actual_etag = response.headers.get("ETag")
        if etag and actual_etag != etag:
            raise OwnedFault("resume_conflict", "Source evidence changed during acquisition")
        with partial.open("ab") as stream:
            while block := response.read(1 << 20):
                budget.charge(work=len(block), output=len(block))
                offset += len(block)
                if offset > expected_bytes:
                    raise OwnedFault("invalid_evidence", "Source exceeds its declared extent")
                stream.write(block)
            stream.flush()
            os.fsync(stream.fileno())
    with partial.open("rb") as stream:
        if offset != expected_bytes or hashlib_file(stream) != expected_sha256:
            raise OwnedFault("corrupt_evidence", "Acquired evidence does not match the authorized source identity")
    os.rename(partial, path)
    return {"sha256": expected_sha256, "bytes": offset, "etag": actual_etag, "rights": grant.receipt}
