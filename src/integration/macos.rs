//! macOS Finder: a Quick Action (Automator service) in ~/Library/Services.
//! It shows in the right-click menu under "Quick Actions" (or at the top
//! level once the user enables it in System Settings → Extensions → Finder).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::MENU_LABEL;

const INFO_PLIST: &str = include_str!("macos_templates/Info.plist");
const DOCUMENT_WFLOW: &str = include_str!("macos_templates/document.wflow");

fn workflow_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("no home directory")?;
    Ok(home.join("Library/Services").join(format!("{MENU_LABEL}.workflow")))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// If running from inside Picquick.app, launch via the bundle so the window
/// gets a Dock icon and focus; otherwise run the bare binary.
fn launch_command(exe: &Path) -> String {
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    match bundle {
        Some(app) => format!("open -n -a {} --args \"$@\"", sh_quote(&app.to_string_lossy())),
        None => format!("nohup {} \"$@\" >/dev/null 2>&1 &", sh_quote(&exe.to_string_lossy())),
    }
}

pub fn is_installed() -> bool {
    workflow_dir().is_ok_and(|d| d.join("Contents/document.wflow").exists())
}

pub fn install(exe: &Path) -> Result<()> {
    let dir = workflow_dir()?;
    let contents = dir.join("Contents");
    fs::create_dir_all(&contents).with_context(|| format!("cannot create {}", contents.display()))?;

    let command = launch_command(exe);
    fs::write(contents.join("Info.plist"), INFO_PLIST.replace("{{LABEL}}", &xml_escape(MENU_LABEL)))?;
    fs::write(contents.join("document.wflow"), DOCUMENT_WFLOW.replace("{{COMMAND}}", &xml_escape(&command)))?;
    refresh_services();
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let dir = workflow_dir()?;
    if dir.exists() {
        fs::remove_dir_all(&dir).with_context(|| format!("cannot remove {}", dir.display()))?;
    }
    refresh_services();
    Ok(())
}

fn refresh_services() {
    let _ = std::process::Command::new("/System/Library/CoreServices/pbs").arg("-update").status();
}
