//! Windows Explorer: per-user registry verbs under SystemFileAssociations.
//! No admin rights needed. On Windows 11 the entry appears under
//! "Show more options" (the classic menu).

use anyhow::{Context, Result};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use std::path::Path;

use super::MENU_LABEL;
use crate::formats;

const VERB: &str = "Picquick";

fn verb_path(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\{VERB}")
}

pub fn is_installed() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(verb_path("png")).is_ok()
}

pub fn install(exe: &Path) -> Result<()> {
    let exe = exe.to_string_lossy();
    // canonicalize() yields a \\?\ path; Explorer prefers the plain form.
    let exe = exe.strip_prefix(r"\\?\").unwrap_or(&exe).to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    for ext in formats::readable_extensions() {
        let (key, _) = hkcu.create_subkey(verb_path(ext)).with_context(|| format!("registry: .{ext}"))?;
        key.set_value("MUIVerb", &MENU_LABEL)?;
        key.set_value("Icon", &format!("\"{exe}\",0"))?;
        // Keep the entry visible when more than 15 files are selected.
        key.set_value("MultiSelectModel", &"Player")?;
        let (cmd, _) = key.create_subkey("command")?;
        cmd.set_value("", &format!("\"{exe}\" \"%1\""))?;
    }
    notify_shell();
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for ext in formats::readable_extensions() {
        match hkcu.delete_subkey_all(verb_path(ext)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("registry: .{ext}")),
        }
    }
    notify_shell();
    Ok(())
}

fn notify_shell() {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    // SAFETY: documented usage; both item pointers may be null for this event.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}
