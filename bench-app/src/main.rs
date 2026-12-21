//! `otfft-bench`: the benchmark app. Without arguments it opens the window (UI-1); with them it is the
//! command line (UI-16, `cli.rs`).
//!
//! ```text
//! otfft-bench
//! otfft-bench info
//! otfft-bench run [--preset quick|standard] [--out FILE] [--no-pin]
//! otfft-bench profile-to-tuning FILE [--out TABLE]
//! ```
//!
//! On Windows a release build is a window program, so it opens no console window (D78); with arguments it
//! attaches to the console it was started from. A shell does not wait for a window program, so scripts use
//! `otfft-bench-cli.exe`, the same command line as a console program.
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod app;
mod cli;
mod clock;
mod settings;
mod shot;
mod spectrum_view;
mod style;
#[cfg(windows)]
mod console;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        #[cfg(windows)]
        console::attach_parent_console();
        std::process::exit(cli::main(&args));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title("otfft-bench")
            // the same name as packaging/linux/otfft-bench.desktop, so a Wayland desktop finds its icon
            .with_app_id("otfft-bench")
            .with_icon(icon()),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("otfft-bench", options, Box::new(|cc| {
        style::apply(&cc.egui_ctx);
        // the theme chosen last time (UI-25, D104)
        if let Some(theme) = settings::path().as_deref().and_then(settings::load_theme) {
            cc.egui_ctx.set_theme(theme);
        }
        let mut app = app::App::new();
        app.find_fftw();
        if let Some(dir) = otfft_bench_core::fetch::data_dir() {
            app.find_cpp(&dir);
        }
        // a picture for the documentation (UI-26): show a saved profile, write the window as a PNG, close
        if let Some(shot) = shot::Screenshot::from_env() {
            if let Some(profile) = shot::Screenshot::profile_to_open() {
                app.open_profile(&profile);
            }
            if shot::Screenshot::spectrum_view() {
                app.show_spectrum();
            }
            app.screenshot = Some(shot);
        }
        Ok(Box::new(app))
    })) {
        eprintln!("cannot open the window: {e}");
        std::process::exit(1);
    }
}

/// The window icon (UI-14, D93): the 256-pixel rendering of `packaging/icon.svg`.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../packaging/icons/otfft-bench-256.png")).expect("the icon is a PNG")
}

#[cfg(test)]
mod icon_tests {
    const ICO: &[u8] = include_bytes!("../../packaging/icons/otfft-bench.ico");
    const ICNS: &[u8] = include_bytes!("../../packaging/icons/otfft-bench.icns");

    #[test]
    fn the_window_icon_is_a_square_rgba_image() {
        let i = super::icon();
        assert_eq!((i.width, i.height), (256, 256));
        assert_eq!(i.rgba.len(), 256 * 256 * 4);
        assert!(i.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 0) && i.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255), "rounded corners: some pixels clear, some solid");
    }

    #[test]
    fn the_windows_icon_has_every_size_as_a_png_inside_the_file() {
        let u16_at = |i: usize| u16::from_le_bytes([ICO[i], ICO[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes(ICO[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!((u16_at(0), u16_at(2)), (0, 1), "an ICONDIR of type icon");
        let n = u16_at(4);
        let sizes: Vec<usize> = (0..n).map(|k| if ICO[6 + 16 * k] == 0 { 256 } else { ICO[6 + 16 * k] as usize }).collect();
        assert_eq!(sizes, [16, 24, 32, 48, 64, 128, 256]);
        for k in 0..n {
            let (len, at) = (u32_at(6 + 16 * k + 8), u32_at(6 + 16 * k + 12));
            assert!(at + len <= ICO.len());
            assert_eq!(&ICO[at..at + 8], b"\x89PNG\r\n\x1a\n", "entry {k} is a PNG");
        }
    }

    #[test]
    fn the_macos_icon_has_its_sizes_up_to_1024() {
        let u32_at = |i: usize| u32::from_be_bytes(ICNS[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&ICNS[..4], b"icns");
        assert_eq!(u32_at(4), ICNS.len());
        let mut types = Vec::new();
        let mut at = 8;
        while at < ICNS.len() {
            types.push(String::from_utf8_lossy(&ICNS[at..at + 4]).into_owned());
            assert_eq!(&ICNS[at + 8..at + 12], b"\x89PNG");
            at += u32_at(at + 4);
        }
        assert_eq!(at, ICNS.len());
        assert_eq!(types, ["icp4", "icp5", "icp6", "ic07", "ic08", "ic09", "ic10"]);
    }
}
