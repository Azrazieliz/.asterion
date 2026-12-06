"""Materialize owned intelligence into the actual neutral `.asterion` writer.

Candidate checkpoint directories are acquisition state, never final products.
This adapter transfers real native bytes/graphs/portable bodies/records to the
existing native host API. It does not create another container or service.
"""
from __future__ import annotations

from pathlib import Path
from hashlib import sha256
from copy import deepcopy
import json
import math
import uuid

from .contracts import OwnedFault, canonical, digest
from .bundle import read_record, hashlib_file, source_closure
from .portable import lower, lower_decoder, lower_context, lower_flow


def construct_digest(kind, data):
    domain = b"chunk/v1/" + int(kind).to_bytes(2, "little")
    return sha256(b"ASTERION\0SHA256\0" + len(domain).to_bytes(8, "little") + domain + len(data).to_bytes(8, "little") + data).hexdigest()


def _unsigned(value):
    result = bytearray()
    while True:
        byte = value & 127
        value >>= 7
        result.append(byte | (128 if value else 0))
        if not value:
            return bytes(result)


def _signed(value):
    result = bytearray()
    while True:
        byte = value & 127
        value >>= 7
        done = value == 0 and not byte & 64 or value == -1 and bool(byte & 64)
        result.append(byte | (0 if done else 128))
        if done:
            return bytes(result)


def _name(value):
    raw = value.encode("utf-8")
    return _unsigned(len(raw)) + raw


def native_dispatch_body(program_id, *, max_input_bytes, kernel="tensor.program"):
    """Emit a concrete Wasm Core closure binding an immutable graph identity.

    The body constructs a canonical CBOR generic-kernel request using its own graph ID
    and the caller's first native input. It cannot replace the graph through the
    input. Generic host execution obtains all weights from the pinned file.
    """
    if not 0 < max_input_bytes < 2**31 - 1024:
        raise OwnedFault("invalid_budget", "Portable input extent")
    if kernel not in ("tensor.program", "tensor.flow", "native.program", "sequence.encode", "sequence.decode", "media.encode", "media.decode"):
        raise OwnedFault("unsupported_kernel", "Portable dispatcher kernel is not an admitted generic program runtime")
    def cbor_text(value):
        raw = value.encode("utf-8")
        size = len(raw)
        if size < 24:
            head = bytes([0x60 + size])
        elif size <= 255:
            head = b"\x78" + bytes([size])
        elif size <= 65535:
            head = b"\x79" + size.to_bytes(2, "big")
        else:
            head = b"\x7a" + size.to_bytes(4, "big")
        return head + raw
    # Deterministic CBOR key order: six-byte inputs, six-byte kernel,
    # seven-byte program. The input is already a canonical native CBOR value.
    prefix = b"\xa3" + cbor_text("inputs")
    suffix = cbor_text("kernel") + cbor_text(kernel) + cbor_text("program") + cbor_text(program_id)
    suffix_offset = len(prefix) + max_input_bytes
    pages = math.ceil((suffix_offset + len(suffix)) / 65536)
    def section(number, payload):
        return bytes([number]) + _unsigned(len(payload)) + payload
    def type_(parameters, results):
        return b"\x60" + _unsigned(len(parameters)) + bytes(parameters) + _unsigned(len(results)) + bytes(results)
    i32, i64 = 0x7f, 0x7e
    types = [type_([i32], [i64]), type_([i32, i64, i32, i32], [i32]),
             type_([i64], [i32]), type_([i32, i32], [i32]), type_([i32], [i32])]
    imports = [("length", 0), ("read", 1), ("allocate", 2), ("write", 1), ("request", 3)]
    import_data = _unsigned(len(imports)) + b"".join(_name("asterion.native/1") + _name(name) + b"\x00" + _unsigned(index) for name, index in imports)
    const32 = lambda value: b"\x41" + _signed(value)
    const64 = lambda value: b"\x42" + _signed(value)
    call = lambda index: b"\x10" + _unsigned(index)
    get = lambda index: b"\x20" + _unsigned(index)
    set_ = lambda index: b"\x21" + _unsigned(index)
    code = bytearray(b"\x01\x02\x7f")  # two i32 locals after the input-handle-vector parameter
    code += const32(1) + call(0) + const64(max_input_bytes) + b"\x56\x04\x40" + const32(-1) + b"\x0f\x0b"
    code += const32(1) + call(0) + b"\xa7" + set_(1)
    code += const32(1) + const64(0) + const32(len(prefix)) + get(1) + call(1) + b"\x1a"
    code += const32(len(prefix)) + get(1) + b"\x6a" + const32(suffix_offset) + const32(len(suffix)) + b"\xfc\x0a\x00\x00"
    code += get(1) + const32(len(prefix) + len(suffix)) + b"\x6a\xad" + call(2) + set_(2)
    code += get(2) + const64(0) + const32(0) + get(1) + const32(len(prefix) + len(suffix)) + b"\x6a" + call(3) + b"\x1a"
    code += const32(2) + get(2) + call(4) + b"\x0b"
    module = bytearray(b"\x00asm\x01\x00\x00\x00")
    module += section(1, _unsigned(len(types)) + b"".join(types))
    module += section(2, import_data)
    module += section(3, b"\x01\x04")
    module += section(5, b"\x01\x01" + _unsigned(pages) + _unsigned(pages))
    module += section(7, b"\x02" + _name("memory") + b"\x02\x00" + _name("run") + b"\x00\x05")
    module += section(10, b"\x01" + _unsigned(len(code)) + code)
    module += section(11, b"\x02\x00" + const32(0) + b"\x0b" + _unsigned(len(prefix)) + prefix
                      + b"\x00" + const32(suffix_offset) + b"\x0b" + _unsigned(len(suffix)) + suffix)
    return bytes(module)


def tensor_dispatch_body(program_id, *, max_input_bytes):
    return native_dispatch_body(program_id, max_input_bytes=max_input_bytes, kernel="tensor.program")


class OwnedNeutralMaterializer:
    """Concrete E09 admission adapter for `NativeLibrary.construct(request)`.

    `publication` is an already authorized host envelope carrying namespace,
    signing-key mechanism, trust roots, destination and capability boundaries.
    It is not inferred from a model path or granted by a clipped file.
    """
    def __init__(self, native_library, publication, association_committer, *, session=None, registration=None):
        self.library = native_library
        self.publication = dict(publication)
        self.association_committer = association_committer
        self.session = session
        self.registration = None if registration is None else dict(registration)
        if self.registration is not None and (session is None or self.registration.get("registrationGrant") is not True):
            raise OwnedFault("permission_denied", "Constructed-file inspection requires the authorized host registration scope")
        if self.publication.get("construct") is not True or self.publication.get("edit") is not True:
            raise OwnedFault("permission_denied", "Native file construction needs explicit host authorization")
        self.namespace = str(uuid.UUID(self.publication["namespace"]))
        if uuid.UUID(self.namespace).version != 4:
            raise OwnedFault("invalid_namespace", "Canonical file namespace requires UUIDv4")

    def _identity(self):
        return self.namespace + ":" + str(uuid.uuid4())

    def stage(self, item, candidate, witnesses, budget):
        native = deepcopy(candidate.get("native"))
        if not native or not all(key in native for key in ("content", "data", "operations", "records")):
            raise OwnedFault("incomplete_candidate", "Native derivative representations/operations are missing")
        if native.get("namespace") != self.namespace:
            raise OwnedFault("authority_mismatch", "Candidate native identities belong to a different file namespace")
        records = {kind: dict(native["records"].get(kind, {})) for kind in ("objects", "assertions", "relations", "mechanisms")}
        chunks = list(native.get("chunks", ()))
        owned_roots = list(native.get("ownedRoots", ()))
        operations = dict(native["operations"])
        operation_exports = {}
        def inline(data, kind=6):
            budget.charge(work=len(data), output=len(data))
            identity = construct_digest(kind, data)
            chunks.append({"kind": kind, "bytes": list(data), "expectedSha256": sha256(data).hexdigest()})
            owned_roots.append(identity)
            return {"chunk": identity, "kind": kind, "bytes": len(data)}
        def resource(type_, payload, *, identity=None):
            identity = identity or self._identity()
            if identity in records["objects"]:
                raise OwnedFault("identity_collision", "Materialization would replace a native object", identity=identity)
            records["objects"][identity] = {"id": identity, "kind": "Object", "type": type_, "payload": payload}
            return identity

        model_cache = {}
        def materialize_model(path, revision, expected_profile):
            root = Path(path).resolve()
            manifest = read_record(root / "manifest.json")
            if not revision or digest(manifest) != revision:
                raise OwnedFault("stale_receipt", "Owned candidate manifest is not the exact acquired revision")
            if manifest["origin"] != "asterion-developed" or manifest["architecture"]["profile"] != expected_profile:
                raise OwnedFault("invalid_candidate", "Owned model lineage/derivative mismatch")
            if manifest["state"] not in ("trained_candidate", "accepted") or manifest["steps"] <= 0:
                raise OwnedFault("unacquired", "Initialized weights cannot become an operational derivative")
            if not manifest.get("evidence_roots") or not manifest.get("lineage") or manifest["sources"] != source_closure():
                raise OwnedFault("incompatible_closure", "Owned source/lineage differs from the actual lowering implementation")
            if revision in model_cache:
                return model_cache[revision]
            parameter_descriptors = {}
            for name, descriptor in manifest["parameters"].items():
                if descriptor["dtype"] != "f32le" or descriptor["bytes"] != math.prod(descriptor["shape"]) * 4:
                    raise OwnedFault("corrupt_closure", "Owned parameter representation/extent differs", parameter=name)
                chunk_path = (root / "chunks" / descriptor["sha256"]).resolve()
                if chunk_path.parent != root / "chunks":
                    raise OwnedFault("corrupt_closure", "Parameter path is outside owned closure")
                with chunk_path.open("rb") as stream:
                    if chunk_path.stat().st_size != descriptor["bytes"] or hashlib_file(stream) != descriptor["sha256"]:
                        raise OwnedFault("corrupt_closure", "Owned parameter chunk is unavailable", parameter=name)
                spans = []
                with chunk_path.open("rb") as stream:
                    offset = 0
                    while raw := stream.read(4 << 20):
                        budget.charge(work=len(raw))
                        native_hash = construct_digest(6, raw)
                        chunks.append({"kind": 6, "path": str(chunk_path), "offset": offset, "length": len(raw), "expectedSha256": sha256(raw).hexdigest()})
                        owned_roots.append(native_hash)
                        spans.append({"chunk": native_hash, "kind": 6, "bytes": len(raw)})
                        offset += len(raw)
                parameter_descriptors[name] = {**descriptor, "dtype": "<f4", "chunks": spans}
            for name, expected in manifest["sources"].items():
                source_path = (root / "sources" / name).resolve()
                if source_path.parent != root / "sources":
                    raise OwnedFault("corrupt_closure", "Source path is outside owned closure")
                raw = source_path.read_bytes()
                if sha256(raw).hexdigest() != expected:
                    raise OwnedFault("corrupt_closure", "Owned program source changed")
                reference = inline(raw)
                resource("owned:source", {"name": name, "mime": "text/x-python", "size": len(raw), "chunks": [reference]})
            specialized = {**manifest, "parameters": parameter_descriptors}
            model_cache[revision] = specialized
            return specialized

        def mechanism(program, kernel, contract, max_input_bytes, *, acquired=None, identity=None):
            program_id = resource("owned:sequence-program" if kernel == "sequence.decode" else
                                  "owned:native-program" if kernel == "native.program" else "owned:tensor-program", program)
            body = native_dispatch_body(program_id, max_input_bytes=max_input_bytes, kernel=kernel)
            body_ref = inline(body)
            identity = identity or self._identity()
            if identity in records["mechanisms"]:
                raise OwnedFault("identity_collision", "Materialization would replace a native mechanism")
            payload = {"contract": contract, "entry": "run", "body": body_ref,
                       "bodySha256": sha256(body).hexdigest(), "abi": "asterion.native/1",
                       "imports": ["length", "read", "allocate", "write", "request"],
                       "program": program_id, "numericalPolicy": "strict-reference-v1", "mode": "deterministic",
                       "origin": "asterion-developed", "effects": []}
            if acquired is not None:
                payload.update(parameters=acquired["parameters"], acquisition=acquired["lineage"],
                               acquisitionState=acquired["state"], evidence=acquired["evidence_roots"])
            records["mechanisms"][identity] = {"id": identity, "kind": "Mechanism", "type": "owned:learned-closure" if acquired else "owned:program-closure",
                                               "payload": payload}
            return identity

        def materialize_entries(specialized, entries):
            if not entries:
                raise OwnedFault("incomplete_candidate", "No actual native inference entries were materialized")
            for entry in entries:
                if entry["operation"] in operations:
                    raise OwnedFault("identity_collision", "Two acquired closures claim the same native operation", operation=entry["operation"])
                if entry["entry"] in ("sequence.decode", "sequence.encode"):
                    from .tokenization import ByteTokenizer
                    tokenizer = entry["tokenizer"]
                    if not isinstance(tokenizer, ByteTokenizer):
                        tokenizer = ByteTokenizer(tokenizer["merges"])
                    if entry["entry"] == "sequence.decode":
                        program = lower_decoder(specialized, entry["schema"], entry["policy"], tokenizer,
                            token_capacity=entry["token_capacity"], context_capacity=entry["context_capacity"],
                            sequence_root=entry.get("root", ""), schema_input=entry.get("schema_input"), encode_context=entry.get("encode_context", True))
                    else:
                        program = lower_context(specialized, tokenizer, context_capacity=entry["context_capacity"],
                            input_name=entry.get("input_name", "text"), text_only=entry.get("text_only", True))
                    kernel = entry["entry"]
                elif entry["entry"] == "tensor.flow":
                    program = lower_flow(specialized, entry["input_shapes"], steps=entry["steps"],
                        maximum_steps=entry["maximum_steps"], root=entry.get("root", ""))
                    kernel = "tensor.flow"
                else:
                    program = lower(specialized, entry["entry"], entry["input_shapes"], root=entry.get("root", ""), output_extent=entry.get("output_extent"))
                    kernel = "tensor.program"
                operations[entry["operation"]] = mechanism(program, kernel, entry["contract"], entry["max_input_bytes"], acquired=specialized)
                if entry.get("public"):
                    operation_exports[entry["operation"]] = {"object": operations[entry["operation"]], "contract": entry["contract"],
                        "policy": entry["export_policy"], "closureRoots": [{"table": "mechanisms", "id": operations[entry["operation"]]}]}

        if candidate.get("owned_model"):
            specialized = materialize_model(candidate["owned_model"], candidate.get("owned_model_revision"), item.derivative)
            materialize_entries(specialized, candidate.get("native_entries", native.get("native_entries", item.objective.get("native_entries", ()))))
            native = {**native, "data": {**native["data"], "ownedArchitecture": specialized["architecture"],
                                          "ownedModelState": specialized["state"], "acquisitionSteps": specialized["steps"]}}
        for descriptor in native.get("owned_models", ()):
            # Knowledge files may own domain-specific acquired operators without
            # becoming an Executable derivative. These are copied actual model
            # closures, never references to an ambient producer or fake weights.
            specialized = materialize_model(descriptor["owned_model"], descriptor["revision"], descriptor["profile"])
            materialize_entries(specialized, descriptor["entries"])
        for descriptor in native.get("native_codecs", ()):
            operations[descriptor["operation"]] = mechanism(descriptor["program"], descriptor["kernel"],
                descriptor["contract"], descriptor["max_input_bytes"])
        if native.get("production_plans"):
            from .production_native import compile_production
            for descriptor in native["production_plans"]:
                program = compile_production(item.derivative, self.namespace, descriptor, operations)
                operations[descriptor["operation"]] = mechanism(program, "native.program", descriptor["contract"], descriptor["max_input_bytes"])
                operation_exports[descriptor["operation"]] = {"object": operations[descriptor["operation"]], "contract": descriptor["contract"],
                    "policy": descriptor["export_policy"], "closureRoots": [{"table": "mechanisms", "id": operations[descriptor["operation"]]}]}
                records["mechanisms"][operations[descriptor["operation"]]]["payload"]["mode"] = descriptor.get("mode", "creative")
        for descriptor in native.get("studies", ()):
            from ..knowledge_providers import native_study
            names = descriptor["operations"]
            if any(name not in operations for name in names):
                raise OwnedFault("unavailable_study_mechanism", "A study references an absent actual owned mechanism")
            payload = native_study(descriptor["payload"], records, mechanisms=[operations[name] for name in names])
            identity = resource("owned:mechanism-study", payload, identity=descriptor["id"])
            native["content"].setdefault("executable.mechanisms", []).append(identity)
        profile_id = native.get("profile_id") or self._identity()
        records["objects"][profile_id] = {"id": profile_id, "kind": "Object", "type": "asterion:profile",
            "payload": {"content": native["content"], "data": native["data"], "operations": operations}}
        exports = {**native.get("exports", {}), **operation_exports}
        resolver = native.get("resolver")
        if item.derivative != "K07" and not resolver:
            raise OwnedFault("unacquired", "Human-facing derivative requires its actual owned request resolver closure")
        if resolver:
            from dataclasses import asdict, is_dataclass
            from .tokenization import ByteTokenizer
            from .resolver_native import normalize_catalog, request_program, resolver_contract
            acquired = materialize_model(resolver["owned_model"], resolver.get("revision"), "E07")
            tokenizer = resolver["tokenizer"]
            if not isinstance(tokenizer, ByteTokenizer):
                tokenizer = ByteTokenizer(tokenizer["merges"])
            policy = asdict(resolver["policy"]) if is_dataclass(resolver["policy"]) else dict(resolver["policy"])
            catalog = normalize_catalog(resolver["catalog"], self.namespace, records)
            catalog_id = resource("owned:request-catalog", catalog)
            decoder = lower_decoder(acquired, {"type": "null"}, policy, tokenizer,
                token_capacity=resolver["token_capacity"], context_capacity=resolver["context_capacity"], schema_input="value_schema")
            decode_id = mechanism(decoder, "sequence.decode", resolver_contract(decoder=True), resolver["max_input_bytes"], acquired=acquired)
            compiled = request_program(self.namespace, catalog_id, decode_id)
            resolver_id = mechanism(compiled, "native.program", resolver_contract(), resolver["max_input_bytes"])
            operations["asterion.request.resolve"] = resolver_id
            export_policy = resolver.get("export_policy")
            if not isinstance(export_policy, dict):
                raise OwnedFault("incomplete_candidate", "Request resolver export requires actual policy")
            exports["asterion.request.resolve"] = {"object": resolver_id, "contract": resolver_contract(), "policy": export_policy,
                "closureRoots": [{"table": "mechanisms", "id": resolver_id}, {"table": "mechanisms", "id": decode_id},
                                 {"table": "objects", "id": catalog_id}]}
        export_descriptor = native.get("profile_export")
        if not export_descriptor or not all(key in export_descriptor for key in ("contract", "policy")):
            raise OwnedFault("incomplete_candidate", "Actual derivative export contract and policy are required")
        # The writer builds the closure only after all new records have actual
        # hashes, recursively including the profile's operation/program roots.
        roots = list(export_descriptor.get("closureRoots", ()))
        roots.append({"table": "objects", "id": profile_id})
        roots.extend({"table": "mechanisms", "id": identity} for identity in operations.values())
        exports["asterion.profile"] = {**export_descriptor, "object": profile_id, "closureRoots": roots}
        request = {**self.publication, "profile": item.derivative, "records": records, "chunks": chunks,
                   "exports": exports, "ownedRoots": sorted(set(owned_roots)), "evidenceRoots": list(item.evidence_roots),
                   "validationReceipts": native.get("validationReceipts", []), "dependencies": native.get("dependencies", []),
                   "discovery": native.get("discovery", {})}
        if item.expected_revision:
            request["expectedRevision"] = item.expected_revision
        profile_witness = witnesses.get("witnesses", {}).get("profile_valid", {})
        return {"request": request, "materialized_closure": True,
                "native_profile_valid": witnesses.get("profile_valid") is True or profile_witness.get("verdict") == "true",
                "independent_witnesses": witnesses, "work_item": asdict_work(item)}

    def commit(self, staged, expected_revision, authority, grant):
        item = staged["work_item"]
        if item["authority"] != authority or item["grant"] != grant or item["expected_revision"] != expected_revision:
            raise OwnedFault("permission_denied", "Construction promotion differs from admitted owner scope")
        # Native host validates closure, profile, expected head and signing scope
        # again before the actual appendable neutral container is published.
        published = self.library.construct(staged["request"])
        required = ("namespace", "revision", "object", "manifestChunk")
        if any(not published.get(key) for key in required):
            raise OwnedFault("invalid_publication", "Native writer omitted the actual constructed-file identity")
        result = {key: value for key, value in published.items() if key not in ("signingKeyFile", "trustedKeys", "revokedKeys", "minimumEpochs")}
        result["targetFile"] = {key: published[key] for key in required}
        if self.registration is not None:
            # Registration is a host-authorized step after actual publication.
            # No path, signing-key mechanism or owner capability comes from an
            # owned executable or is returned in a file's display state.
            envelope = {**self.publication, **self.registration, **{key: published[key] for key in required},
                        "method": "nativeRegisterConstructed", "path": staged["request"]["path"]}
            registered = self.session.request(envelope)
            handle = registered.get("targetFile", registered)
            if any(handle.get(key) != published[key] for key in required):
                raise OwnedFault("stale_receipt", "Constructed-file registration returned a different pinned target")
            result["targetFile"] = {key: handle[key] for key in (*required, "lease", "lease_epoch", "generation", "selector", "native_type") if key in handle}
            result["inspection"] = "registered"
        else:
            result["inspection"] = "unregistered"
        return result

    def associate(self, taxonomy, expected_revision, entry, character_revision, receipt):
        return self.association_committer(taxonomy=taxonomy, expected_revision=expected_revision,
                                          entry=entry, character_revision=character_revision, receipt=receipt)


def asdict_work(item):
    from dataclasses import asdict
    return asdict(item)
