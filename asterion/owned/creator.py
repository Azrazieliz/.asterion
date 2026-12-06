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
import threading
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
                        "verification": verification, "work_item": asdict(item),
                        "uncertainty": candidate.get("uncertainty", []), "evidence": candidate.get("evidence", list(item.evidence_roots)),
                        "identities": candidate.get("native", {}).get("identities", {})}
            if attempts >= item.objective.get("repair_budget", 0) or not verification.get("counterexamples"):
                return {"status": "incomplete_candidate", "candidate": candidate, "verification": verification,
                        "missing": missing, "failed": failed, "work_item": asdict(item)}
            candidate = provider.repair(candidate, verification["counterexamples"], item, self.context, self.context.budget)
            attempts += 1
            candidate={**candidate,"repair_attempts":attempts}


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
            db.execute("PRAGMA synchronous=FULL")
            db.execute("CREATE TABLE IF NOT EXISTS collection_jobs (key TEXT PRIMARY KEY, scope TEXT NOT NULL, identity TEXT NOT NULL, entry_revision TEXT NOT NULL, source TEXT NOT NULL, work TEXT, status TEXT NOT NULL, phase TEXT NOT NULL DEFAULT 'construct', attempt INTEGER NOT NULL DEFAULT 0, owner TEXT, lease_until INTEGER, next_attempt INTEGER NOT NULL DEFAULT 0, constructed TEXT, result TEXT, error TEXT, UNIQUE(scope,identity), UNIQUE(scope,entry_revision,identity))")
            db.execute("CREATE INDEX IF NOT EXISTS collection_job_status ON collection_jobs(scope,status,identity)")
            db.execute("CREATE TABLE IF NOT EXISTS collection_cursors (scope TEXT PRIMARY KEY, taxonomy TEXT NOT NULL, revision TEXT NOT NULL, cursor TEXT, complete INTEGER NOT NULL DEFAULT 0, entries INTEGER NOT NULL DEFAULT 0)")
            legacy = db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='jobs'").fetchone()
            if legacy and db.execute("SELECT COUNT(*) FROM jobs").fetchone()[0] and not db.execute("SELECT COUNT(*) FROM collection_jobs").fetchone()[0]:
                # The earlier queue had no source-entry payload and cannot
                # establish a canonical association after recovery. Preserve
                # every row, and require a fresh pinned enumeration to fill it.
                cursors = db.execute("SELECT * FROM cursors").fetchall()
                if len(cursors) != 1:
                    raise OwnedFault("ambiguous_legacy_scope", "Old collection rows have no unique frozen taxonomy source")
                cursor = cursors[0]
                scope = self.scope(cursor["taxonomy"], cursor["revision"])
                for row in db.execute("SELECT * FROM jobs"):
                    db.execute("INSERT INTO collection_jobs(key,scope,identity,entry_revision,source,work,status,phase,attempt,constructed,result,error) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                        (row["key"], scope, row["identity"], row["entry_revision"], "null", row["work"], "needs_source_reconciliation", "construct", row["attempt"], None, row["result"], "legacy-source-entry-not-retained"))
                db.execute("INSERT INTO collection_cursors(scope,taxonomy,revision,cursor,complete) VALUES(?,?,?,?,0)", (scope,cursor["taxonomy"],cursor["revision"],None))
        self.active_scope = None

    @staticmethod
    def scope(taxonomy, revision):
        return digest({"taxonomy":taxonomy,"revision":revision})

    def _connect(self):
        db = sqlite3.connect(self.journal, timeout=30)
        db.row_factory = sqlite3.Row
        return db

    def enumerate(self, taxonomy, revision, query_page, make_item, *, page_size=256):
        if type(page_size) is not int or not 1 <= page_size < 100000:
            raise OwnedFault("invalid_budget", "Collection page size exceeds the declared native query boundary")
        scope = self.scope(taxonomy, revision)
        self.active_scope = scope
        with self._connect() as db:
            previous = db.execute("SELECT * FROM collection_cursors WHERE scope=?", (scope,)).fetchone()
            if previous and previous["complete"]:
                return
            cursor = json.loads(previous["cursor"]) if previous and previous["cursor"] is not None else None
        while True:
            page = query_page(taxonomy, revision, cursor, page_size)
            if page.get("revision") != revision or page.get("canonical_order") is not True:
                raise OwnedFault("stale_receipt", "Collection page is not the pinned taxonomy")
            entries, next_cursor = page["entries"], page.get("next_cursor")
            if len(entries) > page_size or next_cursor is not None and next_cursor == cursor:
                raise OwnedFault("invalid_query", "Collection native cursor did not advance within its exact page extent")
            prepared = []
            for entry in entries:
                if not all(isinstance(entry.get(key),str) and entry[key] for key in ("identity","revision","object")):
                    raise OwnedFault("invalid_query", "Canonical collection entry has no actual identity, entry revision or object")
                try:
                    item = make_item(entry)
                    if isinstance(item, WorkItem):
                        work, result, status, error = asdict(item), None, "queued", None
                    elif isinstance(item,dict) and item.get("status")=="up_to_date" and item.get("targetFile") and item.get("verification"):
                        work, result, status, error = None, item, "up_to_date", None
                    else:
                        raise OwnedFault("invalid_work_item", "Collection preparation returned no actual work or verified unchanged target")
                except OwnedFault as failure:
                    if failure.code in ("cancelled","resource_exhausted","resumable_pause"):
                        raise
                    work, status, error = None, "blocked", str(failure)
                    result = {"status":status,"code":failure.code,"details":failure.details,"source":entry,
                              "uncertainty":entry.get("uncertainty",[]),"characterUnchanged":True}
                key = digest({"scope":scope,"entry":entry,"work":work})
                prepared.append((entry,key,work,result,status,error))
            # Entry preparation can allocate its durable target identity in the
            # same journal. It therefore happens before this page transaction.
            with self._connect() as db:
                db.execute("BEGIN IMMEDIATE")
                for entry,key,work,result,status,error in prepared:
                    existing = db.execute("SELECT * FROM collection_jobs WHERE scope=? AND identity=?", (scope,entry["identity"])).fetchone()
                    if existing and existing["status"] == "needs_source_reconciliation":
                        if existing["entry_revision"] != entry["revision"] or existing["work"] != (None if work is None else canonical(work).decode()):
                            raise OwnedFault("conflicting_work", "Legacy work differs from the actual pinned entry or original objective")
                        db.execute("DELETE FROM collection_jobs WHERE key=?", (existing["key"],))
                        existing = None
                    if existing and (existing["key"] != key or existing["source"] != canonical(entry).decode()):
                        raise OwnedFault("conflicting_work", "Same entry revision has a different construction objective")
                    db.execute("INSERT OR IGNORE INTO collection_jobs(key,scope,identity,entry_revision,source,work,status,result,error) VALUES(?,?,?,?,?,?,?,?,?)",
                        (key,scope,entry["identity"],entry["revision"],canonical(entry).decode(),None if work is None else canonical(work).decode(),status,
                         None if result is None else canonical(result).decode(),error))
                count = db.execute("SELECT COUNT(*) FROM collection_jobs WHERE scope=?", (scope,)).fetchone()[0]
                db.execute("INSERT INTO collection_cursors(scope,taxonomy,revision,cursor,complete,entries) VALUES(?,?,?,?,?,?) ON CONFLICT(scope) DO UPDATE SET cursor=excluded.cursor,complete=excluded.complete,entries=excluded.entries",
                    (scope,taxonomy,revision,None if next_cursor is None else canonical(next_cursor).decode(),int(next_cursor is None),count))
                if next_cursor is None and type(page.get("count")) is int and page["count"] != count:
                    raise OwnedFault("incomplete_enumeration", "Actual canonical candidate count differs from enumerated unique entries", expected=page["count"],actual=count)
            if next_cursor is None:
                return
            cursor = next_cursor

    def claim(self, now, lease_seconds):
        if type(now) is not int or type(lease_seconds) is not int or lease_seconds <= 0 or self.active_scope is None:
            raise OwnedFault("invalid_budget", "Collection work needs its frozen scope and positive actual wall-clock lease")
        with self._connect() as db:
            db.execute("BEGIN IMMEDIATE")
            db.execute("UPDATE collection_jobs SET status='retry',owner=NULL WHERE scope=? AND status='running' AND lease_until<?", (self.active_scope,now))
            row = db.execute("SELECT * FROM collection_jobs WHERE scope=? AND status IN ('queued','retry') AND next_attempt<=? ORDER BY identity,key LIMIT 1", (self.active_scope,now)).fetchone()
            if row is None:
                return None
            owner = uuid.uuid4().hex
            db.execute("UPDATE collection_jobs SET status='running',owner=?,lease_until=?,attempt=attempt+1 WHERE key=?", (owner,now+lease_seconds,row["key"]))
            return {**dict(row),"owner":owner,"attempt":row["attempt"]+1}

    def renew(self, job, now, lease_seconds):
        with self._connect() as db:
            changed = db.execute("UPDATE collection_jobs SET lease_until=? WHERE key=? AND owner=? AND status='running'", (now+lease_seconds,job["key"],job["owner"])).rowcount
            if changed != 1:
                terminal=db.execute("SELECT status,owner FROM collection_jobs WHERE key=?",(job["key"],)).fetchone()
                if terminal is not None and terminal["status"]!="running" and terminal["owner"] is None:
                    return False
                raise OwnedFault("stale_receipt", "Collection worker no longer owns its actual work lease")
            return True

    def retain_constructed(self, job, result):
        if not result.get("status","").startswith("operationally_complete") or not result.get("targetFile"):
            raise OwnedFault("invalid_publication", "Only actual independently admitted publication enters association recovery")
        with self._connect() as db:
            changed=db.execute("UPDATE collection_jobs SET constructed=?,phase='associate' WHERE key=? AND owner=? AND status='running'",
                (canonical(result).decode(),job["key"],job["owner"])).rowcount
            if changed != 1:
                raise OwnedFault("stale_receipt", "Collection work lease changed before retaining its published target")

    def complete(self, job, result, *, error=None, next_attempt=0):
        status = result.get("status", "unavailable") if result else "retry"
        with self._connect() as db:
            changed = db.execute("UPDATE collection_jobs SET status=?,result=?,error=?,next_attempt=?,owner=NULL,lease_until=NULL WHERE key=? AND owner=? AND status='running'",
                                 (status, None if result is None else canonical(result).decode(), error, next_attempt, job["key"], job["owner"])).rowcount
            if changed != 1:
                raise OwnedFault("stale_receipt", "Work lease changed before result publication")

    def run(self, creator_factory, now, *, parallelism, lease_seconds, associate, cancelled):
        if type(parallelism) is not int or parallelism <= 0:
            raise OwnedFault("invalid_budget", "Collection parallelism must be positive")
        active, lock, stop = {}, threading.RLock(), threading.Event()
        def execute(job):
            creator = None
            try:
                if cancelled() or stop.is_set():
                    raise OwnedFault("cancelled", "Collection promotion was cancelled")
                creator = creator_factory()
                with lock:
                    active[job["key"]] = creator
                item = WorkItem(**json.loads(job["work"]))
                if job["phase"] == "associate":
                    if job["constructed"] is None:
                        raise OwnedFault("corrupt_journal", "Association recovery has no actual retained published result")
                    result = json.loads(job["constructed"])
                else:
                    result = creator.construct(item)
                if result["status"].startswith("operationally_complete"):
                    self.retain_constructed(job,result)
                    if cancelled() or stop.is_set():
                        raise OwnedFault("cancelled", "Published target retained; canonical association cancelled")
                    result["association"] = associate(job, result)
                self.complete(job, result)
            except Exception as error:
                code=getattr(error,"code","provider_failure")
                retry=code in ("resource_exhausted","resumable_pause","unavailable_dependency","cancelled","E_RESOURCE_EXHAUSTED","E_CANCELLED","E_LIMIT","E_BUSY")
                status="retry" if retry else "conflict" if isinstance(error,OwnedFault) or code.startswith("E_") else "failed"
                self.complete(job,{"status":status,"code":code,"details":getattr(error,"details",{}),
                    "publishedTargetRetained":job["phase"]=="associate" or bool(locals().get("result",{}).get("targetFile"))},
                    error=str(error) if isinstance(error,OwnedFault) else type(error).__name__,
                    next_attempt=now()+min(86400,2**min(job["attempt"],16)) if retry else 0)
            finally:
                with lock:
                    active.pop(job["key"],None)
                if creator is not None and hasattr(creator,"close"):
                    creator.close()
        with ThreadPoolExecutor(max_workers=parallelism) as pool:
            pending = {}
            try:
                while not cancelled() and not stop.is_set():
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
                        self.renew(job,now(),lease_seconds)
            finally:
                stop.set()
                with lock:
                    for worker in active.values():
                        if hasattr(worker,"cancel"):
                            worker.cancel()
                for future in pending:
                    future.cancel()
        return self.status()

    def status(self):
        with self._connect() as db:
            return {row["status"]:row["count"] for row in db.execute("SELECT status,COUNT(*) AS count FROM collection_jobs WHERE scope=? GROUP BY status",(self.active_scope,))}

    def entries(self, *, after=None, limit=256):
        if type(limit) is not int or limit <= 0 or self.active_scope is None:
            raise OwnedFault("invalid_budget", "Collection inspection requires an actual scope and bounded page")
        with self._connect() as db:
            rows=db.execute("SELECT * FROM collection_jobs WHERE scope=? AND (? IS NULL OR identity>?) ORDER BY identity LIMIT ?",
                (self.active_scope,after,after,limit)).fetchall()
            return [dict(row) for row in rows]

    def retry_blocked(self,make_item,*,limit=256):
        """Revisit actual unavailable entries without repeating successful work."""
        after=None
        while True:
            with self._connect() as db:
                rows=db.execute("SELECT * FROM collection_jobs WHERE scope=? AND status='blocked' AND (? IS NULL OR identity>?) ORDER BY identity LIMIT ?",
                    (self.active_scope,after,after,limit)).fetchall()
            if not rows:return
            for row in rows:
                entry=json.loads(row["source"])
                try:
                    item=make_item(entry)
                    if not isinstance(item,WorkItem):
                        raise OwnedFault("invalid_work_item","Blocked canonical entry did not produce actual scoped work")
                except OwnedFault as failure:
                    if failure.code in ("cancelled","resource_exhausted","resumable_pause"):raise
                    after=row["identity"]
                    continue
                encoded=canonical(asdict(item)).decode()
                key=digest({"scope":self.active_scope,"entry":entry,"work":asdict(item)})
                with self._connect() as db:
                    changed=db.execute("UPDATE collection_jobs SET key=?,work=?,status='queued',result=NULL,error=NULL,next_attempt=0 WHERE key=? AND status='blocked'",
                        (key,encoded,row["key"])).rowcount
                    if changed!=1:
                        raise OwnedFault("stale_receipt","Blocked entry changed during its actual resumed preparation")
                after=row["identity"]
