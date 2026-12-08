# WP05 — Sound, Artist and Voice (source-only)

Started from the verified shared checkpoint 08dc826. WP01/02 are unchanged; WP06 starts only after WP05 actually closes. No branch integration, build, tests, inference, training, acquisition or device work has been performed.

## Implemented source

- Independent acoustic-decay instrument consumes the independently decoded conventional PCM and held-out measured response, including the native NumPy tensor transport. It debits band/filter and actual tail fitting, compares only supported decay regimes, and returns unknown for silence or truncated/unsupported evidence. The first future fixture covers null evidence and malformed clock/shape. Paths: `native/src/native_independent_audio.rs`, `native/src/native_independent_metrics.rs`, `asterion/owned/independent_metrics.py`.
- E05 laboratory cards expose `soundMode=auto|music|acoustic|hybrid` without requiring a written prompt. Ordinary and long Sound apply the selected mode to real score admission, including direct imported native scores; long Sound retains the constraint in its authenticated request and state. No synthetic default score is substituted if the admitted search cannot satisfy the mode. Paths: `asterion/owned/{sound_native,sound_continuation_native,executable_providers}.py`.

## Interface and integration boundary

WP08 should call the existing `derivativeDescribe` through the native host for typed parameter/control descriptors; native score/part audition routes already include `viewScore`, `mediaStem`, `mediaCompare`, and the ordinary pinned audio window. No Nexus changes and no WP08 branch merges. Numerical instruments are existing `evaluation.measure/*` exports and consume independently decoded files and protected truth. They do not establish listening quality, artistic competence or speaker identity.

## Next source entry points and deferred proof

ASRC-009, Artist composition/studies and E06 vocal/linguistic mechanisms remain open. Subsequent checkpoints will identify each actual source witness and remaining gap. Independent G07/G08 listening, attributed identity, multilingual acceptance and physical playback are deferred; no absent owner recordings or authorizations are manufactured.

- Added independent voice-periodicity and stem-additivity instruments. The first measures F0 from decoded PCM against external frozen voicing/timing windows using cumulative mean normalized differences; the second measures exact independently authorized linear stem reconstruction without treating nonlinear mastering residuals as an error. Neither result asserts intelligibility or perceptual artistry. A synthetic signal fixture was authored only.
