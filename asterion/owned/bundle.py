"""Materialized owned model state without executable pickle or external weights."""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from hashlib import sha256
import json
import math
import os
import shutil
import tempfile

from .contracts import Architecture, OwnedFault, canonical, digest


def read_record(path):
    def pairs(items):
        result = {}
        for key, value in items:
            if key in result:
                raise OwnedFault("invalid_bundle", "Duplicate manifest key")
            result[key] = value
        return result
    return json.loads(Path(path).read_text("utf-8"), object_pairs_hook=pairs,
                      parse_constant=lambda value: (_ for _ in ()).throw(OwnedFault("invalid_bundle", "Nonfinite JSON")))


def source_files():
    root = Path(__file__).parent
    result = {path.name: path for path in sorted(root.glob("*.py"))}
    result["knowledge_providers.py"] = root.parent / "knowledge_providers.py"
    return result


def source_closure():
    return {name: sha256(path.read_bytes()).hexdigest() for name, path in source_files().items()}


@dataclass
class OwnedBundle:
    model: object
    manifest: dict
    root: Path
    revision: str

    @classmethod
    def load(cls, path, expected_digest, grant, *, device="cpu", max_bytes=None):
        import numpy as np
        import torch
        from .networks import create_model
        root = Path(path).resolve()
        manifest = read_record(root / "manifest.json")
        revision = digest(manifest)
        if revision != expected_digest or "inference" not in grant:
            raise OwnedFault("permission_denied", "Model manifest pin or inference grant mismatch")
        if manifest.get("origin") != "asterion-developed" or manifest.get("version") != 1:
            raise OwnedFault("invalid_bundle", "Unowned or unsupported intelligence")
        if manifest.get("state") not in ("trained_candidate", "accepted") or manifest.get("steps", 0) <= 0:
            raise OwnedFault("unacquired", "Initialized parameters are not an acquired inference mechanism")
        if manifest["state"] != "accepted" and "evaluate_candidate" not in grant:
            raise OwnedFault("unvalidated", "Candidate inference needs a candidate evaluation grant")
        if not manifest.get("lineage") or not manifest.get("evidence_roots"):
            raise OwnedFault("invalid_bundle", "Acquisition lineage is required")
        if manifest.get("sources") != source_closure():
            raise OwnedFault("incompatible_runtime", "Installed owned mechanism source differs from the pinned closure")
        for name, expected in manifest["sources"].items():
            if sha256((root / "sources" / name).read_bytes()).hexdigest() != expected:
                raise OwnedFault("corrupt_closure", "Owned program source is missing or corrupt", source=name)
        total = sum(v["bytes"] for v in manifest["parameters"].values())
        if max_bytes is None or total * 2 > max_bytes:
            raise OwnedFault("resource_exhausted", "Explicit model loading memory reservation required", bytes=total * 2)
        architecture = Architecture.from_record(manifest["architecture"])
        model = create_model(architecture)
        state = model.state_dict()
        if set(state) != set(manifest["parameters"]):
            raise OwnedFault("corrupt_closure", "Parameter topology mismatch")
        for name, tensor in state.items():
            descriptor = manifest["parameters"][name]
            if descriptor["dtype"] != "f32le" or list(tensor.shape) != descriptor["shape"]:
                raise OwnedFault("corrupt_closure", "Parameter representation mismatch", parameter=name)
            count = math.prod(descriptor["shape"])
            if descriptor["bytes"] != count * 4:
                raise OwnedFault("corrupt_closure", "Parameter extent mismatch")
            chunk = root / "chunks" / descriptor["sha256"]
            with chunk.open("rb") as stream:
                if os.fstat(stream.fileno()).st_size != descriptor["bytes"] or hashlib_file(stream) != descriptor["sha256"]:
                    raise OwnedFault("corrupt_closure", "Required parameter chunk is corrupt")
            array = np.fromfile(chunk, dtype="<f4").reshape(descriptor["shape"])
            if not np.isfinite(array).all():
                raise OwnedFault("corrupt_closure", "Nonfinite acquired parameters")
            tensor.copy_(torch.from_numpy(array))
        model.load_state_dict(state, strict=True)
        model.to(device).eval()
        for parameter in model.parameters():
            parameter.requires_grad_(False)
        return cls(model, manifest, root, revision)

    def parameter_digest(self):
        """Detect prohibited receiver adaptation, including normalization buffers."""
        h = sha256()
        for name, tensor in sorted(self.model.state_dict().items()):
            h.update(name.encode("utf-8"))
            h.update(tensor.detach().to("cpu").float().contiguous().numpy().astype("<f4", copy=False).tobytes())
        return h.hexdigest()


def hashlib_file(stream):
    h = sha256()
    while block := stream.read(1 << 20):
        h.update(block)
    return h.hexdigest()


def save_candidate(destination, model, architecture, *, steps, evidence_roots, lineage,
                   optimizer=None, training_state=None, native_programs=None, owned_assets=None, parameter_acquisition=None):
    """Write a complete candidate checkpoint atomically, never mark it accepted.

    Its metadata explicitly distinguishes trained source state from a portable
    inference closure. The later materializer supplies verified native programs.
    """
    destination = Path(destination)
    if destination.exists():
        raise OwnedFault("revision_collision", "Candidate destination already exists")
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=".owned-candidate-", dir=destination.parent))
    try:
        (temporary / "chunks").mkdir()
        (temporary / "sources").mkdir()
        parameters = {}
        for name, tensor in sorted(model.state_dict().items()):
            raw = tensor.detach().to("cpu").float().contiguous().numpy().astype("<f4", copy=False).tobytes()
            key = sha256(raw).hexdigest()
            chunk = temporary / "chunks" / key
            if not chunk.exists():
                with chunk.open("xb") as stream:
                    stream.write(raw)
                    stream.flush()
                    os.fsync(stream.fileno())
            parameters[name] = {"sha256": key, "shape": list(tensor.shape), "dtype": "f32le", "bytes": len(raw)}
        sources = source_closure()
        for name, path in source_files().items():
            shutil.copyfile(path, temporary / "sources" / name)
        optimizer_record = None
        if optimizer is not None:
            names = {id(parameter): name for name, parameter in model.named_parameters()}
            optimizer_record = {"groups": [], "state": {}}
            for group in optimizer.param_groups:
                optimizer_record["groups"].append({**{k: v for k, v in group.items() if k != "params"},
                                                   "params": [names[id(p)] for p in group["params"]]})
            for parameter, values in optimizer.state.items():
                stored = {}
                for key, value in values.items():
                    if hasattr(value, "detach"):
                        raw = value.detach().to("cpu").float().contiguous().numpy().astype("<f4", copy=False).tobytes()
                        chunk_id = sha256(raw).hexdigest()
                        path = temporary / "chunks" / chunk_id
                        if not path.exists():
                            path.write_bytes(raw)
                        stored[key] = {"chunk": chunk_id, "shape": list(value.shape), "dtype": "f32le", "bytes": len(raw)}
                    else:
                        stored[key] = {"scalar": value}
                optimizer_record["state"][names[id(parameter)]] = stored
        manifest = {"version": 1, "origin": "asterion-developed", "architecture": architecture.record(),
                    "state": "trained_candidate" if steps else "initialized_candidate", "steps": steps,
                    "parameters": parameters, "sources": sources, "lineage": lineage,
                    "parameter_acquisition": parameter_acquisition or {},
                    "evidence_roots": sorted(evidence_roots), "optimizer": optimizer_record,
                    "training": training_state, "native_programs": native_programs or {},
                    "owned_assets": owned_assets or {},
                    "portable_inference": bool(native_programs), "acceptance": []}
        with (temporary / "manifest.json").open("xb") as stream:
            stream.write(canonical(manifest))
            stream.flush()
            os.fsync(stream.fileno())
        os.rename(temporary, destination)
        return {"revision": digest(manifest), "path": str(destination), "state": manifest["state"],
                "portable_inference": manifest["portable_inference"]}
    except BaseException:
        shutil.rmtree(temporary, ignore_errors=True)
        raise
