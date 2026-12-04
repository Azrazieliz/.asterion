# Asterion computational packages

Asterion packages combine individually addressable knowledge, executable operators, assets and revision history. The v0.2 implementation includes a standalone executor, an offline Studio, a Python SDK, an independent Rust reader and a JavaScript conformance implementation.

**[Capability ledger and acceptance evidence](evidence/CAPABILITIES.md)** · [v0.2 wire and execution profile](spec/V2.md) · [binary packages](samples/packages) · [source examples](samples/source)

## Open a package

Use Python 3.11 or later. The core reader, executor and Studio use the standard library. Install the optional compiler, SMT and Wasm dependencies to run their respective profiles.

```sh
python -m pip install -r requirements.txt
python -m asterion inspect samples/packages/FieldNotes.asterion
python -m asterion verify samples/packages/FieldNotes.asterion
python -m asterion studio samples/packages/FieldNotes.asterion
```

Open the loopback URL printed by Studio. The field notes contain a linked survey, a queryable table, and a playable operational asset. Studio can open another file, link an exact dependency, inspect relationships, compare revisions and export a selection. Run the editable wave experiment on a working copy.

```sh
cp samples/packages/Waves.asterion /tmp/Waves.asterion
python -m asterion studio /tmp/Waves.asterion --edit
python -m asterion rpc samples/packages/Waves.asterion '{"method":"run","params":{"entry":"Waves/frame","inputs":{"tick":7}}}'
python -m asterion compile samples/source/archive.ast NewArchive.astk
```

## Computational examples

| Package | Executable operation |
|---|---|
| FieldNotes.asterion | Browse a document, filter imported station records and play embedded audio |
| Archive.astk | Execute the deeper query on a typed dataset |
| Inclusion.asterion | Check deduction, discharge an integer obligation and inspect a missing definition |
| Waves.asterion | Play an interference timeline, edit an amplitude and replay frames |
| Acoustics.astk | Resolve embedded Echo.asta with original waveform bytes and its sample-time operator |
| Ione.astk | Inspect a character identity and namespaced Astra metadata |
| Cranial.asterion | Compose two independent knowledge packages and execute a Rust-built Wasm tissue constructor |
| Projection.astmodel | Run a dense projection with initialized or fitted rank-one adapter weights |
| Evaluator.asterion and Calibration.astmodel | Generate virtual observations and replay an independently evaluated parameter revision |

```sh
python -m asterion studio samples/packages/Cranial.asterion --wasm \
  --dep samples/packages/ConceptMechanics.astk --dep samples/packages/Ione.astk
python -m asterion rpc samples/packages/Projection.astmodel \
  '{"method":"model","params":{"address":"Projection/linear","adapter":"adapter","conditioning":{"interface":"feature-pair/v1","values":[2,1]}}}'
```

Select **Construct surface** in the cranial study. The construction is a partial cranial organ with three connection strategies. The character's full production appearance and owner acceptance remain open.

## Conformance and integration

```sh
node reference/conformance.mjs
node examples/kinetic-test.mjs
python -m unittest discover -s tests -v
cargo build --locked --manifest-path native/Cargo.toml
PYTHONPATH=. python tests/cross_language.py
PYTHONPATH=. python tests/large_file.py
```

Studio interaction tests use Playwright Chromium. Optional ONNX tests run the compiled graph on ONNX Runtime's CPU provider. ABI versions are pinned in each executable component. Historical specifications, the kinetic experiment, hashes and all v0.1 tests remain in the repository. The native Android reader and execution work is in [the canonical Astra integration](https://github.com/Azrazieliz/AsterionArt/pull/15).

- [Historical v0.1 format](spec/FORMAT.md)
- [Historical expression subset](spec/LANGUAGE.md)
- [Original architecture and owner authority](spec/ARCHITECTURE.md)

The [Array](samples/packages/Array.astk) fixture has an articulated, skinned hydrophone carrier. The [Cells](samples/packages/Cells.asterion) fixture computes and displays the time history of a periodic cellular automaton.
