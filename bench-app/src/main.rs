//! `otfft-bench`: the benchmark app. Without arguments it opens the window (UI-1); with them it is the
//! command line (UI-16).
//!
//! ```text
//! otfft-bench
//! otfft-bench info
//! otfft-bench run [--preset quick|standard] [--out FILE] [--no-pin]
//! ```

mod app;

use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::run::{Options, Preset, run};
use std::sync::atomic::AtomicBool;

const USAGE: &str = "usage: otfft-bench info | run [--preset quick|standard] [--out FILE] [--no-pin]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => println!("{}", serde_json_pretty(&MachineInfo::detect())),
        Some("run") => std::process::exit(run_command(&args[1..])),
        None => {
            let options = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 620.0]).with_title("otfft-bench"),
                ..Default::default()
            };
            if let Err(e) = eframe::run_native("otfft-bench", options, Box::new(|_| Ok(Box::new(app::App::new())))) {
                eprintln!("cannot open the window: {e}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

fn serde_json_pretty(m: &MachineInfo) -> String {
    format!(
        "{}\n{} {}, {} logical CPUs, detected {}, available {}\nflags: {}",
        m.cpu_brand,
        m.os,
        m.arch,
        m.logical_cpus,
        m.detected_isa,
        m.available_isas.join(" "),
        m.features.join(" ")
    )
}

fn run_command(args: &[String]) -> i32 {
    let mut preset = Preset::Quick;
    let mut out: Option<String> = None;
    let mut options = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--no-pin" {
            options.pin_and_raise = false;
            continue;
        }
        match (a.as_str(), it.next()) {
            ("--preset", Some(v)) => match Preset::from_name(v) {
                Some(p) => preset = p,
                None => {
                    eprintln!("unknown preset {v:?} (quick or standard)");
                    return 2;
                }
            },
            ("--out", Some(v)) => out = Some(v.clone()),
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let cancel = AtomicBool::new(false);
    let profile = run(preset, &preset.jobs(), &options, &cancel, &mut |p| {
        eprintln!("[{}/{}] {} N = {}", p.done + 1, p.total, p.kind, p.length);
    });
    let wrong = profile.measurements.iter().filter(|m| !m.correct).count();
    let noisy = profile.measurements.iter().filter(|m| m.noisy).count();
    if let Some(path) = out {
        if let Err(e) = std::fs::write(&path, profile.to_json()) {
            eprintln!("cannot write {path}: {e}");
            return 1;
        }
        eprintln!("profile written to {path}");
    } else {
        print!("{}", profile.to_json());
    }
    match (profile.settings.pin_and_raise, profile.settings.pinned_cpu) {
        (false, _) => eprintln!("not pinned, normal priority (--no-pin)"),
        (true, Some(cpu)) => eprintln!("pinned to logical CPU {cpu}, priority raised: {}", profile.settings.priority_raised),
        (true, None) => eprintln!("could not pin this thread; priority raised: {}", profile.settings.priority_raised),
    }
    if noisy > 0 {
        eprintln!("{noisy} measurement(s) are noisy (samples differ by more than 10%)");
    }
    if wrong > 0 {
        eprintln!("{wrong} wrong result(s)");
        return 1;
    }
    0
}
