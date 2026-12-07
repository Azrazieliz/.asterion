# Checkpoint 19 continuation: WP01

Starting source: `1856adc12be2453f963f066244c8c6992df4cf4f`. Canonical direction: issue #2. Source only; no migration, tests or product execution.

## Native Fusion archive stage and activation

The existing signed K07 session now admits `nativeCanonicalMigrate`, separately from `nativeCanonicalSync`. A trusted opening host supplies `taskRuntime.canonicalMigration` with `migrationGrant`, exact native `namespace`, pre-stage `baseline` and immutable `source`. The latter uses `asterion.fusion-legacy-json/1` and includes the archive SHA-256, canonical header digest, ordered projection-chain digest, source identity/revisions, historical authority and epoch, and exact count. It is an Asterion evidence envelope, **not** a purported description of Fusion's unavailable original archive format.

1. `begin` admits the authority-reviewed namespace/semantics/counter header against the exact native revision. The header includes `legacyMembers`, mapping original and correction JSON member names to exact byte count and SHA-256. Its digest is Asterion's canonical hash under `canonical-snapshot-header/v1`.
2. `retain-member` binds bytes to the named member pin, rejects ambiguous JSON and retains exact bytes. `page` consumes ordered, bounded projection pages; each normalized entry supplies `legacyOrigins` with member name, JSON pointer, and the original raw record. Native checks pointer/value equality against the verified documents and preserves the payload and attribution. Projection chain starts at JSON null and hashes `{prior, first, pageSha256}` under `fusion-json-canonical-projection-chain/v1` for every accepted page. Owner-normalized projection and raw bytes are separately pinned; one does not substitute for the other.
3. `verify` uses the real staged object/index sweep, checks exact counts, projection chain and retained membership, and durably reaches ready **without** changing the live authority. `abort` abandons the stage while retaining the historical revision and evidence.
4. `activate` requires a separately approved host activation, actual legacy-writer freeze confirmation/receipt and exact current head. It publishes the validated object/index set through the existing guarded K07 publication path. The historical external pointer becomes evidence, not a delegate, and normal native owner-authorized canonical actions use the retained K07 counters and signed authority. It does not assert empirical qualification or revive the legacy writer.

The host must verify the archive container itself and attest that the normalization manifest/projection covers **all** authoritative source members, row identities, and later corrections. Exact archive filenames, schema, the source-population mapping, and any exceptional historical identifier forms cannot be inferred. No actual archive was available; no migration occurred. The current bounded raw-member API admits whole members within its cap and does not yet support incremental parsing of oversized original JSON members. Post-activation rollback to an older authority without losing new native decisions needs an explicit coordinated recovery path; pre-activation abort and signed history are not equivalent to that rollback. Character operational associations must still pass actual independent admission, not a historical association label.

## Next implementation entry points

- `native/android/src/org/asterion/runtime/NexusAcquisition.java` and `native/src/native_nexus_corpus.rs`: connect embedded-only opening and observed unverified inventory to explicit verified snapshot acquisition, without a remote canonical mutation capability.
- `native/android/src/org/asterion/runtime/NexusCorpusClient.java`: same-APK live authorised metadata/original source already exists; restrict dispatch and meter native decode/stream and seal stages.
- `native/src/canonical_legacy_evidence.rs` and `native/src/canonical_external.rs`: actual archive schema/mapping, correction precedence and independent inventory reconciliation; bounded oversized member support and signed safe rollback. Do not invent archive semantics.
- `native/src/native_collection_runner.rs` and `native/src/canonical_catalog.rs`: recheck durable native K07 association publication across resumes and old-to-new authority cutover.

Future source fixtures are authored for evidence retention, ordered page/pointer integrity and non-automatic activation; they remain unexecuted.
