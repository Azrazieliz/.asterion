<!-- SPDX-License-Identifier: MIT -->

# Asterion indexed package SDK for Python

Read, create and verify versioned SQLite packages. Query objects across pinned imports and run exported expressions with Python 3.11 or newer. The core uses the standard library. The package name for imports is `asterion_format`.

From the repository root, install the local source with `python3 -m pip install ./sdk/python` in a virtual environment. Alternatively, set `PYTHONPATH=sdk/python` for a source checkout. No package registry release is required.

## Write once, read by revision

Use a fresh directory. Opening a package with `create=True` reserves a new file exclusively. A later write must supply the branch head it expects to replace.

```python
from asterion_format import Package

with Package("Rates.astk", create=True) as db:
    first = db.commit(expected=None, package_id="Rates", profile="knowledge",
                      objects=[{"id": "Scale", "type": "core:data",
                                "value": 3, "refs": []}])
    second = db.commit(expected=first, objects=[
        {"id": "Scale", "type": "core:data", "value": 4, "refs": []}
    ])
    assert db.object("Scale", first)["value"] == 3
    assert db.object("Scale", second)["value"] == 4
    assert db.verify() == 2
```

A stale expected revision fails with `E_CONFLICT`. A package opened without `create=True` or `writable=True` uses a read-only connection. `Package.stream` supports byte ranges over chunked resources. `verify()` walks reachable snapshots, embedded packages and resources. External dependencies are resolved separately by the session.

## Move a v0.1 graph into the indexed format

From the repository root, choose a new output directory. Migration needs the full graph and a filesystem supporting hard links. It verifies source block hashes and dependency pins, records the original digest in metadata and computes new snapshot pins. A v0.1 state package maps to the model profile. Standalone assets are also embedded for distribution.

```sh
python3 -m asterion_format migrate examples/generated/indexed examples/kinetic/*
python3 -m asterion_format verify examples/generated/indexed/Aperture.asterion
python3 -m asterion_format run examples/generated/indexed/Aperture.asterion Aperture/frame '{"tick":10}' \
  examples/generated/indexed/Mechanism.astk examples/generated/indexed/Motion.astk
```

The embedded palette supplies the fourth dependency. The result has radius 60. Repeating migration into the same directory fails rather than overwriting a package.

## Integrate a read-only session

```python
from pathlib import Path
from asterion_format import Session

base = Path("examples/generated/indexed")
with Session.open(base / "Aperture.asterion", base / "Motion.astk",
                  base / "Mechanism.astk") as session:
    assert not session.request({"method": "capabilities"})["gaps"]
    receipt = session.request({"method": "run", "params": {
        "entry": "Aperture/frame", "inputs": {"tick": 10}
    }})
    assert receipt["result"]["radius"] == 60
```

| Request | Parameters | Result |
| --- | --- | --- |
| `capabilities` | none | Session methods, root ID, unresolved imports and grants |
| `packages` | none | Active manifests with pinned revisions |
| `query` | optional `type`, `relation`, `target` | Matching addresses and typed references |
| `inspect` | `address` | One resolved object |
| `run`, `preview` | `entry`, optional `inputs` and `seed` | Result, trace, steps, configuration and snapshot pins |

A missing external package is reported in `gaps` and fails when referenced. A supplied package with the wrong revision fails when the session opens. Catch `asterion_format.Fault` and inspect its `code` and `context`. The session cannot write, train models or enable host capabilities. The lower-level `Environment.run` API has an optional WebAssembly adapter requiring a matching Wasmtime version and an explicit host grant. The core checks do not exercise that optional backend.

## Compatibility

The JavaScript reader handles v0.1 bytes. This SDK reads indexed v0.2 snapshots and can migrate v0.1 sources. Compare application results across versions. Whole-file hashes, snapshot IDs and receipt structures differ by design. Migration does not translate arbitrary operator semantics or establish publisher trust.

The shared storage, evaluator, type system, migration and component modules come from [the Asterion Files integration revision](https://github.com/Azrazieliz/.asterion/tree/be389d8bda690884c6bb417ce67cc80c4905b5ac/asterion). The public session exposes the portable read-only operations. This distribution excludes product-specific training, inference, intelligence and Executables E01–E09.
