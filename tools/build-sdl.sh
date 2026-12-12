#!/usr/bin/env bash
set -euo pipefail
sdk=$1
build_dir=$2
revision=2961f861e962fcf9ddc2b4f1ab278e64baccd2c2
checksum=56f8b923c53533560f11cdcc419d48473e08337a90fb257ff0b8b956d5435a74
source_dir="${SDL_SOURCE:-$build_dir/SDL-webOS-$revision}"
if [[ -n "${SDL_SOURCE:-}" && ! -f "$source_dir/CMakeLists.txt" ]]; then
    echo "SDL_SOURCE must point to an SDL-webOS source tree." >&2
    exit 1
fi
# CMake records absolute paths to the relocated SDK and to the source tree.
sdk_key=$(printf '%s\n' "$sdk" "$source_dir" | sha256sum)
variant="$build_dir/sdl-$revision-${sdk_key:0:12}"
prefix="$variant/install"

# Keep stdout available for the resulting prefix and serialize use of the cache.
exec 3>&1 1>&2
exec 9>"$build_dir/.sdl-webos.lock"
flock 9

if [[ ! -f "$source_dir/CMakeLists.txt" ]]; then
    if [[ ${CARGO_NET_OFFLINE:-false} == true ]]; then
        echo "SDL-webOS source is missing from $build_dir. Build with network access once or set SDL_WEBOS_PREFIX." >&2
        exit 1
    fi

    staging=$(mktemp -d "$build_dir/.sdl-source.XXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    archive="$staging/sdl.tar.gz"
    curl --fail --location --proto '=https' --retry 3 --silent --show-error \
        "https://codeload.github.com/webosbrew/SDL-webOS/tar.gz/$revision" \
        --output "$archive"
    printf '%s  %s\n' "$checksum" "$archive" | sha256sum --check
    mkdir "$staging/source"
    tar -xzf "$archive" -C "$staging/source" --strip-components=1
    mv -T "$staging/source" "$source_dir"
fi

cmake -S "$source_dir" -B "$variant" \
    -DCMAKE_TOOLCHAIN_FILE="$sdk/share/buildroot/toolchainfile.cmake" \
    -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
    -DWEBOS=ON -DSDL_WAYLAND=ON -DSDL_WAYLAND_WEBOS=ON \
    -DSDL_X11=OFF -DSDL_WAYLAND_LIBDECOR=OFF -DSDL_AUDIO=OFF \
    -DSDL_JOYSTICK=OFF -DSDL_HAPTIC=OFF -DSDL_SENSOR=OFF \
    -DSDL_TEST=OFF -DSDL_SHARED=OFF -DSDL_STATIC=ON -DSDL_STATIC_PIC=ON
cmake --build "$variant" --parallel "${BUILD_JOBS:-${NUM_JOBS:-4}}"
cmake --install "$variant"
if ! grep -qx '#define SDL_VIDEO_DRIVER_WAYLAND_WEBOS 1' "$prefix/include/SDL2/SDL_config.h"; then
    echo "CMake did not enable the SDL Wayland webOS extension." >&2
    exit 1
fi
printf '%s\n' "$prefix" >&3
