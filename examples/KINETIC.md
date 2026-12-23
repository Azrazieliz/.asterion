<!-- SPDX-License-Identifier: MIT -->

# Replay a four-package aperture

At tick 0 the opening has a radius of 20. At tick 10 it reaches 60, then closes back to 20 at tick 20. The [viewer](kinetic-viewer.mjs) draws the polygons returned by `Aperture/frame`. Its clock selects a tick. The package computes the geometry.

| [Bundled package](kinetic/) | Role |
| --- | --- |
| `Aperture.asterion` | Declares the entrypoint, builds eight sectors and pins the other packages |
| `Mechanism.astk` | Defines the inner and outer octagons |
| `Motion.astk` | Computes the phase for a tick |
| `Palette.asta` | Supplies the colors |

## Inspect one frame

From the repository root with Node.js 20 or newer, run the following command.

```sh
node reference/cli.mjs run examples/kinetic/Aperture.asterion Aperture/frame '{"tick":10}' \
  examples/kinetic/Mechanism.astk examples/kinetic/Motion.astk examples/kinetic/Palette.asta
```

Look for `result.radius` equal to `60` and four entries in `dependencies`. Tick 21 is outside the operator's contract and returns `E_CONSTRAINT`.

## Compare the browser receipt

Start a local server from the same directory with Python 3.

```sh
python3 -m http.server 8000 --bind 127.0.0.1
```

1. Open [the viewer](http://127.0.0.1:8000/examples/kinetic.html) and select **Open bundled packages**.
2. Drag the slider to tick 10. Check the radius and opening area against the CLI output.
3. Select **Export machine receipt** to compare inputs, dependencies, trace and geometry. Keep playback paused for the comparison.
4. Stop the local server with Ctrl+C.

## Verify the fixture

Run `node examples/kinetic-test.mjs`. It regenerates the expected packages in memory, compares them with the committed files and checks all 21 frames for exact area and tiling. It also checks phase symmetry, missing dependencies and replay with reordered inputs. Browser interaction is a separate manual check.

This example, its four bundled packages and the [reference runtime](../reference/runtime.mjs) are [MIT-licensed](../LICENSE.md).
