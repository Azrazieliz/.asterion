#!/usr/bin/env bash
# Drive the actual native window through the X server, then capture its displayed pixels.
set -euo pipefail
out=${1:?evidence output directory}
mkdir -p "$out"
native/target/debug/asterion-studio samples/packages/Waves.asterion --inspect >"$out/studio.log" 2>&1 &
studio=$!
trap 'kill "$studio" 2>/dev/null || true' EXIT
id=$(timeout 30 xdotool search --sync --name 'interference.*Asterion Studio' | head -1)
shot() { import -window "$id" "$out/$1.png"; }
shot opened
click_at() { xdotool mousemove --window "$id" "$1" "$2" mousedown 1; sleep .22; xdotool mouseup 1; sleep .45; }
click_at 345 178
# Hit-test the native Step control twice. Each release separates the next gesture.
click_at 335 519
shot frame-1
click_at 335 519
shot frame-2
xdotool mousemove --window "$id" 272 519 mousedown 1
sleep .25
xdotool mouseup 1
sleep 1.65
shot playing
xdotool mousedown 1
sleep .25
xdotool mouseup 1
sleep .5
shot paused
# Compare the plot region alone. A changing label cannot satisfy the motion check.
for name in frame-1 frame-2 paused; do convert "$out/$name.png" -crop 620x220+240+200 +repage -depth 8 rgb:"$out/$name.rgb"; done
! cmp -s "$out/frame-1.rgb" "$out/frame-2.rgb" || exit 1
! cmp -s "$out/frame-2.rgb" "$out/paused.rgb" || exit 1
sha256sum "$out"/*.rgb
xdotool windowfocus "$id" keydown Escape
sleep .25
xdotool keyup Escape
wait "$studio"
