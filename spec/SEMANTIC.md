# Native semantic modification profile 1

The computational object remains authoritative. Host presentation and contextual editing use the same snapshot addresses and typed contracts as the machine ABI. The first semantic profile is deliberately bounded, fail-closed and independent of AI. It is not a universal semantic interpreter.

## Requests

- impact: targets (local qualified addresses or IDs). Reports conservative transitive local qualified-address impact. Not-reached is not a proof of independence; unknown/opaque/external consequences stay unresolved.
- semanticPreview / semanticModify: expected main revision, changes (target ID/address or {type: type-name}, path as JSON Pointer under /value or /refs, value, optional before equality), optional source (complete incremental language unit) and explicit replace list, preserve (local IDs), preconditions and postconditions (root entry, inputs, equals). Changes must be disjoint. Source replacement requires editable operators, preserving signature, contracts, relations and authority. New source objects are editable. Protected independent packages are never modified.
- semanticPreview evaluates a private temporary copy and returns the before/after changes, impact, static validation and supplied evaluation results, candidate revision and plan digest. semanticModify repeats validation and optionally checks the preview digest before one CAS commit. No evaluation is automatically published. Both need an explicit host edit grant; ordinary source/author calls remain backward compatible.
- semanticDiff: revision to compare with current root, returning actual changed object content and local impact.

The initial propagation policy is invalidate/recompute on next execution, not persisted automatic rewriting. Results are evaluated from the selected snapshot. Evaluation checks are bounded root operations with no Wasm grant, not general proof or independent external certification. Supported affected operators undergo static analysis; explicit typed relations and schemas are validated. Private candidate staging currently copies the committed v2 database (main only), and scans up to 4096 objects / 32 MiB. This is intentionally not an incremental large-corpus implementation. More efficient overlay staging, complete dynamic dependency tracking, per-object cache reuse, source signature evolution, working sessions, collaboration, and richer constraint solving remain open.

## Binding expansion requirements

The project retains all previously established obligations: presentation is the default human experience; contextual selection maps to authoritative objects; machine inspection is an explicit layer. Extend this contract to scoped semantic selectors, richer pre/postconditions, independent evaluation, controlled reference upgrades, inverse synthesis, virtual objects, representation conversion, document-defined tools, hypothesis discovery, signatures, encryption, collaboration, profiling, compression and optional distribution. Do not equate this initial profile with universal intelligence.
