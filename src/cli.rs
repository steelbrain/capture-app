use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand};

use crate::error::AppError;
use crate::model::WindowInfo;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Capture window contents on KDE Plasma 6 Wayland or macOS",
    arg_required_else_help = true
)]
pub struct Cli {
    /// Install this executable for the current user
    #[arg(long, conflicts_with = "json")]
    pub install: bool,

    /// Remove the current user's installation
    #[arg(long, conflicts_with_all = ["install", "json"])]
    pub uninstall: bool,

    /// Emit machine-readable JSON
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List capturable windows
    List(ListArgs),
    /// Capture a window by its ID or application identifier
    Capture(CaptureArgs),
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Include special and otherwise filtered windows
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("target")
        .required(true)
        .multiple(false)
        .args(["window_id", "active"])
))]
pub struct CaptureArgs {
    /// Session-scoped window ID or application identifier from `list`
    #[arg(value_name = "WINDOW_ID_OR_APP", group = "target")]
    pub window_id: Option<String>,

    /// Capture the currently active window
    #[arg(long, group = "target")]
    pub active: bool,

    /// Destination PNG file
    #[arg(
        short = 'o',
        long,
        value_name = "PATH",
        conflicts_with_all = ["stdout", "out_dir"]
    )]
    pub out_file: Option<PathBuf>,

    /// Directory for a randomly named PNG file
    #[arg(long, value_name = "DIR", conflicts_with_all = ["stdout", "out_file"])]
    pub out_dir: Option<PathBuf>,

    /// Write PNG bytes to standard output
    #[arg(long, conflicts_with_all = ["out_file", "out_dir"])]
    pub stdout: bool,

    /// Include the window decoration
    #[arg(long)]
    pub decoration: bool,

    /// Capture at the native rendering resolution
    #[arg(long)]
    pub native_resolution: bool,
}

pub fn print_window_table(windows: &[WindowInfo]) -> Result<(), AppError> {
    if windows.is_empty() {
        println!("No capturable windows found.");
        return Ok(());
    }

    println!(
        "{:<38} {:<9} {:>5} {:<18} {:<12} TITLE",
        "ID", "SIZE", "SCALE", "APP", "STATE"
    );

    for window in windows {
        let state = if window.active {
            "active"
        } else if window.minimized {
            "minimized"
        } else if window.fullscreen {
            "fullscreen"
        } else if window.hidden {
            "hidden"
        } else {
            "normal"
        };
        let app = window.application_identifier();
        println!(
            "{:<38} {:>4}x{:<4} {:>5.2} {:<18.18} {:<12} {}",
            window.id,
            window.client_geometry.width,
            window.client_geometry.height,
            window.scale,
            app,
            state,
            window.title.replace(['\n', '\r'], " ")
        );
    }
    Ok(())
}
