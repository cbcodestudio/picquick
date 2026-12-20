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

**One click installs it.** Open the downloaded file, either from your browser's download list or by double-clicking it in your Downloads folder. On first launch Picquick:
1. Copies itself to a per-user install location. This needs no admin rights.
   - Windows: `%LOCALAPPDATA%\Programs\Picquick\picquick.exe`
   - macOS: `~/Applications/Picquick.app`
   - Linux: `~/.local/bin/picquick`
2. Adds **Convert Image Format** to the right-click menu.

The downloaded file is left untouched, so you can keep it or delete it.

Opening Picquick again later shows a status window with an **Uninstall** button. To update, open a newer download; it replaces the installed copy.

To install and uninstall from scripts:

```sh
picquick --install       # install without opening a window
picquick --uninstall     # remove the menu entry and the installed copy
```

### Where the menu entry shows up

**Windows Explorer**
- Picquick adds per-user registry verbs under `HKCU\Software\Classes\SystemFileAssociations`.
- On Windows 11, **Shift + right-click** an image, or press **Shift + F10**, to open the classic menu, which lists the entry.
- The new Windows 11 menu only shows signed, packaged apps. See [Code signing](#code-signing-not-yet-set-up).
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

## Code signing (not yet set up)

The builds are currently **unsigned**, which has three effects:
- **Windows:** SmartScreen shows "Windows protected your PC" on first launch. Users click More info → Run anyway.
- **Windows 11:** the entry appears only in the classic menu (Shift + right-click), not in the new right-click menu.
- **macOS:** Gatekeeper blocks the first launch. Users approve it in System Settings → Privacy & Security → Open Anyway.

Since 2023, a Windows code-signing key must live in secure hardware or a cloud signing service. A certificate file stored in a GitHub secret no longer works. The plan:

### Windows: Azure Artifact Signing (formerly Trusted Signing)

Cost and eligibility:
- About $9.99/month on the Basic plan, which includes 5,000 signatures.
- Open to organisations in the US, Canada, EU and UK, and to individuals in the US and Canada.
- Needs a paid pay-as-you-go Azure subscription and identity verification.

One-time setup:
1. Create an Artifact Signing account and a *Public Trust* certificate profile, and complete identity validation.
2. Create an Entra app registration with a federated credential for this repo (OIDC, so no stored password). Give it the *Artifact Signing Certificate Profile Signer* role.
3. Add these repo secrets:
   - `AZURE_TENANT_ID`
   - `AZURE_CLIENT_ID`
   - `AZURE_SUBSCRIPTION_ID`
   - `AZURE_SIGNING_ENDPOINT`
   - `AZURE_SIGNING_ACCOUNT`
   - `AZURE_CERT_PROFILE`

Build changes, once set up:
- Sign `picquick.exe` in the Windows job with `azure/trusted-signing-action`.
- Add a Windows 11 menu add-on (an `IExplorerCommand` handler DLL). Ship it in a signed sparse MSIX package and register it with `Add-AppxPackage -ExternalLocation` during self-install.
  - The package manifest's `Publisher` must exactly match the certificate's subject.

An alternative is a traditional OV certificate kept in a cloud HSM (SSL.com eSigner, DigiCert KeyLocker, Sectigo), at roughly $130–$400/year. Each provider has its own signing tool for CI.

### macOS: Apple Developer ID + notarization

Cost: the Apple Developer Program is $99/year.

One-time setup:
1. Create a **Developer ID Application** certificate and export it as a `.p12` file.
2. Create an App Store Connect API key for notarization.
3. Add these repo secrets:
   - `MACOS_CERT_P12_BASE64`
   - `MACOS_CERT_PASSWORD`
   - `APPLE_API_KEY_ID`
   - `APPLE_API_ISSUER_ID`
   - `APPLE_API_KEY_P8`

Build changes, once set up:
1. Import the certificate into a temporary keychain.
2. Sign with `codesign --options runtime --timestamp`, which turns on Apple's hardened runtime.
3. Notarize with `xcrun notarytool submit --wait`.
4. Staple the result with `xcrun stapler staple`.

### Linux

Linux needs no signing. Publishing SHA-256 checksums next to the downloads is optional.

Make the signing steps conditional on these secrets, so builds without them still work unsigned.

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
