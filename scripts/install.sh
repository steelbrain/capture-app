#!/usr/bin/env bash
# Install capture-app from the latest GitHub release.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/steelbrain/capture-app/master/scripts/install.sh | bash
#
# Environment:
#   CAPTURE_APP_FORCE=1       Re-download even when capture-app is already installed
#   CAPTURE_APP_VERSION=v0.1.0  Install a specific tag instead of latest

set -euo pipefail

if ((EUID == 0)) || [[ -n ${SUDO_UID:-} || -n ${SUDO_USER:-} ]]; then
    echo "error: do not run install.sh as root or through sudo" >&2
    exit 1
fi

if [[ -z ${HOME:-} ]]; then
    echo "error: HOME is not set" >&2
    exit 1
fi

repo="${CAPTURE_APP_REPO:-steelbrain/capture-app}"
binary_name="capture-app"

case "$(uname -s)" in
    Linux) os="linux" ;;
    Darwin) os="macos" ;;
    *) echo "Unsupported OS: $(uname -s)" >&2; exit 1 ;;
esac

case "$(uname -m)" in
    x86_64|amd64) arch="amd64" ;;
    arm64|aarch64) arch="arm64" ;;
    *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

asset="${os}-${arch}-capture-app.zip"
bin_path="$HOME/.local/bin/$binary_name"
force_install="${CAPTURE_APP_FORCE:-}"

case "$force_install" in
    ""|0|f|F|false|False|FALSE|no|No|NO|off|Off|OFF) force_install="" ;;
    *) force_install=1 ;;
esac

if [[ -e "$bin_path" && -z "$force_install" ]]; then
    echo "Found existing binary at $bin_path"
    echo "Set CAPTURE_APP_FORCE=1 to re-download."
    exit 0
fi

if command -v curl >/dev/null 2>&1; then
    fetch() { curl -fsSL "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q -O "$2" "$1"; }
else
    echo "Need either curl or wget to download capture-app." >&2
    exit 1
fi

command -v unzip >/dev/null 2>&1 || {
    echo "Required command 'unzip' not found. Install it and re-run." >&2
    exit 1
}

if [[ -n ${CAPTURE_APP_BASE_URL:-} ]]; then
    base_url="${CAPTURE_APP_BASE_URL%/}"
elif [[ -n ${CAPTURE_APP_VERSION:-} ]]; then
    base_url="https://github.com/${repo}/releases/download/${CAPTURE_APP_VERSION}"
else
    base_url="https://github.com/${repo}/releases/latest/download"
fi

temporary_dir=$(mktemp -d 2>/dev/null || mktemp -d -t capture-app)
trap 'rm -rf -- "$temporary_dir"' EXIT INT TERM

archive_path="$temporary_dir/$asset"
sums_path="$temporary_dir/SHA256SUMS"
extract_dir="$temporary_dir/extract"

echo "Downloading $asset"
fetch "$base_url/$asset" "$archive_path"

echo "Verifying checksum"
fetch "$base_url/SHA256SUMS" "$sums_path"
expected=$(awk -v f="$asset" '$2==f || $2=="*"f { print $1 }' "$sums_path")
if [[ -z "$expected" ]]; then
    echo "Could not find $asset in SHA256SUMS." >&2
    exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$archive_path" | awk '{print $1}')
elif command -v shasum >/dev/null 2>&1; then
    actual=$(shasum -a 256 "$archive_path" | awk '{print $1}')
else
    echo "Need sha256sum or shasum to verify the download." >&2
    exit 1
fi

if [[ "$expected" != "$actual" ]]; then
    echo "Checksum mismatch for $asset" >&2
    echo "  expected: $expected" >&2
    echo "  actual:   $actual" >&2
    exit 1
fi

mkdir -p "$extract_dir"
unzip -q "$archive_path" -d "$extract_dir"

downloaded_binary="$extract_dir/$binary_name"
if [[ ! -f "$downloaded_binary" ]]; then
    echo "Archive did not contain $binary_name." >&2
    exit 1
fi

chmod 0755 "$downloaded_binary"
if [[ "$os" == "macos" ]] && command -v xattr >/dev/null 2>&1; then
    xattr -dr com.apple.quarantine "$downloaded_binary" 2>/dev/null || true
fi
"$downloaded_binary" --install

case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *)
        echo ""
        echo "Add $HOME/.local/bin to your PATH to run capture-app from anywhere."
        ;;
esac
