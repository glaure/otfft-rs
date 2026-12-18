//! FFTW loaded at run time and its Windows download (UI-23). The tests that call into a real FFTW use
//! the file named by `OTFFT_FFTW_LIBRARY`, else the first FFTW the system offers (`Fftw::find`); with none
//! they say so and pass. The download tests use canned answers and an archive made here.

use otfft_bench_core::fetch::{FetchError, Http};
use otfft_bench_core::fftw::{self, Archive, Fftw, FftwError};
use otfft_bench_core::run::{FFTW, Job, Kind, Options, Preset, run};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn library() -> Option<Fftw> {
    let found = match std::env::var_os("OTFFT_FFTW_LIBRARY") {
        Some(p) => Some(Fftw::load(&PathBuf::from(p)).expect("the library named by OTFFT_FFTW_LIBRARY loads")),
        None => Fftw::find(),
    };
    if found.is_none() {
        eprintln!("no FFTW found: the test of FFTW is skipped");
    }
    found
}

fn dft(x: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let n = x.len();
    (0..n)
        .map(|k| {
            x.iter().enumerate().fold((0.0, 0.0), |(re, im), (j, &(a, b))| {
                let t = -2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
                (re + a * t.cos() - b * t.sin(), im + a * t.sin() + b * t.cos())
            })
        })
        .collect()
}

#[test]
fn a_missing_file_is_a_load_error() {
    let e = Fftw::load(&PathBuf::from("no-such-fftw.dll")).expect_err("must fail");
    assert!(matches!(e, FftwError::Load(_)), "{e}");
}

#[test]
fn a_library_that_is_not_fftw_is_refused_by_name_of_the_missing_function() {
    let name = if cfg!(windows) {
        "kernel32.dll"
    } else if cfg!(target_os = "macos") {
        "/usr/lib/libSystem.B.dylib"
    } else {
        "libm.so.6"
    };
    let e = Fftw::load(&PathBuf::from(name)).expect_err("must fail");
    assert!(matches!(e, FftwError::Symbol(ref s) if s == "fftw_malloc"), "{e}");
}

#[test]
fn a_complex_plan_matches_the_direct_sum() {
    let Some(f) = library() else { return };
    assert!(f.version().contains("fftw"), "{}", f.version());
    for n in [1usize, 2, 8, 12, 17, 64, 100] {
        let x: Vec<(f64, f64)> = (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
        let mut plan = f.complex_plan(n).expect("plan");
        let flat: Vec<f64> = x.iter().flat_map(|&(a, b)| [a, b]).collect();
        plan.copy_input(&flat);
        plan.execute();
        plan.execute(); // the input is kept, so a second run gives the same
        for (got, want) in plan.output().chunks(2).zip(dft(&x)) {
            assert!((got[0] - want.0).abs() < 1e-9 && (got[1] - want.1).abs() < 1e-9, "n = {n}");
        }
    }
}

#[test]
fn a_real_plan_gives_the_half_spectrum() {
    let Some(f) = library() else { return };
    for n in [2usize, 8, 24, 64, 100] {
        let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.5).collect();
        let mut plan = f.real_plan(n).expect("plan");
        plan.copy_input(&x);
        plan.execute();
        let want = dft(&x.iter().map(|&v| (v, 0.0)).collect::<Vec<_>>());
        assert_eq!(plan.output().len(), 2 * (n / 2 + 1));
        for (got, w) in plan.output().chunks(2).zip(want) {
            assert!((got[0] - w.0).abs() < 1e-9 && (got[1] - w.1).abs() < 1e-9, "n = {n}");
        }
    }
}

#[test]
fn a_plan_on_two_threads_matches_the_direct_sum_also_after_fftw_was_dropped() {
    let Some(f) = library() else { return };
    if !f.has_threads() {
        eprintln!("this FFTW has no threads: the test is skipped");
        return;
    }
    let check = |f: &Fftw| {
        let n = 1024usize;
        let x: Vec<(f64, f64)> = (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
        let mut plan = f.complex_plan_threads(n, 2).expect("plan");
        plan.copy_input(&x.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<_>>());
        plan.execute();
        for (got, want) in plan.output().chunks(2).zip(dft(&x)) {
            assert!((got[0] - want.0).abs() < 1e-8 && (got[1] - want.1).abs() < 1e-8);
        }
    };
    check(&f);
    // the app drops an FFTW when the user chooses another; the worker threads must survive that
    drop(f);
    check(&library().unwrap());
}

/// D101: the real plan on threads gives the half spectrum of the direct sum.
#[test]
fn a_real_plan_on_two_threads_matches_the_direct_sum() {
    let Some(f) = library() else { return };
    if !f.has_threads() {
        eprintln!("this FFTW has no threads: the test is skipped");
        return;
    }
    let n = 1000usize;
    let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.5).collect();
    let mut plan = f.real_plan_threads(n, 2).expect("plan");
    plan.copy_input(&x);
    plan.execute();
    let want = dft(&x.iter().map(|&v| (v, 0.0)).collect::<Vec<_>>());
    assert_eq!(plan.output().len(), 2 * (n / 2 + 1));
    for (got, w) in plan.output().chunks(2).zip(want) {
        assert!((got[0] - w.0).abs() < 1e-8 && (got[1] - w.1).abs() < 1e-8);
    }
}

#[test]
fn a_length_it_cannot_plan_is_an_error_not_a_crash() {
    let Some(f) = library() else { return };
    assert!(f.complex_plan(0).is_err());
}

#[test]
fn a_run_with_fftw_has_its_rows_and_its_version() {
    let Some(f) = library() else { return };
    let version = f.version().to_string();
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, cpp: None, fftw: Some(Arc::new(f)) };
    let jobs = [Job { kind: Kind::Complex, length: 256 }, Job { kind: Kind::Real, length: 256 }];
    let profile = run(Preset::Quick, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    assert!(profile.libraries.iter().any(|l| l.name == FFTW && l.version == version));
    for kind in ["complex", "real"] {
        let m = profile.measurements.iter().find(|m| m.library == FFTW && m.kind == kind).expect("an FFTW row");
        assert!(m.correct && m.median_ns.is_some(), "{kind}");
    }
}

#[test]
fn only_windows_x86_64_has_a_download_and_the_others_have_commands() {
    assert!(fftw::archive_for("windows", "x86_64").is_some());
    for (os, arch) in [("windows", "aarch64"), ("linux", "x86_64"), ("linux", "aarch64"), ("macos", "aarch64")] {
        assert!(fftw::archive_for(os, arch).is_none(), "{os} {arch}");
    }
    assert!(fftw::install_commands("linux").iter().any(|c| c.contains("apt install libfftw3-dev")));
    assert!(fftw::install_commands("macos").contains(&"brew install fftw"));
    assert!(fftw::WINDOWS_X64.url.starts_with("https://fftw.org/"));
}

struct Canned(Vec<u8>);

impl Http for Canned {
    fn get(&self, _url: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
        assert!(self.0.len() as u64 <= limit, "the limit is the size in the Archive");
        Ok(self.0.clone())
    }
}

fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn archive_of(bytes: &[u8]) -> Archive {
    let sha: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    Archive {
        url: "https://example.invalid/fftw.zip",
        sha256: Box::leak(sha.into_boxed_str()),
        size: bytes.len() as u64,
        version: "9.9.9",
        library: "libfftw3-3.dll",
        licence: "COPYING",
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otfft-bench-fftw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn the_checked_archive_gives_the_dll_and_the_licence_and_nothing_else() {
    let bytes = zip_with(&[("libfftw3-3.dll", b"dll"), ("bench.exe", b"program"), ("COPYING", b"GPL")]);
    let archive = archive_of(&bytes);
    let dir = temp_dir("ok");
    let path = fftw::download(&Canned(bytes), &archive, &dir).unwrap();
    assert_eq!(path, dir.join("fftw").join("9.9.9").join("libfftw3-3.dll"));
    assert_eq!(std::fs::read(&path).unwrap(), b"dll");
    assert_eq!(std::fs::read(dir.join("fftw/9.9.9/COPYING")).unwrap(), b"GPL");
    let mut names: Vec<_> = std::fs::read_dir(dir.join("fftw/9.9.9")).unwrap().map(|e| e.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names.len(), 2, "the programs in the archive are not unpacked: {names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn downloading_again_keeps_files_that_are_the_same_even_if_they_cannot_be_replaced() {
    let bytes = zip_with(&[("libfftw3-3.dll", b"dll"), ("COPYING", b"GPL")]);
    let archive = archive_of(&bytes);
    let dir = temp_dir("again");
    let path = fftw::download(&Canned(bytes.clone()), &archive, &dir).unwrap();
    // read-only: on Windows a rename over it fails, as over a DLL that is loaded (the app loads it at start)
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms).unwrap();
    let again = fftw::download(&Canned(bytes), &archive, &dir).expect("the same file is not replaced");
    assert_eq!(again, path);
    assert_eq!(std::fs::read(&path).unwrap(), b"dll");
    let left: Vec<_> = std::fs::read_dir(dir.join("fftw/9.9.9")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 2, "no temporary file left: {left:?}");
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&path, perms).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_archive_than_the_pinned_one_is_refused_and_nothing_is_stored() {
    let good = zip_with(&[("libfftw3-3.dll", b"dll"), ("COPYING", b"GPL")]);
    let archive = archive_of(&good);
    let other = zip_with(&[("libfftw3-3.dll", b"evl"), ("COPYING", b"GPL")]);
    let same_size = {
        let mut o = good.clone();
        let last = o.len() - 1;
        o[last] ^= 1;
        o
    };
    for bad in [other, same_size, good[..good.len() - 1].to_vec()] {
        let dir = temp_dir("bad");
        let e = fftw::download(&Canned(bad), &archive, &dir).unwrap_err();
        assert!(matches!(e, FetchError::Mismatch { .. }), "{e}");
        assert!(!dir.join("fftw").exists(), "nothing is created");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_archive_without_the_dll_is_refused() {
    let bytes = zip_with(&[("COPYING", b"GPL")]);
    let archive = archive_of(&bytes);
    let dir = temp_dir("nodll");
    assert!(matches!(fftw::download(&Canned(bytes), &archive, &dir), Err(FetchError::Format(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_run_with_threads_has_a_row_of_the_library_for_the_count() {
    let Some(f) = library() else { return };
    if !f.has_threads() {
        return;
    }
    let libs = otfft_bench_core::run::Libs { fftw: Some(&f), ..Default::default() };
    let scope = otfft_bench_core::run::Scope { threads: vec![2], samples: 3, ..Default::default() };
    let rows = otfft_bench_core::run::thread_rows(1 << 19, &scope, 0.0005, &libs);
    let row = rows.iter().find(|m| m.library == otfft_bench_core::run::FFTW).expect("a row");
    assert!(row.correct && row.threads == 2 && row.median_ns.is_some());
}

/// D101: the real transform from 2^20 gets a row of FFTW for each thread count, checked like the others.
#[test]
fn a_real_run_with_threads_has_a_row_of_fftw_for_the_count() {
    let Some(f) = library() else { return };
    if !f.has_threads() {
        return;
    }
    let libs = otfft_bench_core::run::Libs { fftw: Some(&f), ..Default::default() };
    let scope = otfft_bench_core::run::Scope { threads: vec![2], samples: 3, ..Default::default() };
    let rows = otfft_bench_core::run::real_thread_rows(1 << 20, &scope, 0.0005, &libs);
    let row = rows.iter().find(|m| m.library == otfft_bench_core::run::FFTW).expect("a row");
    assert!(row.correct && row.kind == "real" && row.threads == 2 && row.median_ns.is_some());
}
