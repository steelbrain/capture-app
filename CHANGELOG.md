# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-08-30

### Added

- Window enumeration on KDE Plasma/KWin 6 Wayland, including application,
  geometry, display, desktop, activity, state, and capture metadata.
- Off-screen capture of window contents by KWin UUID, including minimized and
  occluded windows.
- Native macOS 14+ window listing and off-screen capture through
  ScreenCaptureKit, including active-window, bundle-identifier, and
  native-resolution support.
- Active-window capture with `--active`.
- Capture by application identifier when exactly one capturable window matches.
- Random UUID filenames for automatic output, plus `--out-file`/`-o` and
  `--out-dir` destination selection.
- PNG output to a file or standard output.
- Optional window decorations and native-resolution capture.
- Human-readable and JSON output modes.
- User-local installation with `--install`, including hidden KWin screenshot
  authorization under the `ai.aneesiqbal` namespace.
- Checksum-verified installation of prebuilt release binaries through
  `scripts/install.sh`.
- Idempotent user-local removal with `--uninstall`.
- Protection against running the utility through sudo or as root.
- Conventional success/failure exit status, structured JSON errors, and
  actionable human-readable error messages.

### Changed

- Platform implementations share a common capture backend contract.

[0.1.0]: https://github.com/steelbrain/capture-app/releases/tag/v0.1.0
