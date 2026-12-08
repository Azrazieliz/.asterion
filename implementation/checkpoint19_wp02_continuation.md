# Checkpoint 19 continuation: WP02

Entry source `1d7ac7c466d3b03d137258216600a643f2a3b22b`. Owner authorized WP02 after the Character-roster clarification. Strictly code-only; Nexus stays read-only and no product, build, test, migration, corpus or device work ran.

## ASRC-010: scoped private edit and publication memory

The private staged-edit path now reserves the actual before/candidate contexts and planned writer metadata separately. Its nested record materialization, indexing, verification, signer and closure check no longer receive the full ambient budget while that state is live. Once the writer is released, native reader/scope memory is charged separately. The shared writer uses the caller's free budget instead of accounting for the same snapshot a second time. Publication restores the caller's ceiling on failure and returns the writer allowance before subsequent reopen/coordinator work. Work, read, output and shared-meter counters are not refunded when a memory phase exits. A nested failure fixture was authored only. This is a bounded ASRC-010 slice, not aggregate accounting closure.

## Next connected work

- `native/src/native_wire.rs`, `native/src/native_memory.rs`, `native/src/neutral/container.rs`: trace simultaneously retained request/FFI copies, parser/codec work, seek/storage history and closure lifetimes under the shared grant. Test source should model cancellation and retry without refunds.
- `native/src/native_session.rs::publish_reserved`, `native/src/native_transactions.rs`, `native/src/operative/transactions.rs`: distinguish a durably committed revision needing reopen from a precommit failure; preserve exact common-vector fences and reconcile authority/interruption before extending the next fault fixture.
- ASRC-010 and ASRC-011 remain open; the source-only phase cannot qualify any runtime behavior.
