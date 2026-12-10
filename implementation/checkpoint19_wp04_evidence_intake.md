# WP04 independent acceptance evidence intake

Use this to locate and hand off originals for the blocked cases. It is not a new upload format or permission to acquire or disclose material, and it cannot mark a case passed.

## Handoff inventory

For each case or existing capture cohort, record the case/requirement IDs, a private read-only source location or immutable package pin, owner and allowed use, original file SHA-256, MIME type and provenance. Record the role (construction, calibration, held-out original, or independent evaluator) and any declared camera calibration, units, clock, and byte/pixel limits required by that case. If the original is missing, record that it still requires acquisition. Group cases only to inventory common inputs; check each case's separate partition and exclusivity rules before reuse.

An existing package pin is `{namespace, revision, signedManifestChunk, closureDigest}`. Do not paste raw material, signing keys, credentials, protected paths, or access tokens into chat. Follow the existing authorized private intake for any approved transfer. If a namespace signer is not enrolled, supply only its public identity to the host operator.

## Validation

1. Confirm read and evaluation grants, signer trust, and byte digests before running anything. Keep held-out evidence and evaluator authority separate from candidate production and fitting.
2. Follow the actual gate schema. For example, [G02](../asterion/owned/wp04_g02_geometry_qualification.py#L105-L147) validates per-view projections, markers, distinct raw hashes and calibrated views for held-out poses. [D24 registered paint](../asterion/owned/wp04_d24_registered_paint.py#L24-L52) expects a separately frozen evaluator-only original PNG and predeclared probes. A generic capture bundle does not replace these case-specific inputs.
3. [Bind the independently enrolled evaluator](../asterion/owned/wp04_instrument_enrollment.py#L169-L199) with the actual trusted context and executable profile. Its namespace and revision must differ from the candidate's. Verify actual reopened observations, not a result copied from a candidate, a test fixture, or a separately asserted score.
4. Record the exact source SHA, case ID, immutable capture and evaluator pins, and measured receipts. Mark each unresolved case as missing evidence, not passed. Successful source regressions and accepted independent evidence are different gates.
