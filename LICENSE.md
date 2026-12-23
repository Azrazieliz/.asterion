# License scope

This repository contains MIT-licensed infrastructure and proprietary material. There is no repository-wide MIT grant.

## MIT-licensed infrastructure

The [MIT License](LICENSES/MIT.txt) applies to the following files with an MIT SPDX identifier. These include the format and language, shared runtimes, Python SDK, CLI tools, integration examples, tests and conformance workflow. Include the copyright and permission notices when distributing copies or substantial portions. The [SDK license](sdk/python/LICENSE) carries the same text.

- `.github/workflows/conformance.yml`
- `examples/KINETIC.md`
- `examples/demo.mjs`
- `examples/kinetic-fixture.mjs`
- `examples/kinetic-test.mjs`
- `examples/kinetic-viewer.mjs`
- `examples/kinetic.html`
- `reference/cli.mjs`
- `reference/conformance.mjs`
- `reference/runtime.mjs`
- `sdk/python/README.md`
- `sdk/python/asterion_format/__init__.py`
- `sdk/python/asterion_format/__main__.py`
- `sdk/python/asterion_format/components.py`
- `sdk/python/asterion_format/engine.py`
- `sdk/python/asterion_format/migrate.py`
- `sdk/python/asterion_format/sdk.py`
- `sdk/python/asterion_format/store.py`
- `sdk/python/asterion_format/typesystem.py`
- `sdk/python/pyproject.toml`
- `sdk/python/tests/test_interop.py`
- `sdk/python/tests/test_store.py`
- `spec/FORMAT.md`
- `spec/LANGUAGE.md`
- `tools/check_license_scope.py`

## MIT-licensed binary fixtures

Only these four specific example packages are included. SHA-256 identifies their exact bytes. They are small procedural geometry fixtures, separate from the product Executables.

| File | SHA-256 |
| --- | --- |
| `examples/kinetic/Aperture.asterion` | `c1cf50ea024a82229af8bfe7fe0ee71d5fc010439759aea72fe1c5767d8d8b46` |
| `examples/kinetic/Mechanism.astk` | `f5f3f5544068ac6319b1710e3f27d8d767220de50cbf670af3458496874606a5` |
| `examples/kinetic/Motion.astk` | `6da51da4834411070251ad451cc17f187763c43b77df06ed5e86091bfd4b4c3b` |
| `examples/kinetic/Palette.asta` | `00894dc8475cebd535b47af43fc85433cd729ac11aca9b40d8885dd271e18838` |

## Reserved rights

**Asterion Executables E01–E09 and specialized intelligence remain proprietary.** This grant excludes their implementations, training and inference pipelines, learned state, product-specific Knowledge, models, production assets and application code. It does not license Control, Nexus, NoWorld or Games, or any separate repository linked from the documentation.

This grant covers only the identified material. It does not extend to other files or versions merely because they share a directory, branch, filename, format or interface. Using an MIT-licensed tool to handle a package grants no rights to the package itself.

All rights to other Azrazieliz material are reserved unless separately licensed. Third-party material remains subject to its own terms.
