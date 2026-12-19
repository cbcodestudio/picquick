# Picquick

Picquick is a fast image format converter that runs from the right-click menu on **Windows, macOS and Linux**. All three platforms build from one Rust codebase.

To use it, right-click one or more images and choose **Convert Image Format**, then pick a format. Each converted file is saved next to the original, with the same name and the new extension. Picquick never overwrites an existing file. If the name is taken, it saves `photo (1).webp`, then `photo (2).webp`, and so on.

## Formats

| Format | Read | Write | Notes |
|--------|:----:|:-----:|-------|
| PNG    | ✓ | ✓ | |
| JPEG   | ✓ | ✓ | Quality slider; transparency is flattened onto white |
| WebP   | ✓ | ✓ | Lossless |
| AVIF   |   | ✓ | Quality slider |
| GIF    | ✓ | ✓ | First frame only |
| BMP    | ✓ | ✓ | |
| TIFF   | ✓ | ✓ | First page only |
| ICO    | ✓ | ✓ | Scaled down to fit 256×256 |
| TGA    | ✓ | ✓ | |
| QOI    | ✓ | ✓ | |
| PNM    | ✓ | ✓ | `.ppm`, `.pgm`, `.pbm`, `.pam` |

Every codec is pure Rust, so Picquick needs no system image libraries. It detects the input format from the file's contents, not its extension. If you select several files, Picquick converts them in parallel.

## Install

**Download it from the website: https://picquick.cbcodestudio.com**

To install, double-click the downloaded file. On first launch Picquick installs itself:
1. It copies itself to a per-user install location. This needs no admin rights.
   - Windows: `%LOCALAPPDATA%\Programs\Picquick\picquick.exe`
   - macOS: `~/Applications/Picquick.app`
   - Linux: `~/.local/bin/picquick`
2. It adds **Convert Image Format** to the right-click menu.
3. It removes the downloaded file.

Later double-clicks, of the installed copy, open a status window with an **Uninstall** button. To update, double-click a newer download; it replaces the installed copy.

To install and uninstall from scripts:

```sh
picquick --install       # install without opening a window
picquick --uninstall     # remove the menu entry and the installed copy
```

### Where the menu entry shows up

**Windows Explorer**
- Picquick adds per-user registry verbs under `HKCU\Software\Classes\SystemFileAssociations`.
- On Windows 11 the entry is under **Show more options**.
- Picquick is also listed in Settings → Apps, so it can be uninstalled there.

**macOS Finder**
- Picquick installs a Quick Action at `~/Library/Services/Convert Image Format.workflow`.
- It appears under **Quick Actions** in the right-click menu.

**Linux**
- **Every desktop:** an "Open With → Picquick" entry.
- **Nautilus:** under **Scripts → Convert Image Format**.
- **Dolphin:** a service menu.
- **Nemo:** an action.
- **Thunar:** a custom action.

When you right-click several files, Windows starts one Picquick process per file. Those processes hand their files to the first one, so you still get a single window.

## Build

```sh
cargo build --release      # binary: target/release/picquick
cargo test --release
```

Linux builds need `libxkbcommon-dev` and `libgtk-3-dev`.

CI (`.github/workflows/build.yml`) builds and tests on all three platforms:
- **Windows:** `picquick-windows-x86_64.exe`
- **macOS:** `picquick-macos-universal.zip`, a universal, ad-hoc-signed `Picquick.app`
- **Linux:** `picquick-linux-x86_64.tar.gz`

On every push to `main`, CI deploys the website (`docs/`) to GitHub Pages, with those builds under `/download/`. Pushing a `v*` tag also attaches the builds to a GitHub Release.

## Layout

```
src/main.rs              CLI: --install / --uninstall / files → GUI
src/formats.rs           Format table
src/convert.rs           Conversion logic (+ tests)
src/ui.rs                egui window
src/single_instance.rs   Merges multiple launches into one window
src/installer.rs         Self-install: copy to install dir, register, uninstall
src/integration/         Per-OS right-click menu install/uninstall
docs/                    GitHub Pages website
```
