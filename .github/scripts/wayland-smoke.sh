#!/usr/bin/env bash
set -euo pipefail

runtime=$(mktemp -d)
export XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY=wayland-gpui LIBGL_ALWAYS_SOFTWARE=1
# A nested X11 compositor supplies a seat for SDL, even on a headless runner.
weston --backend=x11-backend.so --socket="$WAYLAND_DISPLAY" --idle-time=0 --width=1280 --height=720 &
compositor=$!
trap 'kill "$compositor" 2>/dev/null || true; wait "$compositor" || true; rm -rf -- "$runtime"' EXIT
for _ in {1..100}; do
    if [[ -S "$runtime/$WAYLAND_DISPLAY" ]]; then break; fi
    sleep 0.1
done
test -S "$runtime/$WAYLAND_DISPLAY"
for example in counter drop_four; do
    timeout 30s env RUST_LOG=info,gpui_webos=debug "target/debug/examples/$example" --smoke 2>&1 | tee "$runtime/$example.log"
    grep -q 'presented GPUI frame' "$runtime/$example.log"
done
grep -q 'counter=1' "$runtime/counter.log"
grep -q 'Drop Four smoke passed' "$runtime/drop_four.log"
