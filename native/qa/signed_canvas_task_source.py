#!/usr/bin/env python3
"""Wiring for a local read of the one signed Canvas original; not phone qualification."""
from pathlib import Path
src = Path(__file__).resolve().parents[1] / "src"
session = (src / "native_session.rs").read_text()
canvas = (src / "native_canvas.rs").read_text()
assert 'if id==canvas_task::ORIGINAL{return self.canvas_task_original(b)}' in session
assert canvas.index('q["mode"]=="signed-edit"') < canvas.index("let manifest=")
assert 'q["expected"]!=self.source.revision()' in canvas
task = (src / "native_canvas_task.rs").read_text()
assert 'AuthorityState::Authorized' in task
assert 'self.source.reader.preserved_sha256().is_none()' in task
assert 'self.edit||self.compute||self.output_only' in task
assert 'manifest.exports.get("asterion.profile")' in task
assert 'task(&row["payload"]["data"],q_tool' in task
assert 'original["chunks"]' in task and 'kind"]!=6' in task
assert 'replace-rect-keep-outside-rgba/1' in task
assert '"sha256":origin["sha256"]' in task
assert 'path' not in task.split('const FIELDS',1)[1].split('];',1)[0]
assert 'mask' not in task.split('const FIELDS',1)[1].split('];',1)[0]
print("Authorized Canvas edit read uses the exact signed profile and ordered embedded original.")
