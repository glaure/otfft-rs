//! The command line of the benchmark app (UI-16): `info` and `run`. Shared by `otfft-bench` (which
//! runs it when given arguments) and `otfft-bench-cli`, the console program for Windows (D78).

use otfft_bench_core::cpp::Cpp;
use otfft_bench_core::fetch;
use otfft_bench_core::fftw::{self, Fftw};
use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::run::{Options, Preset, run};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const USAGE: &str =
    "usage: otfft-bench info | run [--preset quick|standard|profile] [--out FILE] [--no-pin] [--cpp-lib FILE]\n       [--fftw] [--fftw-lib FILE] | fetch-cpp [--prerelease] [--yes] | fetch-fftw [--yes]";

/// Runs the command in `args` (not empty) and returns the exit code: 0, 1 for a failed run or a wrong
/// result, 2 for a bad argument.
pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("info") => {
            println!("{}", describe_machine(&MachineInfo::detect()));
            0
        }
        Some("run") => run_command(&args[1..]),
        Some("fetch-cpp") => fetch_command(&args[1..]),
        Some("fetch-fftw") => fetch_fftw_command(&args[1..]),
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
        if a == "--fftw" {
            match Fftw::find() {
                Some(f) => {
                    eprintln!("FFTW {} found", f.version());
                    options.fftw = Some(Arc::new(f));
                }
                None => eprintln!("no FFTW found (fetch-fftw shows how to get one); running without it"),
            }
            continue;
        }
        match (a.as_str(), it.next()) {
            ("--preset", Some(v)) => match Preset::from_name(v) {
                Some(p) => preset = p,
                None => {
                    eprintln!("unknown preset {v:?} (quick, standard or profile)");
                    return 2;
                }
            },
            ("--out", Some(v)) => out = Some(v.clone()),
            ("--fftw-lib", Some(v)) => match Fftw::load(std::path::Path::new(v)) {
                Ok(f) => {
                    eprintln!("FFTW {} loaded from {v}", f.version());
                    options.fftw = Some(Arc::new(f));
                }
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            },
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

/// `fetch-cpp`: shows what would be downloaded from the release page of the C++ project and, after a
/// yes (`--yes`, or typed), downloads it into the app's data folder (UI-21). Prints the path of the library.
fn fetch_command(args: &[String]) -> i32 {
    let mut prerelease = false;
    let mut yes = false;
    for a in args {
        match a.as_str() {
            "--prerelease" => prerelease = true,
            "--yes" => yes = true,
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    let (os, arch) = fetch::this_system();
    let plan = match fetch::plan(&fetch::Web, os, arch, prerelease) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    eprintln!(
        "C++ OTFFT {} ({}) for {os} {arch}, {:.1} MB:",
        plan.library_version,
        if plan.prerelease { format!("pre-release {}", plan.tag) } else { plan.tag.clone() },
        plan.total_size() as f64 / 1e6
    );
    for f in &plan.files {
        eprintln!("  {} ({} bytes)  {}", f.install_name, f.size, f.url);
    }
    let Some(dir) = fetch::data_dir() else {
        eprintln!("no data folder found for this user");
        return 1;
    };
    eprintln!("into {}", dir.join("cpp").join(&plan.tag).display());
    if !yes {
        eprint!("Download? [y/N] ");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        if !matches!(line.trim(), "y" | "Y" | "yes") {
            eprintln!("not downloaded");
            return 1;
        }
    }
    match fetch::download(&fetch::Web, &plan, &dir, &mut |i, name| {
        if !name.is_empty() {
            eprintln!("[{}/{}] {name}", i + 1, plan.files.len());
        }
    }) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `fetch-fftw`: on Windows x86-64 shows the archive of fftw.org (URL, size, licence) and, after a yes,
/// downloads it, checks the pinned SHA-256 and unpacks the DLL (UI-23). Elsewhere prints the commands
/// of the package managers; nothing is run.
fn fetch_fftw_command(args: &[String]) -> i32 {
    let yes = match args {
        [] => false,
        [a] if a == "--yes" => true,
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    let (os, arch) = fetch::this_system();
    let Some(archive) = fftw::archive_for(os, arch) else {
        eprintln!("fftw.org has no program files for {os} {arch}. Install FFTW with your package manager, for example:");
        for c in fftw::install_commands(os) {
            eprintln!("  {c}");
        }
        eprintln!("then `otfft-bench run --fftw`, or point to the file with `--fftw-lib FILE`.");
        return 1;
    };
    let Some(dir) = fetch::data_dir() else {
        eprintln!("no data folder found for this user");
        return 1;
    };
    eprintln!(
        "FFTW {} for Windows from fftw.org, {:.1} MB, licence GPL (FFTW is not part of this program and not shipped with it):\n  {}\ninto {}",
        archive.version,
        archive.size as f64 / 1e6,
        archive.url,
        dir.join("fftw").join(archive.version).display()
    );
    if !yes {
        eprint!("Download? [y/N] ");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        if !matches!(line.trim(), "y" | "Y" | "yes") {
            eprintln!("not downloaded");
            return 1;
        }
    }
    match fftw::download(&fetch::Web, archive, &dir) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
