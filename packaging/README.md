Packaging
=========

Installers for `otfft-bench` (spec: `docs/spec/benchui.md`, UI-14 to UI-17; decision D77). The release
workflow `.github/workflows/release.yml` builds them on the three systems; on a pull request it builds and
smoke-tests them without releasing, on a version tag (`v0.0.1`, the version of `bench-app/Cargo.toml`) it makes a
pre-release with the files and `SHA256SUMS`.

| System | File | Made by |
| ------ | ---- | ------- |
| Windows x86-64 | `otfft-bench-<v>-windows-x86_64.msi` (for the current user without administrator rights, or for all users; Start menu entry; removed in *Installed apps*), `...-portable.zip` | `windows/make-installer.ps1` with WiX 5.0.2 |
| Linux x86-64, AArch64 | `otfft-bench-<v>-linux-<arch>.AppImage`, `.tar.gz` | `linux/make-appimage.sh` |
| Linux x86-64, AArch64 (Debian, Ubuntu) | `otfft-bench-<v>-linux-<arch>.deb` | `linux/make-deb.sh` |
| macOS | `otfft-bench-<v>-macos-universal.dmg` | `macos/make-dmg.sh` |

On Windows two programs are installed (D78): `otfft-bench.exe` is the window program (no console window) and
`otfft-bench-cli.exe` is the same command line as a console program, for scripts and CI: a shell does not wait for a
window program, so use the `-cli` one when the exit code or the end of the run matters. `otfft-bench.exe` with
arguments still works and prints into the console it was started from.

Each carries `LICENSE` and `THIRD-PARTY-LICENSES.txt` (made by `cargo about` from `about.toml` and `about.hbs`).

By hand
-------

```bash
cargo about generate packaging/about.hbs --config packaging/about.toml --manifest-path bench-app/Cargo.toml -o THIRD-PARTY-LICENSES.txt
cargo build --release --locked -p otfft-bench-app
packaging/linux/make-appimage.sh "$(packaging/version.sh)" x86_64      # Linux
packaging/macos/make-dmg.sh "$(packaging/version.sh)"                  # macOS: needs both apple-darwin targets built
packaging/windows/make-installer.ps1 -Version (packaging/version.sh)   # Windows: needs WiX 5.0.2, see below
```

The files end up in `dist/`. WiX for the Windows installer (D96), once per machine:

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add --global WixToolset.UI.wixext/5.0.2
```

Starting an unsigned build (D69)
--------------------------------

*   **Windows:** SmartScreen says "Windows protected your PC": *More info*, then *Run anyway*. The installer asks
    whether to install for you alone (no administrator rights, into `%LocalAppData%\Programs\otfft-bench`) or for all
    users; `msiexec /i otfft-bench-*.msi /qn` installs for you alone without questions.
*   **macOS:** Gatekeeper refuses an app from the internet that is not notarised: open the `.dmg`, drag the app to
    Applications, then right-click it and choose *Open* (once), or run `xattr -d com.apple.quarantine /Applications/otfft-bench.app`.
*   **Debian, Ubuntu:** `sudo apt install ./otfft-bench-*.deb`; the app is then in the application menu, with its icon, and
    `otfft-bench` is on the PATH. `sudo apt remove otfft-bench` removes it.
*   **Linux:** `chmod +x otfft-bench-*.AppImage`, then run it (an AppImage needs FUSE 2; without it run it with `--appimage-extract-and-run`).
    On GNOME with Wayland an AppImage shows a generic icon in the dock unless a tool such as AppImageLauncher registers it:
    the dock takes the icon from an installed `.desktop` file, which the `.deb` brings.

Check a download against `SHA256SUMS` first (`sha256sum -c --ignore-missing SHA256SUMS`, or `Get-FileHash` on Windows).

Icon
----

`icon.svg` is the app icon (the FFT butterfly on a tile; the bare mark is the library's logo, `docs/logo.svg`).
`icons/make-icons.py` renders it with Inkscape into the PNGs, `otfft-bench.ico` (Windows: built into the
executables by `bench-app/build.rs`, and the installer's icon) and `otfft-bench.icns` (the macOS bundle). The
outputs are committed; run the script again after a change to `icon.svg`. The window loads the 256-pixel PNG.

Not done
--------

*   Signing and notarisation (D69); a `.deb`.
*   The profile address: set the repository variable `PROFILE_ADDRESS` (Settings, Secrets and variables, Variables) before a release.
