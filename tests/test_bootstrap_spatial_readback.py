"""Independent digital-media checks for the disposable E04 paired smoke."""
from pathlib import Path
import struct
import sys
from unittest import TestCase
from unittest.mock import patch
import zlib

import numpy as np

with patch.object(sys, 'path', [str(Path(__file__).resolve().parents[1] / 'native' / 'qa'), *sys.path]):
    from initial_animation_genesis_smoke import apng, inspect_apng


def replace_chunk(raw, tag, change):
    """Keep the chunk CRC valid: these tests must notice the data itself."""
    at = 8
    while at < len(raw):
        size = int.from_bytes(raw[at:at+4], 'big')
        end = at + size + 12
        if raw[at+4:at+8] == tag:
            data = change(raw[at+8:end-4])
            chunk = struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))
            return raw[:at] + chunk + raw[end:]
        at = end
    raise ValueError(tag)


class DigitalReadback(TestCase):
    def setUp(self):
        self.samples = np.arange(3 * 2 * 4 * 4, dtype='u1').reshape(3, 2, 4, 4)
        self.rates = [60, 24, 30]
        self.raw = apng(self.samples, self.rates)

    def test_exact_timestamp_and_frame_order(self):
        inspect_apng(self.raw, self.samples, self.rates)
        for label, raw in (
            ('different clock', apng(self.samples, [30, 24, 60])),
            ('different pixels', apng(self.samples[::-1], self.rates)),
            ('dropped second frame', apng(self.samples[::2], [60, 30])),
            ('changed sequence', replace_chunk(self.raw, b'fdAT', lambda b: bytes(4) + b[4:])),
            ('repetition changed', replace_chunk(self.raw, b'acTL', lambda b: b[:4] + bytes(4))),
        ):
            with self.subTest(label=label), self.assertRaises(AssertionError):
                inspect_apng(raw, self.samples, self.rates)

    def test_no_hidden_or_incomplete_payload(self):
        for label, raw in (
            ('second stream', replace_chunk(self.raw, b'IDAT', lambda b: b + zlib.compress(b'other'))),
            ('hidden data after IEND', self.raw + self.raw[-12:]),
            ('IEND body', replace_chunk(self.raw, b'IEND', lambda b: b'other')),
            ('undeclared extra byte', self.raw + b'!'),
            ('missing trailer', self.raw[:-1]),
        ):
            with self.subTest(label=label), self.assertRaises(AssertionError):
                inspect_apng(raw, self.samples, self.rates)
