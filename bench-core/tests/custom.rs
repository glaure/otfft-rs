//! The custom run of UI-2.

use otfft_bench_core::custom::{Custom, parse_lengths};
use otfft_bench_core::run::{Event, Job, Kind, Options, Preset, run_live_scoped};
use std::sync::atomic::AtomicBool;

fn form(lengths: &str) -> Custom {
    Custom { lengths: lengths.to_string(), ..Custom::default() }
}

#[test]
fn lengths_are_numbers_powers_and_ranges() {
    assert_eq!(parse_lengths("1000, 2^4, 12").unwrap(), [12, 16, 1000]);
    assert_eq!(parse_lengths("2^3..2^6; 16").unwrap(), [8, 16, 32, 64]);
    assert_eq!(parse_lengths(" 7 ,, ").unwrap(), [7]);
}

#[test]
fn bad_lengths_are_named() {
    for bad in ["0", "abc", "2^99", "2^6..2^3", "8..16", "999999999999"] {
        let e = parse_lengths(bad).unwrap_err();
        assert!(e.contains(bad), "{bad}: {e}");
    }
    assert!(parse_lengths("  ").is_err());
}

#[test]
fn the_real_transform_gets_the_even_lengths() {
    let c = Custom { real: true, ..form("15, 16") };
    let (jobs, _) = c.plan().unwrap();
    let job = |kind, length| Job { kind, length };
    assert_eq!(jobs, [job(Kind::Complex, 15), job(Kind::Complex, 16), job(Kind::Real, 16)]);
    let only_odd = Custom { complex: false, real: true, ..form("15") };
    assert!(only_odd.plan().unwrap_err().contains("even"));
}

#[test]
fn a_form_that_would_measure_nothing_of_what_it_says_is_refused() {
    assert!(Custom { complex: false, ..form("16") }.plan().is_err());
    for samples in [0, 1, 6] {
        assert!(Custom { samples, ..form("16") }.plan().is_err());
    }
    assert!(Custom { threads: "x".to_string(), ..form("2^19") }.plan().is_err());
    let short = Custom { threads: "2".to_string(), ..form("1024") };
    assert!(short.plan().unwrap_err().contains("2^16"));
}

/// A real-only form with threads needs a length from `RealFft::THREADS_MIN_LEN` (D98, D118).
#[test]
fn a_real_form_with_threads_needs_twice_the_complex_length() {
    let real = |lengths: &str| Custom { complex: false, real: true, threads: "2".to_string(), ..form(lengths) };
    assert!(real("2^17").plan().unwrap_err().contains("2^18"));
    assert_eq!(real("2^18").plan().unwrap().1.threads, [2]);
}

#[test]
fn threads_are_sorted_and_one_is_implied() {
    let c = Custom { threads: "4, 1, 2, 4".to_string(), ..form("2^19") };
    assert_eq!(c.plan().unwrap().1.threads, [2, 4]);
}

fn run(c: &Custom) -> otfft_bench_core::profile::Profile {
    let (jobs, scope) = c.plan().unwrap();
    let options = Options { sample_seconds: 0.0005, pin_and_raise: false, ..Options::default() };
    run_live_scoped(Preset::Custom, &scope, &jobs, &options, &AtomicBool::new(false), &mut |_: Event| {})
}

#[test]
fn a_run_takes_the_samples_of_the_form() {
    let p = run(&Custom { samples: 3, real: true, ..form("16") });
    assert_eq!(p.settings.preset, "custom");
    assert_eq!(p.measurements.len(), 4);
    assert!(p.measurements.iter().all(|m| m.correct && m.samples_ns.len() == 3));
}

#[test]
fn without_rustfft_only_otfft_rs_is_timed_and_still_checked() {
    let p = run(&Custom { rustfft: false, real: true, ..form("16, 64") });
    assert_eq!(p.measurements.len(), 4);
    assert!(p.measurements.iter().all(|m| m.library == "otfft-rs" && m.correct));
    assert!(!p.libraries.is_empty());
}
