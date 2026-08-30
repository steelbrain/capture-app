use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn help_describes_supported_environment() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("KDE Plasma 6 Wayland"))
        .stdout(predicate::str::contains("macOS"));
}

#[test]
fn capture_requires_exactly_one_target() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .arg("capture")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("<WINDOW_ID_OR_APP|--active>"));
}

#[test]
fn json_and_binary_stdout_are_mutually_exclusive() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .args(["--json", "capture", "--active", "--stdout"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"code\": \"conflicting_output\""))
        .stdout(predicate::str::contains("cannot be used with '--json'"))
        .stderr(predicate::str::is_empty());
}

#[test]
fn output_file_and_directory_are_mutually_exclusive() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .args([
            "capture",
            "--active",
            "--out-file",
            "window.png",
            "--out-dir",
            "screenshots",
        ])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--out-file <PATH>"))
        .stderr(predicate::str::contains("cannot be used with"))
        .stderr(predicate::str::contains("--out-dir <DIR>"));
}

#[test]
fn rejects_sudo_before_argument_handling() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .env("SUDO_UID", "1000")
        .arg("--help")
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "do not run capture-app as root or through sudo",
        ));
}

#[test]
fn elevated_execution_errors_are_json_when_requested() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .env("SUDO_UID", "1000")
        .args(["--json", "list"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"code\": \"elevated_execution\""))
        .stderr(predicate::str::is_empty());
}

#[test]
fn install_and_uninstall_modes_reject_commands() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .args(["--uninstall", "list"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("choose exactly one"));
}

#[test]
#[cfg(not(target_os = "macos"))]
fn reports_the_detected_unsupported_graphical_platform() {
    let mut command = Command::cargo_bin("capture-app").unwrap();
    command
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_CURRENT_DESKTOP", "GNOME")
        .env_remove("KDE_FULL_SESSION")
        .arg("list");

    let detected = "GNOME on Wayland";
    command
        .assert()
        .code(1)
        .stderr(predicate::str::contains(format!(
            "unsupported graphical platform: detected {detected}"
        )))
        .stderr(predicate::str::contains(
            "supported platforms are KDE Plasma 6 with KWin on Wayland and macOS 14 or later",
        ));
}

#[test]
fn parser_failures_are_json_when_requested() {
    Command::cargo_bin("capture-app")
        .unwrap()
        .args(["--json", "capture"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"code\": \"missing_argument\""))
        .stdout(predicate::str::contains("\"message\":"))
        .stderr(predicate::str::is_empty());
}
