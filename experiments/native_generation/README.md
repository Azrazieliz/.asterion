# Disposable native generation experiment

Scope: independent native knowledge files, executable native resolution, and a modified pretrained-component denoiser. This does **not** implement a complete Asterion intelligence, reproduce the owner's art styles, qualify anime quality, replace the existing model, or establish that a neural architecture is the final choice.

The test builds the existing native Rust runtime without changing it. It creates genuine, separately revision-pinned .astk layout, appearance and policy packages using native authoring, an executable .asterion resolver, and three independent .asterion application files using knowledge:composition. Native knowledgeApply executes the compiled operation, rejects protected input overrides, persists and replays its receipts. The output port is integer-valued operational controls, not a generated prompt or a reference image. The test deliberately holds the subject text and initial random latent constant.

The independent U-Net, decoder and text encoder components come from nota-ai/bk-sdm-tiny (CreativeML Open RAIL-M, checked publisher revision prefix 0364108, exact revision and file digests recorded; weights only, no external dataset). No pretrained pipeline is invoked. Components are local safetensors, and no model weights or owner media are committed. The numerical host implements its own DDIM denoising loop, replaces the cross-attention computation with knowledge-dependent spatial routing, and adds a decoded-image palette/contrast gradient to the denoising estimate at selected steps. The control image uses the original attention and no feedback. Asterion native files are authoritative for the control fields; the Python host is an experimental numerical implementation, not a claim that the native kernel executes neural operators at scale.

The appearance files are deliberately limited, hand-authored numeric fixtures, not the owner's production art styles. The model is a compressed general-purpose image synthesis donor, not Rin Flanime or Miaomiao. Four same-seed new images expose the baseline, independent appearance switch and independent layout switch. The trial records actual changed internal attention, feedback magnitude, output and latent differences, simple palette metrics, native source preservation and generated image resources saved into application packages. There is no automatic artistic acceptance. Spatial quality and aesthetics require inspecting the images. A change in pixels is not evidence of improvement.

Run from repository root with PYTHONPATH set to it:

```sh
cargo build --locked --release --manifest-path native/Cargo.toml --bin asterion-store
python experiments/native_generation/trial.py --runtime native/target/release/asterion-store --output build/native-generation-trial
```

See the isolated GitHub Actions workflow for pinned numerical dependencies. Set ASTERION_TRIAL_COMPONENTS to an authorized local directory with the same component layout to bypass downloads; the receipt will identify it as caller-supplied rather than publisher-pinned. No fallback to random weights or an image-editing demo is permitted. If any stage fails, report.json records the actual failure when possible; partial output remains explicitly partial. The branch is disposable and must not be merged as a production architecture decision.
