# SM8850 native acceleration — WP09 handoff

**Status: connected source continuation authored; integrated build and independent product qualification pending.**

Dedicated branch: `implementation/sm8850-native-acceleration`. Exact base: `b8b7ff2f50d851f56fc0aaafa3aaecdc05037504`. Read-only qualification: `0c2310ccbde3dd32f1fc482eed51f6fed6c74b68`. Source checkpoint before this handoff: `14312a37042c31ac39499fb04c1b9643c23be794`. Controlling Checkpoint 19 SHA-256 verified: `42c47ae74ee097d78acc11ea1df98fc6637c768477fa0d8eccc6cf2e06e742b8`.

This branch implements real native paths, not standalone benchmark wrappers. The source-only restriction was observed: no product build, compilation, tests, inference, training, acquisition, benchmark, migration, installation, deployment or device operation. All standalone evidence is arithmetic evidence only.

## Connected mechanisms

### SM8850-01 — Android public FastRPC, QAIRT and DSP initialization

Declared public FastRPC libraries; explicit local licensed SDK packaging, ARM64 and V81 runtime assets, digest-checked extraction into app-private storage; SM8850 device selection and actual QNN loading.

Source: `native/android/AndroidManifest.xml`, `native/android/package_qairt.py`, `native/android/src/org/asterion/runtime/NativeAcceleration.java`, `native/acceleration/qnn.cpp`.

Limits: Merged Nexus APK, Android linker namespace, packaged SDK ABI and existing signer have not been independently verified. Local SDK redistribution terms and product C++ runtime linkage remain subject to inspection.

Independent acceptance: Build only under later authorization; verify merged manifest, signature identity, APK ABI/SDK versions, exact packaged asset digests, public FastRPC access, QNN initialization and dispatch receipts on the target device.

### SM8850-02 — Cooperative Vulkan matrix operations

Actual KHR cooperative feature and format discovery, subgroup64 FP32 64x64x8 selection, independently compiled static NN/NT/TN layouts, padded row-major kernel, batched and non-square matrix lowering, bias/tails, bounded memory and work, pipeline cache, ordinary fallback and variant receipts.

Source: `native/acceleration/driver.cpp`, `native/acceleration/shaders/cooperative.comp`, `native/acceleration/embed_spirv.py`, `native/android/build.sh`, `native/src/native_acceleration.rs`.

Limits: Only FP32 cooperative operations are implemented for the demonstrated format. Padded and batched integrated paths are newly authored and unqualified. Owned dense contiguous tensor contract; arbitrary external stride layouts are not accelerated by this implementation. GPU FP16/INT8 format enumeration is not evidence of working arithmetic.

Independent acceptance: Run gpu-aligned, gpu-tails-bias and gpu-batched fixtures with variant and independent numerical comparison receipts; exercise unsupported format, alignment, shape, cache invalidation, allocation failure, fence cancellation, device loss and recovery.

### SM8850-03 — Actual phase-aware QNN adjoints

Explicit FP16 linear and batch_matmul input/weight gradient lowering with the required transpositions, mutable RAW input upload each dispatch, phase/argument-sensitive graph identity, bounded retained contexts, synchronous graphExecute on bounded worker, finite/range/error and independent oracle checks, exact boundary guard preservation for output decisions.

Source: `native/acceleration/qnn.cpp`, `native/src/native_acceleration.rs`, `native/acceleration/asterion_accel.h`.

Limits: No general QNN autodifferentiation, INT8 training or NPU optimizer claim. Non-matrix or ineligible operations must retain ordinary/native reference route. Protected input conversions and numerical acceptance over all production ranges require independent verification. Detached vendor execution cannot be forcibly terminated; cancellation withdraws publication and retains private state until vendor returns.

Independent acceptance: Run htp-linear and htp-batched with independent nontrivial transpose/shape/batch references, changed inputs and weights, graph cache reuse/invalidation, range/finite failures, gradient accumulation, fallback, cancellation and repeated execution.

### SM8850-04 — Heterogeneous execution

Separate bounded GPU/HTP gates and retained process caches; shape-specific actual timing observations and eligible route ranking; independent ready matrix-adjoint pair dispatch, shared budget admission, join before gradient promotion; explicit transfer and submission/completion accounting; thermal gate and cancellation. Stable dependency-ready forward graph frontier, real CPU/GPU/HTP worker waves integrated into inference and acquisition, disjoint destination reverse waves integrated into acquisition, cost-ranked engine assignment, admitted scratch, explicit joins, independently compared outputs and adjoints, and per-engine completion/overlap receipts.

Source: `native/src/native_acceleration.rs`, `native/acceleration/driver.cpp`, `native/acceleration/qnn.cpp`, `native/acceleration/asterion_accel.h`, `native/src/native_acceleration_wave.rs`, `native/src/native_acceleration_reverse_wave.rs`, `native/src/owned_inference.rs`, `native/src/owned_training_streamed.rs`.

Limits: Wave scheduling is conservative: at most one job per physical engine, dependency-ready forward nodes, and contiguous reverse nodes with disjoint adjoint destinations. Other nodes preserve serial mathematical order. Costs are invocation-local and need device qualification. Shared zero-copy GPU/HTP memory is unverified and not used; explicit RAW transfers remain. Overlap receipts are submission-window observations, not hardware occupancy or dependency-connected training throughput.

Independent acceptance: Run heterogeneous, dependency-wave and reverse-wave fixtures and independently require the applicable engine receipts, numerical comparisons and actual joined completions. Measure actual observed overlap rather than presuming simultaneous hardware utilization. Exercise competing invocations, cancellation and thermal pressure.

### SM8850-05 — Bounded acquisition and exact streamed learning

Per-node parameter/activation residency, immutable content-addressed f32 activation checkpoints, bounded select layout recomputation with original-byte hash verification, streamed deterministic initialization, f64 reverse adjoints and exact alias accumulation, global clipping after complete adjoints, bounded 65536-element optimizer blocks and authenticated immutable span cursors. Fused FP32 GPU AdamW proposals are independently compared; authoritative f64 moments and correctly rounded f32 master weights remain exact native updates. Scratch isolation, signed history retention (explicit 2..16 generations) and host-authorized exact signed rollback with streamed verification and atomic CURRENT publication. Authenticated bounded operand pages and output span builders; inherited weights imported through chunk visitors; lazy frozen-parameter paging; oversized primitive selection for streamed forward and reverse; exact paged convolution, attention, normalization, elementwise, layout, embedding and other owned operators; ordered FP64 matrix reduction tiling including split reduction axes and actual device tile proposals; private bounded writable adjoint pages with disk metering; paged objectives and gradient merges.

Source: `native/src/owned_training.rs`, `native/src/owned_training_streamed.rs`, `native/src/native_acquisition_storage.rs`, `native/src/native_learning_cycle.rs`, `native/src/native_acceleration.rs`, `native/acceleration/shaders/tensor.comp`, `native/src/owned_training_paged.rs`, `native/src/owned_training_paged_objective.rs`, `native/src/native_kernels.rs`, `native/src/owned_inference.rs`.

Limits: No full 7.05-billion-parameter graph residency, throughput, memory fit or acquired competence has been demonstrated. SDK/driver opaque private allocations are outside explicit buffer accounting. Exact f64 authority can require substantial CPU work; accelerated FP32 proposal does not establish a net optimizer speedup. All nine Executables need not be simultaneously resident; production-wide selective stage partitioning remains to be verified. Paged numerical acquisition is connected. The general inference API still materializes its resident tensors; no claim that arbitrarily large inference graphs fit. Device-backed paging is implemented for matrix tiles. For oversized nonmatrix or aliased scatter shapes, exact native paging is available where policy permits; an unsupported mandatory accelerator route fails rather than weakening declared fidelity. Split matrix reductions retain authoritative ordered FP64 arithmetic; real device proposals are independently compared, not assumed to produce a speedup. Metadata, scratch storage, retained generations, and vendor-private allocations remain subject to actual device and corpus budgets.

Independent acceptance: Run authored streamed storage/recovery/reference fixtures; independently compare uninterrupted versus interrupted/resumed acquisition, exact optimizer moments/weights/steps and multi-stage accumulation, enforce low-memory ceilings including process RSS and vendor allocations, verify signed rollback and stale-scratch recovery, exercise production-sized representative Executables separately.

### SM8850-06 — Phone-host build and dependency closure

Bionic ARM64 phone profile, target/API selection, local native compiler and Rust link wrappers, cooperative shader compilation/embedding, locally licensed QAIRT archive extraction, AAR packaging and ELF/build receipt inspection, offline locked Cargo.

Source: `native/android/build.sh`, `native/android/package_qairt.py`, `native/acceleration/embed_spirv.py`, `native/Cargo.toml`, `native/Cargo.lock`, `native/android/AndroidManifest.xml`.

Limits: Actual local Rust toolchain, product C++ runtime/static-link availability, native symbols and final AAR are not verified. The shared root lock omits ten declared dependencies; no lock generation, checksum invention or build performed. Nexus merged host packaging/signing remains outside this branch.

Independent acceptance: Resolve final integrated Cargo dependency lock, transitive versions, registry checksums, target features and license inventory on the phone after authorization; inspect local C++ runtime/SDK ABI closure, compile locally and verify AAR/host APK.

### SM8850-07 — Independent future product qualification

Opt-in phone-qualification-fixtures feature invokes actual integrated runtime paths, including gpu-aligned, gpu-tails-bias, gpu-batched, htp-linear, htp-batched, heterogeneous, optimizer, fallback, pre-cancel, low-memory; authored storage and exact-boundary fixtures. Added dependency-wave and reverse-wave, Vulkan submitted-work revocation, injected Vulkan loss and recovery, HTP submitted-worker revocation and thermal-signal recovery in explicitly distinct opt-in builds. Authored resident-versus-paged forward, reverse, repeated-destination and objective tests, oversized embedding test, and actual interrupted/resumed streamed acquisition checkpoint/optimizer/evidence comparison.

Source: `native/src/native_acceleration_phone_fixtures.rs`, `native/src/native_acceleration_android.rs`, `native/qa/android/PhoneNativeAccelerationFixture.java`, `native/Cargo.toml`, `native/src/native_acquisition_storage.rs`, `native/src/owned_training_streamed.rs`, `native/src/owned_training.rs`, `native/acceleration/driver.cpp`, `native/acceleration/qnn.cpp`.

Limits: No fixture executed; no pass/fail results exist. Injected faults and host thermal signals are not evidence of physical device loss or actual sustained thermal throttling. Independent signed host orchestration, real target-device product measurements, signed rollback acceptance and production-scale acquisition qualification remain pending.

Independent acceptance: Execute the authored fixtures in the subsequently authorized independent phone build. Preserve independently signed source/build/input/output/reference/dispatch/memory/thermal/cache and checkpoint receipts. Verify host authority, exact signed rollback and production-scale interruption/recovery; do not promote standalone arithmetic measurements.

## WP09 source reconciliation

Snapshot intersections relative to the pinned shared base (recheck on final branch heads):

- shared: `implementation/checkpoint19-code-only` at `b8b7ff2f50d851f56fc0aaafa3aaecdc05037504`; observed overlapping paths: none returned.
- qualification: `qualification/sm8850-phone-readiness` at `0c2310ccbde3dd32f1fc482eed51f6fed6c74b68`; observed overlapping paths: none returned.
- WP04 (Dot): `implementation/wp04-geometry-motion` at `958fff1780a22dde1c82c49a469f4b84b7194f18`; observed overlapping paths: `native/Cargo.toml`.
- WP07: `implementation/wp08-06-intelligence` at `41987b32f4450d8e73316492543c9e50df6d587e`; observed overlapping paths: `native/src/native_learning_cycle.rs`.
- WP08: `implementation/wp08-native-completion` at `f5a055580b698d186174467c656ea28d37de1bcf`; observed overlapping paths: none returned.
- WP03: `implementation/wp03-05-production` at `369daf0224bceacf3691ca0736147f456a804e54`; observed overlapping paths: `native/Cargo.toml`.

Preserve all newer WP01/WP02 infrastructure; resolve WP04/WP03 Cargo.toml and WP07 native_learning_cycle.rs overlaps semantically, not by replacing whole files. Preserve the existing authority and evidence semantics alongside the explicit signed acquisition rollback. No other branch was merged, modified or force-pushed.

## Nexus host handoff

Coordinate with the Nexus specialist: reconcile the actual merged application manifest with the following public declarations:

```xml
<uses-native-library android:name="libcdsprpc.so" android:required="false" />
<uses-native-library android:name="libadsprpc.so" android:required="false" />
```

Preserve supported public linker namespace access, extractNativeLibs=true, ARM64 packaging, target SDK 35 or supported higher, and the exact installed signing identity. The diagnostic APK's signer is not a production signer. Initialize NativeAcceleration using verified app-private V81 assets before use; preserve process memory grants, trusted host thermal notifications, cache ownership, ABI and explicit cancellation. Do not copy private vendor system libraries or weaken Android security.

## Phone-local build and dependency obligations

The phone profile is source-authored, not built. Use the qualified Bionic ARM64 environment, with actual supported Rust target and compiler/linker wrappers; inspect local C++ runtime/static-link availability and SDK ABI closure. The owner archive remains at `/sdcard/Download/v2.50.40.260831.zip` (owner-observed SHA-256 `e821833cff67b0c55a413c920658cf9132a92e06309b6c26900149fd1a8809da`). Verify local license/redistribution terms, package only permitted SDK material, and keep SDK and keys local. Qualification observed Java 25, clang/LLVM 21.1.8-2, shaderc 2026.2, Vulkan headers/tools 1.4.354, and aapt2 2.19. Older aapt2 required API 34 resource linking while Java compilation used the API 35 jar; do not lower target SDK merely to accommodate the resource linker.

The existing root Cargo.lock is not closed. Missing root declarations: `zstd` (0.13), `unicode-normalization` (0.1), `unicode-segmentation` (1.12), `fs2` (0.4), `cpu-time` (1), `zip` (2.4), `serde` (1), `num-bigint` (0.4), `symphonia` (=0.5.5), `flacenc` (=0.5.1). Final integrated dependency resolution must preserve manifest features and exact pins, official registry checksums, transitive closure, target ABI, and licenses/SPDX inventory. Do not fabricate checksums or claim --locked success before verification.

## Source continuation and acceptance boundary

The prior implementation groups have received connected source implementations:

- Oversized acquisition primitive, objective and adjoint paging; inherited parameter chunk streaming; actual forward and reverse matrix tile dispatch.
- Dependency-ready CPU/GPU/HTP forward scheduling and conservative disjoint reverse graph waves.
- Authored opt-in actual-submission fault injection, graph-wave, thermal recovery, paged numerical reference, oversized parameter and streamed continuation fixtures.

The resident inference API remains distinct from storage-backed acquisition. No whole-model memory fit, physical accelerator occupancy or sustained training rate is claimed. Explicit mandatory routes that cannot execute an oversized nonmatrix or aliased scatter topology must reject rather than silently weaken the declared route policy. Optional paths use the exact owned native paged reference.

Remaining integration and independent acceptance:

- Final merged source reconciliation, dependency closure and independent target-device qualification.
- Verify actual integration of native paging and wave paths with all final owner-branch executable graphs, including required-device unsupported shape handling.
- Independent signed fixture orchestration and production-size acceptance require the separately authorized host and signing identity.

Future diagnostic cases: gpu-aligned, gpu-tails-bias, gpu-batched, htp-linear, htp-batched, heterogeneous, optimizer, fallback, pre-cancel, low-memory, dependency-wave, reverse-wave, vulkan-inflight-revoke, vulkan-loss-recovery, htp-inflight-revoke, thermal-recovery. The Rust fixtures additionally compare paged algebra/objectives against resident reference, exercise an embedding parameter larger than the numeric memory grant, and compare actual streamed continuation with uninterrupted acquisition. Fault injection is not a physical failure claim. Execute only after explicit authorization and preserve independent receipts.

Machine-readable counterpart: `implementation/sm8850_native_acceleration_reconciliation.json`.

WP09 belongs to the final integrator. This handoff is neither a merge nor WP09 execution.
