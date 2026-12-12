#!/usr/bin/env bash
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
if (( $# == 0 )); then
    cd "$repo"
    set -- --locked --example counter
fi

for arg in "$@"; do
    case "$arg" in
        --frozen|--offline) export CARGO_NET_OFFLINE=true ;;
    esac
done
export GPUI_WEBOS_BUILD_DIR=${GPUI_WEBOS_BUILD_DIR:-"${CARGO_TARGET_DIR:-target}/gpui-webos"}
# shellcheck source=webos-env.sh
source "$repo/tools/webos-env.sh"
exec cargo build --release --target armv7-unknown-linux-gnueabi "$@"
