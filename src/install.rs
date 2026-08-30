use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use uuid::Uuid;

use crate::error::AppError;

const DESKTOP_FILE_NAME: &str = "ai.aneesiqbal.capture-app.desktop";

pub struct InstallResult {
    pub executable: PathBuf,
    pub desktop_entry: Option<PathBuf>,
}

pub struct UninstallResult {
    pub removed_executable: bool,
    pub removed_desktop_entry: bool,
}

struct UserLocations {
    bin_dir: PathBuf,
    data_home: PathBuf,
}

pub fn is_elevated() -> bool {
    rustix::process::geteuid().is_root()
        || std::env::var_os("SUDO_UID").is_some()
        || std::env::var_os("SUDO_USER").is_some()
}

pub fn install_current_executable(install_kwin_entry: bool) -> Result<InstallResult, AppError> {
    let source = std::env::current_exe()?.canonicalize()?;
    let locations = user_locations()?;
    let result = install_from(
        &source,
        &locations.bin_dir,
        &locations.data_home,
        install_kwin_entry,
    )?;
    if install_kwin_entry {
        refresh_kde_service_cache()?;
    }
    Ok(result)
}

pub fn uninstall_current_user(remove_kwin_entry: bool) -> Result<UninstallResult, AppError> {
    let locations = user_locations()?;
    let executable = locations.bin_dir.join("capture-app");
    let desktop_entry = locations
        .data_home
        .join("applications")
        .join(DESKTOP_FILE_NAME);
    let result = uninstall_paths(
        &executable,
        remove_kwin_entry.then_some(desktop_entry.as_path()),
    )?;
    if remove_kwin_entry {
        refresh_kde_service_cache()?;
    }
    Ok(result)
}

fn user_locations() -> Result<UserLocations, AppError> {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Io(std::io::Error::other("HOME is not set")))?;
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));

    Ok(UserLocations {
        bin_dir: home.join(".local/bin"),
        data_home,
    })
}

fn install_from(
    source: &Path,
    bin_dir: &Path,
    data_home: &Path,
    install_kwin_entry: bool,
) -> Result<InstallResult, AppError> {
    fs::create_dir_all(bin_dir)?;

    let executable = bin_dir.join("capture-app");
    if source != executable {
        atomic_copy_executable(source, &executable)?;
    }

    let executable = executable.canonicalize()?;
    let desktop_entry = if install_kwin_entry {
        let applications_dir = data_home.join("applications");
        fs::create_dir_all(&applications_dir)?;
        let desktop_entry = applications_dir.join(DESKTOP_FILE_NAME);
        let desktop_contents = desktop_entry_contents(&executable);
        atomic_write(&desktop_entry, desktop_contents.as_bytes(), 0o644)?;
        Some(desktop_entry)
    } else {
        None
    };

    Ok(InstallResult {
        executable,
        desktop_entry,
    })
}

fn uninstall_paths(
    executable: &Path,
    desktop_entry: Option<&Path>,
) -> Result<UninstallResult, AppError> {
    let removed_desktop_entry = match desktop_entry {
        Some(path) => remove_if_present(path)?,
        None => false,
    };
    Ok(UninstallResult {
        removed_executable: remove_if_present(executable)?,
        removed_desktop_entry,
    })
}

fn remove_if_present(path: &Path) -> Result<bool, AppError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn atomic_copy_executable(source: &Path, destination: &Path) -> Result<(), AppError> {
    let temporary = temporary_sibling(destination);
    fs::copy(source, &temporary)?;
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755))?;
    fs::rename(&temporary, destination)?;
    Ok(())
}

fn atomic_write(destination: &Path, contents: &[u8], mode: u32) -> Result<(), AppError> {
    let temporary = temporary_sibling(destination);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    fs::rename(&temporary, destination)?;
    Ok(())
}

fn temporary_sibling(destination: &Path) -> PathBuf {
    let name = destination
        .file_name()
        .expect("installation destinations have file names")
        .to_string_lossy();
    destination.with_file_name(format!(".{name}.{}.tmp", Uuid::new_v4().simple()))
}

fn desktop_entry_contents(executable: &Path) -> String {
    let executable = escape_exec_path(executable);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Capture App CLI\n\
         Comment=Capture window contents from KWin\n\
         Exec=\"{executable}\"\n\
         Terminal=true\n\
         NoDisplay=true\n\
         Categories=Utility;Graphics;\n\
         X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\n"
    )
}

fn escape_exec_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
}

fn refresh_kde_service_cache() -> Result<(), AppError> {
    let status = Command::new("kbuildsycoca6")
        .arg("--noincremental")
        .status()
        .map_err(|error| {
            AppError::Io(std::io::Error::new(
                error.kind(),
                format!("failed to run kbuildsycoca6: {error}"),
            ))
        })?;
    if !status.success() {
        return Err(AppError::Io(std::io::Error::other(format!(
            "kbuildsycoca6 exited with {status}"
        ))));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_executable_and_hidden_desktop_entry() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source binary");
        fs::write(&source, b"binary").unwrap();

        let result = install_from(
            &source,
            &root.path().join("bin"),
            &root.path().join("data"),
            true,
        )
        .unwrap();

        assert_eq!(fs::read(&result.executable).unwrap(), b"binary");
        assert_eq!(
            fs::metadata(&result.executable)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        let desktop = fs::read_to_string(result.desktop_entry.unwrap()).unwrap();
        assert!(desktop.contains("NoDisplay=true"));
        assert!(desktop.contains("X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2"));
        assert!(desktop.contains("Exec=\""));
    }

    #[test]
    fn installs_only_the_executable_without_kwin_integration() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source binary");
        fs::write(&source, b"binary").unwrap();

        let result = install_from(
            &source,
            &root.path().join("bin"),
            &root.path().join("data"),
            false,
        )
        .unwrap();

        assert_eq!(fs::read(result.executable).unwrap(), b"binary");
        assert!(result.desktop_entry.is_none());
        assert!(!root.path().join("data/applications").exists());
    }

    #[test]
    fn uninstall_removes_only_managed_files_and_is_idempotent() {
        let root = tempfile::tempdir().unwrap();
        let bin_dir = root.path().join("bin");
        let data_home = root.path().join("data");
        let source = root.path().join("source");
        fs::write(&source, b"binary").unwrap();
        let installed = install_from(&source, &bin_dir, &data_home, true).unwrap();
        let unrelated = data_home.join("applications/unrelated.desktop");
        fs::write(&unrelated, b"unrelated").unwrap();

        let desktop_entry = installed.desktop_entry.unwrap();
        let first = uninstall_paths(&installed.executable, Some(&desktop_entry)).unwrap();
        assert!(first.removed_executable);
        assert!(first.removed_desktop_entry);
        assert!(!installed.executable.exists());
        assert!(!desktop_entry.exists());
        assert!(unrelated.exists());

        let second = uninstall_paths(&installed.executable, Some(&desktop_entry)).unwrap();
        assert!(!second.removed_executable);
        assert!(!second.removed_desktop_entry);
    }
}
