"""Read-only preflight for an authorized, already installed owner build.

No install/uninstall, signer rotation, private file access, corpus transfer or
automatic upload. The operator must explicitly select an authorized device.
The result is a preflight receipt, NOT a completed physical acceptance claim.
"""
import argparse
import hashlib
import json
import re
import struct
import subprocess
import tempfile
import zipfile
from pathlib import Path
from datetime import datetime, timezone

# D29 bounds apply to this exact installed base APK, not to an arbitrary corpus.
BUILD_ASSET = "assets/asterion/native-build-receipt.json"
ARM64_LIBRARY = "lib/arm64-v8a/libasterion_store.so"
MAX_BUILD_RECEIPT_BYTES = 256 << 10
MAX_NATIVE_LIBRARY_BYTES = 256 << 20
MAX_D29_APK_BYTES = 2 << 30
MAX_ZIP_DIRECTORY_BYTES = 16 << 20
MAX_ZIP_ENTRIES = 20_000
BUILD_SCOPE = "exact working tree checked before build and before AAR assembly"

def _unique_json(pairs):
    value = {}
    for key, entry in pairs:
        if key in value:
            raise RuntimeError("Duplicate key in embedded native build receipt")
        value[key] = entry
    return value

def _exact_zip_entry(archive, name, maximum):
    entries = [info for info in archive.infolist() if info.filename == name]
    if len(entries) != 1 or not 1 <= entries[0].file_size <= maximum:
        raise RuntimeError("Embedded native build entry absent, ambiguous or too large: " + name)
    entry = entries[0]
    if entry.flag_bits & 1 or entry.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
        raise RuntimeError("Unsupported compression for embedded native build entry: " + name)
    return entry

def _bounded_d29_directory(source, extent):
    # Android APKs use a single ZIP32 end-of-central-directory record.
    # Limit directory allocation before ZipFile parses the entry roster.
    tail_size = min(extent, 65535 + 22)
    source.seek(extent - tail_size)
    tail = source.read(tail_size)
    end = tail.rfind(b"PK\x05\x06")
    if end < 0 or len(tail) - end < 22:
        raise RuntimeError("D29 installed APK has no bounded ZIP directory")
    disk, start_disk, disk_count, count, size, offset, comment = struct.unpack_from("<4H2IH", tail, end + 4)
    if (disk or start_disk or disk_count != count or not 1 <= count <= MAX_ZIP_ENTRIES
            or not 1 <= size <= MAX_ZIP_DIRECTORY_BYTES or offset + size != extent - tail_size + end
            or end + 22 + comment != len(tail)):
        raise RuntimeError("D29 installed APK directory exceeds its supported single archive envelope")
    source.seek(0)

def _visible_d29_native_build(archive, abi, expected_commit):
    if abi != "arm64-v8a":
        raise RuntimeError("D29 Samsung build requires an actual ARM64 device runtime")
    receipt_entry = _exact_zip_entry(archive, BUILD_ASSET, MAX_BUILD_RECEIPT_BYTES)
    with archive.open(receipt_entry) as stream:
        raw = stream.read(receipt_entry.file_size + 1)
    if len(raw) != receipt_entry.file_size:
        raise RuntimeError("Incomplete embedded native build receipt")
    value = json.loads(raw, object_pairs_hook=_unique_json)
    source = value.get("sourceCheckpoint") if isinstance(value, dict) else None
    if (not isinstance(source, dict) or set(source) != {"commit", "gitTree", "scope"}
            or value.get("schema") != "asterion.phone-native-build/1"
            or source["commit"] != expected_commit or source["scope"] != BUILD_SCOPE
            or not isinstance(source["gitTree"], str) or not re.fullmatch(r"[0-9a-f]{40}", source["gitTree"])):
        raise RuntimeError("Installed APK does not contain its exact protected source checkpoint")
    libraries = value.get("libraryReceipts")
    if not isinstance(libraries, list) or not 1 <= len(libraries) <= 256:
        raise RuntimeError("Unbounded or missing embedded native build library roster")
    rows = [row for row in libraries if isinstance(row, dict) and row.get("abi") == abi
            and row.get("name") == "libasterion_store.so"]
    entry = _exact_zip_entry(archive, ARM64_LIBRARY, MAX_NATIVE_LIBRARY_BYTES)
    if (len(rows) != 1 or type(rows[0].get("bytes")) is not int or rows[0]["bytes"] != entry.file_size
            or not isinstance(rows[0].get("sha256"), str) or not re.fullmatch(r"[0-9a-f]{64}", rows[0]["sha256"])):
        raise RuntimeError("Embedded receipt does not identify the exact visible ARM64 runtime")
    digest = hashlib.sha256()
    with archive.open(entry) as stream:
        header = stream.read(20)
        if (len(header) != 20 or header[:7] != b"\x7fELF\x02\x01\x01"
                or int.from_bytes(header[18:20], "little") != 183):
            raise RuntimeError("Visible runtime is not an ARM64 ELF")
        digest.update(header)
        remaining = entry.file_size - len(header)
        while remaining:
            chunk = stream.read(min(remaining, 1 << 20))
            if not chunk:
                raise RuntimeError("Incomplete visible ARM64 runtime")
            remaining -= len(chunk)
            digest.update(chunk)
        if stream.read(1):
            raise RuntimeError("Visible ARM64 runtime exceeds its signed extent")
    if digest.hexdigest() != rows[0]["sha256"]:
        raise RuntimeError("Visible ARM64 runtime differs from its embedded build receipt")
    return {"embeddedBuildReceiptSha256": hashlib.sha256(raw).hexdigest(),
            "sourceGitTree": source["gitTree"], "nativeLibrarySha256": digest.hexdigest(),
            "nativeLibraryBytes": entry.file_size}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--serial",required=True)
    p.add_argument("--package",required=True)
    p.add_argument("--apk-sha256",required=True,help="SHA-256 of exact owner-signed installed base APK")
    p.add_argument("--runtime-pin",required=True,help="Expected immutable source commit from the owner build manifest")
    p.add_argument("--require-d29-build-receipt",action="store_true",
        help="Require the exact protected source checkpoint and visible ARM64 library from the installed Samsung base APK")
    p.add_argument("--output",type=Path,required=True)
    p.add_argument("--authorized",action="store_true",help="Confirm this is the owner-authorized device")
    a=p.parse_args()
    if not a.authorized:p.error("explicit device authorization required")
    if len(a.apk_sha256)!=64 or any(c not in "0123456789abcdefABCDEF" for c in a.apk_sha256):p.error("invalid SHA-256")
    if len(a.runtime_pin)!=40 or any(c not in "0123456789abcdef" for c in a.runtime_pin):p.error("invalid git pin")
    def adb(*args):return subprocess.check_output(["adb","-s",a.serial,*args],timeout=45).decode().strip()
    if adb("get-state")!="device":raise RuntimeError("Device unavailable or not authorized")
    def prop(name):return adb("shell","getprop",name)
    if a.serial.startswith("emulator-") or prop("ro.kernel.qemu")=="1" or prop("ro.boot.qemu")=="1" or prop("ro.hardware") in ("ranchu","goldfish"):
        raise RuntimeError("Emulator is not physical-device acceptance")
    paths=adb("shell","pm","path",a.package).splitlines()
    base=next((x.removeprefix("package:") for x in paths if x.endswith("/base.apk")),None)
    if not base:raise RuntimeError("Installed base APK not found")
    with tempfile.TemporaryDirectory() as d:
        local=Path(d)/"base.apk"
        adb("pull",base,str(local))
        abi=prop("ro.product.cpu.abi")
        model=prop("ro.product.model")
        build={}
        with local.open("rb") as installed:
            extent=local.stat().st_size
            if a.require_d29_build_receipt and not 1<=extent<=MAX_D29_APK_BYTES:
                raise RuntimeError("D29 installed APK exceeds its physical verification bound")
            digest=hashlib.file_digest(installed,"sha256").hexdigest()
            if digest!=a.apk_sha256.lower():
                raise RuntimeError("Installed APK does not match exact authorized artifact")
            if a.require_d29_build_receipt:
                if model!="SM-S948B":
                    raise RuntimeError("This D29 profile requires the exact physical SM-S948B")
                _bounded_d29_directory(installed,extent)
            with zipfile.ZipFile(installed) as archive:
                if a.require_d29_build_receipt:
                    build=_visible_d29_native_build(archive,abi,a.runtime_pin)
                elif f"lib/{abi}/libasterion_store.so" not in archive.namelist():
                    raise RuntimeError("Native runtime absent for primary device ABI; split-only packages need explicit qualification")
    hardware=prop("ro.serialno") or prop("ro.boot.serialno")
    available_hardware=bool(hardware and hardware.lower()!="unknown" and len(hardware)<=256)
    if a.require_d29_build_receipt and not available_hardware:
        raise RuntimeError("Physical device serial is unavailable; cannot bind independent device review")
    device_hash=(hashlib.sha256(b"ASTERION/D29/physical-serial-v1\0"+hardware.encode("utf-8")).hexdigest()
                 if available_hardware else None)
    receipt={"schema":"asterion.authorized-physical-preflight/1","physicalDeviceObserved":True,
        "deviceSerialSha256":device_hash,"status":"physical-preflight-passed","timestamp":datetime.now(timezone.utc).isoformat(),
        "embeddedBuildVerified":bool(build),**build,
        "package":a.package,"model":model,"android":prop("ro.build.version.release"),"abi":abi,
        "installedApkSha256":digest,"declaredRuntimePin":a.runtime_pin,
        "manualAcceptanceRequired":["Open actual synthetic publications in Nexus and Astra",
            "Exercise declared editor, computation, Save As, reopen and undo",
            "Verify component grant and refusal","Test large font, TalkBack and keyboard or switch access",
            "Verify current owner data, original source and signer remain preserved"],
        "note":("Installed APK embedded source checkpoint and visible ARM64 bytes were verified; no visual or functional acceptance."
                if build else "Runtime pin is declared only; this legacy installed APK preflight is not D29 installed-build proof.")}
    a.output.parent.mkdir(parents=True,exist_ok=True)
    with a.output.open("x",encoding="utf-8") as f:json.dump(receipt,f,indent=2)
    print(json.dumps(receipt,indent=2))
if __name__=="__main__":main()
