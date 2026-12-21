//! UI-26: the system score.

use otfft_bench_core::kpi::{LENGTHS, format_value, mflops, score};
use otfft_bench_core::profile::{Measurement, Profile};
use otfft_bench_core::run::{Options, Preset, complex_jobs, run};
use std::sync::atomic::AtomicBool;

fn base() -> Profile {
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, ..Options::default() };
    run(Preset::Quick, &complex_jobs(&[16]), &options, &AtomicBool::new(false), &mut |_| {})
}

fn row(p: &Profile, kind: &str, n: usize, ns: f64) -> Measurement {
    Measurement {
        kind: kind.to_string(),
        length: n,
        library: "otfft-rs".to_string(),
        isa: Some(p.machine.detected_isa.clone()),
        class: None,
        threads: 1,
        samples_ns: vec![ns; 7],
        median_ns: Some(ns),
        correct: true,
        noisy: false,
    }
}

/// A profile whose otfft-rs rows give `mflops` at each of the `lengths` powers of two (2^k), for `kind`.
fn with(kind: &str, ks: &[u32], target_mflops: f64) -> Profile {
    let mut p = base();
    p.measurements.clear();
    for &k in ks {
        let n = 1usize << k;
        let ns = mflops(kind, n, 1.0) / target_mflops; // mflops scales as 1 / time
        p.measurements.push(row(&p, kind, n, ns));
    }
    p
}

#[test]
fn the_speed_of_a_transform_is_five_n_log_n_over_the_time_and_half_of_that_for_real() {
    // 1024 points in 10240 ns: 5 * 1024 * 10 = 51200 flops in 10.24 us = 5000 MFLOPS
    assert!((mflops("complex", 1024, 10_240.0) - 5000.0).abs() < 1e-6);
    assert!((mflops("real", 1024, 10_240.0) - 2500.0).abs() < 1e-6);
}

#[test]
fn the_score_of_a_kind_is_the_geometric_mean_of_its_lengths() {
    let mut p = with("complex", &[4, 8, 12], 1.0);
    p.measurements.clear();
    for (k, target) in [(4u32, 1000.0), (8, 4000.0), (12, 2000.0)] {
        let n = 1usize << k;
        p.measurements.push(row(&p, "complex", n, 5.0 * n as f64 * k as f64 / target * 1e3));
    }
    let s = score(&p).expect("three lengths are enough");
    let expect = (1000.0f64 * 4000.0 * 2000.0).powf(1.0 / 3.0);
    assert!((s.value - expect).abs() < 1e-6 * expect, "{} against {}", s.value, expect);
    assert_eq!(s.complex.as_ref().unwrap().lengths, 3);
    assert!(s.real.is_none() && !s.is_complete());
}

#[test]
fn the_score_of_both_kinds_is_the_geometric_mean_of_the_two_and_a_full_run_is_complete() {
    let ks: Vec<u32> = (4..=22).collect();
    let mut p = with("complex", &ks, 4000.0);
    p.measurements.extend(with("real", &ks, 1000.0).measurements);
    let s = score(&p).unwrap();
    assert!((s.complex.as_ref().unwrap().mflops - 4000.0).abs() < 1e-6);
    assert!((s.real.as_ref().unwrap().mflops - 1000.0).abs() < 1e-6);
    assert!((s.value - 2000.0).abs() < 1e-6, "sqrt(4000 * 1000): {}", s.value);
    assert!(s.is_complete() && s.complex.unwrap().lengths == LENGTHS);
}

#[test]
fn only_the_rows_the_score_is_defined_on_count() {
    let ks = [4u32, 6, 8, 10];
    let mut p = with("complex", &ks, 1000.0);
    let good = p.measurements.clone();
    // rows that must not change the score: other library, a class, threads, another instruction set,
    // a length that is not a power of two, one beyond 2^22, one below 2^4, a wrong one
    let mut extra = Vec::new();
    for tweak in 0..8 {
        let mut m = row(&p, "complex", 512, 1.0); // a length the good rows do not have, with an absurd speed
        match tweak {
            0 => m.library = "rustfft".to_string(),
            1 => m.class = Some("Dif8".to_string()),
            2 => m.threads = 4,
            3 => m.isa = Some("scalar-not-detected".to_string()),
            4 => m.length = 300,
            5 => m.length = 1 << 23,
            6 => m.length = 8,
            _ => m.correct = false,
        }
        extra.push(m);
    }
    p.measurements.extend(extra);
    let s = score(&p).unwrap();
    assert!((s.value - 1000.0).abs() < 1e-6, "{}", s.value);
    assert_eq!(s.complex.as_ref().unwrap().lengths, good.len());
    assert_eq!(s.noisy_used, 0);
}

#[test]
fn too_few_lengths_give_no_score_and_a_noisy_length_stays_in_and_is_counted() {
    assert!(score(&with("complex", &[4, 8], 1000.0)).is_none());
    let mut p = with("complex", &[4, 6, 8, 10], 1000.0);
    p.measurements[0].noisy = true;
    p.measurements[1].noisy = true;
    let s = score(&p).unwrap();
    assert_eq!(s.complex.as_ref().unwrap().lengths, 4, "a noisy row keeps its length in the score");
    assert_eq!(s.noisy_used, 2);
    assert!(s.summary().contains("2 of its rows are noisy"), "{}", s.summary());
    // a wrong row has no time and leaves its length out
    p.measurements[2].correct = false;
    p.measurements[3].correct = false;
    assert!(score(&p).is_none(), "two right lengths of four");
}

#[test]
fn a_real_quick_run_has_a_partial_score_that_says_so() {
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, ..Options::default() };
    let jobs = complex_jobs(&[16, 256, 4096, 65536]);
    let p = run(Preset::Quick, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
    let s = score(&p).expect("four lengths");
    assert!(s.value > 0.0 && !s.is_complete());
    assert!(s.summary().contains("partial") && s.summary().contains("complex"), "{}", s.summary());
}

#[test]
fn the_number_is_written_with_thin_spaces_between_thousands() {
    assert_eq!(format_value(31_245.4), "31\u{2009}245");
    assert_eq!(format_value(999.6), "1\u{2009}000");
    assert_eq!(format_value(7.0), "7");
    assert_eq!(format_value(1_234_567.0), "1\u{2009}234\u{2009}567");
}
