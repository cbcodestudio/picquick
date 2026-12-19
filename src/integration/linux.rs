//! Linux file managers. Each has its own extension mechanism, so we install
//! one entry per file manager found on the system:
//!   * every desktop: ~/.local/share/applications/picquick.desktop ("Open With")
//!   * Nautilus (GNOME): ~/.local/share/nautilus/scripts/Convert Image Format
//!   * Dolphin (KDE):    ~/.local/share/kio/servicemenus/picquick.desktop
//!   * Nemo (Cinnamon):  ~/.local/share/nemo/actions/picquick.nemo_action
//!   * Thunar (XFCE):    ~/.config/Thunar/uca.xml (one <action>)

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::MENU_LABEL;
use crate::formats;

const THUNAR_ID: &str = "picquick-convert";

struct Paths {
    app_desktop: PathBuf,
    nautilus: PathBuf,
    dolphin: PathBuf,
    nemo: PathBuf,
    thunar: PathBuf,
}

fn paths() -> Result<Paths> {
    let data = dirs::data_dir().context("no XDG data directory")?;
    let config = dirs::config_dir().context("no XDG config directory")?;
    Ok(Paths {
        app_desktop: data.join("applications/picquick.desktop"),
        nautilus: data.join("nautilus/scripts").join(MENU_LABEL),
        dolphin: data.join("kio/servicemenus/picquick.desktop"),
        nemo: data.join("nemo/actions/picquick.nemo_action"),
        thunar: config.join("Thunar/uca.xml"),
    })
}

fn mime_types() -> String {
    let mut m: Vec<&str> = formats::readable().map(|f| f.mime).collect();
    m.extend([
        "image/pjpeg",
        "image/x-bmp",
        "image/x-ms-bmp",
        "image/x-icon",
        "image/x-tga",
        "image/x-targa",
        "image/x-portable-pixmap",
        "image/x-portable-graymap",
        "image/x-portable-bitmap",
        "image/x-qoi",
    ]);
    m.sort_unstable();
    m.dedup();
    m.join(";") + ";"
}

/// Quote a path for a desktop-entry Exec= line.
fn desktop_quote(s: &str) -> String {
    let escaped = s.replace('\\', r"\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$");
    format!("\"{escaped}\"")
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

fn write(path: &Path, contents: &str, executable: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    fs::write(path, contents).with_context(|| format!("cannot write {}", path.display()))?;
    if executable {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

pub fn is_installed() -> bool {
    paths().is_ok_and(|p| p.app_desktop.exists())
}

pub fn install(exe: &Path) -> Result<()> {
    let exe = exe.to_string_lossy();
    let p = paths()?;
    let exec = desktop_quote(&exe);
    let mimes = mime_types();
    let mut installed = vec!["applications menu (\"Open With\")"];

    write(
        &p.app_desktop,
        &format!(
            "[Desktop Entry]\nType=Application\nName=Picquick\nGenericName=Image Converter\n\
             Comment={MENU_LABEL}\nExec={exec} %F\nIcon=image-x-generic\nTerminal=false\n\
             Categories=Graphics;Utility;\nMimeType={mimes}\nStartupWMClass=picquick\n"
        ),
        false,
    )?;

    if on_path("nautilus") {
        write(
            &p.nautilus,
            &format!(
                "#!/bin/sh\n# Installed by Picquick\nset -f\nIFS='\n'\n\
                 if [ -n \"$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS\" ]; then set -- $NAUTILUS_SCRIPT_SELECTED_FILE_PATHS; fi\n\
                 exec {} \"$@\"\n",
                sh_quote(&exe)
            ),
            true,
        )?;
        installed.push("Nautilus (Scripts submenu)");
    }

    if on_path("dolphin") {
        write(
            &p.dolphin,
            &format!(
                "[Desktop Entry]\nType=Service\nMimeType={mimes}\nActions=picquickConvert\n\
                 X-KDE-ServiceTypes=KonqPopupMenu/Plugin\nX-KDE-Priority=TopLevel\n\n\
                 [Desktop Action picquickConvert]\nName={MENU_LABEL}\nIcon=image-x-generic\nExec={exec} %F\n"
            ),
            true, // Plasma 6 requires service menus to be executable
        )?;
        installed.push("Dolphin");
    }

    if on_path("nemo") {
        write(
            &p.nemo,
            &format!(
                "[Nemo Action]\nName={MENU_LABEL}\nComment=Convert with Picquick\nExec={exec} %F\n\
                 Icon-Name=image-x-generic\nSelection=notnone\nMimetypes={mimes}\nExtensions=any;\n"
            ),
            false,
        )?;
        installed.push("Nemo");
    }

    if on_path("thunar") {
        let action = format!(
            "<action>\n\t<icon>image-x-generic</icon>\n\t<name>{MENU_LABEL}</name>\n\
             \t<unique-id>{THUNAR_ID}</unique-id>\n\t<command>{} %F</command>\n\
             \t<description>Convert with Picquick</description>\n\t<patterns>*</patterns>\n\
             \t<image-files/>\n</action>\n",
            xml_escape(&sh_quote(&exe))
        );
        let existing = fs::read_to_string(&p.thunar).unwrap_or_default();
        let base = remove_thunar_action(&existing);
        let updated = match base.rfind("</actions>") {
            Some(i) => format!("{}{action}{}", &base[..i], &base[i..]),
            None => format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n{action}</actions>\n"),
        };
        write(&p.thunar, &updated, false)?;
        installed.push("Thunar (restart Thunar to see it)");
    }

    let _ = std::process::Command::new("update-desktop-database")
        .arg(p.app_desktop.parent().unwrap())
        .status();
    eprintln!("Added to: {}", installed.join(", "));
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let p = paths()?;
    for f in [&p.app_desktop, &p.nautilus, &p.dolphin, &p.nemo] {
        match fs::remove_file(f) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("cannot remove {}", f.display())),
        }
    }
    if let Ok(existing) = fs::read_to_string(&p.thunar) {
        let updated = remove_thunar_action(&existing);
        if updated != existing {
            fs::write(&p.thunar, updated)?;
        }
    }
    Ok(())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Remove the `<action>` block carrying our unique id, if present.
fn remove_thunar_action(xml: &str) -> String {
    let marker = format!("<unique-id>{THUNAR_ID}</unique-id>");
    let Some(m) = xml.find(&marker) else { return xml.to_string() };
    let Some(start) = xml[..m].rfind("<action>") else { return xml.to_string() };
    let Some(end_rel) = xml[m..].find("</action>") else { return xml.to_string() };
    let mut end = m + end_rel + "</action>".len();
    if xml[end..].starts_with('\n') {
        end += 1;
    }
    format!("{}{}", &xml[..start], &xml[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thunar_action_removal_keeps_others() {
        let xml = format!(
            "<actions>\n<action><name>Other</name><unique-id>x</unique-id></action>\n\
             <action>\n<unique-id>{THUNAR_ID}</unique-id>\n</action>\n</actions>\n"
        );
        let out = remove_thunar_action(&xml);
        assert!(out.contains("Other"));
        assert!(!out.contains(THUNAR_ID));
        assert!(out.ends_with("</actions>\n"));
    }

    #[test]
    fn desktop_quoting() {
        assert_eq!(desktop_quote("/opt/my app/pq"), "\"/opt/my app/pq\"");
        assert_eq!(desktop_quote("/a$b"), "\"/a\\$b\"");
    }
}
