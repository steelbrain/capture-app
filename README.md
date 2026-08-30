# capture-app

`capture-app` is a command-line utility for capturing the contents of a
specific window without restoring, focusing, moving, or otherwise disturbing
it. It supports KDE Plasma 6 Wayland and macOS 14 or later, including windows
that are occluded or on another desktop.

## Install

Install the latest prebuilt binary:

```console
curl -fsSL https://raw.githubusercontent.com/steelbrain/capture-app/master/scripts/install.sh | bash
```

The installer selects the binary for the current operating system and
architecture, verifies its checksum, and installs it to `~/.local/bin`. Set
`CAPTURE_APP_FORCE=1` to reinstall over an existing binary, or
`CAPTURE_APP_VERSION=v0.1.0` to install a specific release.

From a source checkout, build and install the current version instead:

```console
scripts/install-local.sh
```

To remove the user-local installation:

```console
~/.local/bin/capture-app --uninstall
```

Uninstall is safe to repeat. It removes the executable and, on KDE, its hidden
desktop entry without removing shared directories or unrelated files.

## Usage

List capturable windows (`--all` includes normally hidden entries):

```console
capture-app list
capture-app list --all
```

Capture by window ID, application identifier, or active window:

```console
capture-app capture 58f72d72-9204-44b2-929b-2aa201550bbd -o window.png
capture-app capture google-chrome --out-dir /tmp/
capture-app capture --active -o active.png
```

Application capture requires exactly one matching window. Output defaults to a
randomly named PNG in the current directory; use `-o`, `--out-dir`, or
`--stdout` to change it. Other options include `--json`, `--decoration`, and
`--native-resolution`. Run `capture-app --help` for the full reference.

## JSON

`--json list` returns an array of window objects containing the window ID,
title, application identifiers, PID, type, frame/client/buffer geometries,
output, desktops, activities, state flags, and capture eligibility. Fields
that have no macOS equivalent, such as KDE activities, are empty or false.

`--json capture ...` returns the captured window ID, pixel dimensions, scale,
and output path. In JSON mode, failures are written to stdout as an `error`
object with stable `code` and human-readable `message` fields. JSON cannot be
combined with `--stdout`, since stdout then carries PNG bytes.

## Build

Building from source requires Rust. On macOS, it also requires Xcode or the
Xcode Command Line Tools.

```console
cargo build --release
```

## License

This project is licensed under the [MIT License](LICENSE).
