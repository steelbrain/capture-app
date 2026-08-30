use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphicalPlatform {
    KdeKwinWayland,
    MacOs,
    Windows,
    Wayland(Option<String>),
    X11(Option<String>),
    Other {
        operating_system: String,
        session_type: Option<String>,
        desktop: Option<String>,
    },
}

impl GraphicalPlatform {
    pub fn detect() -> Self {
        Self::detect_from(
            std::env::consts::OS,
            std::env::var("XDG_SESSION_TYPE").ok(),
            std::env::var("XDG_CURRENT_DESKTOP").ok(),
            std::env::var("KDE_FULL_SESSION").ok(),
        )
    }

    fn detect_from(
        operating_system: &str,
        session_type: Option<String>,
        desktop: Option<String>,
        kde_full_session: Option<String>,
    ) -> Self {
        if operating_system == "macos" {
            return Self::MacOs;
        }
        if operating_system == "windows" {
            return Self::Windows;
        }

        let session_type = nonempty(session_type);
        let desktop = nonempty(desktop);
        let kde_session = kde_full_session
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("true"));
        let kde_desktop = desktop.as_deref().is_some_and(|value| {
            value
                .split(':')
                .any(|part| part.eq_ignore_ascii_case("kde"))
        });

        match session_type.as_deref() {
            Some(value)
                if value.eq_ignore_ascii_case("wayland") && (kde_session || kde_desktop) =>
            {
                Self::KdeKwinWayland
            }
            Some(value) if value.eq_ignore_ascii_case("wayland") => Self::Wayland(desktop),
            Some(value) if value.eq_ignore_ascii_case("x11") => Self::X11(desktop),
            _ => Self::Other {
                operating_system: operating_system.to_owned(),
                session_type,
                desktop,
            },
        }
    }
}

impl fmt::Display for GraphicalPlatform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KdeKwinWayland => formatter.write_str("KDE Plasma/KWin on Wayland"),
            Self::MacOs => formatter.write_str("macOS"),
            Self::Windows => formatter.write_str("Windows"),
            Self::Wayland(Some(desktop)) => write!(formatter, "{desktop} on Wayland"),
            Self::Wayland(None) => formatter.write_str("an unidentified Wayland desktop"),
            Self::X11(Some(desktop)) => write!(formatter, "{desktop} on X11"),
            Self::X11(None) => formatter.write_str("an unidentified X11 desktop"),
            Self::Other {
                operating_system,
                session_type,
                desktop,
            } => {
                write!(formatter, "{operating_system}")?;
                if let Some(desktop) = desktop {
                    write!(formatter, " desktop {desktop}")?;
                }
                if let Some(session_type) = session_type {
                    write!(formatter, " ({session_type} session)")?;
                }
                Ok(())
            }
        }
    }
}

fn nonempty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(
        operating_system: &str,
        session_type: Option<&str>,
        desktop: Option<&str>,
        kde_full_session: Option<&str>,
    ) -> GraphicalPlatform {
        GraphicalPlatform::detect_from(
            operating_system,
            session_type.map(str::to_owned),
            desktop.map(str::to_owned),
            kde_full_session.map(str::to_owned),
        )
    }

    #[test]
    fn detects_supported_kde_wayland_session() {
        assert_eq!(
            detect("linux", Some("wayland"), Some("KDE"), None),
            GraphicalPlatform::KdeKwinWayland
        );
        assert_eq!(
            detect("linux", Some("WAYLAND"), None, Some("TRUE")),
            GraphicalPlatform::KdeKwinWayland
        );
    }

    #[test]
    fn distinguishes_other_wayland_desktops() {
        assert_eq!(
            detect("linux", Some("wayland"), Some("GNOME"), None),
            GraphicalPlatform::Wayland(Some("GNOME".into()))
        );
    }

    #[test]
    fn identifies_kde_on_x11_as_unsupported() {
        let platform = detect("linux", Some("x11"), Some("KDE"), Some("true"));
        assert_eq!(platform, GraphicalPlatform::X11(Some("KDE".into())));
    }

    #[test]
    fn operating_system_detection_takes_precedence_over_xdg_variables() {
        assert_eq!(
            detect("macos", Some("wayland"), Some("KDE"), Some("true")),
            GraphicalPlatform::MacOs
        );
    }
}
