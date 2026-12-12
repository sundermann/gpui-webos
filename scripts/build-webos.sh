#!/usr/bin/env bash
# Keep the original entry point working for applications using a path dependency.
exec bash "$(dirname "$0")/../tools/build-webos.sh" "$@"
