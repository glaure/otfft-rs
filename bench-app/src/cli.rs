//! The command line of the benchmark app (UI-16): `info` and `run`. Shared by `otfft-bench` (which
//! runs it when given arguments) and `otfft-bench-cli`, the console program for Windows (D78).

use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_bench_core::fetch;
use otfft_bench_core::fftw::{self, Fftw};
use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::profile::Profile;
use otfft_bench_core::tuning;
use otfft_bench_core::run::{Options, Preset, noisy_jobs, replace_noisy, run};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const USAGE: &str =
    "usage: otfft-bench info | run [--preset quick|standard|profile] [--out FILE] [--csv FILE] [--no-pin] [--repeat-noisy] [--cpp-lib FILE]\n       [--cpp-backend auto|sse2|avx|avx2|avx512|neon] [--fftw] [--fftw-lib FILE] | fetch-cpp [--prerelease] [--yes] | fetch-fftw [--yes]\n       | profile-to-tuning FILE [--out TABLE] | profile-to-csv FILE [--out CSV]";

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
        Some("profile-to-tuning") => profile_to_tuning_command(&args[1..]),
        Some("profile-to-csv") => profile_to_csv_command(&args[1..]),
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}

/// The machine summary (UI-9), one fact per line.
fn describe_machine(m: &MachineInfo) -> String {
    let details = m.details();
    let width = details.iter().map(|d| d.0.len()).max().unwrap_or(0);
    details.iter().map(|(label, text)| format!("{label:<width$}  {text}")).collect::<Vec<_>>().join("\n")
}

fn run_command(args: &[String]) -> i32 {
    let mut preset = Preset::Quick;
    let mut out: Option<String> = None;
    let mut csv: Option<String> = None;
    let mut options = Options::default();
    let mut repeat_noisy = false;
    let mut cpp: Option<Cpp> = None;
    let mut cpp_backend: Option<Backend> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--no-pin" {
            options.pin_and_raise = false;
            continue;
        }
        if a == "--repeat-noisy" {
            repeat_noisy = true;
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
            ("--csv", Some(v)) => csv = Some(v.clone()),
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
                    cpp = Some(c);
                }
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            },
            ("--cpp-backend", Some(v)) => match Backend::from_name(v) {
                Some(b) => cpp_backend = Some(b),
                None => {
                    eprintln!("unknown C++ backend {v:?} (auto, sse2, avx, avx2, avx512 or neon)");
                    return 2;
                }
            },
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    match apply_cpp_backend(cpp, cpp_backend) {
        Ok(c) => options.cpp = c.map(Arc::new),
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    }
    let cancel = AtomicBool::new(false);
    let started = std::time::Instant::now();
    let mut profile = run(preset, &preset.jobs(), &options, &cancel, &mut |p| {
        // the time left from the share of the work done (UI-1, D83), and when that is (D99)
        let left = match crate::clock::estimate_total(started.elapsed(), p.fraction) {
            Some(total) => format!("  ({})", crate::clock::time_left(Some(total), started.elapsed(), crate::clock::seconds_of_day())),
            None => String::new(),
        };
        eprintln!("[{}/{}] {} N = {}{left}", p.done + 1, p.total, p.kind, p.length);
    });
    let again = noisy_jobs(&profile);
    if repeat_noisy && !again.is_empty() {
        eprintln!("measuring {} length(s) with a noisy row again", again.len());
        let fresh = run(preset, &again, &options, &cancel, &mut |p| {
            eprintln!("[again {}/{}] {} N = {}", p.done + 1, p.total, p.kind, p.length);
        });
        let n = replace_noisy(&mut profile, &fresh.measurements);
        eprintln!("{n} noisy measurement(s) measured again");
    }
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
    if let Some(path) = &csv {
        if let Err(e) = std::fs::write(path, otfft_bench_core::csv::to_csv(&profile)) {
            eprintln!("cannot write {path}: {e}");
            return 1;
        }
        eprintln!("results written as CSV to {path}");
    }
    match (profile.settings.pin_and_raise, profile.settings.pinned_cpu) {
        (false, _) => eprintln!("not pinned, normal priority (--no-pin)"),
        (true, Some(cpu)) => eprintln!("pinned to logical CPU {cpu}, priority raised: {}", profile.settings.priority_raised),
        (true, None) => eprintln!("could not pin this thread; priority raised: {}", profile.settings.priority_raised),
    }
    match otfft_bench_core::kpi::score(&profile) {
        Some(s) => eprintln!("system score: {}", s.summary()),
        None => eprintln!("system score: none (needs three right powers of two, 2^4 to 2^22, one thread)"),
    }
    let logical = profile.machine.logical_cpus;
    eprintln!("conditions: {}", profile.settings.power.summary(logical));
    for w in profile.settings.power.warnings(logical) {
        eprintln!("warning: {w}");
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
/// `--cpp-backend` asks every plan of the C++ library for that backend (D126); without `--cpp-lib` it is an
/// error, and so is a backend the library cannot run on this CPU.
fn apply_cpp_backend(cpp: Option<Cpp>, backend: Option<Backend>) -> Result<Option<Cpp>, String> {
    match (cpp, backend) {
        (cpp, None) => Ok(cpp),
        (None, Some(_)) => Err("--cpp-backend needs --cpp-lib FILE".to_string()),
        (Some(c), Some(b)) => {
            let c = c.with_backend(b).map_err(|e| format!("C++ backend {}: {e}", b.name()))?;
            eprintln!("C++ OTFFT plans ask for backend {}", b.name());
            Ok(Some(c))
        }
    }
}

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

/// `profile-to-tuning FILE [--out TABLE]` (UI-13): the fastest class per instruction set and length of a
/// profile as a tuning file (TUN-1), to TABLE or to standard output. A profile with a wrong or noisy class
/// row is refused with every such row named, and nothing is written.
fn profile_to_tuning_command(args: &[String]) -> i32 {
    let mut file: Option<&String> = None;
    let mut out: Option<&String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let ok = if a == "--out" {
            out.is_none() && it.next().map(|o| out = Some(o)).is_some()
        } else {
            file.is_none() && !a.starts_with("--") && { file = Some(a); true }
        };
        if !ok {
            eprintln!("{USAGE}");
            return 2;
        }
    }
    let Some(file) = file else {
        eprintln!("{USAGE}");
        return 2;
    };
    let profile = match std::fs::read_to_string(file) {
        Ok(text) => match Profile::from_json(&text) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{file}: {e}");
                return 1;
            }
        },
        Err(e) => {
            eprintln!("cannot read {file}: {e}");
            return 1;
        }
    };
    let table = match tuning::from_profile(&profile) {
        Ok(t) => t,
        Err(problems) => {
            eprintln!("{file}: no table written, because of:");
            for p in problems {
                eprintln!("  {p}");
            }
            return 1;
        }
    };
    let text = table.text();
    if tuning::Tuning::parse(&text).as_ref() != Ok(&table.tuning) {
        eprintln!("the library reads another table from the text written: not written");
        return 1;
    }
    match out {
        None => print!("{text}"),
        Some(o) => {
            if let Err(e) = std::fs::write(o, &text) {
                eprintln!("cannot write {o}: {e}");
                return 1;
            }
            eprintln!("wrote {} entries to {o}", table.tuning.len());
        }
    }
    0
}

/// `profile-to-csv FILE [--out CSV]` (UI-6): the measurements of a saved profile as CSV, to CSV or to
/// standard output.
fn profile_to_csv_command(args: &[String]) -> i32 {
    let (file, out) = match args {
        [f] => (f, None),
        [f, o, c] if o == "--out" => (f, Some(c)),
        [o, c, f] if o == "--out" => (f, Some(c)),
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    let profile = match std::fs::read_to_string(file).map_err(|e| e.to_string()).and_then(|t| Profile::from_json(&t).map_err(|e| e.to_string())) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{file}: {e}");
            return 1;
        }
    };
    let text = otfft_bench_core::csv::to_csv(&profile);
    match out {
        None => print!("{text}"),
        Some(o) => {
            if let Err(e) = std::fs::write(o, &text) {
                eprintln!("cannot write {o}: {e}");
                return 1;
            }
            eprintln!("wrote {} rows to {o}", profile.measurements.len());
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use otfft_bench_core::profile::{Measurement, Settings};

    /// D126: `--cpp-backend` with an unknown name, or without `--cpp-lib`, is a bad argument and runs nothing.
    #[test]
    fn a_cpp_backend_needs_a_known_name_and_a_library() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(main(&args(&["run", "--cpp-backend", "avx3"])), 2);
        assert_eq!(main(&args(&["run", "--cpp-backend", "avx512"])), 2);
        assert_eq!(apply_cpp_backend(None, Some(Backend::Avx2)).unwrap_err(), "--cpp-backend needs --cpp-lib FILE");
        assert!(apply_cpp_backend(None, None).unwrap().is_none());
    }

    fn row(class: &str, median: f64, noisy: bool) -> Measurement {
        Measurement {
            kind: "complex".into(),
            length: 1024,
            library: "otfft-rs".into(),
            isa: Some("sse2".into()),
            class: Some(class.into()),
            threads: 1,
            samples_ns: vec![median; 7],
            median_ns: Some(median),
            correct: true,
            noisy,
        }
    }

    fn write_profile(dir: &std::path::Path, rows: Vec<Measurement>) -> String {
        let settings = Settings {
            preset: "standard".into(),
            kinds: vec!["complex".into()],
            lengths: vec![1024],
            pin_and_raise: false,
            pinned_cpu: None,
            priority_raised: false,
            power: Default::default(),
            cpp_backend: None,
        };
        let path = dir.join("profile.json");
        std::fs::write(&path, Profile::new(MachineInfo::detect(), settings, vec![], rows).to_json()).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn profile_to_tuning_writes_a_table_or_refuses_and_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("otfft-bench-ui13-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let table = dir.join("table.txt").to_string_lossy().into_owned();
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();

        let file = write_profile(&dir, vec![row("Dif4", 2.0, false), row("Dit8", 1.0, false)]);
        assert_eq!(profile_to_tuning_command(&s(&[&file, "--out", &table])), 0);
        let t = tuning::Tuning::load(&table).unwrap();
        assert_eq!(t.kernel(tuning::Isa::Sse2, 1024), Some(tuning::Kernel::Dit8));
        std::fs::remove_file(&table).unwrap();

        let file = write_profile(&dir, vec![row("Dif4", 2.0, false), row("Dit8", 1.0, true)]); // the fastest is noisy
        assert_eq!(profile_to_tuning_command(&s(&["--out", &table, &file])), 1);
        assert!(!std::path::Path::new(&table).exists(), "a refused profile writes no table");

        assert_eq!(profile_to_tuning_command(&s(&[])), 2);
        assert_eq!(profile_to_tuning_command(&s(&[&file, "--out"])), 2);
        assert_eq!(profile_to_tuning_command(&s(&[&file, "--bogus"])), 2);
        assert_eq!(profile_to_tuning_command(&s(&[&dir.join("missing.json").to_string_lossy()])), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
