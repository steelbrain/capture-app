#!/usr/bin/env bash

set -euo pipefail

if ((EUID == 0)) || [[ -n ${SUDO_UID:-} || -n ${SUDO_USER:-} ]]; then
    echo "error: do not run install-local.sh as root or through sudo" >&2
    exit 1
fi

repository_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
build_directory=$(mktemp -d "${TMPDIR:-/tmp}/capture-app-build.XXXXXXXX")

cleanup() {
    rm -rf -- "$build_directory"
}
trap cleanup EXIT

cargo build \
    --locked \
    --release \
    --manifest-path "$repository_root/Cargo.toml" \
    --target-dir "$build_directory"

"$build_directory/release/capture-app" --install
