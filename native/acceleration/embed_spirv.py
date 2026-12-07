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
