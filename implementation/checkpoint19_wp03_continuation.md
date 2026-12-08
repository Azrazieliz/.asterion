# WP03 — Anime and Realistic production continuation

Controlling base: 908f0a907c56f36f59e9bdd60b8324a01cfb03ff.
Controlling specification SHA-256: 42c47ae74ee097d78acc11ea1df98fc6637c768477fa0d8eccc6cf2e06e742b8.
Branch: implementation/wp03-05-production. Strict code-only. WP03 source incomplete; WP04 and WP05 not begun.

## Correction WP03-001 — connected bounded original PNG conditioning

Source commits: 92417226edcf47bf8e8ff0e87cbbf0c71b267540, d73958edcfc3f6b36f56e20f650d8853b87d9fc9, ecf58689f6d60ec8fc418fd41f4538dbd5853efc.

- native/src/owned_png_conditioning.rs: generic still PNG scanline/Adam7 decoder. Validates coded extent, CRC, legal color/depth, palette/transparency, EXIF orientation, contiguous IDAT, exact zlib termination, expanded extent. Supports source-coordinate windows with separable Lanczos3 and bounded scanline/destination storage, including low-bit indexed/grayscale and 16-bit source conversion to existing RGBA8 conditioning semantics. Allocates no complete decoded source canvas. No change to source bytes or canonical representation.
- native/src/owned_video.rs: exposes the connected generic decoder; existing full-frame video paths unchanged.
- native/src/owned_codec.rs: actual media.decode route uses the bounded decoder for PNG when conditioningExtent is declared. Optional conditioningWindowInput names a required nullable [x,y,width,height] source-oriented window port; non-PNG window requests return explicit unsupported. Keeps existing tensor shape/channel contract, actual source digest and source metadata. Existing E01/E02 high-resolution overview and other conditioning callers benefit without new receiver training. Distinct implementation metadata; no numerical equivalence or calibration claim.
- Future native fixtures authored in owned_png_conditioning.rs: palette/alpha, native window code values, Adam7, extra expansion and bounded-memory original conditioning. Not executed.

## Remaining / next entry points

- ASRC-007 remains open. JPEG and WebP original decoding still enters full-frame bounded generic decode. Need bounded regional/scanline decode for those codecs, including progressive/lossless cases. Other full-image evidence callers still need the authenticated range projection where applicable. Explicit unsupported is not completion.
- High-resolution detail currently conditions primarily on retained overview latent; connect actual source-native region detail, full-resolution localized correction, unaffected-byte/pixel preservation and dependency-aware overlap checks. Preserve independent anime production.
- Verify acquired conditioning numerical equivalence independently in future phase; the separable implementation uses floating point accumulation and final quantization, not an asserted byte-identical result to the historical generic resize.
- E02: remaining camera/optics/sensor noise and general direct native Knowledge physical constraints. K03/K04: independent native study fixtures and acceptance integration.
- Independent held-out artistic/identity/physical quality, direct use of unfamiliar compatible knowledge, ordinary/specialist distinction, export and recovery acceptance remain binding.
- Integration: Dot owns shared budgets, grants and transactional persistence. This change uses existing owned inference Budget; reconcile with newer shared owned_video.rs/owned_codec.rs changes. Interface agent may bind a window input only when the corresponding typed declared codec/operation is available; no duplicate interface, corpus or runtime added.
- No build, product run, tests, inference, training, acquisition, migration, benchmark or device operation authorized or performed. All source-only corrections are unqualified.

## Correction WP03-002 — connected authenticated compressed PNG source ranges

Source commits: 2768e3191dcb940e0ce1b86683630121f3e413a0, fed68d6200fc3167ccd84cebac00593a71f96d10, cde72d43743ecf82141543f3a93083f1bebe6f20, 92b304fd7143fd2eee1c9bb9daaa743428b1297f, d54b785c302c97704949c95cba65a471c81e9bb4, b674bfadeb979a62c5a67bf64a9e4dd2f3408f2a.

- `native/src/owned_png_conditioning.rs` now accepts an immutable range source as well as a memory slice. Chunk CRC, complete original SHA-256, EXIF IFD0, palette and tRNS are checked over bounded reads; inflation uses a bounded second-pass IDAT buffer. No full compressed/decoded original is required in the range-backed route.
- `native/src/owned_image_resource.rs` implements cached bounded resource reads, explicit source size/pixel/channel/window bounds, matching the actual resource digest, disjoint read/decode memory and work ceilings, preserving the existing read meter and settling observed numerical work on failure. Future digest/shape/range fixture authored, not run.
- `native/src/native_session.rs` adds the narrowly scoped generic `conditionImage` native query alongside `resourceInfo` and `readResource`. Same exact immutable revision, whole-object selector, lease, cancellation, transient/native resource reader, and post-call lease reauthorization; no new authority model. Dot should reconcile this small hook with concurrent shared accounting changes.
- `asterion/owned/executable_providers.py` and `asterion/owned/visual_tiling_native.py`: high-resolution E01/E02 task now actually selects the authenticated range-backed path for PNG source overviews, preserving source handle, actual SHA-256 and conditioning metadata in the continuation. JPEG/WebP still use the existing bounded legacy path.
- New typed generic query fields: `codec`, `maximumSourceBytes`, `maximumPixels`, `conditioningExtent` [w,h], `conditioningChannels`, `window` null or oriented [x,y,w,h]. Source selector and pin fields follow the existing scoped_request contract. Returns `pixels`, `sourceSha256`, `native`. No receiver fitting. The operation has no authority to alter canonical source bytes.
- Next entry points: complete high-resolution region selection, exact unaffected-content preservation and original detail conditioning; implement bounded JPEG/WebP; connect applicable calibration and acquisition paths. Source streaming does not establish artistic or empirical qualification.
