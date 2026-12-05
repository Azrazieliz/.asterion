# Independent native image synthesis spike

This replaces the discarded BK-SDM experiment. No inherited generator, denoiser,
text encoder, pretrained parameters, model download, or external generation API
is used. No owner media or learned parameter files are committed. This is an
experimental independently implemented generative mechanism, **not an artistic
acceptance, finished art intelligence, or decision about the universal format**.

## What actually runs

- `independent.py`: a local acquisition implementation, initialized randomly,
  using PyTorch numerical operators (not pretrained models). It learns a shared
  stochastic latent transport field with a rectified-flow objective, a
  multiresolution spatial decoder, and independently stored per-appearance
  depthwise and full channel convolution operators at every synthesis scale.
  A local acquisition encoder and detail critic are not used in generation.
  Full source frames are resized and augmented for acquisition. No reference
  raster is supplied to the generator at inference.
- The learned structure parameters and graph topology are authored into
  `ImageCore.asterion`. Each experimental appearance package is a genuine
  native `.astk` with its own typed learned parameter tensors and slot map.
  Current extensions are legacy native runtime profiles, not an extension
  decision for the refoundation.
- Native `knowledgeCompose` and `knowledgeApply` resolve the exact independent
  revisions. The graph binds the actual appearance tensors from their own
  embedded package. Native `modelMaterialize` executes the complete unrolled
  latent transport and spatial synthesis graph, including all learned operators.
  Native tensor export verifies its exact output bytes before PNG serialization.
- `render.py` is a standalone host marshaler; its only dependencies are the
  Python standard library and the existing Asterion runtime. It reads the graph
  and open parameter slots from the pinned native packages, validates the slot
  contract, creates fresh seeded noise, executes the graph, writes a native
  result file, exports the RGB image, and checks exact graph and knowledge replay.
  It does not import the acquisition program, PyTorch, NumPy, Pillow, or any
  generation library. The generator is genuinely executable inside the native
  runtime, not an opaque model file or an external inference adapter.

## Local execution

Build the existing runtime or use its verified compatible release. Install
PyTorch, NumPy and Pillow locally for acquisition only. Supply authorized local
reference files; no files are fetched by the code. Each example group needs at
least two source frames. Do not treat arbitrary example groups as canonical styles.

```sh
python experiments/native_generation/independent.py \
  --runtime /path/to/asterion-store \
  --output /new/local/acquisition \
  --style AppearanceA=/private/a.png,/private/b.png \
  --style AppearanceB=/private/c.png,/private/d.png \
  --size 256 --steps 1700 --threads 4

python -S experiments/native_generation/render.py \
  --runtime /path/to/asterion-store \
  --core /new/local/acquisition/ImageCore.asterion \
  --appearance /new/local/acquisition/AppearanceA.astk \
  --output /new/local/production/Production1.asterion --seed 27
```

The acquisition script executes two seeds against every appearance package,
checks identical structural tensor digests when the appearance is swapped,
different RGB digests, different structural digests for different seeds, source
file preservation, and exact native graph replay. The standalone host also
checks replay. These are execution and separability checks, not independent
perceptual or aesthetic evaluation. The standalone and acquisition hosts use
different seeded noise algorithms; their numeric seed alone is not a parity
claim. The recorded exact noise tensor is authoritative.

## Boundaries

The appearance operators in this test are jointly acquired with the shared
core and use a fixed open-slot interface. They are separate operational tensor
resources rather than mature semantic art-style knowledge. Independent
acquisition of new arbitrary styles, dynamically authored graph fragments,
native acquisition/evolution, large-scale visual learning, semantically
controlled character and scene construction, and competitive artwork generation
are not established. The small private reference set cannot establish
generalization or originality. This experiment performs no 3D, sound, or
realistic-domain qualification. Do not merge this spike as an approved
production architecture.

The older donor-based workflow has been removed. The local execution uses the
actual repository runtime rather than creating another format or a standalone
Python image synthesizer. No private references, derived visual weights, or
artworks are included in Git.
