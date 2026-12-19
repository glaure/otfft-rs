//! The loader of the C++ OTFFT library (UI-22). The tests that call into a real library run only when
//! `OTFFT_C_LIBRARY` names one (the CI downloads the release artefact of the C++ project); without it
//! they say so and pass, because the library is not part of this repository.

use otfft_bench_core::cpp::{Backend, Cpp, CppError};
use otfft_bench_core::run::{CPP, Job, Kind, Options, Preset, run};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn library() -> Option<Cpp> {
    let Some(path) = std::env::var_os("OTFFT_C_LIBRARY") else {
        eprintln!("OTFFT_C_LIBRARY not set: the test of the C++ library is skipped");
        return None;
    };
    Some(Cpp::load(&PathBuf::from(path)).expect("the library named by OTFFT_C_LIBRARY loads"))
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
    let e = Cpp::load(&PathBuf::from("no-such-otfft-library.dll")).expect_err("must fail");
    assert!(matches!(e, CppError::Load(_)), "{e}");
}

#[test]
fn a_library_that_is_not_otfft_is_refused_by_name_of_the_missing_function() {
    let name = if cfg!(windows) {
        "kernel32.dll"
    } else if cfg!(target_os = "macos") {
        "/usr/lib/libSystem.B.dylib"
    } else {
        "libm.so.6"
    };
    let e = Cpp::load(&PathBuf::from(name)).expect_err("must fail");
    assert!(matches!(e, CppError::Symbol(ref s) if s == "otfft_c_abi_version"), "{e}");
}

#[test]
fn a_complex_plan_matches_the_direct_sum() {
    let Some(cpp) = library() else { return };
    assert!(!cpp.version().is_empty());
    for n in [1usize, 2, 8, 12, 17, 64, 100] {
        let x: Vec<(f64, f64)> = (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
        let plan = cpp.complex_plan(n).expect("plan");
        assert!(!plan.isa().is_empty());
        let mut buf = cpp.buffer(2 * n).expect("buffer");
        for (d, p) in buf.as_mut_slice().as_chunks_mut::<2>().0.iter_mut().zip(&x) {
            d[0] = p.0;
            d[1] = p.1;
        }
        plan.fwd0(&mut buf).expect("transform");
        for (got, want) in buf.as_slice().as_chunks::<2>().0.iter().zip(dft(&x)) {
            assert!((got[0] - want.0).abs() < 1e-9 && (got[1] - want.1).abs() < 1e-9, "n = {n}");
        }
    }
}

#[test]
fn a_real_plan_gives_the_whole_spectrum() {
    let Some(cpp) = library() else { return };
    for n in [2usize, 8, 24, 64, 100] {
        let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.5).collect();
        let plan = cpp.real_plan(n).expect("plan");
        let mut input = cpp.buffer(n).expect("buffer");
        input.as_mut_slice().copy_from_slice(&x);
        let mut out = cpp.buffer(2 * n).expect("buffer");
        plan.fwd0(&input, &mut out).expect("transform");
        let want = dft(&x.iter().map(|&v| (v, 0.0)).collect::<Vec<_>>());
        for (got, w) in out.as_slice().as_chunks::<2>().0.iter().zip(want) {
            assert!((got[0] - w.0).abs() < 1e-9 && (got[1] - w.1).abs() < 1e-9, "n = {n}");
        }
    }
}

/// The inverse sum `sum_j x_j e^(+2 pi i j k / n)`, no scale.
fn idft(x: &[(f64, f64)]) -> Vec<(f64, f64)> {
    dft(&x.iter().map(|&(a, b)| (a, -b)).collect::<Vec<_>>()).into_iter().map(|(a, b)| (a, -b)).collect()
}

#[test]
fn a_complex_plan_inverts_without_scale_as_the_direct_sum() {
    let Some(cpp) = library() else { return };
    for n in [1usize, 2, 8, 12, 17, 64, 100] {
        let x: Vec<(f64, f64)> = (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
        let plan = cpp.complex_plan(n).expect("plan");
        let mut buf = cpp.buffer(2 * n).expect("buffer");
        for (d, p) in buf.as_mut_slice().as_chunks_mut::<2>().0.iter_mut().zip(&x) {
            d[0] = p.0;
            d[1] = p.1;
        }
        plan.inv(&mut buf).expect("transform");
        for (got, want) in buf.as_slice().as_chunks::<2>().0.iter().zip(idft(&x)) {
            assert!((got[0] - want.0).abs() < 1e-9 && (got[1] - want.1).abs() < 1e-9, "n = {n}");
        }
    }
}

#[test]
fn a_real_plan_inverts_a_spectrum_without_scale() {
    let Some(cpp) = library() else { return };
    for n in [2usize, 8, 24, 64, 100] {
        let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.5).collect();
        let spectrum = dft(&x.iter().map(|&v| (v, 0.0)).collect::<Vec<_>>());
        let plan = cpp.real_plan(n).expect("plan");
        let mut input = cpp.buffer(2 * n).expect("buffer");
        for (d, p) in input.as_mut_slice().as_chunks_mut::<2>().0.iter_mut().zip(&spectrum) {
            d[0] = p.0;
            d[1] = p.1;
        }
        let mut out = cpp.buffer(n).expect("buffer");
        plan.inv(&mut input, &mut out).expect("transform");
        for (got, want) in out.as_slice().iter().zip(&x) {
            assert!((got - n as f64 * want).abs() < 1e-8, "n = {n}");
        }
    }
}

/// D126: every backend the library can run on this CPU gives plans that match the direct sum and say
/// they use it; one it cannot run is refused with the library's status, so no run loses its rows quietly.
#[test]
fn a_named_backend_is_used_or_refused() {
    let Some(_) = library() else { return };
    let path = PathBuf::from(std::env::var_os("OTFFT_C_LIBRARY").unwrap());
    let mut used = Vec::new();
    for &backend in Backend::ALL {
        let cpp = Cpp::load(&path).unwrap();
        let available = cpp.backend_available(backend);
        let cpp = match cpp.with_backend(backend) {
            Ok(c) => c,
            Err(e) => {
                assert!(!available, "{backend:?} is available but refused: {e}");
                assert!(matches!(e, CppError::Status(ref s) if s == "unsupported backend"), "{e}");
                continue;
            }
        };
        assert!(available, "{backend:?}");
        assert_eq!(cpp.requested_backend(), backend);
        used.push(backend.name());
        for n in [1usize, 8, 64, 100, 1 << 12] {
            let x: Vec<(f64, f64)> = (0..n).map(|i| ((i as f64 * 0.37).sin(), (i as f64 * 0.11).cos())).collect();
            let want = dft(&x);
            let plan = cpp.complex_plan(n).expect("plan");
            if backend != Backend::Auto {
                assert_eq!(Backend::from_name(plan.isa()), Some(backend), "n = {n}: {}", plan.isa());
            }
            let mut buf = cpp.buffer(2 * n).unwrap();
            for (d, &(re, im)) in buf.as_mut_slice().chunks_mut(2).zip(&x) {
                d[0] = re;
                d[1] = im;
            }
            plan.fwd0(&mut buf).unwrap();
            for (k, &(re, im)) in want.iter().enumerate() {
                let (a, b) = (buf.as_slice()[2 * k], buf.as_slice()[2 * k + 1]);
                assert!((a - re).abs() < 1e-8 * n as f64 && (b - im).abs() < 1e-8 * n as f64, "{backend:?} n = {n} k = {k}");
            }
            let real = cpp.real_plan(2 * n).expect("real plan");
            if backend != Backend::Auto {
                assert_eq!(Backend::from_name(real.isa()), Some(backend), "real 2n = {}: {}", 2 * n, real.isa());
            }
        }
    }
    eprintln!("backends used: {used:?}");
    assert!(used.len() >= 2, "AUTO and at least the backend it picks are available");
}

/// D126: a run with a named backend has rows of the library that name that backend as `isa`.
#[test]
fn a_run_with_a_named_backend_names_it_in_its_rows() {
    let Some(cpp) = library() else { return };
    // the backend AUTO picks is available on every machine that runs the library
    let picked = Backend::from_name(cpp.complex_plan(256).unwrap().isa()).expect("a known backend");
    let cpp = cpp.with_backend(picked).unwrap();
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, cpp: Some(Arc::new(cpp)), fftw: None };
    let jobs = [Job { kind: Kind::Complex, length: 256 }, Job { kind: Kind::Real, length: 256 }];
    let profile = run(Preset::Quick, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    for kind in ["complex", "real"] {
        let m = profile.measurements.iter().find(|m| m.library == CPP && m.kind == kind).expect("a C++ row");
        assert!(m.correct, "{kind}");
        assert_eq!(m.isa.as_deref().and_then(Backend::from_name), Some(picked), "{kind}");
    }
}

#[test]
fn a_bad_length_is_a_status_not_a_crash() {
    let Some(cpp) = library() else { return };
    assert!(cpp.real_plan(7).is_err(), "odd real length");
    assert!(cpp.complex_plan(0).is_err(), "length 0");
}

#[test]
fn a_run_with_the_library_has_its_rows_and_its_version() {
    let Some(cpp) = library() else { return };
    let version = cpp.version().to_string();
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, cpp: Some(Arc::new(cpp)), fftw: None };
    let jobs = [Job { kind: Kind::Complex, length: 256 }, Job { kind: Kind::Real, length: 256 }];
    let profile = run(Preset::Quick, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    assert!(profile.libraries.iter().any(|l| l.name == CPP && l.version == version));
    for kind in ["complex", "real"] {
        let m = profile.measurements.iter().find(|m| m.library == CPP && m.kind == kind).expect("a C++ row");
        assert!(m.correct && m.median_ns.is_some() && m.isa.is_some(), "{kind}");
    }
}

/// UI-4: 2^16 is above the length from which the C++ library uses its threads (CAPI-9).
#[test]
fn a_plan_on_two_threads_gives_the_transform_of_one() {
    let Some(cpp) = library() else { return };
    let n = 1usize << 16;
    let run = |threads| {
        let plan = cpp.complex_plan_threads(n, threads).expect("plan");
        let mut buf = cpp.buffer(2 * n).unwrap();
        for (i, v) in buf.as_mut_slice().iter_mut().enumerate() {
            *v = (i as f64 * 0.37).sin();
        }
        plan.fwd0(&mut buf).unwrap();
        buf.as_slice().to_vec()
    };
    let (one, two) = (run(1), run(2));
    let err: f64 = one.iter().zip(&two).map(|(a, b)| (a - b).powi(2)).sum();
    let size: f64 = one.iter().map(|a| a * a).sum();
    assert!(size > 0.0 && (err / size).sqrt() < 1e-12);
    assert!(cpp.complex_plan_threads(n, 0).is_err());
    // the app drops the library on *Don't use*; OpenMP's worker threads must survive that
    drop(cpp);
    std::thread::sleep(std::time::Duration::from_millis(500));
}

/// D102: the real plan on two threads gives the transform of one, and the direct sum at sampled bins.
#[test]
fn a_real_plan_on_two_threads_gives_the_transform_of_one_and_the_direct_sum() {
    let Some(cpp) = library() else { return };
    let n = 1usize << 16;
    let x: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin() + 0.1 * (i % 7) as f64).collect();
    let run = |threads| {
        let plan = cpp.real_plan_threads(n, threads).expect("plan");
        let mut input = cpp.buffer(n).unwrap();
        input.as_mut_slice().copy_from_slice(&x);
        let mut out = cpp.buffer(2 * n).unwrap();
        plan.fwd0(&input, &mut out).unwrap();
        out.as_slice().to_vec()
    };
    let (one, two) = (run(1), run(2));
    let err: f64 = one.iter().zip(&two).map(|(a, b)| (a - b).powi(2)).sum();
    let size: f64 = one.iter().map(|a| a * a).sum();
    assert!(size > 0.0 && (err / size).sqrt() < 1e-12);
    for k in [0usize, 1, 7, 1000, n / 2 - 1, n / 2, n / 2 + 5, n - 1] {
        let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (j, &v)| {
            let t = -2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
            (re + v * t.cos(), im + v * t.sin())
        });
        let scale = n as f64; // fwd0 has no scale
        assert!((two[2 * k] - re).abs() < 1e-9 * scale && (two[2 * k + 1] - im).abs() < 1e-9 * scale, "bin {k}");
    }
    assert!(cpp.real_plan_threads(n, 0).is_err());
}

/// D102: the real transform from 2^20 gets a row of the C++ library for each thread count.
#[test]
fn a_real_run_with_threads_has_a_row_of_the_library_for_the_count() {
    let Some(cpp) = library() else { return };
    let libs = otfft_bench_core::run::Libs { cpp: Some(&cpp), ..Default::default() };
    let scope = otfft_bench_core::run::Scope { threads: vec![2], samples: 3, ..Default::default() };
    let rows = otfft_bench_core::run::real_thread_rows(1 << 20, &scope, 0.0005, &libs);
    let row = rows.iter().find(|m| m.library == otfft_bench_core::run::CPP).expect("a row");
    assert!(row.correct && row.kind == "real" && row.threads == 2 && row.median_ns.is_some());
}

#[test]
fn a_run_with_threads_has_a_row_of_the_library_for_the_count() {
    let Some(cpp) = library() else { return };
    let libs = otfft_bench_core::run::Libs { cpp: Some(&cpp), ..Default::default() };
    let scope = otfft_bench_core::run::Scope { threads: vec![2], samples: 3, ..Default::default() };
    let rows = otfft_bench_core::run::thread_rows(1 << 19, &scope, 0.0005, &libs);
    let row = rows.iter().find(|m| m.library == otfft_bench_core::run::CPP).expect("a row");
    assert!(row.correct && row.threads == 2 && row.median_ns.is_some());
}
