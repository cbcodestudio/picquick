//! Adds/removes the "Convert Image Format" entry in the OS file manager.

pub const MENU_LABEL: &str = "Convert Image Format";

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{install, is_installed, uninstall};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{install, is_installed, uninstall};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{install, is_installed, uninstall};

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn install(_exe: &std::path::Path) -> anyhow::Result<()> {
    anyhow::bail!("menu integration is not supported on this OS")
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn is_installed() -> bool {
    false
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn uninstall() -> anyhow::Result<()> {
    Ok(())
}
