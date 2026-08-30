# capture-app Agent Instructions

Follow these instructions when working in this repository. `capture-app` is a
single Rust CLI for listing and capturing windows on KDE Plasma 6 Wayland and
macOS 14 or later.

## Project Shape

- `src/backend.rs` defines the platform-independent `CaptureBackend` contract.
  Keep command dispatch in `main.rs` generic over this trait.
- `src/kwin.rs` implements enumeration and target resolution through transient
  KWin scripts and D-Bus. `src/capture.rs` owns KWin capture, pixel
  normalization, PNG encoding, and output handling.
- `src/macos.rs` implements listing and capture with ScreenCaptureKit through
  Rust `objc2` bindings. It is compiled only on macOS.
- `src/model.rs` is the shared human/JSON data model. Fields without a native
  equivalent on one platform should retain predictable empty or false values.
- `src/cli.rs` owns the Clap interface and human-readable window table.
  `src/error.rs` owns stable machine-readable error codes.
- `src/install.rs`, `scripts/install-local.sh`, and `scripts/install.sh`
  implement user-local source and release installation. KWin authorization is
  user-specific; macOS needs no desktop entry.
- `tests/cli.rs` covers process-level CLI behavior. Focused module tests live
  beside their implementations.

## Platform Boundaries

- Keep platform behavior behind `CaptureBackend`; do not spread calls to
  `kwin::*` or `macos::*` through command handling.
- Keep the shipped program a native Rust binary. Do not add a Swift helper,
  compile source at runtime or install time, or require a second executable for
  macOS behavior.
- macOS capture uses ScreenCaptureKit and Screen Recording permission. Do not
  use Accessibility APIs or add an Accessibility permission requirement.
- Do not reintroduce shadow capture or a `--shadow` option. `--decoration` is a
  supported cross-platform option even when a platform already returns a
  composed window.
- Normal listings contain only capture candidates. On macOS, inactive retained
  surfaces and other stale/special entries may appear under `list --all`, but
  must not be presented as ordinary capturable windows.
- Window IDs are session-scoped and platform-native: KWin UUIDs on KDE and
  numeric Core Graphics window IDs on macOS. Application identifiers must
  resolve to exactly one capture candidate.

## CLI and Data Contracts

- Preserve JSON as a scriptable interface. JSON failures go to stdout as an
  `error` object with stable `code` and human-readable `message` fields.
- Never combine JSON output with PNG bytes on stdout. `--stdout` is exclusively
  for the captured PNG.
- Keep human help and errors platform-neutral unless behavior truly applies to
  only one backend. Do not describe the entire application as KWin-specific.
- Capture destination modes remain mutually exclusive. Without an explicit
  destination, generate a fresh UUID filename in the current directory.
- Preserve pixel correctness around row stride, channel order, and
  premultiplied alpha. Add focused tests for every new pixel format or
  conversion path.
- Update `README.md` when commands, supported platforms, installation, or
  user-visible behavior changes. Record notable changes in `CHANGELOG.md`;
  while version 0.1.0 remains untagged, add them to its existing section rather
  than creating an Unreleased or later-version section.

## Safety and Installation

- Never require or encourage `sudo`. The CLI and local installer must continue
  rejecting root and sudo execution before performing installation or command
  work.
- Installation targets `~/.local/bin/capture-app`. On KDE it also manages only
  capture-app's hidden authorization entry; uninstall must remain idempotent
  and must not remove shared directories or unrelated files.
- Keep temporary KWin scripts uniquely named, bounded by timeouts, and unloaded
  on both success and failure paths.

## Validation

Run the formatter before validating Rust changes:

```console
cargo fmt
```

Then run the same gates used by CI:

```console
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

- Validate every supported release platform and architecture: Linux AMD64,
  Linux ARM64, macOS AMD64, and macOS ARM64. Each native CI matrix entry must
  build the release target, run strict Clippy, and run the test suite; validation
  on one operating system or architecture is not a substitute for another.
  In particular, do not assume macOS ARM64 validation covers Linux ARM64,
  because target-specific code and dependencies can produce different warnings.
- Do not weaken Clippy or add broad lint allowances to make CI pass. Fix the
  warning unless a narrow allowance is required to document an intentional
  exception.
- CI uses stable Rust, so reproduce failures with the stable version reported
  by CI when the local stable toolchain is older.
- Unit and CLI tests must not require a live KWin session, Screen Recording
  approval, or interactive UI. Validate backend integration manually on the
  affected platform when changing live enumeration or capture behavior.
- Documentation-only changes need `git diff --check`; run Rust gates as well if
  documented commands or behavior changed.

## CI and Releases

- `.github/workflows/ci.yml` must validate the full native matrix: Linux AMD64,
  Linux ARM64, macOS AMD64, and macOS ARM64. Keep builds, tests, and strict
  Clippy checks enabled for every matrix entry.
- `.github/workflows/release.yml` builds native Linux and macOS artifacts for
  AMD64 and ARM64. Pull requests and `master` retain artifacts for 30 days; a
  pushed `v*` tag publishes them as a GitHub Release. The workflow does not
  create the tag.
- Keep external GitHub Actions pinned to full commit hashes, with a version
  comment beside each hash. Do not replace pins with movable tags or branches.
- Release archives contain `capture-app`, `README.md`, `CHANGELOG.md`, and
  `LICENSE`, and the release includes an aggregate `SHA256SUMS` file. Preserve
  predictable platform names for the future download installer.

## Working Tree and Commits

- Read the implementation, its callers, and relevant tests before editing.
  Search existing patterns with `rg` before adding another abstraction or
  platform-specific path.
- Preserve unrelated user changes in a dirty working tree. Do not include them
  in a commit unless the user explicitly asks.
- Keep commits focused. Use an imperative, descriptive subject no longer than
  72 characters.
