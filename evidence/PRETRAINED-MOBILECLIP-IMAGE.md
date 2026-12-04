# Actual image and final-document replay qualification — 2026-12-04

The existing MobileCLIP2 vision model was qualified with an already present publisher image on the paired Windows PC. No model or dataset download occurred, no private reference pixels entered the repository, and the original `.astmodel` was reused without duplication.

## Exact sources and scope

The runtime was the unchanged Windows release from source `e78547c3fae109b0f55f43095d6f28b1b6d9e6b3`, executable SHA-256 `5d54ff484040f3d2a10192c4f109e1a050793a48fa4bd5da4722a991eeb52318`. Its archive came from native CI run `47370243187`, artifact `15860135992`, archive SHA-256 `d17fab57eb4374496f1c0ee7d8717efd55d05c8989fea3f941b5c6ff6928c3aa`; the clean source and executable bytes matched its embedded platform receipt.

The prior independently stored model retained revision `ba149692d8a75bb0e504940aa9f2951091504f48d14ca70539e0f3247e1a0f72` and package SHA-256 `06defd14ea9fc1fec93b46a9c86c2c1294619cee853fd1739fb49ccea8b0d4e4`. The original ONNX source remains SHA-256 `13d20ebfa8a8f63890eb2727fe4dc63009ff970f43e0f7d9d2ed999659f70c8a`, 45,555,784 bytes.

The existing Quaternius Universal Animation Library's `Preview.png` is a 1921×1081 RGBA publisher preview, SHA-256 `4491742a3ffe68c571a04fdf8fdf9bf761a3cba690b60d96e87c858df92159ab`. Its adjacent README identifies the free CC0 distribution. The exact local README and LICENSE hashes are retained in the JSON receipt. Pixels remain on the authorized PC.

Preprocessing follows the exact converter-maintainer README at source `99ca0cde6c76c0c56fcfeace07eb3a340ba17fc0`: convert to RGB, bilinearly resize the shorter edge to 256, truncate dimensions to integers, center crop, divide float32 pixels by 255, normalize using the recorded CLIP constants with the maintainer's NumPy precision order, then cast to contiguous float32 NCHW. The actual resized image was 454×256 and the crop was `[99,0,355,256]`. The package stores exact normalization constants as decimal strings in structural metadata; the numerical input is a typed binary tensor.

## Observed gates

Actual ONNX Runtime 1.23.2 CPU inference with one thread produced the same bytes from the original ONNX file and the model bytes exported by the native package. Repeated inference and actual inference after reopening the final saved document produced identical outputs. The saved document's input, output and execution provenance reopened exactly, and its source model is a separate pinned dependency.

| Value | SHA-256 |
| --- | --- |
| Preprocessed image input | `b4a2325da563df089f57218ce94e008971791774dac24e83e568faa89e89c456` |
| Original/native/repeated/final-head image output | `aa77e57c8d1f0d479881feb43e804ca1c223f888858738b300f7338459564996` |
| Persisted independent result document | `5c5834c63ea8fc86337933362eaf2566bffe1b395673e3ca05a49e57e56c7f1f` |

A horizontal flip of the actual preprocessed image changed the output (maximum absolute difference 38,701.875). This is only input sensitivity, not a quality score. Raw image embeddings were preserved; no implicit L2 normalization was applied.

The prior synthetic qualification's final saved document was also reopened with this newer runtime. Its saved input was loaded and executed again against its separate model dependency; the output exactly matched its saved tensor, SHA-256 `98ca5bb18562fce189c70c47e12eb472a02335a04fc7087a6e5cd74e062b9fb8`. Neither original document nor model package changed.

All twelve recorded checks passed. The original Windows image receipt SHA-256 is `3f6d4e3fefafb033103eeb7bb45e21afa553baea806051ab2915bd44f13c3f65`; this repository contains the same structured receipt normalized to LF line endings. Its safe Control result is `results/asterion-qualification-20261204-image-report-status-mx96rli2.json`, blob `5e0d6c47b53a0422deef18c77f230926e4e4ef5f`. The executed PC script had a `_v2.py` basename; its exact bytes match `native/qa/mobileclip_image_qualification.py`, SHA-256 `669d99e568cefe81a324b0c912d470eb8eb73b3f927fb7514547aa56aaf98885`.

## Rejected attempt retained

The first image harness placed raw float normalization constants inside a structural `core:record`. The native author operation rejected that record with `E_TYPE`. No source package was modified. The correction preserved exact decimal constants as strings while numerical values remained typed float tensors. The failed output and old script remain distinct from the successful result on the PC; the error receipt is `results/asterion-qualification-20261204-image-model-run-mx96n6fa.json`, blob `0cddb5aaaa2c4d8aaa47decd67fac2dd54b43962`.

## Limits

This establishes explicit image conditioning, pretrained model interoperability, native storage and independent package replay. It does not establish artistic fidelity, semantic understanding, character/style retention, approved Astra model inventory or owner acceptance. Inference used the explicitly optional CPU ONNX Runtime adapter; ordinary native inspection remains independent of that engine.
