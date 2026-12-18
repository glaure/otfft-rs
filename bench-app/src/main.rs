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
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 760.0]).with_min_inner_size([900.0, 560.0]).with_title("otfft-bench"),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("otfft-bench", options, Box::new(|cc| {
        style::apply(&cc.egui_ctx);
        let mut app = app::App::new();
        app.find_fftw();
        Ok(Box::new(app))
    })) {
        eprintln!("cannot open the window: {e}");
        std::process::exit(1);
    }
}
