"""Future build utility: turn the compiled owned compute shader into C words.

This script is authored only in the code-only phase and is not executed here.
"""
import pathlib
import struct
import sys

source, destination = map(pathlib.Path, sys.argv[1:])
raw = source.read_bytes()
if len(raw) % 4 or len(raw) < 20:
    raise SystemExit("Invalid SPIR-V word stream")
words = struct.unpack("<" + "I" * (len(raw) // 4), raw)
if words[0] != 0x07230203:
    raise SystemExit("Invalid SPIR-V magic")
with destination.open("w", encoding="ascii") as output:
    output.write("#pragma once\n#include <cstdint>\nalignas(4) static const uint32_t asterion_tensor_spv[] = {\n")
    for start in range(0, len(words), 8):
        output.write(",".join(hex(word) + "u" for word in words[start:start + 8]) + ",\n")
    output.write("};\n")

# Driver identity includes the compiled shader and every numerical source that
# determines native ABI/semantics. A changed lowering invalidates qualification.
import hashlib
root = pathlib.Path(__file__).resolve().parents[1]
digest = hashlib.sha256()
for relative in ("Cargo.toml", "Cargo.lock", "android/build.sh", "acceleration/asterion_accel.h", "acceleration/visible_memory.h", "acceleration/driver.cpp", "acceleration/qnn.cpp",
                 "acceleration/shaders/tensor.comp", "src/native_acceleration.rs", "src/native_acceleration_qualification.rs",
                 "src/owned_inference.rs", "src/owned_backward.rs", "src/owned_training.rs"):
    data = (root / relative).read_bytes()
    digest.update(relative.encode("utf8") + b"\0" + len(data).to_bytes(8,"little") + data)
digest.update(raw)
value = digest.hexdigest()
(destination.parent / "driver_fingerprint.h").write_text(
    '#pragma once\n#define ASTERION_ACCELERATION_CODE_DIGEST "' + value + '"\n', encoding="ascii")
(destination.parent / "driver_fingerprint.txt").write_text(value, encoding="ascii")
