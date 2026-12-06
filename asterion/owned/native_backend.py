"""Concrete owned-production adapter to the existing native host C ABI.

No alternate store, process, network model or Library Engine is introduced.
All queries, clips, invocations and predicates run through the selected native
session, where exact source revisions and source-issued grants are checked.
"""
from __future__ import annotations

from dataclasses import asdict, is_dataclass
from fractions import Fraction
from hashlib import sha256
import math

from .contracts import NativeHandle, NativeContext, Offer, OwnedFault, canonical


def native_value(value):
    if isinstance(value, NativeHandle):
        return {"namespace": value.namespace, "revision": value.revision, "object": value.object_id,
                "native_type": value.representation, "lease": value.lease, "lease_epoch": value.lease_epoch,
                "generation": value.generation, "selector": value.selector}
    if isinstance(value, Fraction):
        return {"numerator": value.numerator, "denominator": value.denominator}
    if is_dataclass(value):
        return native_value(asdict(value))
    if hasattr(value, "detach"):
        value = value.detach().to("cpu").float().contiguous().numpy()
    if hasattr(value, "dtype") and hasattr(value, "shape"):
        import numpy as np
        array = np.asarray(value)
        if array.dtype.kind not in "biuf" or not np.isfinite(array).all():
            raise OwnedFault("invalid_native_value", "Only actual finite numeric tensors may enter native invocation")
        if array.dtype.kind in "iu" and array.size and np.max(np.abs(array.astype(object))) > 9_007_199_254_740_992:
            raise OwnedFault("invalid_native_value", "An exact integer tensor needs a declared native integer codec")
        return {"shape": list(array.shape), "values": array.reshape(-1).tolist(), "dtype": str(array.dtype)}
    if isinstance(value, dict):
        if any(not isinstance(key, str) for key in value):
            raise OwnedFault("invalid_native_value", "Native record keys must be strings")
        return {key: native_value(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [native_value(item) for item in value]
    if isinstance(value, (set, frozenset)):
        return sorted((native_value(item) for item in value), key=canonical)
    if value is None or type(value) in (str, bool, int):
        return value
    if type(value) is float and math.isfinite(value):
        return value
    raise OwnedFault("invalid_native_value", "Value has no declared native serialization", type=type(value).__name__)


def tensor_values(value):
    """Decode only explicit native tensor records, preserving other structures."""
    if isinstance(value, dict):
        if "shape" in value and "values" in value and set(value) <= {"shape", "values", "dtype"}:
            import numpy as np
            shape = value["shape"]
            if any(type(n) is not int or n < 0 for n in shape) or math.prod(shape) != len(value["values"]):
                raise OwnedFault("invalid_native_value", "Returned native tensor extent differs")
            dtype = value.get("dtype", "float32")
            admitted = {"bool", "uint8", "uint16", "uint32", "uint64", "int8", "int16", "int32", "int64", "float32", "float64", "<f4", "f32"}
            if dtype not in admitted:
                raise OwnedFault("invalid_native_value", "Returned native tensor dtype is unsupported")
            result = np.asarray(value["values"], dtype="float32" if dtype == "f32" else dtype).reshape(shape)
            if not np.isfinite(result).all():
                raise OwnedFault("invalid_native_value", "Returned native tensor is nonfinite")
            return result
        return {key: tensor_values(item) for key, item in value.items()}
    if isinstance(value, list):
        return [tensor_values(item) for item in value]
    return value


class SessionBackend:
    def __init__(self, session, *, expected_namespace, expected_revision):
        if getattr(session, "native", False) is not True:
            raise OwnedFault("incompatible_host", "Owned production requires the actual neutral native host")
        self.session = session
        self.namespace, self.revision = expected_namespace, expected_revision
        info = session.request({"method": "capabilities"})
        if info.get("namespace") != expected_namespace or info.get("revision") != expected_revision:
            raise OwnedFault("stale_receipt", "Selected native consumer differs from its exact pin")

    def _request(self, request, budget):
        budget.charge()
        limits = {"work": budget.max_work - budget.work, "read_bytes": budget.max_bytes,
                  "output_bytes": budget.max_outputs - budget.output_bytes,
                  "memory_bytes": budget.max_bytes - budget.reservations, "depth": 128,
                  "branches": max(1, budget.max_work - budget.work)}
        expected = self.revision if request.get("method") == "clipAttach" else request.get("revision", self.revision)
        encoded = native_value({**request, "expected": expected, "consumerRevision": self.revision, "hostView": False, "budget": limits})
        raw_size = len(canonical(encoded))
        budget.charge(work=raw_size, reserve=raw_size)
        try:
            if limits["work"] <= raw_size:
                raise OwnedFault("resource_exhausted", "Native request encoding exhausted its work grant")
            encoded["budget"]["work"] -= raw_size
            if "maximumWork" in encoded:
                encoded["maximumWork"] = min(encoded["maximumWork"], encoded["budget"]["work"])
            result = self.session.request(encoded)
            size = len(canonical(result))
            receipt = result.get("receipt", result.get("budget", {}))
            work = receipt.get("work", receipt.get("fuel", 0) + receipt.get("hostWork", 0))
            budget.charge(work=work, output=size)
            return result
        finally:
            budget.release(raw_size)

    def attach(self, *, namespace, revision, manifest_chunk, policy, budget):
        result = self._request({"method": "clipAttach", "namespace": namespace, "revision": revision,
            "manifestChunk": manifest_chunk, "policy": policy}, budget)
        if result.get("attached") is not True or result.get("receiverUnchanged") is not True:
            raise OwnedFault("invalid_binding", "Native clip attachment did not preserve receiver state")
        return result

    def query(self, handle, selector, budget):
        if any(key in selector and selector[key] != expected for key, expected in
               (("namespace", handle.namespace), ("revision", handle.revision), ("id", handle.object_id))):
            raise OwnedFault("permission_denied", "Native query attempts to widen the supplied handle")
        request = {"operation": "get", "kind": "objects", "pointer": handle.selector,
                   **selector, "method": "nativeQuery", "namespace": handle.namespace,
                   "revision": handle.revision, "id": handle.object_id, "lease": handle.lease,
                   "lease_epoch": handle.lease_epoch, "generation": handle.generation, "selector": handle.selector}
        result = self._request(request, budget)
        return {**result, "status": "ok" if result.get("complete") else "incomplete",
                "receipt": result.get("budget"), "records": tensor_values(result.get("records", []))}

    def invoke(self, offer, inputs, budget):
        result = self._request({"method": "nativeInvoke", "namespace": offer.owner,
            "revision": offer.revision, "operation": offer.mechanism, "inputs": inputs,
            "maximumWork": budget.max_work - budget.work}, budget)
        value = result.get("result")
        if not isinstance(value, dict):
            raise OwnedFault("semantic_incompatibility", "Native producer returned no typed output role record")
        outputs = value["outputs"] if "outputs" in value else value
        if set(outputs) != set(offer.output_roles):
            raise OwnedFault("semantic_incompatibility", "Native producer output roles differ from the bound offer",
                             contract=offer.contract, expected=offer.output_roles, actual=sorted(outputs))
        return {"status": "ok", "revision": result.get("revision"), "outputs": tensor_values(outputs),
                "receipt": result.get("receipt"), "mechanism": result.get("mechanism")}

    def verify(self, predicates, state, budget):
        result = self._request({"method": "nativeVerify", "predicates": list(predicates), "state": state}, budget)
        return result["results"]

    def resource(self, handle, budget, *, maximum_bytes):
        """Read exact selected resource bytes; never reopen a clipped source."""
        query = self.query(handle, {"operation": "get", "kind": "objects", "pointer": ""}, budget)
        records = query["records"]
        if len(records) != 1:
            raise OwnedFault("unavailable_resource", "Selected native resource does not exist")
        metadata = records[0].get("payload", records[0].get("value", {}))
        size = metadata.get("size")
        if type(size) is not int or size < 0 or size > maximum_bytes:
            raise OwnedFault("resource_exhausted", "Selected native resource extent exceeds declared budget")
        budget.charge(reserve=size, work=size)
        try:
            raw = bytearray()
            if handle.namespace == self.namespace:
                if handle.revision != self.revision:
                    raise OwnedFault("stale_receipt", "Owned resource is from a different revision")
                for block in self.session.stream(handle.object_id, handle.revision):
                    budget.charge()
                    raw.extend(block)
            else:
                for start in range(0, size, 1 << 20):
                    result = self._request({"method": "nativeResourceRead", "namespace": handle.namespace,
                        "revision": handle.revision, "id": handle.object_id, "start": start,
                        "end": min(size, start + (1 << 20)), "lease": handle.lease, "lease_epoch": handle.lease_epoch,
                        "generation": handle.generation, "selector": handle.selector}, budget)
                    if result.get("revision") != handle.revision:
                        raise OwnedFault("stale_receipt", "Clipped resource range pin changed")
                    native_bytes = result["bytes"]
                    raw.extend(bytes(native_bytes["nativeBytes"] if isinstance(native_bytes, dict) else native_bytes))
            if len(raw) != size or metadata.get("sha256") and sha256(raw).hexdigest() != metadata["sha256"]:
                raise OwnedFault("corrupt_resource", "Native resource bytes differ from their exact descriptor")
            return {"bytes": bytes(raw), "metadata": metadata, "handle": handle, "sha256": sha256(raw).hexdigest()}
        finally:
            budget.release(size)

    def context(self, *, pins, handles, offers, grants, budget):
        context = NativeContext(self, dict(pins), tuple(handles), tuple(offers), frozenset(grants), budget)
        if not context.is_pinned(self.namespace, self.revision):
            raise OwnedFault("stale_receipt", "Native production context omits its exact consumer revision")
        return context
