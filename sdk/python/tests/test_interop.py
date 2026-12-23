# SPDX-FileCopyrightText: 2026 Azrazieliz
# SPDX-License-Identifier: MIT
"""Check the same committed packages through both public implementations."""
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

from asterion_format import Fault, Package, Session, migrate

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "examples" / "kinetic"


class Interop(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dest = Path(tmp.name)
        self.files = sorted(FIXTURE.glob("*"))
        self.revisions = migrate(self.files, self.dest)
        self.root = self.dest / "Aperture.asterion"
        self.deps = [self.dest / "Mechanism.astk", self.dest / "Motion.astk"]

    def test_compare_every_frame_with_javascript(self):
        process = subprocess.run(
            ["node", "--input-type=module", "-e", """
                import {runtime} from './reference/runtime.mjs';
                import {readFileSync} from 'node:fs';
                const files = process.argv.slice(1).map(p => readFileSync(p));
                const env = runtime.compose('Aperture', files);
                console.log(JSON.stringify(Array.from({length: 21}, (_, tick) =>
                    env.run('Aperture/frame', {tick}).result)));
            """, *self.files], cwd=ROOT, check=True, capture_output=True, text=True)
        frames = json.loads(process.stdout)
        self.assertEqual(len(frames), 21)
        with Session.open(self.root, *self.deps) as session:
            for tick, frame in enumerate(frames):
                with self.subTest(tick=tick):
                    receipt = session.request({"method": "run", "params": {
                        "entry": "Aperture/frame", "inputs": {"tick": tick}}})
                    self.assertEqual(receipt["result"], frame)
                    self.assertEqual(receipt["dependencies"]["Palette"], self.revisions["Palette"])

    def test_read_only_session(self):
        with Session.open(self.root, *self.deps) as session:
            caps = session.request({"method": "capabilities"})
            self.assertFalse(caps["edit"])
            self.assertEqual(caps["gaps"], [])
            packages = session.request({"method": "packages"})
            packages["Aperture"]["manifest"]["entrypoints"].clear()
            self.assertTrue(session.request({"method": "query"}))
            self.assertEqual(session.request({"method": "inspect", "params": {
                "address": "Aperture/frame"}})["type"], "core:operator")
            params = {"entry": "Aperture/frame", "inputs": {"tick": 10}}
            self.assertEqual(session.request({"method": "preview", "params": params})["result"]["radius"], 60)
            for request in ({"method": "edit"}, {"method": "run", "params": {
                    **params, "grants": ["compute.wasm"]}}):
                with self.assertRaises(Fault):
                    session.request(request)

    def test_changed_dependency_is_rejected(self):
        with Package(self.deps[0], writable=True) as dep:
            dep.commit(expected=dep.head(), metadata={"note": "new revision"})
        with self.assertRaises(Fault) as failed:
            with Session.open(self.root, *self.deps):
                self.fail("unexpectedly accepted different dependency")
        self.assertEqual(failed.exception.code, "E_INTEGRITY")

    def test_migration_requires_complete_graph_and_preserves_destinations(self):
        with self.assertRaises(Fault):
            migrate([FIXTURE / "Aperture.asterion"], self.dest / "incomplete")
        self.assertFalse(list((self.dest / "incomplete").iterdir()))
        before = self.root.read_bytes()
        with self.assertRaises(Fault):
            migrate(self.files, self.dest)
        self.assertEqual(self.root.read_bytes(), before)
