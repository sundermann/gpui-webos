#!/usr/bin/env bash
# Build the distributable crate and exercise its documented application boundary.
set -euo pipefail

target=armv7-unknown-linux-gnueabi
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
name=gpui-webos-$version
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GPUI_WEBOS_BUILD_DIR="${GPUI_WEBOS_BUILD_DIR:-$CARGO_TARGET_DIR/gpui-webos}"
unset SDL_SOURCE SDL_WEBOS_PREFIX
source tools/webos-env.sh

staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT
# Stage the native archive outside the checkout so future source builds keep
# testing SDL from source, even if packaging is interrupted.
mkdir "$staging/src"
cp -R Cargo.toml Cargo.lock build.rs Dockerfile LICENSE README.md src examples scripts tools "$staging/src/"
prefix=$(bash tools/build-sdl.sh "$WEBOS_SDK" "$GPUI_WEBOS_BUILD_DIR")
bundle="$staging/src/tools/sdl-webos"
install -Dm644 "$prefix/lib/libSDL2.a" "$bundle/lib/libSDL2.a"
install -Dm644 "$prefix/include/SDL2/SDL_config.h" "$bundle/include/SDL2/SDL_config.h"
cargo package --manifest-path "$staging/src/Cargo.toml" --locked --no-verify
archive="$CARGO_TARGET_DIR/package/$name.crate"
tar -xzf "$archive" -C "$staging"
crate="$staging/$name"
cmp "$prefix/lib/libSDL2.a" "$crate/tools/sdl-webos/lib/libSDL2.a"
cmp "$prefix/include/SDL2/SDL_config.h" "$crate/tools/sdl-webos/include/SDL2/SDL_config.h"

mkdir -p "$staging/app/src"
cp "$crate/examples/counter.rs" "$staging/app/src/main.rs"
cp "$crate/Cargo.lock" "$staging/app/Cargo.lock"
cat > "$staging/app/Cargo.toml" <<MANIFEST
[package]
name = "gpui-webos-consumer"
version = "0.0.0"
edition = "2024"

[dependencies]
gpui-webos = { path = "../$name" }
anyhow = "1"
env_logger = "0.11"
log = "0.4"
MANIFEST
# Exercise the exact patch block users copy from the packaged README.
sed -n '/^\[patch\.crates-io\]$/,/^```$/{ /^```$/!p; }' "$crate/README.md" >> "$staging/app/Cargo.toml"
(
    cd "$staging/app"
    cargo fetch --target "$target"
    # Cargo can warn about an unused patch and still build successfully.
    python3 - "$crate/Cargo.toml.orig" <<'PY'
from pathlib import Path
import sys
import tomllib

patches = tomllib.loads(Path(sys.argv[1]).read_text())["patch"]["crates-io"]
if tomllib.loads(Path("Cargo.toml").read_text())["patch"]["crates-io"] != patches:
    sys.exit("README patches differ from the workspace manifest")
packages = tomllib.loads(Path("Cargo.lock").read_text())["package"]
for name in ("wgpu", "wgpu-hal", "khronos-egl"):
    patch = patches["wgpu" if name == "wgpu-hal" else name]
    sources = [p.get("source") for p in packages if p["name"] == name]
    if sources != [f"git+{patch['git']}?rev={patch['rev']}#{patch['rev']}"]:
        sys.exit(f"unexpected {name} source in consumer lockfile: {sources}")
PY
    bash "$crate/tools/build-webos.sh" --frozen --bin gpui-webos-consumer
    python3 "$crate/tools/verify_elf.py" "$CARGO_TARGET_DIR/$target/release/gpui-webos-consumer"
)
mkdir -p dist
cp "$archive" dist/
