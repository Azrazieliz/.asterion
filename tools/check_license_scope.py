# SPDX-FileCopyrightText: 2026 Azrazieliz
# SPDX-License-Identifier: MIT
"""Require an explicit, reviewed license entry for each public source file."""
import hashlib
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[1]
tracked = set(subprocess.check_output(
    ["git", "ls-files", "-z"], cwd=root, text=True
).rstrip("\0").split("\0"))
scope = (root / "LICENSE.md").read_text()
listed = set(re.findall(r"^- `([a-zA-Z0-9._/-]+)`$", scope, re.MULTILINE))
binary = dict(re.findall(r"^\| `(examples/kinetic/[^ ]+)` \| `([0-9a-f]{64})` \|$", scope, re.MULTILINE))
public = {p for p in tracked if p.startswith(("sdk/python/", "examples/", "reference/"))}
public |= {"spec/FORMAT.md", "spec/LANGUAGE.md", ".github/workflows/conformance.yml",
           "tools/check_license_scope.py"}
public.discard("sdk/python/LICENSE")
errors = []
if not listed or len(binary) != 4 or (listed | binary.keys()) != public:
    errors.append(f"Review license list: {sorted((listed | binary.keys()) ^ public)}")
if (root / "LICENSES/MIT.txt").read_bytes() != (root / "sdk/python/LICENSE").read_bytes():
    errors.append("SDK license text differs")
for name in tracked:
    data = (root / name).read_bytes()
    if name in binary:
        if hashlib.sha256(data).hexdigest() != binary[name]:
            errors.append(f"Review changed fixture: {name}")
    elif (b"SPDX-License-Identifier: MIT" in data[:512]) != (name in listed):
        errors.append(f"Header and license list disagree: {name}")
if errors:
    raise SystemExit("\n".join(errors))
print(f"Verified {len(listed)} source and documentation files and {len(binary)} fixtures")
