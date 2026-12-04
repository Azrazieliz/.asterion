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
