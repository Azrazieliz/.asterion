"""Source regressions for the installed-APK preflight parser (no device required)."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import warnings
import zipfile


_MODULE = Path(__file__).resolve().parents[1] / "native/qa/physical_device.py"
_SPEC = importlib.util.spec_from_file_location("d29_physical_device", _MODULE)
preflight = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(preflight)

_COMMIT = "4" * 40
_TREE = "5" * 40
_ARM64 = b"\x7fELF\x02\x01\x01" + bytes(11) + (183).to_bytes(2, "little") + b"bounded ARM64 payload"


def embedded():
    return {"schema": "asterion.phone-native-build/1",
            "sourceCheckpoint": {"commit": _COMMIT, "gitTree": _TREE, "scope": preflight.BUILD_SCOPE},
            "libraryReceipts": [{"abi": "arm64-v8a", "name": "libasterion_store.so", "bytes": len(_ARM64),
                                 "sha256": hashlib.sha256(_ARM64).hexdigest()}]}


class PhysicalDeviceBuildReceiptTest(unittest.TestCase):
    def inspect(self, value, library=_ARM64, duplicate=False):
        with tempfile.TemporaryDirectory() as directory:
            apk = Path(directory) / "base.apk"
            with zipfile.ZipFile(apk, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                archive.writestr(preflight.BUILD_ASSET, json.dumps(value))
                archive.writestr(preflight.ARM64_LIBRARY, library)
                if duplicate:
                    with warnings.catch_warnings():
                        warnings.simplefilter("ignore", UserWarning)
                        archive.writestr(preflight.ARM64_LIBRARY, library)
            with apk.open("rb") as source:
                preflight._bounded_d29_directory(source, apk.stat().st_size)
                with zipfile.ZipFile(source) as archive:
                    return preflight._visible_d29_native_build(archive, "arm64-v8a", _COMMIT)

    def test_exact_ordinary_receipt_and_visible_elf(self):
        value = embedded()
        self.assertEqual(self.inspect(value), {
            "embeddedBuildReceiptSha256": hashlib.sha256(json.dumps(value).encode()).hexdigest(),
            "sourceGitTree": _TREE,
            "nativeLibrarySha256": hashlib.sha256(_ARM64).hexdigest(),
            "nativeLibraryBytes": len(_ARM64),
        })

    def test_declared_only_wrong_source_wrong_lib_and_duplicate_entry_are_not_proof(self):
        value = embedded()
        value.pop("sourceCheckpoint")
        with self.assertRaisesRegex(RuntimeError, "exact protected source"):
            self.inspect(value)
        value = embedded()
        value["sourceCheckpoint"]["commit"] = "6" * 40
        with self.assertRaisesRegex(RuntimeError, "exact protected source"):
            self.inspect(value)
        with self.assertRaisesRegex(RuntimeError, "differs from its embedded"):
            self.inspect(embedded(), _ARM64[:-1] + b"!")
        with self.assertRaisesRegex(RuntimeError, "ambiguous"):
            self.inspect(embedded(), duplicate=True)
