"""Bounded native mechanism synthesis, derivative providers and collection jobs.

No work is started on import. Provider construction and the independent verifier
are separate authorities. Operational admission requires real witnesses, not a
generated description, queue completion, or initialized parameter state.
"""
from __future__ import annotations

from dataclasses import dataclass, field, asdict
from itertools import product
from pathlib import Path
from typing import Any, Callable, Mapping, Protocol
from concurrent.futures import ThreadPoolExecutor, wait, FIRST_COMPLETED
import heapq
import json
import math
import sqlite3
import uuid

from .contracts import Architecture, Budget, OwnedFault, canonical, digest


DERIVATIVES = frozenset([f"K{i:02}" for i in range(1, 8)] + [f"E{i:02}" for i in range(1, 10)])


@dataclass(frozen=True)
class NativeType:
    name: str
    shape: tuple[int, ...] = ()
    units: tuple[int, ...] = ()
    role: str = ""


@dataclass(frozen=True)
class Primitive:
    identity: str
    inputs: tuple[NativeType, ...]
    output: NativeType
    body: Callable
    owned_body_digest: str
    effects: frozenset[str] = frozenset()
    work_bound: int = 1
    precondition: Callable = lambda args: True
    postcondition: Callable = lambda value: True


@dataclass(frozen=True)
class Term:
    operation: str
    arguments: tuple["Term", ...] = ()
    binding: str | None = None

    def record(self):
        return {"operation": self.operation, "binding": self.binding,
                "arguments": [argument.record() for argument in self.arguments]}

    @classmethod
    def from_record(cls, record):
        return cls(record["operation"], tuple(cls.from_record(a) for a in record["arguments"]), record["binding"])


class TypedSearch:
    def __init__(self, primitives, inputs, budget, *, effects=frozenset()):
        self.primitives = {primitive.identity: primitive for primitive in primitives}
        self.inputs, self.budget, self.effects = dict(inputs), budget, effects
        if len(self.primitives) != len(primitives):
            raise OwnedFault("invalid_provider", "Duplicate primitive identity")
        self.by_type, self.seen = {}, set()
        for binding, type_ in sorted(inputs.items()):
            self.by_type.setdefault(type_, []).append(Term("input", binding=binding))

    def infer(self, term):
        if term.operation == "input":
            if term.arguments or term.binding not in self.inputs:
                raise OwnedFault("invalid_term", "Unknown native input binding")
            return self.inputs[term.binding]
        primitive = self.primitives.get(term.operation)
        if primitive is None or primitive.effects - self.effects:
            raise OwnedFault("illegal_effect", "Term requests an unavailable primitive/effect")
        if tuple(self.infer(a) for a in term.arguments) != primitive.inputs:
            raise OwnedFault("semantic_incompatibility", "Typed operator units/shape/roles differ")
        return primitive.output

    def evaluate(self, term, inputs, memo=None):
        memo = {} if memo is None else memo
        key = digest(term.record())
        if key in memo:
            return memo[key]
        self.infer(term)
        if term.operation == "input":
            value = inputs[term.binding]
        else:
            primitive = self.primitives[term.operation]
            self.budget.charge(work=primitive.work_bound)
            arguments = tuple(self.evaluate(a, inputs, memo) for a in term.arguments)
            if not primitive.precondition(arguments):
                raise OwnedFault("precondition_failed", "Native primitive domain is not satisfied", primitive=primitive.identity)
            value = primitive.body(*arguments)
            if not primitive.postcondition(value):
                raise OwnedFault("postcondition_failed", "Native primitive violated its checked output contract", primitive=primitive.identity)
        memo[key] = value
        return value

    def candidates(self, target, *, max_nodes, max_depth, rank=None):
        """Exhaustive bounded typed expansion; optional scores only reorder ties."""
        expanded = 0
        frontier = [(0, digest(term.record()), term) for term in self.by_type.get(target, ())]
        heapq.heapify(frontier)
        while frontier:
            yield heapq.heappop(frontier)[2]
        for depth in range(1, max_depth + 1):
            discovered = []
            snapshot = {type_: tuple(terms) for type_, terms in self.by_type.items()}
            for primitive in sorted(self.primitives.values(), key=lambda p: p.identity):
                if primitive.effects - self.effects:
                    continue
                choices = [snapshot.get(type_, ()) for type_ in primitive.inputs]
                if any(not choice for choice in choices):
                    continue
                for arguments in product(*choices):
                    term = Term(primitive.identity, arguments)
                    key = digest(term.record())
                    if key in self.seen:
                        continue
                    self.seen.add(key)
                    expanded += 1
                    self.budget.charge(work=1)
                    if expanded > max_nodes:
                        raise OwnedFault("resumable_pause", "Typed synthesis expansion budget exhausted",
                                         explored=expanded - 1, depth=depth,
                                         frontier=[t.record() for _, _, t, _ in discovered])
                    self.infer(term)
                    score = float(rank(term)) if rank else float(depth)
                    if not math.isfinite(score):
                        raise OwnedFault("invalid_ranker", "Nonfinite proposal priority")
                    discovered.append((score, key, term, primitive.output))
            for score, key, term, output in sorted(discovered):
                self.by_type.setdefault(output, []).append(term)
                if output == target:
                    yield term
            if not discovered:
                return


def anti_unify(left: Term, right: Term, types, bindings=None):
    """Typed least general generalization, preserving repeated substitutions."""
    bindings = {} if bindings is None else bindings
    if left == right:
        return left, bindings
    if left.operation == right.operation and left.binding == right.binding and len(left.arguments) == len(right.arguments):
        arguments = []
        for a, b in zip(left.arguments, right.arguments):
            generalized, bindings = anti_unify(a, b, types, bindings)
            arguments.append(generalized)
        return Term(left.operation, tuple(arguments), left.binding), bindings
    lt, rt = types(left), types(right)
    if lt != rt:
        raise OwnedFault("semantic_incompatibility", "Cannot abstract different native roles/units/effects")
    pair = (digest(left.record()), digest(right.record()))
    if pair not in bindings:
        bindings[pair] = {"name": f"argument-{len(bindings)}", "type": lt,
                          "left": left.record(), "right": right.record()}
    return Term("input", binding=bindings[pair]["name"]), bindings


def numerical_primitives(size, unit=()):
    """Actual differentiable numerical bodies usable by provider synthesis."""
    import torch
    vector = NativeType("tensor", (size,), unit)
    matrix = NativeType("tensor", (size, size), ())
    scalar = NativeType("tensor", (), ())
    def finite(value):
        return bool(torch.isfinite(value).all())
    def entry(name, inputs, output, body, work):
        return Primitive(name, inputs, output, body, digest({"owned_source": "creator.py", "operation": name, "version": 1}),
                         work_bound=work, postcondition=finite)
    return [entry("vector.add", (vector, vector), vector, torch.add, size),
            entry("vector.subtract", (vector, vector), vector, torch.subtract, size),
            entry("vector.scale", (scalar, vector), vector, lambda s, v: s * v, size),
            entry("matrix.apply", (matrix, vector), vector, torch.mv, size * size),
            entry("matrix.solve", (matrix, vector), vector, torch.linalg.solve, size ** 3),
            entry("matrix.transpose", (matrix,), matrix, lambda a: a.T, size * size),
            entry("matrix.compose", (matrix, matrix), matrix, torch.matmul, size ** 3)]


def fit_term(search, term, examples, parameters, *, iterations, learning_rate, budget):
    import torch
    trainable = {name: torch.nn.Parameter(value.clone()) for name, value in parameters.items()}
    optimizer = torch.optim.Adam(trainable.values(), lr=learning_rate)
    for _ in range(iterations):
        budget.charge(work=len(examples))
        optimizer.zero_grad()
        residuals = []
        for inputs, expected in examples:
            actual = search.evaluate(term, {**inputs, **trainable})
            residuals.append(torch.nn.functional.huber_loss(actual, expected))
        if not residuals:
            raise OwnedFault("unavailable_evidence", "Mechanism fitting requires actual observation examples")
        loss = torch.stack(residuals).mean()
        if not torch.isfinite(loss):
            raise OwnedFault("unidentifiable", "Mechanism fit is nonfinite")
        loss.backward()
        torch.nn.utils.clip_grad_norm_(list(trainable.values()), 1.0, error_if_nonfinite=True)
        optimizer.step()
    return {name: value.detach() for name, value in trainable.items()}


@dataclass(frozen=True)
class WorkItem:
    identity: str
    derivative: str
    mode: str
    expected_revision: str | None
    evidence_roots: tuple[str, ...]
    authority: str
    grant: str
    obligations: tuple[str, ...]
    objective: Mapping[str, Any]
    seed: int

    def __post_init__(self):
        if self.derivative not in DERIVATIVES or self.mode not in ("reconstruction", "original"):
            raise OwnedFault("invalid_work_item", "Unknown derivative or construction intent")
        if not self.authority or not self.grant or not self.obligations:
            raise OwnedFault("invalid_work_item", "Canonical authority/grant/required obligations are mandatory")


class Provider(Protocol):
    derivative: str
    def construct(self, item: WorkItem, context, budget) -> Mapping[str, Any]: ...
    def repair(self, candidate, counterexamples, item, context, budget) -> Mapping[str, Any]: ...


class IndependentVerifier(Protocol):
    revision: str
    def verify(self, item: WorkItem, candidate, budget) -> Mapping[str, Any]: ...


class Materializer(Protocol):
    def prepare(self, item, candidate, budget) -> Mapping[str, Any]: ...
    def admit(self, prepared, verification) -> Mapping[str, Any]: ...
    def commit(self, staged, expected_revision, authority, grant) -> Mapping[str, Any]: ...
    def associate(self, taxonomy, expected_revision, entry, character_revision, receipt) -> Mapping[str, Any]: ...


class Creator:
    def __init__(self, bundle, context, providers, materializer, verifier):
        self.bundle, self.context = bundle, context
        self.providers = dict(providers)
        self.materializer, self.verifier = materializer, verifier
        if any(name != provider.derivative or name not in DERIVATIVES for name, provider in self.providers.items()):
            raise OwnedFault("invalid_provider", "Derivative provider registry mismatch")

    def construct(self, item):
        if isinstance(item, dict):
            item = WorkItem(**item)
        provider = self.providers.get(item.derivative)
        if provider is None:
            raise OwnedFault("unavailable_dependency", "Required native derivative provider is absent", derivative=item.derivative)
        candidate = provider.construct(item, self.context, self.context.budget)
        attempts = 0
        while True:
            prepared = self.materializer.prepare(item, candidate, self.context.budget)
            verification = self.verifier.verify(item, {**candidate, "materialized": prepared}, self.context.budget)
            if verification.get("verifier") != self.verifier.revision:
                raise OwnedFault("invalid_verifier", "Independent evaluator revision changed")
            witnesses = verification.get("witnesses", {})
            missing = sorted(set(item.obligations) - witnesses.keys())
            failed = [key for key, value in witnesses.items() if value.get("verdict") != "true"]
            if not missing and not failed and verification.get("independent") is True:
                staged = self.materializer.admit(prepared, verification)
                if not staged.get("materialized_closure") or not staged.get("native_profile_valid"):
                    return {"status": "incomplete_candidate", "candidate": candidate, "verification": verification,
                            "missing": ["materialized_closure_or_native_profile"]}
                published = self.materializer.commit(staged, item.expected_revision, item.authority, item.grant)
                return {"status": "operationally_complete_with_uncertainty" if candidate.get("uncertainty") else "operationally_complete",
                        "file": published, "targetFile": published["targetFile"],
                        "verification": verification, "work_item": asdict(item)}
            if attempts >= item.objective.get("repair_budget", 0) or not verification.get("counterexamples"):
                return {"status": "incomplete_candidate", "candidate": candidate, "verification": verification,
                        "missing": missing, "failed": failed, "work_item": asdict(item)}
            candidate = provider.repair(candidate, verification["counterexamples"], item, self.context, self.context.budget)
            attempts += 1


class OwnedModelProvider:
    """Construct/train actual derivative-owned model programs from authorized data.

    The complete derivative provider also attaches its native analytic and
    representation content through the supplied constructor; this is enforced
    by the final independent profile witness, never assumed from model creation.
    """
    def __init__(self, derivative, corpus_resolver, candidate_root, native_constructor):
        if derivative not in {f"E{i:02}" for i in range(1, 10)}:
            raise OwnedFault("invalid_provider", "Owned model provider derivative")
        self.derivative, self.corpus_resolver = derivative, corpus_resolver
        self.candidate_root, self.native_constructor = Path(candidate_root), native_constructor

    def construct(self, item, context, budget):
        import torch
        from .networks import create_model
        from .training import acquire_curriculum
        specification = Architecture(profile=self.derivative, **item.objective["architecture"])
        # Initialization is itself part of the recorded acquisition seed. The
        # isolated RNG scope does not mutate another file's random stream.
        with torch.random.fork_rng(devices=[]):
            torch.manual_seed(item.seed)
            model = create_model(specification)
        directory = self.candidate_root / digest(asdict(item))
        outcome = acquire_curriculum(model, specification, item.objective["acquisition_stages"], self.corpus_resolver, budget,
            directory=directory, grant=item.grant, evidence_roots=item.evidence_roots, assets=item.objective["owned_assets"])
        native = self.native_constructor(item, model, context, budget)
        return {"derivative": self.derivative, "owned_model": outcome["checkpoint"]["path"],
                "owned_model_revision": outcome["checkpoint"]["revision"],
                "acquisition": outcome, "native": native, "evidence": list(item.evidence_roots),
                "status": "trained_candidate", "uncertainty": native.get("uncertainty", [])}

    def repair(self, candidate, counterexamples, item, context, budget):
        # Counterexamples are construction evidence only after independent
        # reproduction. They cannot silently become sealed release truth.
        if not all(example.get("independently_reproduced") and example.get("source_hash") for example in counterexamples):
            raise OwnedFault("unavailable_evidence", "Repair requires independently reproduced counterexamples")
        revised = dict(item.objective)
        revised["counterexamples"] = counterexamples
        return self.construct(WorkItem(item.identity, item.derivative, item.mode, item.expected_revision,
                                     item.evidence_roots + tuple(e["source_hash"] for e in counterexamples),
                                     item.authority, item.grant, item.obligations, revised, item.seed), context, budget)


class CollectionJobs:
    """Durable ordinary E09 work items; no separate corpus service or engine."""
    def __init__(self, journal):
        self.journal = Path(journal)
        self.journal.parent.mkdir(parents=True, exist_ok=True)
        with self._connect() as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("CREATE TABLE IF NOT EXISTS jobs (key TEXT PRIMARY KEY, identity TEXT NOT NULL, entry_revision TEXT NOT NULL, work TEXT NOT NULL, status TEXT NOT NULL, attempt INTEGER NOT NULL DEFAULT 0, owner TEXT, lease_until INTEGER, next_attempt INTEGER NOT NULL DEFAULT 0, result TEXT, error TEXT, UNIQUE(identity,entry_revision))")
            db.execute("CREATE INDEX IF NOT EXISTS job_status ON jobs(status,identity)")
            db.execute("CREATE TABLE IF NOT EXISTS cursors (taxonomy TEXT PRIMARY KEY, revision TEXT NOT NULL, cursor TEXT, complete INTEGER NOT NULL DEFAULT 0)")

    def _connect(self):
        db = sqlite3.connect(self.journal, timeout=30)
        db.row_factory = sqlite3.Row
        return db

    def enumerate(self, taxonomy, revision, query_page, make_item, *, page_size=256):
        with self._connect() as db:
            previous = db.execute("SELECT * FROM cursors WHERE taxonomy=?", (taxonomy,)).fetchone()
            if previous and previous["revision"] != revision:
                raise OwnedFault("rebase_required", "Taxonomy changed during collection traversal")
            if previous and previous["complete"]:
                return
            cursor = previous["cursor"] if previous else None
        while True:
            page = query_page(taxonomy, revision, cursor, page_size)
            if page.get("revision") != revision:
                raise OwnedFault("stale_receipt", "Collection page is not the pinned taxonomy")
            entries, next_cursor = page["entries"], page.get("next_cursor")
            with self._connect() as db:
                db.execute("BEGIN IMMEDIATE")
                for entry in entries:
                    item = make_item(entry)
                    key = digest({"identity": entry["identity"], "revision": entry["revision"], "work": asdict(item)})
                    existing = db.execute("SELECT key FROM jobs WHERE identity=? AND entry_revision=?", (entry["identity"], entry["revision"])).fetchone()
                    if existing and existing["key"] != key:
                        raise OwnedFault("conflicting_work", "Same entry revision has a different construction objective")
                    db.execute("INSERT OR IGNORE INTO jobs(key,identity,entry_revision,work,status) VALUES(?,?,?,?,?)",
                               (key, entry["identity"], entry["revision"], canonical(asdict(item)).decode(), "queued"))
                db.execute("INSERT INTO cursors(taxonomy,revision,cursor,complete) VALUES(?,?,?,?) ON CONFLICT(taxonomy) DO UPDATE SET cursor=excluded.cursor, complete=excluded.complete", (taxonomy, revision, next_cursor, int(next_cursor is None)))
            if next_cursor is None:
                return
            if next_cursor == cursor:
                raise OwnedFault("invalid_query", "Collection traversal cursor did not advance")
            cursor = next_cursor

    def claim(self, now, lease_seconds):
        with self._connect() as db:
            db.execute("BEGIN IMMEDIATE")
            db.execute("UPDATE jobs SET status='retry',owner=NULL WHERE status='running' AND lease_until<?", (now,))
            row = db.execute("SELECT * FROM jobs WHERE status IN ('queued','retry') AND next_attempt<=? ORDER BY identity,key LIMIT 1", (now,)).fetchone()
            if row is None:
                return None
            owner = uuid.uuid4().hex
            db.execute("UPDATE jobs SET status='running',owner=?,lease_until=?,attempt=attempt+1 WHERE key=?", (owner, now + lease_seconds, row["key"]))
            return {**dict(row), "owner": owner}

    def renew(self, job, now, lease_seconds):
        with self._connect() as db:
            db.execute("UPDATE jobs SET lease_until=? WHERE key=? AND owner=? AND status='running'", (now + lease_seconds, job["key"], job["owner"]))

    def complete(self, job, result, *, error=None, next_attempt=0):
        status = result.get("status", "unavailable") if result else "retry"
        with self._connect() as db:
            changed = db.execute("UPDATE jobs SET status=?,result=?,error=?,next_attempt=?,owner=NULL,lease_until=NULL WHERE key=? AND owner=? AND status='running'",
                                 (status, None if result is None else canonical(result).decode(), error, next_attempt, job["key"], job["owner"])).rowcount
            if changed != 1:
                raise OwnedFault("stale_receipt", "Work lease changed before result publication")

    def run(self, creator_factory, now, *, parallelism, lease_seconds, associate, cancelled):
        if parallelism <= 0:
            raise OwnedFault("invalid_budget", "Collection parallelism must be positive")
        def execute(job):
            creator = creator_factory()
            item = WorkItem(**json.loads(job["work"]))
            try:
                result = creator.construct(item)
                if result["status"].startswith("operationally_complete"):
                    # The callback must use expected taxonomy revision/authority
                    # and the existing serializable multi-owner transaction path.
                    result["association"] = associate(job, result)
                self.complete(job, result)
            except OwnedFault as error:
                status = "retry" if error.code in ("resource_exhausted", "resumable_pause", "unavailable_dependency", "cancelled") else "conflict"
                self.complete(job, {"status": status, "code": error.code, "details": error.details}, error=str(error),
                              next_attempt=now() + min(86400, 2 ** min(job["attempt"] + 1, 16)) if status == "retry" else 0)
            except Exception as error:
                self.complete(job, {"status": "failed", "code": "provider_failure"}, error=type(error).__name__)
        with ThreadPoolExecutor(max_workers=parallelism) as pool:
            pending = {}
            while not cancelled():
                while len(pending) < parallelism:
                    job = self.claim(now(), lease_seconds)
                    if job is None:
                        break
                    pending[pool.submit(execute, job)] = job
                if not pending:
                    return self.status()
                finished, _ = wait(pending, timeout=1, return_when=FIRST_COMPLETED)
                for future in finished:
                    future.result()
                    del pending[future]
                for job in pending.values():
                    self.renew(job, now(), lease_seconds)
            for future in pending:
                future.cancel()
        return self.status()

    def status(self):
        with self._connect() as db:
            return {row["status"]: row["count"] for row in db.execute("SELECT status,COUNT(*) AS count FROM jobs GROUP BY status")}
