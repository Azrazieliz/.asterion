"""Read-only preflight for an authorized, already installed owner build.

No install/uninstall, signer rotation, private file access, corpus transfer or
automatic upload. The operator must explicitly select an authorized device.
The result is a preflight receipt, NOT a completed physical acceptance claim.
"""
import argparse
import hashlib
import json
import subprocess
import tempfile
import zipfile
from pathlib import Path
from datetime import datetime, timezone

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--serial",required=True)
    p.add_argument("--package",required=True)
    p.add_argument("--apk-sha256",required=True,help="SHA-256 of exact owner-signed installed base APK")
    p.add_argument("--runtime-pin",required=True,help="Source pin from the verified owner build manifest")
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
        digest=hashlib.sha256(local.read_bytes()).hexdigest()
        if digest.lower()!=a.apk_sha256.lower():raise RuntimeError("Installed APK does not match exact authorized artifact")
        with zipfile.ZipFile(local) as z:
            names=z.namelist()
            abi=prop("ro.product.cpu.abi")
            if not any(n==f"lib/{abi}/libasterion_store.so" for n in names):
                raise RuntimeError("Native runtime absent for primary device ABI; split-only packages need explicit qualification")
    receipt={"status":"physical-preflight-passed","timestamp":datetime.now(timezone.utc).isoformat(),
        "package":a.package,"model":prop("ro.product.model"),"android":prop("ro.build.version.release"),"abi":abi,
        "installedApkSha256":digest,"declaredRuntimePin":a.runtime_pin,
        "manualAcceptanceRequired":["Open actual synthetic publications in Nexus and Astra",
            "Exercise declared editor, computation, Save As, reopen and undo",
            "Verify component grant and refusal","Test large font, TalkBack and keyboard or switch access",
            "Verify current owner data, original source and signer remain preserved"],
        "note":"Runtime pin is supplied from owner build provenance; this preflight checks installed APK hash and native library, not visual or functional acceptance."}
    a.output.parent.mkdir(parents=True,exist_ok=True)
    with a.output.open("x",encoding="utf-8") as f:json.dump(receipt,f,indent=2)
    print(json.dumps(receipt,indent=2))
if __name__=="__main__":main()
