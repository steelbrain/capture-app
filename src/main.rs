mod backend;
mod capture;
mod cli;
mod error;
mod install;
mod kwin;
#[cfg(target_os = "macos")]
mod macos;
mod model;
mod platform;

use std::io::Write;
use std::process::ExitCode;

use backend::CaptureBackend;
use clap::{Parser, error::ErrorKind};
use cli::{Cli, Command};
use error::AppError;
use serde::Serialize;

#[derive(Serialize)]
struct ErrorOutput<'a> {
    error: ErrorDetail<'a>,
}

#[derive(Serialize)]
struct ErrorDetail<'a> {
    code: &'a str,
    message: &'a str,
}

#[tokio::main]
async fn main() -> ExitCode {
    let json_requested = std::env::args_os().any(|argument| argument == "--json");
    if install::is_elevated() {
        let error = AppError::ElevatedExecution;
        return report_error(error.code(), &error.to_string(), json_requested);
    }

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return report_clap_error(error, json_requested),
    };
    let json = cli.json;
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_error(error.code(), &error.to_string(), json),
    }
}

fn report_clap_error(error: clap::Error, json: bool) -> ExitCode {
    if matches!(
        error.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    ) {
        return if error.print().is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    if json {
        report_error(clap_error_code(error.kind()), &error.to_string(), true)
    } else {
        let _ = error.print();
        ExitCode::FAILURE
    }
}

fn clap_error_code(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::ArgumentConflict => "argument_conflict",
        ErrorKind::InvalidValue => "invalid_value",
        ErrorKind::InvalidSubcommand => "invalid_subcommand",
        ErrorKind::NoEquals => "missing_equals",
        ErrorKind::UnknownArgument => "unknown_argument",
        ErrorKind::MissingRequiredArgument => "missing_argument",
        ErrorKind::TooManyValues => "too_many_values",
        ErrorKind::TooFewValues => "too_few_values",
        ErrorKind::WrongNumberOfValues => "wrong_number_of_values",
        _ => "invalid_arguments",
    }
}

fn report_error(code: &str, message: &str, json: bool) -> ExitCode {
    if json {
        let output = ErrorOutput {
            error: ErrorDetail { code, message },
        };
        let stdout = std::io::stdout();
        let mut stdout = stdout.lock();
        if serde_json::to_writer_pretty(&mut stdout, &output).is_ok() {
            let _ = writeln!(stdout);
        }
    } else {
        eprintln!("error: {message}");
    }
    ExitCode::FAILURE
}

async fn run(cli: Cli) -> Result<(), AppError> {
    if (cli.install || cli.uninstall) && cli.command.is_some() {
        return Err(AppError::ConflictingMode);
    }
    if cli.json && matches!(&cli.command, Some(Command::Capture(args)) if args.stdout) {
        return Err(AppError::ConflictingOutput);
    }

    match platform::GraphicalPlatform::detect() {
        platform::GraphicalPlatform::KdeKwinWayland => run_kwin(cli).await,
        platform::GraphicalPlatform::MacOs => {
            #[cfg(target_os = "macos")]
            {
                run_macos(cli).await
            }
            #[cfg(not(target_os = "macos"))]
            {
                unreachable!("macOS is only detected in macOS builds")
            }
        }
        platform => Err(AppError::UnsupportedPlatform(platform.to_string())),
    }
}

async fn run_kwin(cli: Cli) -> Result<(), AppError> {
    if cli.install {
        let result = install::install_current_executable(true)?;
        println!("Installed capture-app to {}", result.executable.display());
        if let Some(desktop_entry) = result.desktop_entry {
            println!(
                "Installed hidden KWin authorization entry to {}",
                desktop_entry.display()
            );
        }
        return Ok(());
    }

    if cli.uninstall {
        let result = install::uninstall_current_user(true)?;
        if result.removed_executable || result.removed_desktop_entry {
            println!("Uninstalled capture-app for the current user");
        } else {
            println!("capture-app is already uninstalled for the current user");
        }
        return Ok(());
    }

    let connection = zbus::Connection::session().await?;
    let backend = kwin::KwinBackend::new(&connection);
    run_backend(cli, &backend).await
}

async fn run_backend<B: CaptureBackend>(cli: Cli, backend: &B) -> Result<(), AppError> {
    match cli.command.ok_or(AppError::MissingCommand)? {
        Command::List(args) => {
            let mut windows = backend.list_windows().await?;
            if !args.all {
                windows.retain(|window| window.capture_candidate);
            }

            if cli.json {
                serde_json::to_writer_pretty(std::io::stdout().lock(), &windows)?;
                println!();
            } else {
                cli::print_window_table(&windows)?;
            }
        }
        Command::Capture(args) => {
            let id = if args.active {
                backend.active_window_id().await?
            } else {
                let target = args.window_id.as_deref().ok_or(AppError::MissingWindowId)?;
                backend.resolve_window_id(target).await?
            };

            let result = backend.capture_window(&id, &args).await?;
            if cli.json {
                serde_json::to_writer_pretty(std::io::stdout().lock(), &result)?;
                println!();
            } else if !args.stdout {
                println!(
                    "Captured {}x{} window {} to {}",
                    result.width,
                    result.height,
                    result.window_id,
                    result
                        .output
                        .as_deref()
                        .expect("non-stdout captures have an output path")
                        .display()
                );
            }
        }
    }

    Ok(())
}

#[cfg(target_os = "macos")]
async fn run_macos(cli: Cli) -> Result<(), AppError> {
    if cli.install {
        let result = install::install_current_executable(false)?;
        println!("Installed capture-app to {}", result.executable.display());
        return Ok(());
    }

    if cli.uninstall {
        let result = install::uninstall_current_user(false)?;
        if result.removed_executable {
            println!("Uninstalled capture-app for the current user");
        } else {
            println!("capture-app is already uninstalled for the current user");
        }
        return Ok(());
    }

    run_backend(cli, &macos::MacOsBackend).await
}
