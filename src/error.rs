use std::io;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("do not run capture-app as root or through sudo; installation is user-specific")]
    ElevatedExecution,
    #[error("choose exactly one of --install, --uninstall, or a command")]
    ConflictingMode,
    #[error("a command, --install, or --uninstall is required")]
    MissingCommand,
    #[error(
        "unsupported graphical platform: detected {0}; supported platforms are KDE Plasma 6 with KWin on Wayland and macOS 14 or later"
    )]
    UnsupportedPlatform(String),
    #[error("KWin 6 screenshot support is unavailable: {0}")]
    UnsupportedKwin(String),
    #[error("a window ID or --active is required")]
    MissingWindowId,
    #[error("--stdout cannot be used with '--json'")]
    ConflictingOutput,
    #[error("there is no active capturable window")]
    NoActiveWindow,
    #[error("invalid window ID: {0}")]
    InvalidWindowId(String),
    #[error("no capturable window matches application {0:?}")]
    AppNotFound(String),
    #[error("{count} capturable windows match application {app:?}; use a window ID instead")]
    AmbiguousApp { app: String, count: usize },
    #[error("window enumeration timed out")]
    EnumerationTimeout,
    #[error("the capture backend returned malformed window data: {0}")]
    InvalidWindowData(String),
    #[error("the capture backend returned malformed image data: {0}")]
    InvalidImageData(String),
    #[cfg(target_os = "macos")]
    #[error("macOS screen capture failed: {0}")]
    MacOsCapture(String),
    #[error("window capture failed: {0}")]
    Capture(String),
    #[error(
        "KWin denied screenshot access; run capture-app --install, then use the installed copy"
    )]
    NotAuthorized,
    #[error(transparent)]
    Dbus(#[from] zbus::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Image(#[from] image::ImageError),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ElevatedExecution => "elevated_execution",
            Self::ConflictingMode => "conflicting_mode",
            Self::MissingCommand => "missing_command",
            Self::UnsupportedPlatform(_) => "unsupported_platform",
            Self::UnsupportedKwin(_) => "unsupported_kwin",
            Self::MissingWindowId => "missing_window_id",
            Self::ConflictingOutput => "conflicting_output",
            Self::NoActiveWindow => "no_active_window",
            Self::InvalidWindowId(_) => "invalid_window_id",
            Self::AppNotFound(_) => "app_not_found",
            Self::AmbiguousApp { .. } => "ambiguous_app",
            Self::EnumerationTimeout => "enumeration_timeout",
            Self::InvalidWindowData(_) => "invalid_window_data",
            Self::InvalidImageData(_) => "invalid_image_data",
            #[cfg(target_os = "macos")]
            Self::MacOsCapture(_) => "macos_capture_failed",
            Self::Capture(_) => "capture_failed",
            Self::NotAuthorized => "not_authorized",
            Self::Dbus(_) => "dbus_error",
            Self::Io(_) => "io_error",
            Self::Json(_) => "json_error",
            Self::Image(_) => "image_error",
        }
    }
}
