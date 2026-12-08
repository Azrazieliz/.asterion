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

- ASRC-007 remains open. JPEG and WebP original decoding still enters full-frame bounded generic decode. Need bounded regional/scanline decode for those codecs, including progressive/lossless cases, and authenticated compressed-resource reads without compulsory whole compressed JSON materialization. Explicit unsupported is not completion.
- High-resolution detail currently conditions primarily on retained overview latent; connect actual source-native region detail, full-resolution localized correction, unaffected-byte/pixel preservation and dependency-aware overlap checks. Preserve independent anime production.
- Verify acquired conditioning numerical equivalence independently in future phase; the separable implementation uses floating point accumulation and final quantization, not an asserted byte-identical result to the historical generic resize.
- E02: remaining camera/optics/sensor noise and general direct native Knowledge physical constraints. K03/K04: independent native study fixtures and acceptance integration.
- Independent held-out artistic/identity/physical quality, direct use of unfamiliar compatible knowledge, ordinary/specialist distinction, export and recovery acceptance remain binding.
- Integration: Dot owns shared budgets, grants and transactional persistence. This change uses existing owned inference Budget; reconcile with newer shared owned_video.rs/owned_codec.rs changes. Interface agent may bind a window input only when the corresponding typed declared codec/operation is available; no duplicate interface, corpus or runtime added.
- No build, product run, tests, inference, training, acquisition, migration, benchmark or device operation authorized or performed. All source-only corrections are unqualified.
