# .asterion — portable computational objects

Version 0.1.0-draft | reference conformance baseline

A format family, not a document reader or an AI wrapper. Files can represent executable intelligence, knowledge, operational assets, learned models, and persistent states. The executor composes version-pinned independent packages into a temporary environment without rewriting their sources. Deterministic execution does not require AI, an internet connection, Nexus, or a particular visual medium.

- [Normative v0.1 specification](spec/FORMAT.md)
- [Language and runtime contract](spec/LANGUAGE.md)
- [Architecture and full capability roadmap](spec/ARCHITECTURE.md)
- [Reference runtime](reference/runtime.mjs)
- [Conformance tests](reference/conformance.mjs)
- [Executable composition example](examples/demo.mjs)

## Try the reference

Requires Node.js 20+ (no npm dependencies).

```sh
node reference/conformance.mjs
node examples/demo.mjs
node reference/cli.mjs inspect examples/generated/Concept.astk
node reference/cli.mjs run examples/generated/Executor.asterion Executor/scale '{"x":7}' examples/generated/Concept.astk
```

The example writes real binary files locally and demonstrates pinned, read-only composition and a checked typed operation. It is not an art-quality demonstration.

## Evidence boundary

The reference core implements an indexed binary container, SHA-256 content addressing, typed object relations, dependency pinning, deterministic integer expressions, entrypoints, assertions, explicit gaps, execution receipts and seeded randomness. It is intentionally a small conformance kernel. Full Asterion conformance requires interactive pages, graphics, motion, audio, pluggable components, machine parity, evolution and optional learned-model/external integration; these are specified, not implemented here.

Production runtime remains planned in Rust. This portable ECMAScript reference is a test oracle, not the production engine. No AI, arbitrary code execution, or network access occurs in core expressions. No assets, secrets or private library content are included.

## Actual binary packages and interactive motion fixture

[Open the four-package kinetic aperture experiment](examples/KINETIC.md). The fixture provides checked procedural 2D geometry and motion with the same machine-readable state used by its browser projection. It is a limited reference profile, not full Studio or artistic conformance.
