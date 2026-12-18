//! Puts the icon into the Windows executables, so Explorer, the taskbar and the Start menu show it
//! (UI-14, D93). The other systems take the icon from their package: the macOS bundle has
//! `otfft-bench.icns`, the Linux AppImage `icon.svg`; the window sets its own at run time (`main.rs`).

fn main() {
    println!("cargo:rerun-if-changed=../packaging/icons/otfft-bench.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../packaging/icons/otfft-bench.ico");
        if let Err(e) = res.compile() {
            panic!("cannot put the icon into the executable (is the Windows SDK resource compiler installed?): {e}");
        }
    }
}
