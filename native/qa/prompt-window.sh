#!/usr/bin/env bash
# Real keyboard input and native modal commit in the actual desktop host.
set -euo pipefail
out=${1:?evidence output directory}
mkdir -p "$out"
cp build/presentation/HybridStudy.asterion "$out/PromptStudy.asterion"
native/target/debug/asterion-studio "$out/PromptStudy.asterion" --edit >"$out/prompt.log" 2>&1 &
studio=$!
trap 'kill "$studio" 2>/dev/null || true' EXIT
id=$(timeout 30 xdotool search --sync --name 'Hybrid structure laboratory.*Asterion' | head -1)
xdotool windowfocus "$id"
# Value is at the left of the first authored binding row, separate from +/-.
xdotool mousemove --window "$id" 72 159 mousedown 1
sleep .25
xdotool mouseup 1
sleep .4
import -window "$id" "$out/edit-prompt.png"
xdotool type '4'
sleep .35
xdotool keydown Return
sleep .2
xdotool keyup Return
sleep .6
import -window "$id" "$out/edit-committed.png"
printf '%s\n' '{"method":"object","id":"input"}' | native/target/debug/asterion-store rpc "$out/PromptStudy.asterion" >"$out/prompt-value.json"
python - "$out/prompt-value.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1]))
assert v.get("ok",v)["value"]==4,v
PY
xdotool keydown Escape
sleep .25
xdotool keyup Escape
wait "$studio"

# Author a structure in a real desktop window, preview the actual native
# tree, commit it, and verify persisted contents using an independent reader.
native/target/debug/asterion-store new "$out/AuthoredWorkspace.asterion" AuthorWindow
native/target/debug/asterion-studio "$out/AuthoredWorkspace.asterion" --edit >"$out/author-window.log" 2>&1 &
studio=$!
id=$(timeout 30 xdotool search --sync --name 'Asterion document.*Asterion' | head -1)
xdotool windowfocus "$id"
key() { xdotool keydown "$1"; sleep .15; xdotool keyup "$1"; sleep .25; }
click() { xdotool mousemove --window "$id" "$1" "$2" mousedown 1; sleep .15; xdotool mouseup 1; sleep .3; }
key F5
click 100 93
xdotool type 'Native authoring acceptance'
sleep .35
key Return
click 100 256
click 100 216
xdotool type 'Evidence and observations'
sleep .35
key Return
import -window "$id" "$out/workspace-authoring.png"
click 640 28
import -window "$id" "$out/workspace-draft-preview.png"
click 835 24
click 850 28
sleep .5
printf '%s\n' '{"method":"object","id":"Workspace1"}' | native/target/debug/asterion-store rpc "$out/AuthoredWorkspace.asterion" >"$out/authored-workspace.json"
python - "$out/authored-workspace.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1])); v=v.get("ok",v)["value"]
assert v["kind"]=="workspace" and v["title"]=="Native authoring acceptance",v
assert [s["title"] for s in v["sections"]]==["Overview","Evidence and observations"],v
PY
# Host file actions must be initiated by the user, not by authored content.
key F6
xdotool type "$out/WindowCopy.asterion"
sleep .35
key Return
test -f "$out/WindowCopy.asterion"
key F7
xdotool type "$out/WindowTemplate.asterion"
sleep .35
key Tab
xdotool type 'WindowTemplate'
sleep .35
key Return
test -f "$out/WindowTemplate.asterion"
printf '%s\n' '{"method":"inspect"}' | native/target/debug/asterion-store rpc "$out/WindowTemplate.asterion" >"$out/window-template.json"
python - "$out/window-template.json" <<'PY'
import json,sys
v=json.load(open(sys.argv[1])); v=v.get("ok",v)["manifest"]
assert v["id"]=="WindowTemplate",v
assert v["parent"] is None,v
PY
key Escape
wait "$studio"
