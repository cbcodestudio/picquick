//! Self-install: the downloaded binary copies itself to a per-user install
//! location and registers the right-click menu against that copy. The
//! downloaded file is left where it is. No admin rights needed on any OS.
//!
//!   Windows: %LOCALAPPDATA%\Programs\Picquick\picquick.exe
//!   macOS:   ~/Applications/Picquick.app
//!   Linux:   ~/.local/bin/picquick

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::integration;

fn current_exe() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// Where the installed binary lives.
pub fn installed_exe() -> Result<PathBuf> {
    #[cfg(windows)]
    let p = dirs::data_local_dir().context("no %LOCALAPPDATA%")?.join(r"Programs\Picquick\picquick.exe");
    #[cfg(target_os = "macos")]
    let p = app_bundle()?.join("Contents/MacOS/picquick");
    #[cfg(not(any(windows, target_os = "macos")))]
    let p = dirs::home_dir().context("no home directory")?.join(".local/bin/picquick");
    Ok(p)
}

#[cfg(target_os = "macos")]
fn app_bundle() -> Result<PathBuf> {
    Ok(dirs::home_dir().context("no home directory")?.join("Applications/Picquick.app"))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// True when this process is the installed copy.
pub fn running_installed() -> bool {
    match (current_exe(), installed_exe()) {
        (Ok(cur), Ok(inst)) => same_file(&cur, &inst),
        _ => false,
    }
}

/// Copy this binary to the install location (replacing an older install),
/// and register the menu. The downloaded original is left untouched.
/// Returns the installed path.
pub fn install() -> Result<PathBuf> {
    let src = current_exe()?;
    let dest = installed_exe()?;

    if !same_file(&src, &dest) {
        copy_binary(&src, &dest)?;
    }
    integration::install(&dest)?;
    #[cfg(windows)]
    register_uninstaller(&dest)?;
    Ok(dest)
}

/// Remove the menu entry and the installed copy.
pub fn uninstall() -> Result<()> {
    integration::uninstall()?;
    #[cfg(windows)]
    unregister_uninstaller();

    let inst = installed_exe()?;
    #[cfg(target_os = "macos")]
    {
        let bundle = app_bundle()?;
        if bundle.exists() {
            fs::remove_dir_all(&bundle).with_context(|| format!("cannot remove {}", bundle.display()))?;
        }
    }
    #[cfg(not(target_os = "macos"))]
    if inst.exists() {
        if running_installed() {
            delete_after_exit(&inst);
        } else {
            fs::remove_file(&inst).with_context(|| format!("cannot remove {}", inst.display()))?;
            #[cfg(windows)]
            if let Some(dir) = inst.parent() {
                let _ = fs::remove_dir(dir); // only succeeds once empty
            }
        }
    }
    let _ = inst;
    Ok(())
}

fn copy_binary(src: &Path, dest: &Path) -> Result<()> {
    let dir = dest.parent().context("bad install path")?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;

    // Write beside the target then rename, so a running old copy is replaced cleanly.
    let tmp = dest.with_extension("new");
    fs::copy(src, &tmp).with_context(|| format!("cannot copy to {}", tmp.display()))?;
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| {
            format!("cannot replace {} (close any open Picquick windows and try again)", dest.display())
        });
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dest, fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(target_os = "macos")]
    {
        let bundle = app_bundle()?;
        let version = env!("CARGO_PKG_VERSION");
        let plist = include_str!("../packaging/macos/Info.plist").replace("{{VERSION}}", version);
        fs::write(bundle.join("Contents/Info.plist"), plist)?;
        // The user already chose to open this download; don't re-prompt for the copy.
        let _ = std::process::Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&bundle).status();
        let _ = std::process::Command::new("codesign").args(["--force", "--sign", "-"]).arg(&bundle).status();
    }
    Ok(())
}

/// Windows can't delete a running .exe, so a hidden PowerShell waits for
/// this process to exit, then removes the file and its (now empty) folder.
/// On Unix, deleting a running binary is fine.
#[cfg(not(target_os = "macos"))]
fn delete_after_exit(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let dir = path.parent().unwrap_or(path);
        let script = format!(
            "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
             Remove-Item -LiteralPath {file} -Force -ErrorAction SilentlyContinue; \
             if (-not (Get-ChildItem -LiteralPath {dir} -Force)) {{ Remove-Item -LiteralPath {dir} -Force }}",
            pid = std::process::id(),
            file = quote(path),
            dir = quote(dir),
        );
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = fs::remove_file(path);
}

/// Adds Picquick to Settings → Apps so it can be uninstalled normally.
#[cfg(windows)]
fn register_uninstaller(exe: &Path) -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let exe = exe.to_string_lossy();
    let exe = exe.strip_prefix(r"\\?\").unwrap_or(&exe);
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Picquick")?;
    key.set_value("DisplayName", &"Picquick")?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    key.set_value("Publisher", &"CB Code Studio")?;
    key.set_value("DisplayIcon", &format!("\"{exe}\",0"))?;
    key.set_value("UninstallString", &format!("\"{exe}\" --uninstall"))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}

#[cfg(windows)]
fn unregister_uninstaller() {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let _ = RegKey::predef(HKEY_CURRENT_USER)
        .delete_subkey_all(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Picquick");
}
