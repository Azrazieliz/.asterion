# WP05 — Sound, Artist and Voice (source-only)

Started from the verified shared checkpoint 08dc826. WP01/02 are unchanged; WP06 starts only after WP05 actually closes. No branch integration, build, tests, inference, training, acquisition or device work has been performed.

## Implemented source

- Independent acoustic-decay instrument consumes the independently decoded conventional PCM and held-out measured response, including the native NumPy tensor transport. It debits band/filter and actual tail fitting, compares only supported decay regimes, and returns unknown for silence or truncated/unsupported evidence. The first future fixture covers null evidence and malformed clock/shape. Paths: `native/src/native_independent_audio.rs`, `native/src/native_independent_metrics.rs`, `asterion/owned/independent_metrics.py`.
- E05 laboratory cards expose `soundMode=auto|music|acoustic|hybrid` without requiring a written prompt. Ordinary and long Sound apply the selected mode to real score admission, including direct imported native scores; long Sound retains the constraint in its authenticated request and state. No synthetic default score is substituted if the admitted search cannot satisfy the mode. Paths: `asterion/owned/{sound_native,sound_continuation_native,executable_providers}.py`.
- E06 laboratory exposes `deliveryMode=auto|speech|singing` and an optional `voiceIdentity` clip. The selectable Character offer is the K01 `character.voice` contract (`asterion:voice/performance` → `asterion:voice/realization`), not a transferred weight pack, inferred speaker label, or generic file selector. Existing native contextual clip discovery, active lease, exact independent conformance binding, and invocation enforce compatibility. Speech with selected original audio can consume the actual admitted transcription; other production needs supplied vocal content or a native score, not a mandatory free-form prompt.
- The E05 `correct/stem-level/<profile>` action binds the exact selected local isolated stem and its retained native pre-master state, changes only that source's gain envelope, reruns the original mix/master graph, and exports a new candidate. It does not retrieve the old mix as a synthesis surrogate or regenerate unaffected performances. The native source card accepts multiplier 0–4; no retroactive rebuild of earlier result objects or long-form blocks is implied.

## Interface and integration boundary

WP08 should call the existing `derivativeDescribe` through the native host for typed parameter/control descriptors; native score/part audition routes already include `viewScore`, `mediaStem`, `mediaCompare`, and the ordinary pinned audio window. No Nexus changes and no WP08 branch merges. Numerical instruments are existing `evaluation.measure/*` exports and consume independently decoded files and protected truth. They do not establish listening quality, artistic competence or speaker identity.

The short and resumable E05 forms carry the same `soundMode` options. E06 clip controls should populate the signed cooperation slot by exact offered handle, including namespace, revision, operation, lease, epoch, generation and binding. Vocal performance uses `transcript`, optional typed `score` and optional selected source audio; visual score controls should not encode note gestures in an instruction string. Parallel WP08 edits in `executable_providers.py` must preserve the E05/E06 domain-specific forms and signed cooperation declarations.

## Next source entry points and deferred proof

ASRC-009, Artist composition/studies and E06 vocal/linguistic mechanisms remain open. Subsequent checkpoints will identify each actual source witness and remaining gap. Independent G07/G08 listening, attributed identity, multilingual acceptance and physical playback are deferred; no absent owner recordings or authorizations are manufactured.

- Added independent voice-periodicity and stem-additivity instruments. The first measures F0 from decoded PCM against external frozen voicing/timing windows using cumulative mean normalized differences; the second measures exact independently authorized linear stem reconstruction without treating nonlinear mastering residuals as an error. Neither result asserts intelligibility or perceptual artistry. A synthetic signal fixture was authored only.
