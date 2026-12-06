"""Future independent conventional decoder and exact-locality checks."""
import io
import json
import tempfile
import unittest
import wave
import zipfile
from fractions import Fraction
from pathlib import Path
import numpy as np
from PIL import Image
from asterion.owned import exports
from asterion.owned.evaluation import protected_pixels


class IndependentOutputContracts(unittest.TestCase):
    def test_rgba_png_preserves_exact_source_pixels(self):
        pixels = np.array([[[28, 44, 72, 255], [3, 5, 7, 0]]], dtype=np.uint8)
        with Image.open(io.BytesIO(exports.png_bytes(pixels))) as decoded:
            np.testing.assert_array_equal(np.asarray(decoded), pixels)

    def test_apng_schedule_omits_duplicate_endpoint(self):
        frames = [np.full((2, 2, 4), [i, 0, 0, 255], dtype=np.uint8) for i in range(120)]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cycle.png"
            exports.apng(path, frames, [Fraction(1, 20)] * 120)
            with Image.open(path) as decoded:
                self.assertEqual(decoded.n_frames, 120)
                duration = 0
                for i in range(decoded.n_frames):
                    decoded.seek(i)
                    duration += decoded.info["duration"]
                self.assertEqual(duration, 6000)

    def test_audio_stem_and_frame_archive_are_independently_readable(self):
        with tempfile.TemporaryDirectory() as directory:
            audio = np.zeros((480, 2), dtype=np.float32)
            path = Path(directory) / "audio.wav"
            exports.audio(path, audio, 48000)
            with wave.open(str(path), "rb") as decoded:
                self.assertEqual((decoded.getnframes(), decoded.getnchannels(), decoded.getframerate()), (480, 2, 48000))
            frame = np.full((2, 2, 4), 255, dtype=np.uint8)
            archive = Path(directory) / "frames.zip"
            exports.ugoira(archive, [frame, frame], [Fraction(1, 20)] * 2)
            with zipfile.ZipFile(archive) as decoded:
                timing = json.loads(decoded.read("timing.json"))
                self.assertEqual(sum(f["delay"] for f in timing["frames"]), 100)
                for item in timing["frames"]:
                    Image.open(io.BytesIO(decoded.read(item["file"]))).load()

    def test_outside_edit_mask_is_an_exact_constraint(self):
        before = np.zeros((4, 4, 4), dtype=np.uint8)
        after = before.copy()
        after[0, 0] = 1
        mask = np.zeros((4, 4), dtype=bool)
        mask[0, 0] = True
        self.assertEqual(protected_pixels(before, after, mask)["verdict"], "true")
        after[3, 3] = 2
        self.assertEqual(protected_pixels(before, after, mask)["verdict"], "false")
