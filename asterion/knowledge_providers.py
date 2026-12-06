"""Owned Knowledge acquisition, native construction and portable operations.

Nothing is acquired, fitted, generated, or written when this module is imported.
Construction is an E09 provider operation under pinned evidence, native offers,
resource limits and an independent admission verifier. Source text remains
evidence: it is never promoted to operational knowledge merely by being stored.
"""
from __future__ import annotations

from copy import deepcopy
from dataclasses import asdict
from hashlib import sha256
from pathlib import Path
from typing import Any, Mapping
import json
import math
import re
import uuid

from .owned.contracts import OwnedFault, canonical, digest
from .owned.creator import WorkItem
from .owned.package import construct_digest, native_dispatch_body


KNOWLEDGE = {f"K{i:02}" for i in range(1, 8)}
DOMAIN = dict(zip(sorted(KNOWLEDGE), ("character", "methodology", "theme", "style", "artist", "motion", "taxonomy")))
SUBJECT_ORDER = ("SX", "HC", "HL", "HS", "EC", "ET", "BH", "SC", "BT", "BS", "BY", "AG", "SA", "SP")
IMAGE_ORDER = ("AC", "GE", "PO", "OF", "WP", "FR", "OR", "CA", "EN", "WE", "LI", "RT")
SCENERY_ORDER = ("EN", "WE", "LI", "FR", "OR", "CA")


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


def keyed(values):
    if isinstance(values, dict):
        return deepcopy(values)
    result = {}
    for value in values:
        identity = value["id"]
        if identity in result:
            fail("duplicate_identity", "Native knowledge contains a duplicate identity", identity=identity)
        result[identity] = deepcopy(value)
    return result


def finite(value):
    if type(value) not in (int, float) or not math.isfinite(value):
        fail("invalid_numeric_content", "Native knowledge requires a finite quantity")
    return value


def source_pin(record):
    if not record.get("source") or not record.get("revision") or not record.get("rights"):
        fail("unavailable_evidence", "Knowledge evidence lacks source, exact revision or rights")
    return {key: record[key] for key in ("source", "revision", "rights")}


class FileEvidenceResolver:
    """Resolve only explicit, already acquired evidence manifests.

    `authorize` is the host's current grant validator. Acquisition itself uses
    owned.data.acquire; this resolver cannot select an external source or obtain
    credentials. Byte identity is checked before decoding any native record.
    """
    def __init__(self, manifests, authorize, *, maximum_bytes):
        self.manifests = dict(manifests)
        self.authorize = authorize
        self.maximum_bytes = maximum_bytes

    def __call__(self, roots, grant, budget):
        output = []
        for root in roots:
            if root not in self.manifests:
                fail("unavailable_evidence", "An exact construction source is unavailable", root=root)
            record = deepcopy(self.manifests[root])
            self.authorize(grant, record, "knowledge-construction")
            source_pin(record)
            path = Path(record["path"])
            size = path.stat().st_size
            if size != record["bytes"] or size > self.maximum_bytes:
                fail("invalid_evidence", "Construction source extent differs from its manifest", root=root)
            budget.charge(work=size, reserve=size)
            try:
                raw = path.read_bytes()
                if sha256(raw).hexdigest() != record["sha256"]:
                    fail("corrupt_evidence", "Construction source hash differs from its pin", root=root)
                record["root"] = root
                if record["mime"] == "application/asterion-native+json":
                    record["native"] = json.loads(raw)
                    canonical(record["native"])
                elif record["mime"] in ("text/markdown", "text/plain", "application/json"):
                    record["text"] = raw.decode("utf-8")
                output.append(record)
            finally:
                budget.release(size)
        return output


def parse_concept_source(text, pin):
    """Recover the entire canonical selector and every SC source body.

    This compiler preserves the source's branch-plus-direct-leaf structure,
    immutable identifiers, aliases and disjoint authority. Extracted prose is
    explicitly acquisition evidence until an owned construction program is fit.
    """
    marker = re.search(r"^##\s+4\.\s+Canonical recursive selector hierarchy\s*$", text, re.M)
    if marker is None:
        fail("incompatible_source", "Canonical recursive selector section is absent")
    block = re.search(r"```json\s*\n(.*?)\n```", text[marker.end():], re.S)
    if block is None:
        fail("incompatible_source", "Canonical selector JSON is absent")
    taxonomy = json.loads(block.group(1))
    headings = list(re.finditer(r"^###\s+(SC\d+)\s+[—–-]\s+(.+?)\s*$", text, re.M))
    if not headings:
        fail("incompatible_source", "Canonical selectable SC entry registry is absent")
    section_end = re.search(r"^##\s+6\.", text[headings[-1].end():], re.M)
    final = headings[-1].end() + section_end.start() if section_end else len(text)
    entries = {}
    for index, heading in enumerate(headings):
        identity, name = heading.group(1), heading.group(2).strip()
        if identity in entries:
            fail("duplicate_identity", "SC identity occurs twice in the authoritative source", identity=identity)
        end = headings[index + 1].start() if index + 1 < len(headings) else final
        body = text[heading.end():end].strip()
        entries[identity] = {"id": identity, "name": name, "kind": "leaf", "canonical": True,
                             "sourceBody": body, "source": pin, "acquisitionState": "source-evidence"}
    taxonomy["entries"] = entries
    taxonomy["source"] = pin
    taxonomy["canonicalPaths"] = validate_taxonomy(taxonomy)
    taxonomy["selectionPolicy"] = {"uniformOverEligibleLeaves": True, "replacementAcrossCandidates": True,
                                    "unknownLiteralAdmission": "temporary-scoped-record",
                                    "crossCuttingViewsCreateCanonicalPaths": False}
    return taxonomy


def validate_taxonomy(taxonomy):
    nodes, entries = keyed(taxonomy["nodes"]), keyed(taxonomy["entries"])
    paths = {}
    active = set()
    def walk(identity, parent):
        if identity in active:
            fail("cyclic_taxonomy", "Canonical hierarchy contains a cycle", identity=identity)
        if identity not in nodes:
            fail("unavailable_taxonomy_node", "Canonical branch is absent", identity=identity)
        active.add(identity)
        node = nodes[identity]
        path = (*parent, identity)
        for leaf in node.get("leaves", ()):
            if leaf not in entries:
                fail("unavailable_taxonomy_leaf", "Canonical leaf body is absent", identity=leaf)
            if leaf in paths:
                fail("multiple_canonical_paths", "An SC identity has multiple canonical paths", identity=leaf)
            paths[leaf] = list(path)
        for child in node.get("children", ()):
            walk(child, path)
        active.remove(identity)
    for root in taxonomy["roots"]:
        walk(root, ())
    if set(paths) != set(entries):
        fail("taxonomy_registry_mismatch", "Canonical hierarchy and complete entry registry differ",
             absent=sorted(set(entries) - paths.keys()), unregistered=sorted(paths.keys() - entries.keys()))
    for alias in (*taxonomy.get("aliases", ()), *taxonomy.get("domains", ())):
        if not alias.get("targets") or any(target not in nodes and target not in entries for target in alias["targets"]):
            fail("invalid_alias", "A taxonomy alias points outside canonical content")
    return paths


def pools_for_taxonomy(taxonomy):
    nodes, entries = keyed(taxonomy["nodes"]), keyed(taxonomy["entries"])
    excluded = set(taxonomy.get("excludedLeaves", ()))
    def pool(identity):
        if identity in entries:
            return [] if identity in excluded or entries[identity].get("eligible") is False else [identity]
        node = nodes[identity]
        return sorted(set(leaf for target in (*node.get("leaves", ()), *node.get("children", ())) for leaf in pool(target)))
    branches, leaves = {}, {}
    def register(table, name, ids):
        name = " ".join(name.casefold().split())
        choices = table.setdefault(name, [])
        if ids not in choices:
            choices.append(ids)
    for identity, entry in entries.items():
        for name in (identity, entry["name"]):
            register(leaves, name, pool(identity))
    for identity, node in nodes.items():
        for name in (identity, node["name"]):
            register(branches, name, pool(identity))
    for alias in (*taxonomy.get("aliases", ()), *taxonomy.get("domains", ()), *taxonomy.get("semanticLexicon", ())):
        ids = sorted(set(leaf for target in alias["targets"] for leaf in pool(target)))
        table = leaves if alias.get("kind") == "leaf" else branches
        for name in (*alias.get("terms", ()), *([alias["name"]] if alias.get("name") else [])):
            register(table, name, ids)
    return {"all": sorted(set(leaf for root in taxonomy["roots"] for leaf in pool(root))),
            "branches": branches, "leaves": leaves}


class Assembly:
    def __init__(self, item, budget, namespace):
        parsed = uuid.UUID(namespace)
        if parsed.version != 4:
            fail("invalid_namespace", "A Knowledge file requires an independently allocated UUIDv4 namespace")
        self.item, self.budget, self.namespace = item, budget, str(parsed)
        self.identities = dict(item.objective.get("identities", {}))
        if any(not value.startswith(self.namespace + ":") for value in self.identities.values()):
            fail("foreign_identity", "Update identity registry crosses an independent file namespace")
        self.records = {kind: {} for kind in ("objects", "assertions", "relations", "mechanisms")}
        self.content, self.data, self.operations = {}, {}, {}
        self.chunks, self.owned_roots, self.exports = [], set(), {}
        self.uncertainty, self.dependencies = [], []

    def identity(self, label):
        if label not in self.identities:
            self.identities[label] = self.namespace + ":" + str(uuid.uuid4())
        return self.identities[label]

    def record(self, table, label, type_, payload, *, evidence=()):
        identity = self.identity(label)
        record = {"id": identity, "kind": {"objects": "Object", "assertions": "Assertion",
                  "relations": "Relation", "mechanisms": "Mechanism"}[table], "type": type_,
                  "payload": payload, "authority": self.item.authority, "evidence": list(evidence)}
        self.budget.charge(work=1, output=len(canonical(record)))
        if identity in self.records[table] and self.records[table][identity] != record:
            fail("identity_collision", "Construction attempted two different records under one identity", identity=identity)
        self.records[table][identity] = record
        return identity

    def object(self, label, type_, payload, *, role=None, evidence=()):
        identity = self.record("objects", label, type_, payload, evidence=evidence)
        if role:
            if identity not in self.content.setdefault(role, []):
                self.content[role].append(identity)
        return identity

    def bytes(self, raw, *, kind=6):
        raw = bytes(raw)
        self.budget.charge(work=len(raw), output=len(raw))
        native_hash = construct_digest(kind, raw)
        if native_hash not in self.owned_roots:
            self.chunks.append({"kind": kind, "bytes": list(raw), "expectedSha256": sha256(raw).hexdigest()})
            self.owned_roots.add(native_hash)
        return {"chunk": native_hash, "kind": kind, "bytes": len(raw)}

    def asset(self, label, descriptor, *, role=None):
        """Copy actual bytes or actual native buffers into this independent file."""
        payload = deepcopy(descriptor.get("native", {}))
        evidence = descriptor.get("evidence", ())
        if descriptor.get("path"):
            path = Path(descriptor["path"])
            size = path.stat().st_size
            if size != descriptor["bytes"]:
                fail("corrupt_representation", "Native representation byte extent changed")
            source_hash = sha256()
            references = []
            with path.open("rb") as stream:
                while raw := stream.read(4 << 20):
                    source_hash.update(raw)
                    references.append(self.bytes(raw))
            if source_hash.hexdigest() != descriptor["sha256"]:
                fail("corrupt_representation", "Native representation bytes changed")
            resource = self.object(label + "/resource", "native:resource", {"mime": descriptor["mime"], "size": size,
                "sha256": descriptor["sha256"], "chunks": references, "filename": descriptor.get("filename", path.name)})
            payload.update(resource=resource, mime=descriptor["mime"], bytes=size, sha256=descriptor["sha256"])
        elif "bytesData" in descriptor:
            raw = bytes(descriptor["bytesData"])
            if not raw or sha256(raw).hexdigest() != descriptor["sha256"]:
                fail("corrupt_representation", "Inline representation lacks actual checked bytes")
            resource = self.object(label + "/resource", "native:resource", {"mime": descriptor["mime"], "size": len(raw),
                "sha256": descriptor["sha256"], "chunks": [self.bytes(raw)]})
            payload.update(resource=resource, mime=descriptor["mime"], bytes=len(raw), sha256=descriptor["sha256"])
        elif not any(payload.get(field) for field in ("paths", "regions", "vertices", "controls", "events", "drivers", "blocks", "samples")):
            fail("unmaterialized_representation", "An asset descriptor contains no native buffers or bytes", label=label)
        payload.update({key: deepcopy(descriptor[key]) for key in ("title", "palette", "legend", "dimensions", "duration",
                        "semanticRegions", "viewModes", "frame", "units", "actions", "provenance", "exports", "score", "alignment",
                        "frames", "framesPerSecond", "cyclic", "stems") if key in descriptor})
        payload["evidence"] = list(evidence)
        source_id = self.identity(label)
        if payload.get("resource") and not payload.get("exports"):
            formats = {"image/png": "png", "image/apng": "apng", "image/jpeg": "jpg", "image/webp": "webp",
                       "audio/wav": "wav", "audio/x-wav": "wav", "audio/flac": "flac", "audio/mpeg": "mp3",
                       "audio/ogg": "ogg", "video/mp4": "mp4", "video/webm": "webm", "model/gltf-binary": "glb",
                       "text/plain": "txt", "text/markdown": "markdown", "image/svg+xml": "svg"}
            if payload.get("mime") in formats:
                format_ = formats[payload["mime"]]
                filename = re.sub(r"[^A-Za-z0-9._-]+", "_", label)[:80] + "." + format_
                payload["exports"] = [{"format": format_, "label": format_.upper(), "resource": payload["resource"], "filename": filename}]
        if not payload.get("exports"):
            codec = None
            if payload.get("paths") or payload.get("layers"):
                codec = {"schema": "asterion.codec/1", "format": "png", "input": "media", "layout": "native-illustration"}
                media = C(payload)
            elif payload.get("vertices") and payload.get("faces"):
                codec = {"schema": "asterion.codec/1", "format": "glb", "input": "media"}
                media = C({"parts": [{key: value for key, value in payload.items() if key in ("vertices", "faces", "normals", "uv", "uvSets", "material", "joints", "weights")}],
                           "skeleton": payload.get("skeleton", {}), "materials": payload.get("materials", [])})
            elif payload.get("samples") and payload.get("sampleRate"):
                codec = {"schema": "asterion.codec/1", "format": "wav", "input": "media", "layout": "TC",
                         "sampleRate": payload["sampleRate"], "bitDepth": payload.get("bitDepth", 24), "sampleDomain": "signed-unit"}
                samples = payload["samples"]
                channels = len(samples[0]) if isinstance(samples[0], list) else 1
                media = C({"shape": [len(samples), channels], "values": [value for row in samples for value in (row if isinstance(row, list) else [row])]})
            if codec:
                format_ = codec["format"]
                codec_operation = "encode/" + label + "/" + format_
                self.program(codec_operation, codec, ordinary_contract("codec", format_, ["media"], ["bytes", "mime"]))
                export_id = self.identity("export-resource/" + label + "/" + format_)
                filename = re.sub(r"[^A-Za-z0-9._-]+", "_", label)[:80] + "." + format_
                operation = "export/" + label + "/" + format_
                construction = {"source": source_id, "format": format_, "nativeStateRetained": True}
                encoded = G({"op": "native.invoke", "request": R(operation=C(codec_operation), revision=C("self"), inputs=R(media=media))}, "/result")
                wrapper = Program(Require(Q("eq", I("/object"), C(source_id)), L([("encoded", encoded)],
                    R(artifacts=List(R(id=C(export_id), bytes=G(V("encoded"), "/bytes"), mime=G(V("encoded"), "/mime"),
                                      sha256=G(V("encoded"), "/sha256"), filename=C(filename), construction=C(construction))),
                      objects=C([]), resource=C(export_id), mime=G(V("encoded"), "/mime"), filename=C(filename), construction=C(construction))),
                    "export-bound-native-source"))
                self.program(operation, wrapper, ordinary_contract("export", format_, ["object", "format"], ["resource"]), dependencies=[source_id])
                payload["exports"] = [{"format": format_, "label": format_.upper(), "operation": operation, "filename": filename}]
        return self.object(label, descriptor.get("type", "native:representation"), payload, role=role, evidence=evidence)

    def program(self, name, program, contract, *, dependencies=(), effects=(), role=None, creative=False):
        if program.get("schema") not in ("asterion.program/1", "asterion.codec/1") and program.get("version") != 1:
            fail("invalid_owned_program", "A Knowledge operation requires an actual portable program", operation=name)
        kernel = "native.program" if program.get("schema") == "asterion.program/1" else "media.encode" if program.get("schema") == "asterion.codec/1" else "tensor.program"
        program_id = self.object("program/" + name, {"native.program": "owned:native-program", "media.encode": "native:codec-program", "tensor.program": "owned:tensor-program"}[kernel], program)
        body = native_dispatch_body(program_id, max_input_bytes=self.item.objective.get("maximum_input_bytes", 8 << 20), kernel=kernel)
        contract_id = self.object("contract/" + name, "native:contract", contract)
        mechanism = self.record("mechanisms", "mechanism/" + name, "owned:knowledge-closure", {
            "contract": contract, "contractObject": contract_id, "program": program_id, "body": self.bytes(body), "bodySha256": sha256(body).hexdigest(),
            "abi": "asterion.native/1", "imports": ["length", "read", "allocate", "write", "request"], "entry": "run",
            "mode": "creative" if creative else "deterministic", "effects": list(effects), "dependencies": list(dependencies),
            "origin": "asterion-developed", "acquisitionState": "constructed-native-operator",
            "evidence": list(self.item.evidence_roots)})
        self.operations[name] = mechanism
        self.exports[name] = {"object": mechanism, "contract": contract, "policy": self.item.objective["export_policy"],
            "closureRoots": [{"table": "mechanisms", "id": mechanism}, {"table": "objects", "id": program_id},
                             {"table": "objects", "id": contract_id}, *[{"table": "objects", "id": identity} for identity in dependencies]]}
        if role:
            self.content.setdefault(role, []).append(program_id)
        return mechanism

    def finish(self):
        return {"namespace": self.namespace, "content": self.content, "data": self.data,
                "operations": self.operations, "records": self.records, "chunks": self.chunks,
                "ownedRoots": sorted(self.owned_roots), "exports": self.exports, "identities": self.identities,
                "dependencies": self.dependencies, "uncertainty": self.uncertainty,
                "profile_export": {"contract": self.item.objective.get("profile_contract", ordinary_contract(DOMAIN[self.item.derivative], "profile", [], ["native"])),
                                   "policy": self.item.objective["export_policy"],
                                   "closureRoots": [{"table": kind, "id": identity} for kind, records in self.records.items() for identity in records]}}


# These expression constructors compile owned algorithms; they do not execute
# the product or hide domain decisions in a receiver-side kernel.
def C(value): return {"op": "const", "value": value}
def V(name): return {"op": "var", "name": name}
def I(path=""): return {"op": "input", "path": path}
def G(value, path, default=None):
    result = {"op": "get", "value": value, "path": path}
    if default is not None:
        result["default"] = default
    return result
def A(operator, *args): return {"op": "arithmetic", "operator": operator, "args": list(args)}
def Z(operator, left, right): return {"op": "integer", "operator": operator, "args": [left, right]}
def Q(operator, left, right): return {"op": "compare", "operator": operator, "args": [left, right]}
def R(**fields): return {"op": "record", "fields": fields}
def L(bindings, body): return {"op": "let", "bindings": [{"name": name, "value": value} for name, value in bindings], "body": body}
def T(condition, yes, no): return {"op": "if", "condition": condition, "then": yes, "else": no}
def At(value, key): return {"op": "at", "value": value, "key": key}
def List(*items): return {"op": "array", "items": list(items)}
def Call(name, *args): return {"op": "call", "name": name, "args": list(args)}
def Map(value, body, name="item"): return {"op": "map", "value": value, "body": body, "itemName": name}
def Filter(value, body, name="item"): return {"op": "filter", "value": value, "body": body, "itemName": name}
def Fold(value, initial, body, name="item", accumulator="acc"):
    return {"op": "fold", "value": value, "initial": initial, "body": body, "itemName": name, "accumulatorName": accumulator}
def Len(value): return {"op": "length", "value": value}
def Merge(*args): return {"op": "merge", "args": list(args), "replace": True}
def Concat(*args): return {"op": "concat", "args": list(args)}
def Both(*items): return {"op": "and", "items": list(items)}
def Either(*items): return {"op": "or", "items": list(items)}
def Require(condition, value, code): return {"op": "assert", "condition": condition, "value": value, "code": code}
def Range(start, end): return {"op": "range", "start": start, "end": end}
def Program(body, functions=None):
    return {"schema": "asterion.program/1", "numericPolicy": "strict-reference-v1", "body": body, "functions": functions or {}}


def random_functions():
    """Unbiased bounded rejection from a pinned seed and owned domain hash."""
    word = Fold(C([0, 1, 2, 3]), C(0), Z("or", Z("shl", V("acc"), C(8)), At(V("bytes"), V("item"))))
    body = Require(Both(Q("gt", V("count"), C(0)), Q("le", V("count"), C(2**32))), L([
        ("bytes", {"op": "digest", "domain": "knowledge-native-uniform/v1", "bytes": True,
                   "value": R(seed=V("seed"), attempt=V("attempt"))}),
        ("word", word), ("threshold", Z("rem", C(2**32), V("count")))],
        T(Q("ge", V("word"), V("threshold")), Z("rem", V("word"), V("count")),
          Require(Q("lt", V("attempt"), C(128)), Call("drawIndex", V("count"), V("seed"), Z("add", V("attempt"), C(1))), "bounded-random-rejection"))),
        "nonempty-uniform-pool")
    weighted = L([
        ("total", Fold(V("choices"), C(0), Z("add", V("acc"), G(V("item"), "/weight")))),
        ("rank", Call("drawIndex", V("total"), V("seed"), C(0))),
        ("selection", Fold(V("choices"), R(total=C(0), found=C(False), value=C(None)), L([
            ("end", Z("add", G(V("acc"), "/total"), G(V("item"), "/weight")))],
            T(G(V("acc"), "/found"), V("acc"), R(total=V("end"), found=Q("lt", V("rank"), V("end")),
                value=T(Q("lt", V("rank"), V("end")), G(V("item"), "/value"), C(None)))))))],
        Require(G(V("selection"), "/found"), G(V("selection"), "/value"), "nonempty-weighted-knowledge-distribution"))
    return {"drawIndex": {"parameters": ["count", "seed", "attempt"], "body": body},
            "draw": {"parameters": ["pool", "seed", "attempt"], "body": At(V("pool"), Call("drawIndex", Len(V("pool")), V("seed"), V("attempt")))},
            "weighted": {"parameters": ["choices", "seed"], "body": weighted}}


def ordinary_contract(domain, operation, input_roles, output_roles):
    """The concrete shape and predicates accompany, rather than replace, code."""
    def role(name):
        return {"semantic_id": f"asterion:{domain}/{name}", "native_type": f"{domain}:{name}",
                "schema_revision": "asterion.native/1", "shape": [], "unit": None, "frame": None,
                "orientation": None, "range": {"lower": None, "upper": None},
                "statuses": ["known", "unknown", "conflicted", "inapplicable"]}
    return {"id": f"asterion.{domain}.{operation}/1", "version": 1, "owner_revision": "self",
            "inputs": {name: role(name) for name in input_roles}, "outputs": {name: role(name) for name in output_roles},
            "effects": [], "preconditions": [{"op": "present", "value": {"path": "/" + name}} for name in input_roles],
            "postconditions": [], "numeric_policy": "strict-reference-v1", "fidelity": {},
            "reference_checks": [], "applicability": f"owned-{domain}-{operation}"}


def compile_correspondence(character):
    records = C(character["correspondences"])
    matches = Filter(records, Both(Q("eq", G(V("edge"), "/feature"), I("/feature")),
        Either(Q("eq", G(I(), "/representation", C(None)), C(None)),
               Q("eq", G(V("edge"), "/representation"), G(I(), "/representation", C(None))))), "edge")
    return Program(R(feature=At(C(character["features"]), I("/feature")), correspondences=matches,
                     receiverModified=C(False), authority=C(character["authority"])))


def compile_selection(methodology):
    """Compile complete source pools and actual unbiased multi-slot sampling."""
    pools = pools_for_taxonomy(methodology["taxonomy"])
    functions = random_functions()
    normalized = {"op": "normalize", "value": G(V("selection"), "/value", C("")), "lowercase": True, "trim": True}
    # `at` is evaluated only after membership, preserving an absent literal as
    # an explicitly scoped TLCR rather than converting it to a canonical SC.
    def named(table):
        return T(Q("in", V("query"), {"op": "keys", "value": C(table)}), At(C(table), V("query")), C([]))
    branch_choice, leaf_choice = named(pools["branches"]), named(pools["leaves"])
    ordinary = T(Q("gt", Len(V("leafPools")), C(0)), V("leafPools"), V("branchPools"))
    constrained = T(Q("gt", Len(V("branchPools")), C(0)), V("branchPools"), V("leafPools"))
    functions["resolve"] = {"parameters": ["selection"], "body": L([
        ("query", normalized), ("branchPools", branch_choice), ("leafPools", leaf_choice),
        ("choices", T(Q("eq", G(V("selection"), "/kind"), C("constrained")), constrained, ordinary))],
        T(Q("eq", G(V("selection"), "/kind"), C("wildcard")),
          R(state=C("bound"), kind=C("canonical"), pool=C(pools["all"])),
          T(Q("eq", Len(V("choices")), C(1)),
            R(state=C("bound"), kind=C("canonical"), pool=At(V("choices"), C(0))),
            T(Both(Q("eq", Len(V("choices")), C(0)), Q("eq", G(V("selection"), "/kind"), C("fixed"))),
              R(state=C("bound"), kind=C("temporary-literal"), pool=List(G(V("selection"), "/value")),
                literal=G(V("selection"), "/value"), operativeFragment=G(V("selection"), "/operativeFragment", C(None)),
                canonicalAdmission=C(False), constructionRequired=Q("eq", G(V("selection"), "/operativeFragment", C(None)), C(None))),
              R(state=C("clarification-required"), query=G(V("selection"), "/value"), alternatives=V("choices"))))))}
    resolved = Map(I("/selections"), Call("resolve", V("item")))
    bindings = Map(V("resolved"), L([
        ("identity", Call("draw", G(V("choice"), "/pool"), R(seed=I("/seed"), candidate=V("candidate"), slot=V("index")), C(0)))],
        R(slot=V("index"), identity=V("identity"), selection=V("choice"),
          native=T(Q("eq", G(V("choice"), "/kind"), C("canonical")),
                   At(C(methodology["taxonomy"]["entries"]), V("identity")), G(V("choice"), "/operativeFragment", C(None))))), "choice")
    candidates = Map(Range(C(0), I("/count")), R(index=V("candidate"), group=Z("div", V("candidate"), C(5)),
                     bindings=bindings, frozen=C(True)), "candidate")
    main = L([("resolved", resolved)], T(Q("eq", Len(Filter(V("resolved"), Q("eq", G(V("item"), "/state"), C("bound")))), Len(V("resolved"))),
        R(state=C("bound-selection"), candidates=candidates, seed=I("/seed"), replacementAcrossCandidates=C(True),
          taxonomyUnchanged=C(True), producedArtwork=C(False)),
        R(state=C("clarification-required"), selections=V("resolved"))))
    if methodology.get("selectionPolicy", {}).get("phaseOnePopulation") == 15:
        main = Require(Q("eq", I("/count"), C(15)), main, "source-phase-one-fifteen-candidates")
    main = Require(Both(Q("gt", I("/count"), C(0)), Q("gt", Len(I("/selections")), C(0))), main, "nonempty-population-and-concept-selection")
    return Program(main, functions)


def compile_controls(controls):
    records = keyed(controls)
    functions = {}
    for identity, control in records.items():
        calibration = control.get("calibration", {})
        if calibration.get("kind", "signed-parabolic") == "signed-parabolic":
            value = A("div", A("mul", V("score"), A("abs", V("score"))), C(100.0))
            origin = "checkpoint19-symmetric-default"
        elif calibration.get("kind") == "source-polynomial" and calibration.get("sourceRevision"):
            a, b, c = map(finite, calibration["coefficients"])
            value = A("add", A("mul", C(a), V("score"), V("score")), A("mul", C(b), V("score")), C(c))
            origin = "source-pinned"
        else:
            fail("unrecovered_calibration", "Creative-control calibration has no recovered authority", control=identity)
        functions[identity] = {"parameters": ["score"], "body": Require(Both(Q("ge", A("add", V("score"), C(0.0)), C(-100.0)), Q("le", A("add", V("score"), C(0.0)), C(100.0))),
            R(value=value, input=V("score"), units=C(control.get("units")), calibrationOrigin=C(origin),
              historicalCalibrationRecovered=C(origin == "source-pinned")), "signed-creative-control-domain")}
    # Entry dispatch is compiled with exact own control names, never a dynamic
    # ambient function name or a silently shared calibration for all methods.
    body = Require(C(False), C(None), "unknown-methodology-control")
    for identity in sorted(records, reverse=True):
        body = T(Q("eq", I("/control"), C(identity)), Call(identity, I("/score")), body)
    return Program(body, functions)


def compile_motion(motion):
    """Compile file-owned periodic field evaluation, including exact derivative."""
    rows = []
    for identity, driver in keyed(motion["drivers"]).items():
        numerator, denominator = driver["period"]
        if type(numerator) is not int or type(denominator) is not int or min(numerator, denominator) <= 0:
            fail("invalid_period", "Motion period must be an exact positive rational")
        duration = numerator / denominator
        phase = A("sub", A("div", I("/time"), C(duration)), A("floor", A("div", I("/time"), C(duration))))
        if driver["basis"] == "harmonic":
            dimensions = len(driver["offset"])
            values, velocities = [], []
            for dimension in range(dimensions):
                position, velocity = C(finite(driver["offset"][dimension])), C(0)
                for term in driver["harmonics"]:
                    order = term["order"]
                    if type(order) is not int or order <= 0:
                        fail("invalid_harmonic", "Motion harmonic order must be a positive integer")
                    omega = math.tau * order / duration
                    theta = A("mul", C(math.tau * order), V("phase"))
                    sine, cosine = finite(term["sin"][dimension]), finite(term["cos"][dimension])
                    position = A("add", position, A("mul", C(sine), A("sin", theta)), A("mul", C(cosine), A("cos", theta)))
                    velocity = A("add", velocity, A("mul", C(omega), A("sub", A("mul", C(sine), A("cos", theta)), A("mul", C(cosine), A("sin", theta)))))
                values.append(position)
                velocities.append(velocity)
            field = L([("phase", phase)], R(value=List(*values), derivative=List(*velocities)))
        elif driver["basis"] == "periodic-cubic":
            controls = driver["controls"]
            if len(controls) < 4 or any(len(row) != len(controls[0]) for row in controls):
                fail("invalid_spline", "A cyclic cubic field requires four or more consistent native controls")
            n, dimensions = len(controls), len(controls[0])
            for point in controls:
                for value in point:
                    finite(value)
            # Array indexing expects exact integers. The segment is selected by
            # an owned finite comparison, avoiding lossy float-to-index coercion.
            field = Require(C(False), C(None), "periodic-phase-outside-domain")
            for segment in reversed(range(n)):
                points = [controls[(segment + delta) % n] for delta in (-1, 0, 1, 2)]
                values, velocities = [], []
                for d in range(dimensions):
                    a, b, c, e = (point[d] for point in points)
                    coefficients = (2 * b, -a + c, 2 * a - 5 * b + 4 * c - e, -a + 3 * b - 3 * c + e)
                    values.append(A("mul", C(.5), A("add", C(coefficients[0]), A("mul", C(coefficients[1]), V("t")),
                        A("mul", C(coefficients[2]), V("t"), V("t")), A("mul", C(coefficients[3]), V("t"), V("t"), V("t")))))
                    velocities.append(A("mul", C(.5 * n / duration), A("add", C(coefficients[1]),
                        A("mul", C(2 * coefficients[2]), V("t")), A("mul", C(3 * coefficients[3]), V("t"), V("t")))))
                value = L([("t", A("sub", A("mul", V("phase"), C(n)), C(segment)))], R(value=List(*values), derivative=List(*velocities)))
                field = T(Q("lt", V("phase"), C((segment + 1) / n)), value, field)
            field = L([("phase", phase)], field)
        else:
            fail("unknown_motion_basis", "Motion field basis requires its actual owned portable evaluator", basis=driver["basis"])
        rows.append(Merge(C({key: driver[key] for key in ("target", "effect", "frame", "units")}), C({"id": identity}), field))
    return Program(R(time=I("/time"), drivers=List(*rows), scope=C("task-state"), receiverModified=C(False)))


def compile_style(style):
    """Compose native path geometry, line weight, palette and contour rules."""
    state = I("/native")
    rules = keyed(style["rules"])
    for identity in dependency_order(rules):
        rule = rules[identity]
        if rule["kind"] == "owned-learned":
            # The actual acquired program is copied into the same file below;
            # its invocation is capability scoped and carries native fields.
            request = R(operation=C(rule["mechanism"]), revision=C("self"), inputs=R(native=V("state")))
            state = L([("state", state)], G({"op": "native.invoke", "request": request}, "/result/native"))
            continue
        role = G(V("item"), "/role", C(None))
        allowed = Either(Q("eq", C(rule.get("roles", [])), C([])), Q("in", role, C(rule.get("roles", []))))
        protected = Q("in", G(V("item"), "/feature", C(None)), G(I(), "/protectedFeatures", C([])))
        applies = Both(allowed, {"op": "not", "value": protected})
        if rule["kind"] == "morphology-affine":
            matrix = rule["matrix"]
            if len(matrix) != 4 or any(len(row) != 4 for row in matrix) or matrix[3] != [0, 0, 0, 1]:
                fail("invalid_transform", "Style morphology requires an explicit affine native transform")
            coordinates = []
            for row in matrix[:3]:
                coordinates.append(A("add", C(finite(row[3])), *[A("mul", C(finite(row[d])),
                    T(Q("lt", C(d), Len(V("point"))), At(V("point"), C(d)), C(0))) for d in range(3)]))
            transformed = T(Q("eq", Len(V("point")), C(2)), List(*coordinates[:2]), List(*coordinates))
            mapped = Merge(V("item"), R(points=Map(G(V("item"), "/points"), transformed, "point"), styleRule=C(identity)))
            state = L([("state", state)], Merge(V("state"), R(paths=Map(G(V("state"), "/paths"), T(applies, mapped, V("item"))))))
        elif rule["kind"] == "palette-bands":
            bands = rule["bands"]
            if not bands or any(finite(a["upper"]) >= finite(b["upper"]) for a, b in zip(bands, bands[1:])):
                fail("invalid_palette", "Style palette bands must be ordered operational intervals")
            selected = C(bands[-1])
            for band in reversed(bands[:-1]):
                selected = T(Q("le", A("add", G(V("item"), "/illumination"), C(0.0)), C(float(band["upper"]))), C(band), selected)
            mapped = L([("band", selected)], Merge(V("item"), R(color=G(V("band"), "/color"), paletteRole=G(V("band"), "/role"), styleRule=C(identity))))
            state = L([("state", state)], Merge(V("state"), R(regions=Map(G(V("state"), "/regions"), T(applies, mapped, V("item"))))))
        elif rule["kind"] == "contour-selection":
            included = Both(G(V("item"), "/visible"), Q("ge", A("add", G(V("item"), "/salience"), C(0.0)), C(float(rule.get("minimumSalience", 0)))),
                            Either(C(not rule.get("classes")), Q("in", G(V("item"), "/class"), C(rule.get("classes", [])))))
            mapped = Merge(V("item"), R(included=included, styleRule=C(identity)))
            state = L([("state", state)], Merge(V("state"), R(paths=Map(G(V("state"), "/paths"), T(applies, mapped, V("item"))))))
        elif rule["kind"] == "stroke":
            knots = rule["widthKnots"]
            if len(knots) < 2 or any(a[0] >= b[0] for a, b in zip(knots, knots[1:])):
                fail("invalid_stroke", "Native stroke-width control knots must be strictly ordered")
            point_distance = A("sqrt", Fold(Range(C(0), Len(V("point"))), C(0), A("add", V("acc"),
                A("pow", A("sub", At(V("point"), V("item")), At(V("previous"), V("item"))), C(2)))))
            lengths = Fold(G(V("item"), "/points"), R(previous=C(None), lengths=C([]), total=C(0)), L([
                ("point", V("point")), ("previous", G(V("acc"), "/previous")),
                ("distance", T(Q("eq", V("previous"), C(None)), C(0), point_distance)),
                ("length", A("add", G(V("acc"), "/total"), V("distance")))],
                R(previous=V("point"), lengths=Concat(G(V("acc"), "/lengths"), List(V("length"))), total=V("length"))), name="point")
            width = C(knots[-1][1])
            for left, right in reversed(list(zip(knots, knots[1:]))):
                interpolated = A("add", C(left[1]), A("mul", C((right[1] - left[1]) / (right[0] - left[0])), A("sub", V("coordinate"), C(left[0]))))
                width = T(Q("le", V("coordinate"), C(float(right[0]))), interpolated, width)
            width = T(Q("le", V("coordinate"), C(float(knots[0][0]))), C(knots[0][1]), width)
            widths = Map(G(V("measure"), "/lengths"), L([("coordinate", A("div", V("item"), A("max", G(V("measure"), "/total"), C(1e-12))))], width))
            mapped = L([("measure", lengths)], Merge(V("item"), R(widths=widths, styleRule=C(identity)), C({"strokeColor": rule["color"]} if "color" in rule else {})))
            state = L([("state", state)], Merge(V("state"), R(paths=Map(G(V("state"), "/paths"), T(applies, mapped, V("item"))))))
        else:
            fail("unsupported_style_rule", "A style rule has no actual native construction program", rule=identity)
    return Program(R(native=state, protectedFeatures=G(I(), "/protectedFeatures", C([])), receiverModified=C(False)))


def dependency_order(records):
    remaining = set(records)
    order = []
    while remaining:
        ready = sorted(identity for identity in remaining if set(records[identity].get("dependencies", ())) <= set(order))
        if not ready:
            fail("invalid_dependency_graph", "Owned native dependencies are cyclic or absent", unresolved=sorted(remaining))
        order.extend(ready)
        remaining.difference_update(ready)
    return order


def at_pointer(value, pointer):
    if not pointer:
        return value
    if not pointer.startswith("/"):
        fail("invalid_path", "Native scope must be a JSON pointer")
    try:
        for component in pointer[1:].split("/"):
            component = component.replace("~1", "/").replace("~0", "~")
            value = value[int(component)] if isinstance(value, list) else value[component]
        return value
    except (KeyError, IndexError, ValueError, TypeError):
        fail("unknown_applicability", "A native applicability operand is absent", pointer=pointer)


def resolve_theme(theme):
    """Materialize every complete version under the same authoritative root."""
    rules = keyed(theme["shared"]["rules"])
    sequence = dependency_order(rules)
    versions = {}
    for identity, version in keyed(theme["versions"]).items():
        resolved, origins = {}, {}
        refinements = keyed(version.get("delta", {}).get("refinements", {}))
        overrides = keyed(version.get("delta", {}).get("overrides", {}))
        if (set(refinements) | set(overrides)) - rules.keys():
            fail("unknown_shared_rule", "A Theme version modifies an absent shared rule", version=identity)
        for name in sequence:
            shared = rules[name]
            applies = True
            for condition in shared.get("conditions", ()):
                actual = at_pointer(version, condition["path"])
                operation = condition["operator"]
                if operation == "equals":
                    applies &= actual == condition["value"]
                elif operation == "contains":
                    applies &= isinstance(actual, list) and condition["value"] in actual
                elif operation == "range":
                    applies &= finite(condition["minimum"]) <= finite(actual) <= finite(condition["maximum"])
                else:
                    fail("unknown_condition", "Theme applicability has no actual predicate", rule=name)
            if not applies:
                origins[name] = {"origin": "shared", "state": "inapplicable"}
                continue
            result = deepcopy(shared)
            origins[name] = {"origin": "shared", "rule": name}
            if name in refinements:
                local = refinements[name]
                if local.get("obligation", shared.get("obligation")) != shared.get("obligation"):
                    fail("weakened_shared_obligation", "Version refinement changes shared obligation", version=identity, rule=name)
                policy = shared.get("variation", {"mode": "fixed"})
                mode = policy.get("mode", "fixed")
                if any(key in local and local[key] != shared.get(key) for key in ("scope", "dependencies", "verification", "authority")):
                    fail("illegal_refinement", "Version changes shared scope, dependency, verification or authority", version=identity, rule=name)
                if mode != "extend-role" and "roles" in local and local["roles"] != shared.get("roles"):
                    fail("illegal_refinement", "Version changes shared roles outside the permitted envelope", version=identity, rule=name)
                for parameter, value in local.get("parameters", {}).items():
                    if value == shared.get("parameters", {}).get(parameter):
                        continue
                    variation = policy.get("parameters", {}).get(parameter, {})
                    allowed = (variation.get("mode") == "range" and finite(variation["minimum"]) <= finite(value) <= finite(variation["maximum"]) or
                               variation.get("mode") == "alternatives" and value in variation["values"])
                    if not allowed:
                        fail("illegal_refinement", "Version parameter changes an unlicensed shared constraint", version=identity, rule=name, parameter=parameter)
                permitted = (mode == "fixed" and local.get("value", shared.get("value")) == shared.get("value") or
                             mode == "range" and finite(policy["minimum"]) <= finite(local["value"]) <= finite(policy["maximum"]) or
                             mode == "alternatives" and local["value"] in policy["values"] or
                             mode == "extend-role" and set(local.get("roles", ())) <= set(policy["roles"]) and local.get("value", shared.get("value")) == shared.get("value"))
                if not permitted:
                    fail("illegal_refinement", "Version refinement exceeds shared permitted variation", version=identity, rule=name)
                result.update({key: local[key] for key in ("value", "roles", "parameters") if key in local})
                origins[name] = {"origin": "shared-with-permitted-refinement", "rule": name}
            if name in overrides:
                local = overrides[name]
                if shared.get("obligation") not in ("preferred", "preference") or not shared.get("variation", {}).get("allowOverridePreference", shared.get("overrideAllowed", False)) or not local.get("authority") or not local.get("rationale"):
                    fail("illegal_override", "Shared Theme obligation cannot be overridden", version=identity, rule=name)
                if local.get("obligation", shared.get("obligation")) != shared.get("obligation"):
                    fail("illegal_override", "Preference override changes obligation class", version=identity, rule=name)
                result.update({key: local[key] for key in ("value", "roles", "parameters") if key in local})
                origins[name] = {"origin": "explicit-local-preference-override", "rule": name, "authority": local["authority"]}
            resolved[name] = result
        for name, local in keyed(version.get("delta", {}).get("additions", {})).items():
            if name in rules:
                fail("identity_collision", "Version-local rule collides with shared authority", version=identity, rule=name)
            resolved[name] = local
            origins[name] = {"origin": "local"}
        dependency_order(resolved)
        content = deepcopy(theme["shared"].get("content", {}))
        content.update(deepcopy(version.get("content", {})))
        objects = deepcopy(theme["shared"].get("objects", {}))
        for key, value in version.get("objects", {}).items():
            if key in objects and objects[key] != value:
                fail("shared_object_collision", "Version changes an independently shared native object", version=identity, object=key)
            objects[key] = deepcopy(value)
        versions[identity] = {"version": identity, "identity": deepcopy(version.get("identity", {})),
                              "rules": resolved, "origins": origins, "content": content, "objects": objects,
                              "systems": deepcopy(version.get("systems", theme.get("systems", {}))),
                              "relations": deepcopy(version.get("relations", theme.get("relations", {}))),
                              "source": version.get("source"), "state": "resolved"}
    if not versions:
        fail("empty_theme", "A Theme file requires actual complete internal versions")
    return versions


def compile_theme(theme):
    versions = resolve_theme(theme)
    return Program(At(C(versions), I("/version")))


def compile_artist(artist):
    """Owned semi-Markov form search and native score construction.

    Form, pitch, rhythm and instrument roles come from the Artist's acquired
    parameters. Backtracking is bounded by the native VM, and musical/acoustic
    admission remains independent of this construction path.
    """
    eras = keyed(artist["eras"])
    functions = random_functions()
    entry = Require(C(False), C(None), "unknown-Artist-era")
    for era_id in reversed(sorted(eras)):
        era = eras[era_id]
        states = keyed(era["form"]["states"])
        names = sorted(states)
        indices = {name: index for index, name in enumerate(names)}
        required = list(era["form"].get("requiredFunctions", ()))
        if len(required) > 20:
            fail("resource_exhausted", "Artist form obligation lattice requires a larger sparse program plan", era=era_id)
        mask_count = 1 << len(required)
        all_mask = mask_count - 1
        initial = len(names)
        start_states = era["form"]["startStates"]
        end_indices = [indices[name] for name in era["form"]["endStates"]]
        masks = {name: sum(1 << i for i, function in enumerate(required) if function in states[name].get("functions", ())) for name in names}
        alternatives = []
        for previous in [*names, None]:
            next_names = start_states if previous is None else states[previous].get("next", ())
            choices = []
            for name in next_names:
                if name not in states:
                    fail("invalid_musical_form", "Artist form references an absent state", state=name)
                for bars in states[name]["durations"]:
                    if type(bars) is not int or bars <= 0:
                        fail("invalid_musical_form", "Artist section length must be a positive number of bars")
                    choices.append({"index": indices[name], "state": name, "bars": bars, "mask": masks[name]})
            alternatives.append(choices)
        # F(r, previous, obligations) is computed for increasing remaining bars.
        # Every selected continuation consults this exact feasibility table.
        column = lambda state, mask: Z("add", Z("mul", state, C(mask_count)), mask)
        feasible_choice = Both(Q("le", G(V("choice"), "/bars"), V("remaining")),
            At(At(V("table"), Z("sub", V("remaining"), G(V("choice"), "/bars"))),
               column(G(V("choice"), "/index"), Z("or", V("mask"), G(V("choice"), "/mask")))))
        cell = T(Q("eq", V("remaining"), C(0)), Both(Q("in", V("previous"), C(end_indices)), Q("eq", V("mask"), C(all_mask))),
            Q("gt", Len(Filter(At(C(alternatives), V("previous")), feasible_choice, "choice")), C(0)))
        row = Fold(Map(Range(C(0), C(len(names) + 1)), Map(Range(C(0), C(mask_count)), cell, "mask"), "previous"),
                   C([]), Concat(V("acc"), V("item")))
        table = Fold(Range(C(0), Z("add", I("/bars"), C(1))), C([]),
                     Concat(V("table"), List(row)), name="remaining", accumulator="table")
        choose_section = L([
            ("remaining", G(V("formState"), "/remaining")), ("mask", G(V("formState"), "/mask")),
            ("choices", Filter(At(C(alternatives), G(V("formState"), "/previous")), feasible_choice, "choice")),
            ("chosen", Call("draw", V("choices"), R(seed=I("/seed"), section=V("sectionIndex")), C(0)))],
            R(remaining=Z("sub", V("remaining"), G(V("chosen"), "/bars")), previous=G(V("chosen"), "/index"),
              mask=Z("or", V("mask"), G(V("chosen"), "/mask")), sections=Concat(G(V("formState"), "/sections"),
                List(Merge(V("chosen"), R(startBar=Z("sub", I("/bars"), V("remaining"))))))))
        form = Fold(Range(C(0), I("/bars")), R(remaining=I("/bars"), previous=C(initial), mask=C(0), sections=C([])),
                    T(Q("gt", G(V("formState"), "/remaining"), C(0)), choose_section, V("formState")),
                    name="sectionIndex", accumulator="formState")
        # Native rhythmic reachability prevents a random duration choice from
        # stranding the last fraction of a section. No duration is invented.
        beats = era["metre"]["beatsPerBar"]
        scale = era["pitch"]["scale"]
        if type(beats) is not int or beats <= 0 or not scale or any(type(pitch) is not int for pitch in scale):
            fail("invalid_musical_grammar", "Artist metre and pitch grammar must be native discrete values")
        for name in names:
            state = states[name]
            rhythms = state.get("rhythms", era["rhythms"])
            intervals = state.get("intervals", era["pitch"]["intervals"])
            for choice in [*rhythms, *intervals]:
                if type(choice["weight"]) is not int or choice["weight"] <= 0 or type(choice["value"]) is not int:
                    fail("invalid_music_distribution", "Artist distributions require explicit positive integer sampling mass")
            if any(choice["value"] <= 0 for choice in rhythms):
                fail("invalid_music_duration", "Artist native rhythm durations must be positive ticks")
        pitch_of = lambda degree: Z("add", I("/tonic"), Z("add",
            Z("mul", C(12), Z("div", Z("sub", degree, Z("rem", degree, C(len(scale)))), C(len(scale)))),
            At(C(scale), Z("rem", degree, C(len(scale))))))
        rhythm_rows = {name: states[name].get("rhythms", era["rhythms"]) for name in names}
        interval_rows = {name: states[name].get("intervals", era["pitch"]["intervals"]) for name in names}
        rhythm_reachable = Fold(Range(C(0), Z("add", V("length"), C(1))), C([]),
            Concat(V("reachable"), List(T(Q("eq", V("tick"), C(0)), C(True), Q("gt", Len(Filter(V("rhythms"),
                Both(Q("le", G(V("choice"), "/value"), V("tick")),
                     At(V("reachable"), Z("sub", V("tick"), G(V("choice"), "/value")))), "choice")), C(0))))),
            name="tick", accumulator="reachable")
        interval_degree = Z("add", G(V("noteState"), "/degree"), G(V("choice"), "/value"))
        valid_intervals = Filter(V("intervals"), Both(Q("ge", pitch_of(interval_degree), C(era["pitch"]["minimum"])),
            Q("le", pitch_of(interval_degree), C(era["pitch"]["maximum"]))), "choice")
        valid_rhythms = Filter(V("rhythms"), Both(Q("le", G(V("choice"), "/value"), V("remainingTicks")),
            At(V("rhythmTable"), Z("sub", V("remainingTicks"), G(V("choice"), "/value")))), "choice")
        note_step = L([
            ("remainingTicks", Z("sub", V("length"), G(V("noteState"), "/elapsed"))),
            ("step", Call("weighted", valid_intervals, R(seed=I("/seed"), section=G(V("section"), "/startBar"), note=V("noteIndex"), choice=C("pitch")))),
            ("duration", Call("weighted", valid_rhythms, R(seed=I("/seed"), section=G(V("section"), "/startBar"), note=V("noteIndex"), choice=C("rhythm")))),
            ("degree", Z("add", G(V("noteState"), "/degree"), V("step")))],
            R(elapsed=Z("add", G(V("noteState"), "/elapsed"), V("duration")), degree=V("degree"),
              events=Concat(G(V("noteState"), "/events"), List(R(role=C("melody"), pitch=pitch_of(V("degree")),
                startTick=Z("add", V("start"), G(V("noteState"), "/elapsed")), durationTicks=V("duration"),
                velocity=C(era.get("velocity", 0.75)), articulation=G(V("state"), "/articulation", C("legato")), section=G(V("section"), "/state"))))))
        notes = Fold(Range(C(0), V("length")), R(elapsed=C(0), degree=G(V("score"), "/degree"), events=G(V("score"), "/events")),
            T(Q("lt", G(V("noteState"), "/elapsed"), V("length")), note_step, V("noteState")), name="noteIndex", accumulator="noteState")
        score = Fold(G(V("form"), "/sections"), R(degree=C(0), events=C([])), L([
            ("state", At(C(states), G(V("section"), "/state"))),
            ("rhythms", At(C(rhythm_rows), G(V("section"), "/state"))),
            ("intervals", At(C(interval_rows), G(V("section"), "/state"))),
            ("length", Z("mul", Z("mul", G(V("section"), "/bars"), C(beats)), I("/ticksPerBeat"))),
            ("start", Z("mul", Z("mul", G(V("section"), "/startBar"), C(beats)), I("/ticksPerBeat"))),
            ("rhythmTable", rhythm_reachable)], Require(At(V("rhythmTable"), V("length")), notes, "Artist-rhythmic-section-closure")),
            name="section", accumulator="score")
        body = L([("table", table)], Require(At(At(V("table"), I("/bars")), C(initial * mask_count)),
            L([("form", form), ("score", score)], R(era=C(era_id), sections=G(V("form"), "/sections"),
                events=G(V("score"), "/events"), ticksPerBeat=I("/ticksPerBeat"), metre=C(era["metre"]),
                arrangement=C(era["arrangement"]), signalChains=C(era["signalChains"]),
                seed=I("/seed"), sourceFingerprints=C(artist.get("sourceFingerprints", [])),
                acceptance=C("requires-independent-originality-musical-and-acoustic-verification"))), "Artist-form-and-obligation-feasibility"))
        body = Require(Both(Q("gt", I("/bars"), C(0)), Q("gt", I("/ticksPerBeat"), C(0))), body, "positive-musical-time-domain")
        entry = T(Q("eq", I("/era"), C(era_id)), body, entry)
    return Program(entry, functions)


def taxonomy_order(taxonomy, *, scenery=False):
    families = keyed(taxonomy["families"])
    def extras(scope, known):
        return sorted((name for name, value in families.items() if value["scope"] == scope and name not in known),
                      key=lambda name: (families[name].get("order", math.inf), name))
    result = []
    if not scenery:
        for name in SUBJECT_ORDER:
            if name == "SA":
                result.extend(extras("subject", set(SUBJECT_ORDER) | {"EA"}))
            if name in families:
                result.append(name)
            if name == "ET" and "EA" in families:
                result.append("EA")
    primary = SCENERY_ORDER if scenery else IMAGE_ORDER
    result.extend(name for name in primary if name in families)
    result.extend(extras("image", set(primary)))
    if len(result) != len(set(result)):
        fail("invalid_order", "Canonical taxonomy traversal repeats a family")
    return result


def compile_taxonomy(taxonomy):
    families = keyed(taxonomy["families"])
    order = T(G(I(), "/sceneryOnly", C(False)), C(taxonomy_order(taxonomy, scenery=True)), C(taxonomy_order(taxonomy)))
    row = L([("family", At(C(families), V("familyID"))),
             ("observation", T(Q("in", V("familyID"), {"op": "keys", "value": I("/observations")}),
                               At(I("/observations"), V("familyID")), C({"status": "missing-evidence"})))],
        Require(Either(Q("ne", G(V("family"), "/scope"), C("subject")),
                       Q("eq", G(V("observation"), "/status"), C("missing-evidence")),
                       Q("eq", G(V("observation"), "/subject", C(None)), I("/subject"))),
            R(family=V("familyID"), authority=V("family"), observation=V("observation"), subject=I("/subject")), "no-cross-subject-evidence-leakage"))
    return Program(R(rows=Map(order, row, "familyID"), canonicalFactsAssertedVisible=C(False),
                     subject=I("/subject"), state=C("traversed")))


def compile_taxonomy_page(taxonomy):
    # Canonical semantic-map cursors pin revision, query plan and lease. The
    # program owns the query and never loads all Character comparison graphs.
    request = R(operation=C("scan"), kind=C("objects"), revision=I("/revision"),
                cursor=G(I(), "/cursor", C(None)), limit=I("/limit"),
                filter=C({"op": "eq", "left": {"path": "/type"}, "right": {"literal": "taxonomy:candidate"}}))
    body = L([("page", {"op": "native.query", "request": request})],
        R(entries=Map(G(V("page"), "/records"), Merge(G(V("item"), "/payload"), R(object=G(V("item"), "/id")))),
          next_cursor=G(V("page"), "/next"), revision=G(V("page"), "/revision"), complete=G(V("page"), "/complete"),
          count=C(taxonomy["candidateObjects"]["count"]), canonical_order=C(True)))
    return Program(Require(Q("gt", I("/limit"), C(0)), body, "valid-canonical-page"))


def compile_taxonomy_compare(taxonomy):
    """Evidence-preserving page comparison with explicit per-family unknowns."""
    families = [name for name in taxonomy_order(taxonomy) if taxonomy["families"][name]["scope"] == "subject"]
    row = L([
        ("observed", T(Q("in", V("family"), {"op": "keys", "value": I("/observations")}), At(I("/observations"), V("family")), C({"status": "missing-evidence"}))),
        ("canonical", T(Q("in", V("family"), {"op": "keys", "value": G(V("candidate"), "/attributes", C({}))}),
                        At(G(V("candidate"), "/attributes"), V("family")), C({"status": "unknown"})))],
        Require(Either(Q("eq", G(V("observed"), "/status"), C("missing-evidence")),
                       Q("eq", G(V("observed"), "/subject", C(None)), I("/subject"))),
            R(family=V("family"), observed=V("observed"), canonical=V("canonical"),
              state=T(Both(Q("eq", G(V("observed"), "/status"), C("accepted")),
                           Q("eq", G(V("canonical"), "/status"), C("known"))),
                      T(Q("gt", Len(Filter(G(V("observed"), "/values"), Q("in", V("item"), G(V("canonical"), "/values")))), C(0)),
                        C("supported-alternative"), C("unresolved-disagreement")), C("unknown-preserved"))), "no-cross-subject-comparison"))
    return Program(R(subject=I("/subject"), candidates=Map(I("/candidates"),
        R(identity=G(V("candidate"), "/identity"), character=G(V("candidate"), "/character", C(None)),
          evidence=Map(C(families), row, "family"), state=C("possible"), graphComparisonRequired=C(True)), "candidate"),
        eliminated=C([]), identity=C(None), completion=C("page-comparison"),
        unknownKnowledgeDoesNotEliminate=C(True)))


def fit_periodic_observations(observations, *, period, order, regularization, budget):
    """Fit actual cyclic native tracks, retaining residuals and source support."""
    import numpy as np
    numerator, denominator = period
    if min(numerator, denominator) <= 0 or type(order) is not int or order <= 0 or regularization < 0:
        fail("invalid_fit", "Cyclic fitting domain is invalid")
    visible = [row for row in observations if row.get("status") == "observed"]
    if not visible or len(visible) < 1 + 2 * order:
        fail("underdetermined", "Actual cyclic observations do not constrain the requested native basis")
    dimensions = len(visible[0]["value"])
    if any(len(row["value"]) != dimensions or not row.get("evidence") for row in visible):
        fail("invalid_observation", "Cyclic observations require consistent dimensions and evidence")
    duration = numerator / denominator
    times = np.asarray([finite(row["time"]) for row in visible], dtype=np.float64)
    weights = np.asarray([1 / finite(row["sigma"]) ** 2 for row in visible], dtype=np.float64)
    if not np.isfinite(weights).all() or (weights <= 0).any():
        fail("invalid_observation", "Cyclic observation uncertainty must be positive")
    design = np.stack([np.ones_like(times), *[value for k in range(1, order + 1)
        for value in (np.sin(math.tau * k * times / duration), np.cos(math.tau * k * times / duration))]], axis=1)
    target = np.asarray([[finite(v) for v in row["value"]] for row in visible], dtype=np.float64)
    budget.charge(work=len(visible) * (1 + 2 * order) ** 2 * dimensions,
                  reserve=design.nbytes + target.nbytes + weights.nbytes)
    try:
        root_weight = np.sqrt(weights)[:, None]
        weighted = design * root_weight
        penalty = np.diag([0, *[float(k**4) for k in range(1, order + 1) for _ in range(2)]]) * regularization
        information = weighted.T @ weighted + penalty
        coefficients = np.linalg.solve(information, weighted.T @ (target * root_weight))
        residual = design @ coefficients - target
        if not np.isfinite(coefficients).all():
            fail("numeric_failure", "Cyclic fit produced nonfinite field coefficients")
        return {"basis": "harmonic", "period": list(period), "offset": coefficients[0].tolist(),
                "harmonics": [{"order": k, "sin": coefficients[2*k-1].tolist(), "cos": coefficients[2*k].tolist()} for k in range(1, order + 1)],
                "fit": {"residuals": residual.tolist(), "information": information.tolist(), "regularization": regularization,
                        "evidence": [row["evidence"] for row in visible], "heldoutValidation": "required"}}
    finally:
        budget.release(design.nbytes + target.nbytes + weights.nbytes)


def fit_artist_observations(examples, *, budget):
    """Acquire native musical distributions from attributed scores and stems.

    Full source sections and transitions remain distinct; no style or era is
    silently averaged with another. This is one analytic acquisition path, used
    together with the owned learned perceptual and generative programs.
    """
    from collections import Counter, defaultdict
    eras = defaultdict(list)
    for example in examples:
        if not example.get("source") or not example.get("audio") or not example.get("events") or not example.get("sections"):
            fail("incomplete_music_evidence", "Artist acquisition requires actual audio, score, section and source alignment")
        eras[example["era"]].append(example)
    acquired = {}
    for era, sources in sorted(eras.items()):
        durations, transitions, rhythms, intervals = defaultdict(Counter), defaultdict(Counter), Counter(), Counter()
        starts, ends, pitches, functions = Counter(), Counter(), [], defaultdict(set)
        metre = sources[0]["metre"]
        for example in sources:
            if example["metre"] != metre:
                fail("scope_partition_required", "Incompatible metres require distinct native Artist subgrammars", era=era)
            sections = example["sections"]
            starts[sections[0]["function"]] += 1
            ends[sections[-1]["function"]] += 1
            for section in sections:
                durations[section["function"]][section["bars"]] += 1
                functions[section["function"]].update(section.get("roles", ()))
            for a, b in zip(sections, sections[1:]):
                transitions[a["function"]][b["function"]] += 1
            melody = sorted((event for event in example["events"] if event["role"] == "melody"), key=lambda event: event["startTick"])
            for event in melody:
                rhythms[event["durationTicks"]] += 1
                pitches.append(event["pitch"])
            for a, b in zip(melody, melody[1:]):
                # Scale-degree annotations are native evidence; semitone
                # intervals are never silently relabelled as scale steps.
                intervals[b["degree"] - a["degree"]] += 1
            budget.charge(work=len(example["events"]) + len(sections))
        if not pitches or not intervals:
            fail("insufficient_music_evidence", "Artist melodic distributions are unconstrained", era=era)
        acquired[era] = {"form": {"states": {name: {"id": name, "durations": sorted(values),
            "next": sorted(transitions[name]), "functions": sorted(functions[name])} for name, values in durations.items()},
            "startStates": sorted(starts), "endStates": sorted(ends), "requiredFunctions": []},
            "metre": metre, "rhythms": [{"value": value, "weight": count} for value, count in sorted(rhythms.items())],
            "pitch": {"minimum": min(pitches), "maximum": max(pitches), "scale": sources[0]["scale"],
                      "intervals": [{"value": value, "weight": count} for value, count in sorted(intervals.items())]},
            "evidence": [source["source"] for source in sources], "acquisitionState": "fitted-analytic-grammar"}
    return acquired


def _validate_program(program, allowed_references):
    if program.get("schema") == "asterion.program/1":
        if not isinstance(program.get("body"), dict) or not isinstance(program.get("functions", {}), dict):
            fail("invalid_owned_program", "Native operation has no actual executable term body")
        allowed = {"input", "const", "var", "let", "if", "array", "record", "object", "entries", "get", "at", "map", "filter", "fold",
                   "call", "native.query", "native.invoke", "arithmetic", "integer", "compare", "and", "or", "not", "assert", "match", "rewrite",
                   "patch", "length", "keys", "normalize", "digest", "concat", "sort", "unique", "merge", "range"}
        stack = [program["body"], *[function["body"] for function in program.get("functions", {}).values()]]
        while stack:
            value = stack.pop()
            if not isinstance(value, dict):
                continue
            if "op" in value:
                if value["op"] not in allowed:
                    fail("invalid_owned_program", "Native operation contains an unknown generic instruction", operation=value["op"])
                if value["op"] == "const":
                    continue
            for child in value.values():
                if isinstance(child, dict):
                    stack.append(child)
                elif isinstance(child, list):
                    stack.extend(item for item in child if isinstance(item, dict))
    elif program.get("version") == 1 and program.get("origin") == "asterion-developed":
        if not program.get("nodes") or not program.get("outputs"):
            fail("invalid_owned_program", "Learned native program has no actual topology")
        for parameter in program.get("parameters", {}).values():
            if not parameter.get("chunks") or any(chunk["chunk"] not in allowed_references for chunk in parameter["chunks"]):
                fail("unacquired", "Knowledge learned closure lacks its actual owned parameter chunks")
    else:
        fail("invalid_owned_program", "Unknown native operator representation")


class E09KnowledgeAcquirer:
    """Bind the actual owned E09 inference path to bounded native record schemas."""
    def __init__(self, bundle, tokenizer, policy, schemas, validator):
        self.bundle, self.tokenizer, self.policy = bundle, tokenizer, policy
        self.schemas, self.validator = dict(schemas), validator

    def __call__(self, item, evidence, context, budget):
        from .owned.resolver import infer_knowledge
        if item.derivative not in self.schemas:
            fail("unavailable_contract", "The owned acquirer lacks this derivative's native decoding contract", derivative=item.derivative)
        request = {"derivative": item.derivative, "identity": item.identity, "mode": item.mode,
                   "evidence": evidence, "objective": dict(item.objective), "seed": item.seed}
        result = infer_knowledge(self.bundle, context, request, self.schemas[item.derivative], self.tokenizer,
                                 self.policy, native_validator=self.validator)
        return result["operational_native_state"]


class KnowledgeProvider:
    """Construct an independent K01–K07 native file through ordinary E09 work."""
    def __init__(self, derivative, evidence_resolver, *, acquirer=None, namespace_resolver=None, representation_producers=None,
                 resolver=None, representation_resolver=None):
        if derivative not in KNOWLEDGE:
            fail("invalid_provider", "Unknown Knowledge derivative")
        self.derivative, self.evidence_resolver = derivative, evidence_resolver
        self.acquirer = acquirer
        self.namespace_resolver = namespace_resolver or (lambda item: item.objective["namespace"])
        self.representation_producers = dict(representation_producers or {})
        self.resolver = resolver
        self.representation_resolver = representation_resolver

    def _checked_representation(self, descriptor, item, context, budget):
        descriptor = deepcopy(descriptor)
        if not descriptor.get("path"):
            return descriptor
        # A model-produced string is never filesystem authority. Native producer
        # handles may be resolved by a separately scoped host capability; otherwise
        # only an exact already-authorized evidence manifest path is accepted.
        if self.representation_resolver is not None:
            return self.representation_resolver(descriptor, item, context, budget)
        manifests = getattr(self.evidence_resolver, "manifests", {})
        resolved = Path(descriptor["path"]).resolve()
        for root in item.evidence_roots:
            manifest = manifests.get(root)
            if manifest and Path(manifest["path"]).resolve() == resolved and manifest["sha256"] == descriptor.get("sha256"):
                self.evidence_resolver.authorize(item.grant, manifest, "knowledge-construction")
                if manifest["bytes"] != descriptor.get("bytes"):
                    fail("corrupt_representation", "Authorized representation extent changed")
                return descriptor
        fail("permission_denied", "A representation path has no explicit evidence or native resource capability")

    def _proposal(self, item, evidence, context, budget):
        candidates = [record["native"] for record in evidence if record.get("native", {}).get("derivative") == item.derivative]
        if "native_knowledge" in item.objective:
            if item.mode != "original":
                fail("unsupported_canonical_fact", "Reconstruction cannot treat an objective as canonical source evidence")
            candidates.append(item.objective["native_knowledge"])
        unique = {digest(candidate): candidate for candidate in candidates}
        if len(unique) == 1:
            proposal = deepcopy(next(iter(unique.values())))
        elif self.acquirer is not None:
            proposal = self.acquirer(item, evidence, context, budget)
        else:
            fail("unavailable_dependency", "Knowledge construction needs an acquired owned E09 native reasoning closure",
                 derivative=item.derivative, source_alternatives=len(unique))
        if proposal.get("derivative") != item.derivative or not isinstance(proposal.get("knowledge"), dict):
            fail("invalid_acquisition", "Owned inference did not produce the requested actual native domain state")
        actual_roots = set(item.evidence_roots)
        for assertion in proposal.get("assertions", ()):
            status = assertion.get("status")
            if status not in ("supported", "authored", "unknown", "conflicted", "inapplicable"):
                fail("invalid_epistemic_state", "Knowledge assertion has no honest support state")
            if status == "supported" and (not assertion.get("evidence") or not set(assertion["evidence"]) <= actual_roots):
                fail("unsupported_canonical_fact", "An assertion claims evidence outside this construction's pinned sources")
            if status == "authored" and item.mode != "original":
                fail("unsupported_canonical_fact", "An original invention cannot silently become reconstruction truth")
        return proposal

    def _represent(self, label, descriptors, item, knowledge, context, budget):
        if label in descriptors:
            return self._checked_representation(descriptors[label], item, context, budget)
        binding = self.representation_producers.get(label) or self.representation_producers.get(label.split("/")[0])
        if binding is None:
            fail("unavailable_dependency", "A required independent native representation has no bound owned producer", representation=label)
        contract = binding["contract"]
        request = {"identity": item.identity, "role": label, "knowledge": knowledge, "seed": item.seed,
                   "mode": item.mode, "protected": item.objective.get("protected", {}), "evidence": list(item.evidence_roots)}
        outputs = context.invoke(contract, {binding.get("input_role", "request"): request})
        result = outputs[binding.get("output_role", "representation")]
        if not isinstance(result, dict) or not any(key in result for key in ("native", "path", "bytesData")):
            fail("unmaterialized_representation", "Owned producer returned no actual native representation", representation=label)
        result = self._checked_representation(result, item, context, budget)
        descriptors[label] = result
        return result

    def _owned_programs(self, assembly, proposal):
        for blob in proposal.get("owned_blobs", ()):
            raw = bytes(blob["bytes"])
            if sha256(raw).hexdigest() != blob["sha256"]:
                fail("corrupt_closure", "Acquired Knowledge program/parameter chunk changed")
            reference = assembly.bytes(raw, kind=blob.get("kind", 6))
            if blob.get("nativeChunk") and reference["chunk"] != blob["nativeChunk"]:
                fail("corrupt_closure", "Acquired native chunk identity differs from actual bytes")
        for specification in proposal.get("programs", ()):
            _validate_program(specification["program"], assembly.owned_roots)
            assembly.program(specification["name"], specification["program"], specification["contract"],
                             dependencies=specification.get("dependencies", ()), effects=specification.get("effects", ()),
                             creative=specification.get("mode") == "creative")

    def construct(self, item, context, budget):
        if item.derivative != self.derivative:
            fail("invalid_provider", "Knowledge provider and WorkItem derivative differ")
        evidence = self.evidence_resolver(item.evidence_roots, item.grant, budget)
        proposal = self._proposal(item, evidence, context, budget)
        assembly = Assembly(item, budget, self.namespace_resolver(item))
        assembly.uncertainty.extend(deepcopy(proposal.get("uncertainty", ())))
        assembly.uncertainty.extend({"assertion": row["id"], "state": row["status"], "evidence": row.get("evidence", [])}
                                    for row in proposal.get("assertions", ()) if row["status"] in ("unknown", "conflicted"))
        for record in evidence:
            assembly.object("evidence/" + record["root"], "evidence:source", {"pin": source_pin(record),
                "sha256": record["sha256"], "mime": record["mime"], "use": "construction-evidence"}, evidence=[record["root"]])
        self._owned_programs(assembly, proposal)
        knowledge = deepcopy(proposal["knowledge"])
        knowledge["authority"] = item.authority
        descriptors = keyed(proposal.get("representations", {}))
        builder = getattr(self, "_" + DOMAIN[self.derivative])
        builder(assembly, knowledge, descriptors, item, evidence, context, budget)
        for row in proposal.get("assertions", ()):
            assembly.record("assertions", "assertion/" + row["id"], row.get("type", "knowledge:assertion"), row, evidence=row.get("evidence", ()))
        for row in proposal.get("relations", ()):
            assembly.record("relations", "relation/" + row["id"], row["type"], row, evidence=row.get("evidence", ()))
        assembly.data[DOMAIN[self.derivative]] = knowledge
        native = assembly.finish()
        native["profile_id"] = assembly.identity("asterion.profile")
        if self.derivative != "K07":
            resolver = self.resolver(item, native, context) if callable(self.resolver) else deepcopy(self.resolver)
            if not resolver or not resolver.get("owned_model"):
                fail("unacquired", "Human-facing Knowledge requires its actual file-owned acquired request resolver", derivative=self.derivative)
            fields = {}
            for name, declaration in knowledge.get("editableFields", {}).items():
                pointer = declaration["pointer"]
                current = at_pointer(knowledge, pointer)
                if declaration["authority"] != item.authority:
                    fail("foreign_authority", "Conversational edit metadata crosses independent Knowledge authority", field=name)
                fields[name] = {**declaration, "kind": "objects", "id": native["profile_id"],
                    "pointer": "/payload/data/" + DOMAIN[self.derivative] + pointer, "current": current}
            resolver["catalog"] = {**resolver.get("catalog", {}), "namespace": native["namespace"],
                "records": {kind: [{"id": identity, "type": row["type"], "queryable": True} for identity, row in records.items()]
                            for kind, records in native["records"].items()}, "editable_fields": fields,
                "permitted_effects": sorted({effect for row in fields.values() for effect in row["effects"]}),
                "protected": item.objective.get("protected", {}), "retention": item.objective["retention"],
                "query_limit": item.objective.get("query_limit", 128), "max_query_depth": item.objective.get("max_query_depth", 8),
                "max_patch_changes": item.objective.get("max_patch_changes", 64),
                "traversal_roles": sorted({row["payload"].get("role", row["type"]) for row in native["records"]["relations"].values()}),
                "creative_operations": deepcopy(knowledge.get("creativeOperations", {}))}
            native["resolver"] = resolver
        return {"derivative": self.derivative, "native": native, "evidence": list(item.evidence_roots),
                "uncertainty": native["uncertainty"], "status": "constructed-native-candidate",
                "admission": "requires-independent-complete-profile-and-quality-witnesses"}

    def repair(self, candidate, counterexamples, item, context, budget):
        if not counterexamples or any(not row.get("independently_reproduced") or not row.get("source_hash") for row in counterexamples):
            fail("unavailable_evidence", "Knowledge correction requires independently reproduced counterexamples")
        objective = {**item.objective, "counterexamples": deepcopy(counterexamples),
                     "identities": candidate["native"]["identities"], "previous_native_state": candidate["native"]["data"]}
        return self.construct(WorkItem(item.identity, item.derivative, item.mode, item.expected_revision,
            tuple(dict.fromkeys((*item.evidence_roots, *(row["source_hash"] for row in counterexamples)))),
            item.authority, item.grant, item.obligations, objective, item.seed), context, budget)

    def _character(self, assembly, character, descriptors, item, evidence, context, budget):
        identity = character["identity"]
        if identity.get("canonicalForm") != item.identity:
            fail("identity_scope", "Character construction must target one exact canonical identity/form")
        features = keyed(character["features"])
        feature_ids = {name: assembly.identity("character/feature/" + name) for name in features}
        def rebind_features(value, *, field=None):
            if isinstance(value, list):
                return [rebind_features(child, field=field) for child in value]
            if isinstance(value, dict):
                return {key: rebind_features(child, field=key) for key, child in value.items()}
            if isinstance(value, str) and field in ("feature", "featureId", "parentFeature", "anchorFeature", "protectedFeatures"):
                return feature_ids.get(value, value)
            return value
        for label in list(descriptors):
            descriptors[label] = rebind_features(descriptors[label])
        for name, feature in features.items():
            if not feature.get("role") or not feature.get("native"):
                fail("incomplete_character_feature", "Character feature lacks actual role-specific native knowledge", feature=name)
            assembly.object("character/feature/" + name, "character:feature", {**feature, "canonicalLabel": name},
                            evidence=feature.get("evidence", ()))
        character["features"] = {feature_ids[name]: {**feature, "id": feature_ids[name], "canonicalLabel": name} for name, feature in features.items()}
        representations = {}
        for label, role in (("model", "character.model"), ("canonical", "character.canonical"), ("clinical", "character.clinical")):
            descriptor = self._represent(label, descriptors, item, character, context, budget)
            if label != "model" and (not descriptor.get("palette") or not descriptor.get("legend")):
                fail("incomplete_illustration", "Every independent Character illustration requires its actual palette and legend", role=role)
            representations[label] = assembly.asset("character/" + label, descriptor, role=role)
        if not character.get("detailRoles"):
            fail("incomplete_character", "Character native detail knowledge is absent")
        for name in character["detailRoles"]:
            descriptor = self._represent("detail/" + name, descriptors, item, character, context, budget)
            if not descriptor.get("palette") or not descriptor.get("legend"):
                fail("incomplete_illustration", "A Character detail plate lacks its native palette/legend", detail=name)
            representations["detail/" + name] = assembly.asset("character/detail/" + name, descriptor, role="character.details")
        for kind in ("clothing", "weapons", "equipment"):
            for name, asset in keyed(character.get(kind, {})).items():
                two = self._represent(f"{kind}/{name}/2d", descriptors, item, character, context, budget)
                three = self._represent(f"{kind}/{name}/3d", descriptors, item, character, context, budget)
                if not two.get("palette") or not two.get("legend") or asset.get("independentConsumption") is not True:
                    fail("incomplete_independent_asset", "Outfit/weapon/equipment must retain independent native consumption and 2D palette")
                two_id = assembly.asset(f"character/{kind}/{name}/2d", two)
                three_id = assembly.asset(f"character/{kind}/{name}/3d", three)
                asset["representations"] = {"2d": two_id, "3d": three_id}
                representations[f"{kind}/{name}"] = assembly.object(f"character/{kind}/{name}", "character:independent-asset", asset, role="character." + kind)
        voice = character["voice"]
        if not voice.get("samples") or not voice.get("mechanisms"):
            fail("unacquired_voice", "Character identity requires actual playable voice and owned reusable vocal intelligence")
        for name in voice["samples"]:
            descriptor = self._represent("voice/" + name, descriptors, item, character, context, budget)
            if not descriptor.get("mime", "").startswith("audio/"):
                fail("invalid_voice_sample", "Character voice example is not independently playable audio")
            assembly.asset("character/voice/" + name, descriptor, role="character.voice.samples")
        for name in voice["mechanisms"]:
            if name not in assembly.operations:
                fail("unacquired_voice", "Character lacks actual owned vocal mechanism", operation=name)
            assembly.content.setdefault("character.voice.mechanisms", []).append(assembly.operations[name])
        identity["voice"] = voice
        identity["representations"] = representations
        assembly.object("character/identity", "character:identity", identity, role="character.identity", evidence=item.evidence_roots)
        for edge in character["correspondences"]:
            if edge["representation"] not in representations:
                fail("unavailable_correspondence", "Character correspondence does not resolve an independent native representation")
            edge["representation"] = representations[edge["representation"]]
            edge["feature"] = feature_ids.get(edge["feature"], edge["feature"])
            if edge["feature"] not in character["features"] or not edge.get("locator") or not edge.get("evidence"):
                fail("unsupported_correspondence", "Character semantic link lacks actual feature locator and support")
            assembly.record("relations", "character/correspondence/" + digest(edge), "character:semantic-correspondence",
                {"ports": {"feature": edge["feature"], "representation": edge["representation"]},
                 "locator": edge["locator"], "frame": edge.get("frame"), "tolerance": edge.get("tolerance"),
                 "visibility": edge.get("visibility"), "scope": edge.get("scope")}, evidence=edge["evidence"])
        graph = character["graph"]
        nodes = keyed(graph["nodes"])
        graph["nodes"] = {feature_ids.get(name, name): {**rebind_features(node), "id": feature_ids.get(name, name)} for name, node in nodes.items()}
        graph["relations"] = {name: {**relation, "ports": {role: feature_ids.get(target, target) for role, target in relation["ports"].items()}}
                              for name, relation in keyed(graph["relations"]).items()}
        character["representations"] = representations
        assembly.program("character.correspondence", compile_correspondence(character),
                         ordinary_contract("character", "correspondence", ["feature"], ["correspondences"]), dependencies=representations.values())

    def _methodology(self, assembly, method, descriptors, item, evidence, context, budget):
        source = next((record for record in evidence if record.get("role") == "canonical-concept-taxonomy"), None)
        if source is not None:
            source_taxonomy = parse_concept_source(source["text"], source_pin(source))
            actual_entries = keyed(method["taxonomy"]["entries"])
            if set(actual_entries) != set(source_taxonomy["entries"]):
                fail("incomplete_local_taxonomy", "Operational Methodology must cover every canonical source leaf")
            for identity, entry in actual_entries.items():
                entry["sourceBody"] = source_taxonomy["entries"][identity]["sourceBody"]
                entry["source"] = source_pin(source)
            method["taxonomy"] = {**source_taxonomy, "entries": actual_entries}
        validate_taxonomy(method["taxonomy"])
        for identity, entry in method["taxonomy"]["entries"].items():
            if not entry.get("fragment") or not entry.get("constructionOperations"):
                fail("unacquired_concept", "A Methodology leaf has no operative body-materialization knowledge", leaf=identity)
            if any(name not in assembly.operations for name in entry["constructionOperations"]):
                fail("unacquired_concept", "A Methodology leaf references absent owned construction intelligence", leaf=identity)
        if "methodology.construct" not in assembly.operations:
            if not method.get("symbolicProductions"):
                fail("unacquired_methodology", "Methodology lacks actual higher-order construction productions")
            program = Program({"op": "rewrite", "value": I("/state"), "rules": C(method["symbolicProductions"]),
                               "maxPasses": method["maximumRewritePasses"]})
            assembly.program("methodology.construct", program, ordinary_contract("methodology", "construct", ["state"], ["native"]), creative=True)
        assembly.program("methodology.select", compile_selection(method), ordinary_contract("methodology", "select", ["selections", "count", "seed"], ["candidates"]), creative=True)
        assembly.program("methodology.controls", compile_controls(method["controls"]), ordinary_contract("methodology", "controls", ["control", "score"], ["value"]))
        purpose = {**method["purpose"], "actions": {"Use methodology": "methodology.construct"}}
        assembly.object("methodology/purpose", "methodology:purpose", purpose, role="methodology.purpose")
        for identity, rule in keyed(method["rules"]).items():
            if len(rule.get("jointConcepts", ())) > 1 and not rule.get("nonfactorizationEvidence"):
                fail("unsupported_higher_order_claim", "Joint construction must identify its actual coupled structural witness", rule=identity)
            assembly.object("methodology/rule/" + identity, "methodology:production", {**rule,
                "mechanism": assembly.operations["methodology.construct"], "actions": {"Construct": "methodology.construct"}}, role="methodology.rules")
        assembly.object("methodology/controls", "methodology:controls", {"controls": method["controls"], "actions": {"Apply controls": "methodology.controls"}}, role="methodology.controls")
        assembly.object("methodology/taxonomy", "methodology:taxonomy", {**method["taxonomy"], "actions": {"Resolve selection": "methodology.select"}}, role="methodology.taxonomy")
        assembly.object("methodology/laboratory", "methodology:laboratory", {"title": method["purpose"].get("title", "Construction"),
            "selectionPolicy": method["selectionPolicy"], "differentiation": method["differentiation"],
            "actions": {"Construct": "methodology.construct"}}, role="methodology.laboratory")
        for identity in method.get("experiments", ()):
            assembly.asset("methodology/experiment/" + identity, self._represent(identity, descriptors, item, method, context, budget), role="methodology.experiments")

    def _theme(self, assembly, theme, descriptors, item, evidence, context, budget):
        versions = keyed(theme["versions"])
        if not versions:
            fail("incomplete_theme", "Theme has no actual complete internal versions")
        version_ids = {}
        for identity, version in versions.items():
            version_ids[identity] = assembly.object("theme/version/" + identity, "theme:version", {
                "id": identity, "title": version["identity"]["title"], "identity": version["identity"],
                "sharedInheritance": version.get("inherits", "shared"), "delta": version.get("delta", {}),
                "actions": {"Open complete version": {"operation": "theme.resolve", "inputs": {"version": identity}}}}, role="theme.versions")
        for identity, version in versions.items():
            content = {"theme.versions": list(version_ids.values())}
            identity_id = assembly.object("theme/identity/" + identity, "theme:identity", version["identity"])
            content["theme.identity"] = [identity_id]
            plates = version["representations"]
            if not plates:
                fail("incomplete_theme", "Each Theme version needs complete independent visual works", version=identity)
            content["theme.representations"] = [assembly.asset("theme/representation/" + identity + "/" + label,
                self._represent("version/" + identity + "/" + label, descriptors, item, theme, context, budget)) for label in plates]
            content["theme.systems"], content["theme.relations"] = [], []
            systems = {**keyed(theme.get("systems", {})), **keyed(version.get("systems", {}))}
            for name, system in systems.items():
                if any(field not in system for field in ("requirements", "dependencies", "variation", "interaction", "verification")):
                    fail("incomplete_theme_system", "Theme contextual system lacks a required operational dimension", version=identity, system=name)
                content["theme.systems"].append(assembly.object(f"theme/system/{identity}/{name}", "theme:system", system))
            if not content["theme.systems"]:
                fail("incomplete_theme_system", "Theme version has no constitutive native systems", version=identity)
            relationships = {**keyed(theme.get("relations", {})), **keyed(version.get("relations", {}))}
            for name, relation in relationships.items():
                if not relation.get("ports") or not relation.get("type"):
                    fail("incomplete_theme_relation", "Theme relation is not bound to native typed participants")
                relation_id = assembly.object(f"theme/relation/{identity}/{name}", "theme:relation", relation)
                content["theme.relations"].append(relation_id)
                assembly.record("relations", f"theme/native-relation/{identity}/{name}", relation["type"], relation)
            for name in version.get("variationStudies", ()):
                content.setdefault("theme.variation", []).append(assembly.asset(f"theme/variation/{identity}/{name}",
                    self._represent(f"version/{identity}/variation/{name}", descriptors, item, theme, context, budget)))
            version["content"] = content
        theme["versions"] = versions
        resolved = resolve_theme(theme)
        default = theme.get("defaultVersion", next(iter(versions)))
        if default not in versions:
            fail("unknown_theme_version", "Default Theme version is absent")
        assembly.content.update(resolved[default]["content"])
        assembly.program("theme.resolve", compile_theme(theme), ordinary_contract("theme", "resolve", ["version"], ["native"]))

    def _studies(self, assembly, knowledge, descriptors, item, context, budget, domain, name):
        values = knowledge[name]
        if not values:
            fail("incomplete_studies", "Knowledge requires actual native studies and counterexamples", domain=domain, study=name)
        for identity, study in keyed(values).items():
            native = deepcopy(study)
            examples = study.get("examples", ())
            if not examples:
                fail("unmaterialized_study", "A study requires actual comparable native examples", study=identity)
            native["examples"] = []
            for example in examples:
                label = example["representation"] if isinstance(example, dict) else example
                descriptor = self._represent(label, descriptors, item, knowledge, context, budget)
                example_id = assembly.asset(f"{domain}/{name}/{identity}/{label}", descriptor)
                native["examples"].append({**(example if isinstance(example, dict) else {}), "object": example_id})
            assembly.object(f"{domain}/{name}/{identity}", f"{domain}:study", native, role=f"{domain}.{name}")

    def _style(self, assembly, style, descriptors, item, evidence, context, budget):
        assembly.object("style/identity", "style:identity", style["identity"], role="style.identity")
        if not style.get("illustrations"):
            fail("incomplete_style", "Art Style must contain actual independent complete illustrations")
        for name in style["illustrations"]:
            assembly.asset("style/illustration/" + name, self._represent(name, descriptors, item, style, context, budget), role="style.illustrations")
        rules = keyed(style["rules"])
        if not rules:
            fail("unacquired_style", "Art Style has no operative visual grammar")
        for name, rule in rules.items():
            if rule["kind"] == "owned-learned" and rule["mechanism"] not in assembly.operations:
                fail("unacquired_style", "Art Style learned operator is absent", rule=name)
            assembly.object("style/grammar/" + name, "style:grammar", {**rule, "actions": {"Apply grammar": "style.apply"}}, role="style.grammar")
        self._studies(assembly, style, descriptors, item, context, budget, "style", "studies")
        self._studies(assembly, style, descriptors, item, context, budget, "style", "variation")
        assembly.program("style.apply", compile_style(style), ordinary_contract("style", "apply", ["native"], ["native"]))

    def _artist(self, assembly, artist, descriptors, item, evidence, context, budget):
        if artist.get("scoreObservations"):
            fitted = fit_artist_observations(artist["scoreObservations"], budget=budget)
            for era, grammar in fitted.items():
                existing = artist["eras"].get(era)
                if existing is None:
                    fail("unscoped_artist_era", "Observed musical grammar has no explicitly scoped creative era", era=era)
                artist["eras"][era] = {**existing, **grammar, "arrangement": existing["arrangement"], "signalChains": existing["signalChains"]}
        assembly.object("artist/identity", "artist:identity", artist["identity"], role="artist.identity")
        for role, labels in (("artist.examples", artist["examples"]), ("artist.demonstrations", artist["demonstrations"])):
            if not labels:
                fail("incomplete_artist_audio", "Artist knowledge requires actual audible examples and demonstrations", role=role)
            for name in labels:
                descriptor = self._represent(name, descriptors, item, artist, context, budget)
                if not descriptor.get("mime", "").startswith("audio/"):
                    fail("incomplete_artist_audio", "Artist example must be independently playable audio", example=name)
                native = deepcopy(descriptor.get("native", {}))
                if descriptor.get("stems"):
                    native["stems"] = []
                    for stem in descriptor["stems"]:
                        stem_descriptor = self._represent(stem, descriptors, item, artist, context, budget)
                        stem_id = assembly.asset("artist/stem/" + name + "/" + stem, stem_descriptor)
                        native["stems"].append({"name": stem, "object": stem_id})
                assembly.asset("artist/audio/" + name, {**descriptor, "native": native}, role=role)
        for name, era in keyed(artist["eras"]).items():
            assembly.object("artist/grammar/" + name, "artist:musical-grammar", {**era, "id": name,
                "actions": {"Compose": {"operation": "artist.compose", "inputs": {"era": name}}}}, role="artist.grammar")
        self._studies(assembly, artist, descriptors, item, context, budget, "artist", "studies")
        self._studies(assembly, artist, descriptors, item, context, budget, "artist", "variation")
        if "artist.compose" not in assembly.operations:
            assembly.program("artist.compose", compile_artist(artist), ordinary_contract("artist", "compose", ["era", "bars", "tonic", "ticksPerBeat", "seed"], ["events"]), creative=True)

    def _motion(self, assembly, motion, descriptors, item, evidence, context, budget):
        drivers = keyed(motion["drivers"])
        if not drivers:
            fail("unacquired_motion", "Motion has no actual native time field")
        for identity, driver in drivers.items():
            if driver.get("observations"):
                fit = fit_periodic_observations(driver["observations"], period=driver["period"], order=driver["fitOrder"],
                    regularization=driver.get("regularization", 0), budget=budget)
                driver.update(fit)
            if driver.get("representation") not in ("native-2d", "native-3d", "appearance"):
                fail("incomplete_motion", "Motion driver must retain its actual native representation domain", driver=identity)
            assembly.object("motion/dynamics/" + identity, "motion:periodic-field", {**driver, "id": identity,
                "actions": {"Evaluate field": "motion.evaluate"}}, role="motion.dynamics")
        motion["drivers"] = drivers
        assembly.object("motion/identity", "motion:identity", motion["identity"], role="motion.identity")
        if len(motion["loops"]) < 2:
            fail("incomplete_motion_examples", "Motion requires multiple actual representative cyclic clips")
        for name in motion["loops"]:
            assembly.asset("motion/loop/" + name, self._represent(name, descriptors, item, motion, context, budget), role="motion.loops")
        for identity, interaction in keyed(motion["interactions"]).items():
            if not interaction.get("ports") or not interaction.get("type"):
                fail("incomplete_motion_interaction", "Motion interaction must name actual native region/field participants")
            assembly.object("motion/interaction/" + identity, "motion:interaction", interaction, role="motion.interactions")
            assembly.record("relations", "motion/relation/" + identity, interaction["type"], interaction)
        self._studies(assembly, motion, descriptors, item, context, budget, "motion", "variation")
        assembly.program("motion.evaluate", compile_motion(motion), ordinary_contract("motion", "evaluate", ["time"], ["drivers"]))

    def _taxonomy(self, assembly, taxonomy, descriptors, item, evidence, context, budget):
        families = keyed(taxonomy["families"])
        terms = keyed(taxonomy["terms"])
        for name, family in families.items():
            if family["scope"] not in ("subject", "image") or family.get("canonicalID", name) != name:
                fail("invalid_canonical_family", "Recognition family changed its canonical identity or scope", family=name)
            assembly.object("taxonomy/family/" + name, "taxonomy:family", family)
        for name, term in terms.items():
            if term["family"] not in families or term.get("canonicalID", name) != name:
                fail("invalid_canonical_term", "Recognition term changed identity or lost its native family", term=name)
            assembly.object("taxonomy/term/" + name, "taxonomy:term", term)
        candidates = keyed(taxonomy.pop("candidates"))
        for name, candidate in candidates.items():
            if candidate.get("identity", name) != name:
                fail("invalid_candidate_identity", "Taxonomy candidate identity changed")
            association = candidate.get("character")
            if association is not None and any(not association.get(key) for key in ("namespace", "revision", "object")):
                fail("unversioned_character_association", "Character association must pin an independent actual file revision")
            if candidate.get("comparisonSource") == "sheet":
                fail("discontinued_authority", "Recognition comparison authority must be a Character file")
            for family, attribute in candidate.get("attributes", {}).items():
                if family not in families:
                    fail("unknown_canonical_family", "Candidate attribute references an unadmitted family", family=family)
                if attribute.get("status") == "known" and not attribute.get("evidence"):
                    fail("unsupported_canonical_fact", "Canonical recognition attribute has no evidence")
                if any(value not in terms for value in attribute.get("values", ())):
                    fail("unknown_canonical_term", "Candidate attribute uses an unadmitted recognition term")
            assembly.object("taxonomy/candidate/" + name, "taxonomy:candidate", {**candidate, "identity": name,
                "revision": candidate.get("revision", item.expected_revision), "associationStatus": candidate.get("associationStatus", "unassociated")})
        taxonomy["families"], taxonomy["terms"] = families, terms
        taxonomy["candidateObjects"] = {"table": "objects", "nativeType": "taxonomy:candidate", "count": len(candidates),
                                        "index": "canonical-semantic-map", "graphAuthority": "independent-Character-files"}
        taxonomy["subjectOrder"] = taxonomy_order(taxonomy)
        taxonomy["sceneryOrder"] = taxonomy_order(taxonomy, scenery=True)
        assembly.program("taxonomy.traverse", compile_taxonomy(taxonomy), ordinary_contract("taxonomy", "traverse", ["subject", "observations"], ["rows"]))
        assembly.program("taxonomy.page", compile_taxonomy_page(taxonomy), ordinary_contract("taxonomy", "page", ["revision", "limit"], ["entries", "next_cursor"]))
        assembly.program("taxonomy.compare-page", compile_taxonomy_compare(taxonomy), ordinary_contract("taxonomy", "compare-page", ["subject", "observations", "candidates"], ["candidates"]))
        assembly.content.clear()


def providers(evidence_resolver, **options):
    return {derivative: KnowledgeProvider(derivative, evidence_resolver, **options) for derivative in sorted(KNOWLEDGE)}
