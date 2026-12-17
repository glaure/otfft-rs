//! The command line of the benchmark app (UI-16): `info` and `run`. Shared by `otfft-bench` (which
//! runs it when given arguments) and `otfft-bench-cli`, the console program for Windows (D78).

use otfft_bench_core::cpp::Cpp;
use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::run::{Options, Preset, run};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const USAGE: &str = "usage: otfft-bench info | run [--preset quick|standard] [--out FILE] [--no-pin] [--cpp-lib FILE]";

/// Runs the command in `args` (not empty) and returns the exit code: 0, 1 for a failed run or a wrong
/// result, 2 for a bad argument.
pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("info") => {
            println!("{}", describe_machine(&MachineInfo::detect()));
            0
        }
        Some("run") => run_command(&args[1..]),
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}

fn describe_machine(m: &MachineInfo) -> String {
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
            ("--cpp-lib", Some(v)) => match Cpp::load(std::path::Path::new(v)) {
                Ok(c) => {
                    eprintln!("C++ OTFFT {} loaded from {v}", c.version());
                    options.cpp = Some(Arc::new(c));
                }
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            },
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
