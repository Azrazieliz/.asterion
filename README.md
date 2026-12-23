# .asterion

[![Core conformance](https://github.com/Azrazieliz/.asterion/actions/workflows/conformance.yml/badge.svg?branch=main)](https://github.com/Azrazieliz/.asterion/actions/workflows/conformance.yml)
**v0.1.0 draft** · [Format](spec/FORMAT.md) · [Language](spec/LANGUAGE.md) · [Reference runtime](reference/runtime.mjs) · [License scope](LICENSE.md)

**Package data and the operations that use it, then replay a computation offline.** An `.asterion` package can refer to an exact version of a separate Knowledge file. The reference runtime checks the dependency, runs a typed operation and returns a receipt with the inputs, result, package digests and execution trace.

Use the MIT-licensed specification and JavaScript runtime to build a reader, inspect a package or compare an independent implementation against the reference. The runtime has no npm dependencies.

## Run a two-file example

Use Node.js 20 or newer. From a POSIX shell, run the following commands.

```sh
git clone --depth 1 --branch main https://github.com/Azrazieliz/.asterion.git asterion-format
cd asterion-format
node examples/demo.mjs
```

The demo writes two files under `examples/generated/` and prints a receipt. The Knowledge file `Concept.astk` supplies a scale of **3**. The operator in `Executor.asterion` multiplies its input **7** by that value. Look for `"result": 21` and two entries in `dependencies`.

Run the same operator with a different input, without rebuilding either file.

```sh
node reference/cli.mjs verify examples/generated/Concept.astk
node reference/cli.mjs run examples/generated/Executor.asterion Executor/scale '{"x":9}' examples/generated/Concept.astk
```

The result is **27**. Omit the final path to see `E_DEP`, or supply `{"x":0}` with both files to see `E_CONSTRAINT`. The runtime also rejects a replacement Knowledge file whose ID matches but whose digest has changed.

## Build a compatible tool

| Task | Start here | What to check |
| --- | --- | --- |
| Read or write a package | [Binary layout and manifest](spec/FORMAT.md) | Header, canonical JSON, block offsets and content hashes |
| Resolve dependencies | [Composition rules](spec/FORMAT.md#5-composition) | Exact package digests, direct imports and typed references |
| Implement an evaluator | [Expression language](spec/LANGUAGE.md) | Input types, evaluation order, execution budgets and error codes |
| Inspect an existing file | [Command-line interface](reference/cli.mjs) | `inspect` prints the manifest, `verify` checks the package and `query` lists the composed objects |

For example, a reader can inspect a manifest before deciding which blocks to verify. Run this from the repository root after the demo.

```sh
node --input-type=module <<'JS'
import { readFileSync } from 'node:fs';
import { runtime } from './reference/runtime.mjs';

const pkg = runtime.open(readFileSync('examples/generated/Concept.astk'));
const { id, profile } = pkg.manifest();
pkg.verify();
console.log(id, profile, pkg.get('Crystal').value.scale); // Concept knowledge 3
JS
```

## Check interoperability

```sh
node reference/conformance.mjs
node examples/kinetic-test.mjs
```

The [core suite](reference/conformance.mjs) checks canonical bytes, corruption handling, dependency mismatches, type errors and repeatable execution. The [kinetic aperture](examples/KINETIC.md) combines four binary packages. Its tests check 21 frames of geometry and compare full receipts after reordering the input packages. The browser viewer draws the same coordinates that a headless client receives.

[The conformance workflow](.github/workflows/conformance.yml) runs both suites and the CLI example on pushes and pull requests. Asterion Nexus [pins this repository as a submodule](https://github.com/Azrazieliz/AsterionNexus/blob/132ea08c12d62c2b655297216542145961a3e612/.gitmodules) for Android integration.

## Implementation status

The v0.1 reference keeps packages in memory and evaluates bounded expressions. The same packages, entrypoint, inputs and seed produce a repeatable receipt. Package hashes check content integrity. They do not authenticate the publisher.

The [architecture roadmap](spec/ARCHITECTURE.md) covers streaming, richer media and extensible computation. Those capabilities are outside the current reference profile.

## Report an interoperability issue

[Open an issue](https://github.com/Azrazieliz/.asterion/issues/new) with the specification section, commit, runtime version, smallest shareable input, expected result and actual receipt or error code. Use synthetic data for private packages. For a pull request, include a regression case and the results of both checks above.

## License

The **[MIT License](LICENSES/MIT.txt)** covers the format and language specifications, the JavaScript reference runtime and its CLI. **Asterion Executables E01–E09 remain proprietary.** See the [exact file list and exclusions](LICENSE.md) before redistributing anything.
