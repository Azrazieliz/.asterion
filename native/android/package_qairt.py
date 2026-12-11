"""Local, license-gated QAIRT packaging for the SM8850 Android runtime.
No network, private vendor libraries, APK key access, or SDK redistribution.
Only the pinned archive's explicitly demonstrated runtime subset is copied.
"""
import hashlib
import json
import pathlib
import re
import shutil
import stat
import subprocess
import sys
import zipfile

VERSION = "2.50.40.260831"
ARCHIVE_HASH = "e821833cff67b0c55a413c920658cf9132a92e06309b6c26900149fd1a8809da"
ROOT = "qairt/" + VERSION + "/"
ARM = ("libQnnHtp.so", "libQnnHtpPrepare.so", "libQnnSystem.so",
       "libQnnHtpV81Stub.so", "libQnnHtpV81CalculatorStub.so")
DSP = ("libQnnHtpV81Skel.so", "libQnnHtpV81.so", "libQnnSystem.so")
PUBLIC = {"libc.so", "libm.so", "libdl.so", "liblog.so", "libandroid.so",
          "libvulkan.so", "libz.so", "libOpenCL.so", "libcdsprpc.so",
          "libadsprpc.so", "libGLESv2.so", "libGLESv3.so", "libEGL.so",
          "libjnigraphics.so", "libmediandk.so", "libaaudio.so", "libnativewindow.so"}

def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def extract(archive, target):
    if digest(archive) != ARCHIVE_HASH:
        raise SystemExit("Local QAIRT archive identity differs from owner-observed SHA-256")
    target.mkdir(mode=0o700, parents=True, exist_ok=False)
    required = {f"lib/aarch64-android/{x}" for x in ARM} | {f"lib/hexagon-v81/unsigned/{x}" for x in DSP}
    optional = {"lib/aarch64-android/libc++_shared.so"}
    with zipfile.ZipFile(archive) as z:
        seen = set()
        for member in z.infolist():
            if not member.filename.startswith(ROOT) or member.is_dir():
                continue
            name = member.filename[len(ROOT):]
            if name not in required | optional and not name.startswith("include/QNN/"):
                continue
            rel = pathlib.PurePosixPath(name)
            mode = member.external_attr >> 16
            if rel.is_absolute() or ".." in rel.parts or "\\" in name or stat.S_ISLNK(mode) or name in seen:
                raise SystemExit("Unexpected QAIRT archive member: " + name)
            if member.file_size > (512 << 20):
                raise SystemExit("QAIRT member exceeds local packaging bound")
            seen.add(name)
            dest = target.joinpath(*rel.parts)
            dest.parent.mkdir(parents=True, exist_ok=True)
            with z.open(member) as src, dest.open("xb") as out:
                shutil.copyfileobj(src, out, length=1 << 20)
        if not required <= seen or "include/QNN/QnnInterface.h" not in seen:
            raise SystemExit("QAIRT archive lacks demonstrated V81 headers/runtime components")
    (target / ".owner-archive-sha256").write_text(ARCHIVE_HASH + "\n")

def package(sdk, stage):
    jni = stage / "jni/arm64-v8a"
    dsp = stage / "assets/asterion/qairt/v81"
    dsp.mkdir(parents=True, exist_ok=True)
    for name in ARM:
        shutil.copyfile(sdk / "lib/aarch64-android" / name, jni / name)
    cpp = sdk / "lib/aarch64-android/libc++_shared.so"
    if cpp.is_file():
        shutil.copyfile(cpp, jni / cpp.name)
    files = []
    for name in DSP:
        dest = dsp / name
        shutil.copyfile(sdk / "lib/hexagon-v81/unsigned" / name, dest)
        files.append({"name": name, "bytes": dest.stat().st_size, "sha256": digest(dest)})
    manifest = {"schema": "asterion.qairt-dsp-assets/1", "architecture": "hexagon-v81",
                "sdk": VERSION, "archiveSha256": ARCHIVE_HASH if (sdk / ".owner-archive-sha256").is_file() else None,
                "files": files}
    (dsp / "manifest.json").write_text(json.dumps(manifest, sort_keys=True, separators=(",", ":")))

def receipt(stage, readelf, profile, api, lock, jar, source_checkpoint=()):
    entries = []
    for abi in sorted((stage / "jni").iterdir()):
        libraries = {p.name for p in abi.glob("*.so")}
        for path in sorted(abi.glob("*.so")):
            header = subprocess.check_output([readelf, "-h", str(path)], text=True)
            dyn = subprocess.check_output([readelf, "-d", str(path)], text=True)
            machine = "AArch64" if abi.name == "arm64-v8a" else "X86-64"
            if not re.search(r"Machine:\s*.*" + re.escape(machine), header, re.I):
                raise SystemExit("Incorrect JNI ELF architecture: " + path.name)
            needed = re.findall(r"\(NEEDED\).*?\[([^]]+)\]", dyn)
            unresolved = set(needed) - libraries - PUBLIC
            if unresolved:
                raise SystemExit("Unresolved/private Android ELF dependencies: " + str(sorted(unresolved)) + " in " + path.name)
            for runpath in re.findall(r"\((?:RUNPATH|RPATH)\).*?\[([^]]+)\]", dyn):
                if runpath != "$ORIGIN":
                    raise SystemExit("Nonportable Android native library search path: " + path.name)
            entries.append({"abi": abi.name, "name": path.name, "bytes": path.stat().st_size,
                            "sha256": digest(path), "needed": needed})
    out = stage / "assets/asterion/native-build-receipt.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    body = {"schema": "asterion.phone-native-build/1", "profile": profile, "nativeApi": int(api),
            "cargoLockSha256": digest(lock), "androidJavaPlatformSha256": digest(jar),
            "driverSourceDigest": (stage / "driver_fingerprint.txt").read_text().strip(),
            "libraryReceipts": entries, "sdkLicenseLocalPackagingAcknowledged": True,
            "apkSigningIdentity": "host-owned; not changed by this AAR build",
            "qualification": "artifact identity and ELF closure only; no runtime competence established"}
    if source_checkpoint:
        if len(source_checkpoint) != 2 or not all(re.fullmatch(r"[a-f0-9]{40}", value) for value in source_checkpoint):
            raise SystemExit("Exact clean source commit/tree receipt required")
        body["sourceCheckpoint"] = {
            "commit": source_checkpoint[0],
            "gitTree": source_checkpoint[1],
            "scope": "exact working tree checked before build and before AAR assembly",
        }
    out.write_text(json.dumps(body, sort_keys=True, indent=2) + "\n")

if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "extract":
        extract(*map(pathlib.Path, sys.argv[2:]))
    elif cmd == "package":
        package(*map(pathlib.Path, sys.argv[2:]))
    elif cmd == "receipt":
        stage, readelf, profile, api, lock, jar, *source_checkpoint = sys.argv[2:]
        receipt(pathlib.Path(stage), readelf, profile, api, pathlib.Path(lock), pathlib.Path(jar), source_checkpoint)
    else:
        raise SystemExit("Unknown local QAIRT packaging operation")
