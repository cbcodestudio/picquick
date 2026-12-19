// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod convert;
mod formats;
mod installer;
mod integration;
mod single_instance;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Picquick - fast image format converter

USAGE:
    picquick                 First run: install and add \"Convert Image Format\" to the
                             right-click menu. Afterwards: show install status.
    picquick [FILES...]      Open the converter for these images
    picquick --install       Install without opening a window
    picquick --uninstall     Remove the menu entry and the installed copy
    picquick --help";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--install") => {
            return report(installer::install().map(|p| println!("Installed to {}", p.display())),
                "Right-click an image and choose \"Convert Image Format\".");
        }
        Some("--uninstall") => return report(installer::uninstall(), "Picquick has been uninstalled."),
        Some(flag) if flag.starts_with("--") => {
            eprintln!("unknown option {flag}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
        _ => {}
    }

    let files: Vec<PathBuf> = args
        .iter()
        .map(PathBuf::from)
        .map(|p| std::path::absolute(&p).unwrap_or(p))
        .collect();

    // Double-clicked with no files: install on first run (copy to the
    // install location, register the menu), otherwise show the status window.
    if files.is_empty() {
        let message = if installer::running_installed() {
            None
        } else {
            Some(match installer::install() {
                Ok(p) => ui::SetupMessage::ok(format!(
                    "Installed to {}\nRight-click any image and choose “{}”.",
                    pretty_path(&p),
                    integration::MENU_LABEL
                )),
                Err(e) => ui::SetupMessage::err(format!("Install failed: {e:#}")),
            })
        };
        return match ui::run_setup(message) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("picquick: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // If another Picquick window is already open (e.g. Explorer launched one
    // process per selected file), hand our files to it and exit.
    let incoming = match single_instance::claim_or_forward(&files) {
        single_instance::Role::Forwarded => return ExitCode::SUCCESS,
        single_instance::Role::Primary(rx) => Some(rx),
    };

    match ui::run(files, incoming) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("picquick: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `~/…` on Unix-likes, so the install message stays short.
fn pretty_path(p: &std::path::Path) -> String {
    #[cfg(unix)]
    if let Some(rest) = dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(|r| r.to_path_buf())) {
        return format!("~/{}", rest.display());
    }
    p.display().to_string()
}

fn report(result: anyhow::Result<()>, ok: &str) -> ExitCode {
    match result {
        Ok(()) => {
            println!("{ok}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("picquick: {e:#}");
            ExitCode::FAILURE
        }
    }
}
